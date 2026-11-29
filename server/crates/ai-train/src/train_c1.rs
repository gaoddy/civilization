//! C1 训练：单座位构筑环境 + PPO。
//!
//! 每批采集若干整局，按候选动作采样并记录；采样打分走 `ai_model::forward`，
//! 优势由 Rust 算好写进共享内存，参数更新由 Python/MLX worker 承担。
//! 奖励由 `RecruitEnv` 给出（C0 棋盘强度差或战斗结果）。

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use ai_core::{ActionFeatures, CardIndex};
use ai_model::{ModelConfig, Weights, forward};
use rule_engine::data::Catalog;
use rule_engine::error::EngineError;

use crate::bridge::Hello;
use crate::data_c0::BoardSample;
use crate::env_recruit::{RecruitEnv, RewardMode};
use crate::ppo::{Batch, Metrics, PpoConfig, gae_objective, log_prob, masked_probs, sample_action};
use crate::random_policy::RandomPolicy;
use crate::trainer::{SubmitOptions, Trainer, TrainerError, production_layout};
use crate::weights_init::{copy_matching, seeded_weights};

/// 单局最多推进的决策数；正常对局远小于这个上限，超过视为异常并截断。
const EPISODE_GUARD: usize = 20_000;

/// C1 训练配置。
///
/// 默认结构与 C0 产物一致（512×4、嵌入 32），才能把 C0 的主干与价值头直接带进来。
#[derive(Debug, Clone)]
pub struct C1Config {
    pub model: ModelConfig,
    pub ppo: PpoConfig,
    /// 总训练局数。
    pub episodes: usize,
    /// 每次 PPO 更新采集的局数。
    pub batch_episodes: usize,
    pub seed: u64,
    /// 奖励用 C0 棋盘强度差（需要 C0 权重）；否则直接用战斗结果。
    pub value_reward: bool,
    /// 用 C0 权重初始化主干与价值头。
    pub init_from_c0: bool,
    /// 并行采样线程数；0 表示按可用 CPU 核数自动取。
    pub sample_threads: usize,
    /// 是否从 `run_dir/checkpoint.safetensors` 续训；默认关闭，已有检查点时报错。
    pub resume: bool,
    /// 是否置零 R1–R6 扩展观测/候选特征（消融实验）；默认关闭。
    pub ablate_features: bool,
}

impl Default for C1Config {
    fn default() -> Self {
        Self {
            model: ModelConfig {
                obs_dim: ai_core::OBS_DIM,
                card_emb: 32,
                hidden: 512,
                layers: 4,
            },
            ppo: PpoConfig::default(),
            episodes: 1000,
            batch_episodes: 8,
            seed: 0,
            value_reward: true,
            init_from_c0: true,
            sample_threads: 0,
            resume: false,
            ablate_features: false,
        }
    }
}

/// 训练产物。
#[derive(Debug)]
pub struct C1Output {
    pub weights: Weights,
    pub episodes: usize,
    pub mean_return: f32,
    pub last_metrics: Metrics,
    /// 从 C0 热启动时实际复制的张量数；未热启动为 0。
    pub c0_copied: usize,
    /// PPO 更新轮数与实际生效 / 被跳过的块数。
    pub rounds: usize,
    pub updates: usize,
    pub skipped_updates: usize,
}

/// C1 训练错误。
#[derive(Debug)]
pub enum C1Error {
    Trainer(TrainerError),
    Engine(EngineError),
    Model(ai_model::ModelError),
    Weights(crate::weights_init::CopyError),
    NoData(String),
}

impl std::fmt::Display for C1Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Trainer(error) => write!(f, "训练失败：{error}"),
            Self::Engine(error) => write!(f, "环境失败：{}", error.0),
            Self::Model(error) => write!(f, "模型失败：{error}"),
            Self::Weights(error) => write!(f, "权重初始化失败：{error}"),
            Self::NoData(message) => write!(f, "没有可用数据：{message}"),
        }
    }
}

impl std::error::Error for C1Error {}

impl From<TrainerError> for C1Error {
    fn from(error: TrainerError) -> Self {
        Self::Trainer(error)
    }
}

