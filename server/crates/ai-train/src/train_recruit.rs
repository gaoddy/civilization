//! 单座位构筑训练：单座位构筑环境 + PPO。
//!
//! 每批采集若干整局，按候选动作采样并记录；采样打分走 `ai_model::forward`，
//! 优势由 Rust 算好写进共享内存，参数更新由 Python/MLX worker 承担。
//! 奖励由 `RecruitEnv` 给出（棋盘估值的棋盘强度差或战斗结果）。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use ai_core::{Action, ActionFeatures, CardIndex, MAX_REARRANGE_PER_TURN};
use ai_model::{ModelConfig, Weights, forward};
use rule_engine::data::Catalog;
use rule_engine::error::EngineError;
use rule_engine::state::MinionInstance;

use crate::board_pairs::BoardSample;
use crate::bridge::Hello;
use crate::env_recruit::{LEARNING_SEAT, RecruitEnv, RewardMode, RewardShape};
use crate::ppo::{Batch, Metrics, PpoConfig, gae_objective, log_prob, masked_probs, sample_action};
use crate::random_policy::RandomPolicy;
use crate::rearrange::{RearrangeGate, resulting_key};
use crate::train_full_game::{decision_reward, prepare_candidates};
use crate::trainer::{SubmitOptions, Trainer, TrainerError, production_layout};
use crate::weights_init::{copy_matching, seeded_weights};

/// 单局最多推进的决策数；正常对局远小于这个上限，超过视为异常并截断。
const EPISODE_GUARD: usize = 20_000;

/// 英雄抽样口径。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeroMode {
    /// 每 `heroes.len()` 局一轮、轮内每个英雄恰好一次；默认。
    #[default]
    Uniform,
    /// 每局独立均匀抽样；只作对照，少局数下次数会偏斜。
    Random,
}

/// 单座位构筑训练配置。
///
/// 默认结构与棋盘估值产物一致（512×4、嵌入 32），才能把棋盘估值的主干与价值头直接带进来。
#[derive(Debug, Clone)]
pub struct RecruitConfig {
    pub model: ModelConfig,
    pub ppo: PpoConfig,
    /// 总训练局数。
    pub episodes: usize,
    /// 每次 PPO 更新采集的局数。
    pub batch_episodes: usize,
    pub seed: u64,
    /// 奖励用棋盘估值的棋盘强度差（需要棋盘估值权重）；否则直接用战斗结果。
    ///
    /// 默认关闭：估值价值头当奖励时策略会利用其偏差，真实胜率随更新次数下降
    /// （674 卡表 2000 局 249 次更新后胜率 0.10；同一配置改用战斗胜负为 0.72）。
    pub value_reward: bool,
    /// 用棋盘估值权重初始化主干与价值头。
    pub init_from_board_value: bool,
    /// 并行采样线程数；0 表示按可用 CPU 核数自动取。
    pub sample_threads: usize,
    /// 是否从 `run_dir/checkpoint.safetensors` 续训；默认关闭，已有检查点时报错。
    /// 续训只补 `run/progress.json` 记录的剩余局数；没有进度记录时报错。
    pub resume: bool,
    /// 是否置零 R1–R6 扩展观测/候选特征（消融实验）；默认关闭。
    pub ablate_features: bool,
    /// holdout 棋盘比例；`0` 表示不切分。
    pub holdout_ratio: f32,
    /// 每多少局保存一次快照；`None` 表示不保存。
    pub snapshot_every: Option<usize>,
    /// 每多少局评测一次并写入曲线；`None` 表示只在结束时评测。
    pub eval_every: Option<usize>,
    /// 快照与曲线评测使用的评测种子数。
    pub snapshot_eval_seeds: usize,
    /// combat 奖励每次 EndRecruit 模拟的战斗场数；1 表示单场。
    pub combat_samples: u8,
    /// combat 奖励塑形口径。
    pub reward_shape: RewardShape,
    /// 英雄抽样口径。
    pub hero_mode: HeroMode,
    /// KL 正则参考策略权重路径；`kl_coef > 0` 时必填。
    pub reference_weights: Option<PathBuf>,
    /// 相对参考策略的行为 KL 惩罚系数；`0` 表示关闭。
    pub kl_coef: f32,
}

impl Default for RecruitConfig {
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
            value_reward: false,
            init_from_board_value: true,
            sample_threads: 0,
            resume: false,
            ablate_features: false,
            holdout_ratio: 0.2,
            snapshot_every: None,
            eval_every: None,
            snapshot_eval_seeds: 100,
            combat_samples: 1,
            reward_shape: RewardShape::Binary,
            hero_mode: HeroMode::Uniform,
            reference_weights: None,
            kl_coef: 0.0,
        }
    }
}

/// `--config` 文件里的实验参数：只覆盖给出的项，未给出的保持默认。
///
/// 字段与命令行参数同名；命令行显式给出的值优先于文件。
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecruitFileConfig {
    pub episodes: Option<usize>,
    pub batch_episodes: Option<usize>,
    pub seed: Option<u64>,
    /// 对手棋盘池大小；只由 `train-recruit` 子命令使用。
    pub distribution: Option<usize>,
    /// 评测种子数；只由 `train-recruit` 子命令使用。
    pub eval_seeds: Option<usize>,
    pub sample_threads: Option<usize>,
    pub value_reward: Option<bool>,
    pub ablate_features: Option<bool>,
    pub holdout_ratio: Option<f32>,
    pub snapshot_every: Option<usize>,
    pub eval_every: Option<usize>,
    pub snapshot_eval_seeds: Option<usize>,
    pub combat_samples: Option<u8>,
    pub reward_shape: Option<RewardShape>,
    pub hero_mode: Option<HeroMode>,
    pub lr: Option<f32>,
    pub entropy: Option<f32>,
    pub entropy_floor_ratio: Option<f32>,
    pub grad_clip: Option<f32>,
    pub gamma: Option<f32>,
    pub lambda: Option<f32>,
    pub clip: Option<f32>,
    pub epochs: Option<usize>,
    pub value_clip: Option<f32>,
    pub min_update_decisions: Option<usize>,
    pub hidden: Option<usize>,
    pub layers: Option<usize>,
    pub card_emb: Option<usize>,
}

impl RecruitConfig {
    /// 用配置文件覆盖默认值；只覆盖文件中出现的字段。
    pub fn apply_file(&mut self, file: &RecruitFileConfig) {
        if let Some(value) = file.episodes {
            self.episodes = value;
        }
        if let Some(value) = file.batch_episodes {
            self.batch_episodes = value;
        }
        if let Some(value) = file.seed {
            self.seed = value;
        }
        if let Some(value) = file.sample_threads {
            self.sample_threads = value;
        }
        if let Some(value) = file.value_reward {
            self.value_reward = value;
        }
        if let Some(value) = file.ablate_features {
            self.ablate_features = value;
        }
        if let Some(value) = file.holdout_ratio {
            self.holdout_ratio = value;
        }
        if let Some(value) = file.snapshot_every {
            self.snapshot_every = Some(value);
        }
        if let Some(value) = file.eval_every {
            self.eval_every = Some(value);
        }
        if let Some(value) = file.snapshot_eval_seeds {
            self.snapshot_eval_seeds = value;
        }
        if let Some(value) = file.combat_samples {
            self.combat_samples = value.max(1);
        }
        if let Some(value) = file.reward_shape {
            self.reward_shape = value;
        }
        if let Some(value) = file.hero_mode {
            self.hero_mode = value;
        }
        if let Some(value) = file.lr {
            self.ppo.lr = value;
        }
        if let Some(value) = file.entropy {
            self.ppo.entropy = value;
        }
        if let Some(value) = file.entropy_floor_ratio {
            self.ppo.entropy_floor_ratio = value;
        }
        if let Some(value) = file.grad_clip {
            self.ppo.grad_clip = value;
        }
        if let Some(value) = file.gamma {
            self.ppo.gamma = value;
        }
        if let Some(value) = file.lambda {
            self.ppo.lambda = value;
        }
        if let Some(value) = file.clip {
            self.ppo.clip = value;
        }
        if let Some(value) = file.epochs {
            self.ppo.epochs = value;
        }
        if let Some(value) = file.value_clip {
            self.ppo.value_clip = value;
        }
        if let Some(value) = file.min_update_decisions {
            self.ppo.min_update_decisions = value;
        }
        if let Some(value) = file.hidden {
            self.model.hidden = value;
        }
        if let Some(value) = file.layers {
            self.model.layers = value;
        }
        if let Some(value) = file.card_emb {
            self.model.card_emb = value;
        }
    }
}

/// 训练产物。
#[derive(Debug)]
pub struct RecruitOutput {
    /// 部署权重：有 holdout 评测点时取 best，否则取训练终点。
    pub weights: Weights,
    pub episodes: usize,
    pub mean_return: f32,
    pub last_metrics: Metrics,
    /// 从棋盘估值热启动时实际复制的张量数；未热启动为 0。
    pub board_value_copied: usize,
    /// PPO 更新轮数与实际生效 / 被跳过的块数。
    pub rounds: usize,
    pub updates: usize,
    pub skipped_updates: usize,
    /// 按局数记录的 holdout 评测曲线。
    pub curve: Vec<CurvePoint>,
    /// best 对应的局数；没有评测点时为 `None`。
    pub best_episodes: Option<usize>,
    /// 训练终点在 holdout 上的胜率；没有评测点时为 `None`。
    pub final_win_rate: Option<f32>,
    /// 按英雄统计的训练局数。
    pub hero_counts: BTreeMap<String, usize>,
}