impl From<EngineError> for C1Error {
    fn from(error: EngineError) -> Self {
        Self::Engine(error)
    }
}

impl From<ai_model::ModelError> for C1Error {
    fn from(error: ai_model::ModelError) -> Self {
        Self::Model(error)
    }
}

impl From<crate::weights_init::CopyError> for C1Error {
    fn from(error: crate::weights_init::CopyError) -> Self {
        Self::Weights(error)
    }
}

fn empty_batch() -> Batch {
    Batch {
        obs: Vec::new(),
        actions: Vec::new(),
        masks: Vec::new(),
        logps: Vec::new(),
        values: Vec::new(),
        rewards: Vec::new(),
        dones: Vec::new(),
        candidates: Vec::new(),
        objective: None,
    }
}

fn append_batch(target: &mut Batch, mut source: Batch) {
    target.obs.append(&mut source.obs);
    target.actions.append(&mut source.actions);
    target.masks.append(&mut source.masks);
    target.logps.append(&mut source.logps);
    target.values.append(&mut source.values);
    target.rewards.append(&mut source.rewards);
    target.dones.append(&mut source.dones);
    target.candidates.append(&mut source.candidates);
}

/// 本轮下一次采样取多少局。
///
/// 正常按 `batch_episodes` 一块一块采；剩余不足两块时一次取完，避免最后
/// 一次提交只剩一两个小局、再次触发阈值跳过。
fn next_sample_count(remaining: usize, batch_episodes: usize) -> usize {
    if remaining <= batch_episodes.saturating_mul(2) {
        remaining
    } else {
        batch_episodes.min(remaining)
    }
}

/// 校验评测种子没有落进本次训练用过的随机流。
///
/// C1 每局用 `seed.wrapping_add(episode_index)` 作为环境种子；评测若从
/// 同一个区间取种子，就是在训练过的开局上评测。`eval_seeds` 必须有序。
pub fn validate_eval_seeds(
    train_seed: u64,
    episodes: usize,
    eval_seeds: &[u64],
) -> Result<(), String> {
    for index in 0..episodes {
        let seed = train_seed.wrapping_add(index as u64);
        if eval_seeds.binary_search(&seed).is_ok() {
            return Err(format!(
                "评测种子 {seed} 与训练第 {index} 局重叠；请改 --seed 或 --eval-seeds"
            ));
        }
    }
    Ok(())
}

/// 单座位采样 worker：独立环境、同一份权重快照与独立随机流。
struct C1Worker<'a> {
    env: RecruitEnv,
    weights: Weights,
    model: ModelConfig,
    distribution: &'a [BoardSample],
    heroes: &'a [String],
    seed: u64,
}

impl<'a> C1Worker<'a> {
    fn new(
        catalog: &Catalog,
        distribution: &'a [BoardSample],
        heroes: &'a [String],
        value_weights: Option<&Weights>,
        cfg: &C1Config,
        weights: &Weights,
    ) -> Result<Self, C1Error> {
        let mut env = RecruitEnv::new(catalog, value_weights.cloned(), cfg.model);
        env.set_ablation(cfg.ablate_features);
        env.set_reward_mode(if cfg.value_reward {
            RewardMode::Value
        } else {
            RewardMode::Combat
        });
        Ok(Self {
            env,
            weights: weights.clone(),
            model: cfg.model,
            distribution,
            heroes,
            seed: cfg.seed,
        })
    }