/// 一个 holdout 评测点。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurvePoint {
    pub episodes: usize,
    pub win_rate: f32,
    pub mean_margin: f32,
}

/// 单座位构筑训练错误。
#[derive(Debug)]
pub enum RecruitError {
    Trainer(TrainerError),
    Engine(EngineError),
    Model(ai_model::ModelError),
    Weights(crate::weights_init::CopyError),
    NoData(String),
}

impl std::fmt::Display for RecruitError {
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

impl std::error::Error for RecruitError {}

impl From<TrainerError> for RecruitError {
    fn from(error: TrainerError) -> Self {
        Self::Trainer(error)
    }
}

impl From<EngineError> for RecruitError {
    fn from(error: EngineError) -> Self {
        Self::Engine(error)
    }
}

impl From<ai_model::ModelError> for RecruitError {
    fn from(error: ai_model::ModelError) -> Self {
        Self::Model(error)
    }
}

impl From<crate::weights_init::CopyError> for RecruitError {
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
/// 单座位构筑每局用 `seed.wrapping_add(episode_index)` 作为环境种子；评测若从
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

/// 第 `episode_index` 局使用的英雄下标。
///
/// 每 `heroes_len` 局为一轮，轮内每个英雄恰好出现一次；轮间顺序由 `seed` 洗牌。
/// 这样英雄训练次数只差 0 或 1，不会因为独立抽样在少局数下出现明显偏斜。
fn hero_slot(heroes_len: usize, seed: u64, episode_index: usize) -> usize {
    if heroes_len == 0 {
        return 0;
    }
    let round = episode_index / heroes_len;
    let slot = episode_index % heroes_len;
    let mut order: Vec<usize> = (0..heroes_len).collect();
    let mut rng = RandomPolicy::new(seed ^ 0x4852_4F45_4F53 ^ round as u64);
    for i in (1..heroes_len).rev() {
        let j = rng.below((i + 1) as u64) as usize;
        order.swap(i, j);
    }
    order[slot]
}

/// 单座位采样 worker：独立环境、同一份权重快照与独立随机流。
struct RecruitWorker<'a> {
    env: RecruitEnv,
    weights: Weights,
    model: ModelConfig,
    distribution: &'a [BoardSample],
    heroes: &'a [String],
    seed: u64,
    hero_mode: HeroMode,
}

impl<'a> RecruitWorker<'a> {
    fn new(
        catalog: &Catalog,
        distribution: &'a [BoardSample],
        heroes: &'a [String],
        value_weights: Option<&Weights>,
        cfg: &RecruitConfig,
        weights: &Weights,
    ) -> Result<Self, RecruitError> {
        let mut env = RecruitEnv::new(catalog, value_weights.cloned(), cfg.model);
        env.set_ablation(cfg.ablate_features);
        env.set_reward_mode(if cfg.value_reward {
            RewardMode::Value
        } else {
            RewardMode::Combat
        });
        env.set_reward_shape(cfg.reward_shape);
        env.set_combat_samples(cfg.combat_samples);
        Ok(Self {
            env,
            weights: weights.clone(),
            model: cfg.model,
            distribution,
            heroes,
            seed: cfg.seed,
            hero_mode: cfg.hero_mode,
        })
    }

    fn run(&mut self, episode_index: usize) -> Result<(f32, Batch, String), RecruitError> {
        // 每局独立随机流：结果与线程数、调度顺序无关。
        let mut rng = RandomPolicy::new(self.seed ^ 0x51EE_D1CE ^ episode_index as u64);
        let opponent = &self.distribution[rng.below(self.distribution.len() as u64) as usize];
        let hero = match self.hero_mode {
            HeroMode::Uniform => {
                self.heroes[hero_slot(self.heroes.len(), self.seed, episode_index)].clone()
            }
            HeroMode::Random => self.heroes[rng.below(self.heroes.len() as u64) as usize].clone(),
        };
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
        // 站位防护与完整对局同口径：每回合站位预算、按结果棋盘去重、非 `End`
        // 决策扣时间成本。没有这三道时站位零成本且可逆，策略会反复挪位置直到
        // `DECISIONS_PER_TURN` 上限，批次被无效站位淹没（S16 实测八成以上是站位）。
        let mut rearrange_used = 0usize;
        let mut gate = RearrangeGate::new(self.learning_board());
        while !self.env.is_done() && steps < EPISODE_GUARD {
            if self.env.turn() != turn {
                turn = self.env.turn();
                per_turn = 0;
                rearrange_used = 0;
                gate.reset(self.learning_board());
            }
            let obs = self.env.observe();
            let board = self.learning_board();
            let candidates = prepare_candidates(
                self.env.action_candidates(),
                board,
                &gate,
                rearrange_used,
                MAX_REARRANGE_PER_TURN,
                true,
            );
            if candidates.is_empty() {
                break;
            }
            let features: Vec<ActionFeatures> =
                candidates.iter().map(|(_, feature)| *feature).collect();
            let (logits, value) = forward(&self.weights, &self.model, &obs, &features)?;
            let mask = vec![true; features.len()];
            let forced = if per_turn >= crate::eval::DECISIONS_PER_TURN {
                candidates
                    .iter()
                    .position(|(candidate, _)| matches!(candidate, Action::End))
            } else {
                None
            };
            let choice =
                forced.unwrap_or_else(|| sample_action(&masked_probs(&logits, &mask), &mut rng));
            let logp = log_prob(&logits, &mask, choice);
            let action = candidates[choice].0.clone();
            let is_end = matches!(action, Action::End);
            let rearrange_key = match &action {
                Action::Rearrange { from, to } => {
                    Some(resulting_key(board, usize::from(*from), usize::from(*to)))
                }
                _ => None,
            };
            let stepped = self.env.step(action)?;
            if let Some(key) = rearrange_key {
                rearrange_used += 1;
                gate.record(key);
            }
            // 局回报只记战斗奖励，曲线与改动前同口径；时间成本只进训练批次。
            episode_return += stepped.reward;
            batch.obs.push(obs);
            batch.actions.push(choice);
            batch.masks.push(mask);
            batch.logps.push(logp);
            batch.values.push(value);
            batch.rewards.push(decision_reward(stepped.reward, is_end));
            batch.dones.push(stepped.done);
            batch.candidates.push(features);
            steps += 1;
            per_turn += 1;
        }
        Ok((episode_return, batch, hero))
    }