    fn run(&mut self, episode_index: usize) -> Result<(f32, Batch), C1Error> {
        // 每局独立随机流：结果与线程数、调度顺序无关。
        let mut rng = RandomPolicy::new(self.seed ^ 0x51EE_D1CE ^ episode_index as u64);
        let opponent = &self.distribution[episode_index % self.distribution.len()];
        let hero = self.heroes[rng.below(self.heroes.len() as u64) as usize].clone();
        self.env.reset(
            self.seed.wrapping_add(episode_index as u64),
            &hero,
            opponent,
        )?;
        let mut batch = empty_batch();
        let mut episode_return = 0.0f32;
        let mut steps = 0usize;
        let mut turn = self.env.turn();
        let mut per_turn = 0usize;
        while !self.env.is_done() && steps < EPISODE_GUARD {
            if self.env.turn() != turn {
                turn = self.env.turn();
                per_turn = 0;
            }
            let obs = self.env.observe();
            let candidates = self.env.action_candidates();
            let features: Vec<ActionFeatures> =
                candidates.iter().map(|(_, feature)| *feature).collect();
            let (logits, value) = forward(&self.weights, &self.model, &obs, &features)?;
            let mask = vec![true; features.len()];
            let forced = if per_turn >= crate::eval::DECISIONS_PER_TURN {
                candidates
                    .iter()
                    .position(|(candidate, _)| matches!(candidate, ai_core::Action::End))
            } else {
                None
            };
            let choice =
                forced.unwrap_or_else(|| sample_action(&masked_probs(&logits, &mask), &mut rng));
            let logp = log_prob(&logits, &mask, choice);
            let action = candidates[choice].0.clone();
            let stepped = self.env.step(action)?;
            episode_return += stepped.reward;
            batch.obs.push(obs);
            batch.actions.push(choice);
            batch.masks.push(mask);
            batch.logps.push(logp);
            batch.values.push(value);
            batch.rewards.push(stepped.reward);
            batch.dones.push(stepped.done);
            batch.candidates.push(features);
            steps += 1;
            per_turn += 1;
        }
        Ok((episode_return, batch))
    }
}

/// 并行跑一批 C1 局，结果按局序返回。
fn run_c1_batch(
    catalog: &Catalog,
    distribution: &[BoardSample],
    heroes: &[String],
    value_weights: Option<&Weights>,
    cfg: &C1Config,
    weights: &Weights,
    indices: &[usize],
) -> Result<Vec<(f32, Batch)>, C1Error> {
    let threads = crate::ppo::sample_threads(cfg.sample_threads, indices.len());
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::with_capacity(indices.len()));
    let failure = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let worker = || -> Result<(), C1Error> {
                    let mut worker =
                        C1Worker::new(catalog, distribution, heroes, value_weights, cfg, weights)?;
                    loop {
                        let slot = next.fetch_add(1, Ordering::Relaxed);
                        if slot >= indices.len() {
                            break;
                        }
                        let outcome = worker.run(indices[slot])?;
                        results.lock().expect("结果锁").push((slot, outcome));
                    }
                    Ok(())
                };
                if let Err(error) = worker() {
                    let mut slot = failure.lock().expect("错误锁");
                    if slot.is_none() {
                        *slot = Some(error);
                    }
                }
            });
        }
    });
    if let Some(error) = failure.into_inner().expect("错误锁") {
        return Err(error);
    }
    let mut collected = results.into_inner().expect("结果锁");
    collected.sort_by_key(|(slot, _)| *slot);
    Ok(collected.into_iter().map(|(_, outcome)| outcome).collect())
}

/// C1 的 hello：结构、目录计数与批次容量都来自本次配置。
fn hello_for(cfg: &C1Config, catalog: &Catalog, index: &CardIndex) -> Hello {
    let layout = production_layout();
    Hello {
        hidden: cfg.model.hidden,
        layers: cfg.model.layers,
        card_emb: cfg.model.card_emb,
        catalog_hash: ai_core::catalog_hash(catalog),
        n_cap: layout.n_cap,
        m_cap: layout.m_cap,
        card_count: index.card_count(),
        hero_count: index.hero_count(),
        skill_count: index.skill_count(),
        checkpoint_every: None,
        clip: Some(cfg.ppo.clip),
        value_clip: Some(cfg.ppo.value_clip),
        epochs: Some(cfg.ppo.epochs),
        lr: Some(cfg.ppo.lr),
        entropy: Some(cfg.ppo.entropy),
        min_update_decisions: Some(cfg.ppo.min_update_decisions),
        ..Hello::default()
    }
}

/// 训练 C1 策略；`python` 是训练环境解释器，`run_dir` 存放批次、权重与检查点。
pub fn train_c1(
    catalog: &Catalog,
    distribution: &[BoardSample],
    c0: Option<&Weights>,
    cfg: &C1Config,
    python: &Path,
    run_dir: &Path,
) -> Result<C1Output, C1Error> {
    if distribution.is_empty() {
        return Err(C1Error::NoData("棋盘分布为空".to_string()));
    }
    let heroes: Vec<String> = catalog.heroes.keys().cloned().collect();
    if heroes.is_empty() {
        return Err(C1Error::NoData("目录里没有英雄".to_string()));
    }
    let index = CardIndex::build(catalog);
    let mut weights = seeded_weights(
        &cfg.model,
        index.card_count(),
        index.hero_count(),
        index.skill_count(),
        cfg.seed,
    );
    // 续训时 worker 以检查点为准，初始权重不参与；此时不去做 C0 复制，
    // 避免旧目录与新 C0 形状不一致时把一次合法续训卡在无关的初始化上。
    let c0_copied = if cfg.init_from_c0 && !cfg.resume {
        let source = c0.ok_or_else(|| C1Error::NoData("热启动需要 C0 权重".to_string()))?;
        let copied = copy_matching(&mut weights, source)?;
        println!("从 C0 热启动：复制 {copied} 个张量");
        copied
    } else {
        if cfg.resume {
            println!("续训：忽略 C0 初始权重，以检查点为准");
        }
        0
    };
    let value_weights = if cfg.value_reward { c0.cloned() } else { None };
    if cfg.value_reward && value_weights.is_none() {
        return Err(C1Error::NoData("价值奖励需要 C0 权重".to_string()));
    }

    let hello = hello_for(cfg, catalog, &index);
    let layout = production_layout();
    let mut trainer = Trainer::start(python, run_dir, &hello, &weights, layout, cfg.resume)?;

    let mut returns = Vec::with_capacity(cfg.episodes);
    let mut episodes = 0usize;
    let mut last_metrics = Metrics::default();
    let mut rounds = 0usize;
    let mut updates = 0usize;
    let mut skipped_updates = 0usize;
    let sync_every = 3; // 每 3 轮同步一次权重
    while episodes < cfg.episodes {
        // 同一轮的所有样本都来自同一份权重快照；累计到阈值再提交，避免
        // 「不足 512 条就整批丢弃」。提交后重新取快照，不把旧策略样本带进
        // 下一次更新。
        let snapshot = trainer.weights().clone();
        let mut batch = empty_batch();
        rounds += 1;
        loop {
            let wanted = next_sample_count(cfg.episodes - episodes, cfg.batch_episodes);
            let indices: Vec<usize> = (episodes..episodes + wanted).collect();
            let outcomes = run_c1_batch(
                catalog,
                distribution,
                &heroes,
                value_weights.as_ref(),
                cfg,
                &snapshot,
                &indices,
            )?;
            for (episode_return, part) in outcomes {
                append_batch(&mut batch, part);
                returns.push(episode_return);
            }
            episodes += wanted;
            if batch.len() >= cfg.ppo.min_update_decisions || episodes >= cfg.episodes {
                break;
            }
        }
        if !batch.is_empty() {
            let objective = gae_objective(&batch, &cfg.ppo);
            batch.objective = Some(objective.clone());
            // 异步提交训练，不等待完成
            trainer.submit_async(&batch, &objective, SubmitOptions::default())?;
            // 周期性同步权重：每 sync_every 轮或最后一轮
            if rounds.is_multiple_of(sync_every) || episodes >= cfg.episodes {
                // 阻塞等待至少一次训练完成
                while trainer.sync_weights_if_ready()?.is_none() {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            // 注意：此时 outcome 信息无法立即获取，统计会延后
            // 临时方案：在最后 drain_pending 时汇总
            updates += 1; // 粗略计数
        }
    }

    // 等待所有待处理训练完成
    let pending_results = trainer.drain_pending()?;
    for result in pending_results {
        let step_metrics = Metrics::from_json(&result.metrics);
        let step_skipped = result
            .metrics
            .get("skipped")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        if step_skipped {
            skipped_updates += 1;
        } else {
            last_metrics = step_metrics;
        }
    }

    let mean_return = if returns.is_empty() {
        0.0
    } else {
        returns.iter().sum::<f32>() / returns.len() as f32
    };
    let weights = trainer.weights().clone();
    trainer.shutdown()?;
    Ok(C1Output {
        weights,
        episodes,
        mean_return,
        last_metrics,
        c0_copied,
        rounds,
        updates,
        skipped_updates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Catalog {
        Catalog::from_json(
            include_str!("../../../data/v0.1/cards.json"),
            include_str!("../../../data/v0.1/heroes.json"),
            include_str!("../../../data/v0.1/skills.json"),
            include_str!("../../../data/v0.1/config.json"),
            include_str!("../../../data/v0.1/taxonomy.json"),
        )
        .expect("卡表")
    }

    fn assert_candidates_ablated(candidates: &[ActionFeatures]) {
        for features in candidates {
            assert_eq!(
                features.values[ai_core::features::FEATURE_EFFECT_BOARD_VALUE],
                0.0,
                "候选棋盘价值效果位应清零"
            );
            assert_eq!(
                features.values[ai_core::features::FEATURE_EFFECT_HAND_VALUE],
                0.0,
                "候选手牌价值效果位应清零"
            );
        }
    }

    /// `C1Config::ablate_features` 必须到达 worker 的采样环境。
    #[test]
    fn ablate_config_reaches_c1_worker() {
        let catalog = catalog();
        let index = CardIndex::build(&catalog);
        let hero = catalog.heroes.keys().next().expect("英雄").clone();
        let cfg = C1Config {
            model: ModelConfig {
                obs_dim: ai_core::OBS_DIM,
                card_emb: 4,
                hidden: 8,
                layers: 1,
            },
            seed: 3,
            ablate_features: true,
            value_reward: false,
            init_from_c0: false,
            episodes: 1,
            ..C1Config::default()
        };
        let distribution = vec![BoardSample {
            hero: hero.clone(),
            playstyles: 0,
            board: Vec::new(),
        }];
        let heroes = vec![hero];
        let weights = seeded_weights(
            &cfg.model,
            index.card_count(),
            index.hero_count(),
            index.skill_count(),
            cfg.seed,
        );
        let mut worker = C1Worker::new(&catalog, &distribution, &heroes, None, &cfg, &weights)
            .expect("构造 C1 worker");
        assert!(worker.env.ablation(), "采样环境应开启消融");

        let (_, batch) = worker.run(0).expect("C1 采样");
        assert!(!batch.obs.is_empty(), "应采样到决策");
        for obs in &batch.obs {
            assert!(crate::ablation::is_ablated(obs), "C1 观测应已消融");
        }
        for candidates in &batch.candidates {
            assert_candidates_ablated(candidates);
        }
    }

    #[test]
    fn c1_defaults_are_sized_for_updates() {
        let cfg = C1Config::default();
        assert_eq!(cfg.episodes, 1000);
        assert_eq!(cfg.batch_episodes, 8);
    }

    #[test]
    fn next_sample_count_uses_blocks_then_folds_tail() {
        assert_eq!(next_sample_count(1000, 8), 8);
        assert_eq!(next_sample_count(16, 8), 16, "剩余两块时一次取完");
        assert_eq!(next_sample_count(15, 8), 15, "不足两块时不留小尾巴");
        assert_eq!(next_sample_count(3, 8), 3);
    }

    #[test]
    fn hello_includes_update_threshold() {
        let catalog = catalog();
        let index = CardIndex::build(&catalog);
        let cfg = C1Config::default();
        let hello = hello_for(&cfg, &catalog, &index);
        assert_eq!(
            hello.min_update_decisions,
            Some(cfg.ppo.min_update_decisions)
        );
    }

    #[test]
    fn eval_seeds_are_disjoint_from_training_stream() {
        let seeds = crate::eval::eval_seeds(200);
        assert_eq!(seeds.first().copied(), Some(crate::eval::EVAL_SEED_BASE));
        assert_eq!(seeds.len(), 200);
        validate_eval_seeds(0, 1000, &seeds).expect("默认训练与评测种子不相交");
    }

    #[test]
    fn eval_seed_collision_is_rejected() {
        let seeds = vec![crate::eval::EVAL_SEED_BASE, crate::eval::EVAL_SEED_BASE + 1];
        let error = validate_eval_seeds(crate::eval::EVAL_SEED_BASE - 1, 2, &seeds)
            .expect_err("训练种子落进评测段必须报错");
        assert!(error.contains("重叠"), "{error}");
    }
}