    /// 学习座位当前棋盘。
    fn learning_board(&self) -> &[MinionInstance] {
        &self.env.state().players[usize::from(LEARNING_SEAT)].board
    }
}

/// 并行跑一批单座位构筑局，结果按局序返回。
fn run_recruit_batch(
    catalog: &Catalog,
    distribution: &[BoardSample],
    heroes: &[String],
    value_weights: Option<&Weights>,
    cfg: &RecruitConfig,
    weights: &Weights,
    indices: &[usize],
) -> Result<Vec<(f32, Batch, String)>, RecruitError> {
    let threads = crate::ppo::sample_threads(cfg.sample_threads, indices.len());
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::with_capacity(indices.len()));
    let failure = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let worker = || -> Result<(), RecruitError> {
                    let mut worker = RecruitWorker::new(
                        catalog,
                        distribution,
                        heroes,
                        value_weights,
                        cfg,
                        weights,
                    )?;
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

/// 两次 holdout 评测之间的局数间隔；`eval_every` 与 `snapshot_every` 都给出时取较小值。
fn eval_interval(cfg: &RecruitConfig) -> Option<usize> {
    match (cfg.eval_every, cfg.snapshot_every) {
        (Some(left), Some(right)) => Some(left.min(right)),
        (left, right) => left.or(right),
    }
}

/// 保存一份快照权重与它在 holdout 上的评测结果。
fn save_snapshot(
    run_dir: &Path,
    episodes: usize,
    weights: &Weights,
    report: &crate::eval::EvalReport,
) -> Result<(), RecruitError> {
    let dir = run_dir.join("snapshots").join(episodes.to_string());
    std::fs::create_dir_all(&dir)
        .map_err(|error| RecruitError::NoData(format!("创建快照目录失败：{error}")))?;
    weights.save(&dir.join(ai_model::WEIGHTS_FILE))?;
    let payload = serde_json::json!({
        "episodes": episodes,
        "win_rate": report.win_rate,
        "mean_margin": report.mean_margin,
        "games": report.games,
    });
    std::fs::write(
        dir.join("eval.json"),
        serde_json::to_vec_pretty(&payload)
            .map_err(|error| RecruitError::NoData(format!("序列化快照评测失败：{error}")))?,
    )
    .map_err(|error| RecruitError::NoData(format!("写入快照评测失败：{error}")))?;
    Ok(())
}

/// 单座位构筑的 hello：结构、目录计数与批次容量都来自本次配置。
fn hello_for(cfg: &RecruitConfig, catalog: &Catalog, index: &CardIndex) -> Hello {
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
        kl_coef: (cfg.kl_coef > 0.0).then_some(cfg.kl_coef),
        ..Hello::default()
    }
}

/// 训练单座位构筑策略；`python` 是训练环境解释器，`run_dir` 存放批次、权重与检查点。
pub fn train_recruit(
    catalog: &Catalog,
    distribution: &[BoardSample],
    holdout: &[BoardSample],
    board_value: Option<&Weights>,
    cfg: &RecruitConfig,
    python: &Path,
    run_dir: &Path,
) -> Result<RecruitOutput, RecruitError> {
    if distribution.is_empty() {
        return Err(RecruitError::NoData("棋盘分布为空".to_string()));
    }
    let heroes: Vec<String> = crate::heroes::enabled_heroes(catalog);
    let per_hero = cfg.episodes / heroes.len().max(1);
    if per_hero < 20 {
        println!(
            "警告：{} 局 / {} 个英雄 ≈ {} 局每英雄，覆盖偏低；建议提高 --episodes",
            cfg.episodes,
            heroes.len(),
            per_hero
        );
    }
    if heroes.is_empty() {
        return Err(RecruitError::NoData("目录里没有英雄".to_string()));
    }
    let index = CardIndex::build(catalog);
    let mut weights = seeded_weights(
        &cfg.model,
        index.card_count(),
        index.hero_count(),
        index.skill_count(),
        cfg.seed,
    );
    // 续训时 worker 以检查点为准，初始权重不参与；此时不去做棋盘估值复制，
    // 避免旧目录与新棋盘估值形状不一致时把一次合法续训卡在无关的初始化上。
    let board_value_copied = if cfg.init_from_board_value && !cfg.resume {
        let source = board_value
            .ok_or_else(|| RecruitError::NoData("热启动需要棋盘估值权重".to_string()))?;
        let copied = copy_matching(&mut weights, source)?;
        println!("从棋盘估值热启动：复制 {copied} 个张量");
        copied
    } else {
        if cfg.resume {
            println!("续训：忽略棋盘估值初始权重，以检查点为准");
        }
        0
    };
    let value_weights = if cfg.value_reward {
        board_value.cloned()
    } else {
        None
    };
    if cfg.value_reward && value_weights.is_none() {
        return Err(RecruitError::NoData("价值奖励需要棋盘估值权重".to_string()));
    }

    // 续训从进度文件接着跑：只补剩余局数。没有进度记录时明确报错，
    // 不退回「再跑满全部局数」的旧行为；检查放在启动 worker 之前，失败不必拉起 Python。
    let saved_progress = if cfg.resume {
        let Some(saved) = crate::progress::load(run_dir).map_err(|error| {
            RecruitError::NoData(format!(
                "读取训练进度 {} 失败：{error}",
                crate::progress::progress_path(run_dir).display()
            ))
        })?
        else {
            return Err(RecruitError::NoData(format!(
                "续训需要 {}，但运行目录 {} 没有进度记录；旧运行目录请用「重跑本阶段」",
                crate::progress::PROGRESS_FILE,
                run_dir.display()
            )));
        };
        if saved.episodes_done > cfg.episodes {
            return Err(RecruitError::NoData(format!(
                "进度记录已完成 {} 局，超过本次总预算 {} 局；请调大 --episodes 或换运行目录",
                saved.episodes_done, cfg.episodes
            )));
        }
        println!(
            "从进度续训：已完成 {} / {} 局，更新 {} 次",
            saved.episodes_done, cfg.episodes, saved.updates
        );
        Some(saved)
    } else {
        None
    };

    if !cfg.kl_coef.is_finite() || cfg.kl_coef < 0.0 {
        return Err(RecruitError::NoData(format!(
            "kl_coef 必须为非负有限数：{}",
            cfg.kl_coef
        )));
    }
    if cfg.kl_coef > 0.0 {
        let reference_path = cfg.reference_weights.as_ref().ok_or_else(|| {
            RecruitError::NoData("开启 kl_coef 需要提供参考策略权重路径".to_string())
        })?;
        let reference = Weights::load(reference_path)?;
        std::fs::create_dir_all(run_dir)
            .map_err(|error| RecruitError::NoData(format!("创建运行目录失败：{error}")))?;
        reference.save(&run_dir.join(crate::trainer::REFERENCE_FILE))?;
    }
    let hello = hello_for(cfg, catalog, &index);
    let layout = production_layout();
    let mut trainer = Trainer::start(python, run_dir, &hello, &weights, layout, cfg.resume)?;
    if saved_progress.is_none() {
        // 只有全新运行才清旧进度；`Trainer::start` 已保证没有可续训的检查点。
        crate::progress::clear(run_dir)
            .map_err(|error| RecruitError::NoData(format!("清理旧进度失败：{error}")))?;
    }

    let mut returns = Vec::with_capacity(cfg.episodes);
    let mut hero_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut episodes = match saved_progress.as_ref() {
        None => 0,
        Some(saved) => {
            let start =
                crate::progress::resume_start(saved.episodes_done, trainer.checkpoint_episodes());
            if start.episodes < start.saved {
                println!(
                    "从检查点续训：进度记录 {} 局领先检查点的 {} 局，回退到检查点补跑中间 {} 局",
                    start.saved,
                    start.episodes,
                    start.saved - start.episodes
                );
            } else if start.episodes > start.saved {
                println!(
                    "从检查点续训：检查点 {} 局领先进度记录的 {} 局，以检查点为准",
                    start.episodes, start.saved
                );
            }
            start.episodes
        }
    };
    let mut last_metrics = Metrics::default();
    let mut rounds = 0usize;
    let mut updates = saved_progress
        .as_ref()
        .map(|progress| progress.updates)
        .unwrap_or(0);
    crate::progress::print_progress(
        "单座位构筑",
        episodes,
        cfg.episodes,
        "局",
        Some(&format!("更新 {updates}")),
    );
    let mut skipped_updates = 0usize;
    let sync_every = 3; // 每 3 轮同步一次权重
    // holdout 评测曲线与 best 选择；没有 holdout 或评测种子为 0 时跳过。
    let eval_seeds = crate::eval::eval_seeds(cfg.snapshot_eval_seeds);
    let can_evaluate = !holdout.is_empty() && !eval_seeds.is_empty();
    let eval_every = eval_interval(cfg);
    let mut curve: Vec<CurvePoint> = Vec::new();
    let mut best: Option<(usize, f32, Weights)> = None;
    let mut next_eval = eval_every.unwrap_or(usize::MAX).max(1);
    let mut next_snapshot = cfg.snapshot_every.unwrap_or(usize::MAX).max(1);
    while episodes < cfg.episodes {
        // 每批采样前先落进度：中断时最多重跑最后一批，不会跳过未训练的局。
        crate::progress::save(
            run_dir,
            &crate::progress::RunProgress::new(episodes, updates),
        )
        .map_err(|error| RecruitError::NoData(format!("写入训练进度失败：{error}")))?;
        // 同一轮的所有样本都来自同一份权重快照；累计到阈值再提交，避免
        // 「不足 512 条就整批丢弃」。提交后重新取快照，不把旧策略样本带进
        // 下一次更新。
        let snapshot = trainer.weights().clone();
        let mut batch = empty_batch();
        rounds += 1;
        loop {
            let wanted = next_sample_count(cfg.episodes - episodes, cfg.batch_episodes);
            let indices: Vec<usize> = (episodes..episodes + wanted).collect();
            let outcomes = run_recruit_batch(
                catalog,
                distribution,
                &heroes,
                value_weights.as_ref(),
                cfg,
                &snapshot,
                &indices,
            )?;
            for (episode_return, part, hero) in outcomes {
                append_batch(&mut batch, part);
                returns.push(episode_return);
                *hero_counts.entry(hero).or_insert(0) += 1;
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
            trainer.submit_async(
                &batch,
                &objective,
                SubmitOptions {
                    episodes_done: Some(episodes),
                    ..SubmitOptions::default()
                },
            )?;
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
            let mean_return = if returns.is_empty() {
                0.0
            } else {
                returns.iter().sum::<f32>() / returns.len() as f32
            };
            crate::progress::print_progress(
                "单座位构筑",
                episodes,
                cfg.episodes,
                "局",
                Some(&format!("更新 {updates}，均回报 {mean_return:+.2}")),
            );
        }
        if can_evaluate && episodes >= next_eval {
            // 取最新已同步的权重；没有新更新时沿用当前权重。
            trainer.sync_weights_if_ready()?;
            let current = trainer.weights().clone();
            let report = crate::eval::eval_recruit_with_ablation(
                catalog,
                &current,
                holdout,
                &eval_seeds,
                cfg.ablate_features,
            );
            curve.push(CurvePoint {
                episodes,
                win_rate: report.win_rate,
                mean_margin: report.mean_margin,
            });
            println!(
                "评测：局 {episodes}，胜率 {:.2}，均差 {:+.2}",
                report.win_rate, report.mean_margin
            );
            if best
                .as_ref()
                .is_none_or(|(_, rate, _)| report.win_rate > *rate)
            {
                best = Some((episodes, report.win_rate, current.clone()));
            }
            if episodes >= next_snapshot {
                save_snapshot(run_dir, episodes, &current, &report)?;
                next_snapshot = episodes.saturating_add(cfg.snapshot_every.unwrap_or(0).max(1));
            }
            next_eval = episodes.saturating_add(eval_every.unwrap_or(1).max(1));
        }
    }

    // 等待所有待处理训练完成
    let pending_results = trainer.drain_pending()?;
    crate::progress::save(
        run_dir,
        &crate::progress::RunProgress::new(episodes, updates),
    )
    .map_err(|error| RecruitError::NoData(format!("写入训练进度失败：{error}")))?;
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

    crate::progress::print_progress(
        "单座位构筑",
        episodes,
        cfg.episodes,
        "局",
        Some(&format!("更新 {updates}，跳过 {skipped_updates}")),
    );
    let mean_return = if returns.is_empty() {
        0.0
    } else {
        returns.iter().sum::<f32>() / returns.len() as f32
    };
    let final_weights = trainer.weights().clone();
    // 终点点也评一次，让曲线覆盖最后一个局数（批次可能跨过评测间隔）。
    if can_evaluate && curve.last().map(|point| point.episodes) != Some(episodes) {
        let report = crate::eval::eval_recruit_with_ablation(
            catalog,
            &final_weights,
            holdout,
            &eval_seeds,
            cfg.ablate_features,
        );
        curve.push(CurvePoint {
            episodes,
            win_rate: report.win_rate,
            mean_margin: report.mean_margin,
        });
        if best
            .as_ref()
            .is_none_or(|(_, rate, _)| report.win_rate > *rate)
        {
            best = Some((episodes, report.win_rate, final_weights.clone()));
        }
        if episodes >= next_snapshot {
            save_snapshot(run_dir, episodes, &final_weights, &report)?;
        }
    }
    let final_win_rate = curve.last().map(|point| point.win_rate);
    let (weights, best_episodes) = match best {
        Some((best_episodes, _, weights)) => (weights, Some(best_episodes)),
        None => (final_weights, None),
    };
    trainer.shutdown()?;
    Ok(RecruitOutput {
        weights,
        episodes,
        mean_return,
        last_metrics,
        board_value_copied,
        rounds,
        updates,
        skipped_updates,
        curve,
        best_episodes,
        final_win_rate,
        hero_counts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Catalog {
        Catalog::from_json(
            include_str!("../../../data/current/cards.json"),
            include_str!("../../../data/current/heroes.json"),
            include_str!("../../../data/current/skills.json"),
            include_str!("../../../data/current/config.json"),
            include_str!("../../../data/current/taxonomy.json"),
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

    /// `RecruitConfig::ablate_features` 必须到达 worker 的采样环境。
    #[test]
    fn ablate_config_reaches_recruit_worker() {
        let catalog = catalog();
        let index = CardIndex::build(&catalog);
        let hero = catalog.heroes.keys().next().expect("英雄").clone();
        let cfg = RecruitConfig {
            model: ModelConfig {
                obs_dim: ai_core::OBS_DIM,
                card_emb: 4,
                hidden: 8,
                layers: 1,
            },
            seed: 3,
            ablate_features: true,
            value_reward: false,
            init_from_board_value: false,
            episodes: 1,
            ..RecruitConfig::default()
        };
        let distribution = vec![BoardSample {
            hero: hero.clone(),
            playstyles: 0,
            turn: 0,
            era: 1,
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
        let mut worker = RecruitWorker::new(&catalog, &distribution, &heroes, None, &cfg, &weights)
            .expect("构造单座位构筑 worker");
        assert!(worker.env.ablation(), "采样环境应开启消融");

        let (_, batch, _) = worker.run(0).expect("单座位构筑采样");
        assert!(!batch.obs.is_empty(), "应采样到决策");
        for obs in &batch.obs {
            assert!(crate::ablation::is_ablated(obs), "单座位构筑观测应已消融");
        }
        for candidates in &batch.candidates {
            assert_candidates_ablated(candidates);
        }
    }

    /// 构筑采样与完整对局同口径的三道站位防护：每回合站位不超过预算、
    /// 非 `End` 决策扣时间成本。权重把类别头偏向站位，模拟训练中刷站位的策略；
    /// 没有防护时一回合会挪到 `DECISIONS_PER_TURN` 上限。
    #[test]
    fn recruit_sampling_applies_rearrange_guards() {
        let catalog = catalog();
        let index = CardIndex::build(&catalog);
        let hero = catalog.heroes.keys().next().expect("英雄").clone();
        let cfg = RecruitConfig {
            model: ModelConfig {
                obs_dim: ai_core::OBS_DIM,
                card_emb: 4,
                hidden: 8,
                layers: 1,
            },
            seed: 5,
            value_reward: false,
            init_from_board_value: false,
            episodes: 1,
            ..RecruitConfig::default()
        };
        let distribution = vec![BoardSample {
            hero: hero.clone(),
            playstyles: 0,
            turn: 0,
            era: 1,
            board: Vec::new(),
        }];
        let heroes = vec![hero];
        let mut weights = seeded_weights(
            &cfg.model,
            index.card_count(),
            index.hero_count(),
            index.skill_count(),
            cfg.seed,
        );
        let rearrange_kind = usize::from(Action::Rearrange { from: 0, to: 1 }.kind_index());
        weights.tensors.get_mut("kind.bias").expect("类别头偏置")[rearrange_kind] = 20.0;
        let mut worker = RecruitWorker::new(&catalog, &distribution, &heroes, None, &cfg, &weights)
            .expect("构造单座位构筑 worker");
        let (_, batch, _) = worker.run(0).expect("单座位构筑采样");

        let end_kind = usize::from(Action::End.kind_index());
        let mut per_turn = 0usize;
        let mut total_rearrange = 0usize;
        for (step, candidates) in batch.candidates.iter().enumerate() {
            let taken = &candidates[batch.actions[step]];
            let is_end = taken.values[end_kind] == 1.0;
            if taken.values[rearrange_kind] == 1.0 {
                per_turn += 1;
                total_rearrange += 1;
                assert!(
                    per_turn <= MAX_REARRANGE_PER_TURN,
                    "第 {step} 步：一回合站位 {per_turn} 次，超过预算"
                );
            }
            if is_end {
                per_turn = 0;
            } else {
                assert!(
                    (batch.rewards[step] + crate::train_full_game::STEP_COST).abs() < 1e-6,
                    "第 {step} 步非 End 决策应只扣时间成本，实际 {}",
                    batch.rewards[step]
                );
            }
        }
        assert!(total_rearrange > 0, "偏置后应采到站位，用例才有意义");
    }

    #[test]
    fn recruit_defaults_are_sized_for_updates() {
        let cfg = RecruitConfig::default();
        assert_eq!(cfg.episodes, 1000);
        assert_eq!(cfg.batch_episodes, 8);
        assert!(
            !cfg.value_reward,
            "默认用真实战斗胜负，估值奖励会被策略利用"
        );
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
        let cfg = RecruitConfig::default();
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

    #[test]
    fn file_config_overrides_only_given_fields() {
        let mut cfg = RecruitConfig::default();
        let file: RecruitFileConfig = serde_json::from_str(
            r#"{"episodes": 4000, "entropy": 0.02, "holdout_ratio": 0.3, "snapshot_every": 500}"#,
        )
        .expect("配置应能解析");
        cfg.apply_file(&file);
        assert_eq!(cfg.episodes, 4000);
        assert!((cfg.ppo.entropy - 0.02).abs() < 1e-6);
        assert!((cfg.holdout_ratio - 0.3).abs() < 1e-6);
        assert_eq!(cfg.snapshot_every, Some(500));
        assert_eq!(
            cfg.batch_episodes,
            RecruitConfig::default().batch_episodes,
            "未给出的项保持默认"
        );
        assert!(!cfg.value_reward, "未给出的奖励口径保持默认");
    }

    #[test]
    fn file_config_rejects_unknown_fields() {
        let error = serde_json::from_str::<RecruitFileConfig>(r#"{"episode": 10}"#)
            .expect_err("拼错字段必须报错");
        assert!(error.to_string().contains("unknown field"), "{error}");
    }

    #[test]
    fn hero_slots_are_uniform_per_round() {
        let len = 7;
        for round in 0..3 {
            let mut counted = vec![0usize; len];
            for slot in 0..len {
                counted[hero_slot(len, 42, round * len + slot)] += 1;
            }
            assert_eq!(counted, vec![1; len], "第 {round} 轮每个英雄恰好一次");
        }
    }

    #[test]
    fn hero_slots_cover_all_heroes_and_vary_by_round() {
        let len = 9;
        let first: Vec<usize> = (0..len).map(|i| hero_slot(len, 7, i)).collect();
        let second: Vec<usize> = (0..len).map(|i| hero_slot(len, 7, len + i)).collect();
        assert_ne!(first, second, "轮间顺序应由 seed 洗牌改变");
        let mut sorted = first;
        sorted.sort();
        assert_eq!(sorted, (0..len).collect::<Vec<_>>(), "一轮覆盖全部英雄");
    }
}
