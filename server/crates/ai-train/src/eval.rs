//! 单座位构筑评测：在冻结棋盘分布上按固定种子跑贪心打法。
//!
//! 评测只做推理（`ai_model::forward`），与训练后端无关；同一份权重、同一组种子
//! 与同一份分布必须给出同一份报告，用于比较检查点。

use std::collections::BTreeMap;

use ai_core::Action;
use ai_model::{ModelConfig, Weights, forward};
use rule_engine::data::Catalog;
use serde::Serialize;

use crate::board_pairs::BoardSample;
use crate::env_recruit::{RecruitEnv, RewardMode};

/// 评测报告：`win_rate` 是最后一回合战斗的胜率，`mean_margin` 是同一回合
/// 奖励（胜 +1、平 0、负 −1）的均值。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EvalReport {
    pub win_rate: f32,
    pub mean_margin: f32,
    pub games: usize,
    /// 按学习座位英雄拆分的评测结果；键是英雄名。
    pub by_hero: BTreeMap<String, HeroEval>,
}

/// 单个英雄的评测结果。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HeroEval {
    pub games: usize,
    pub win_rate: f32,
    pub mean_margin: f32,
}

/// 单回合最多决策数；超过后强制结束招募，避免零费动作之间原地打转。
///
/// 正常回合十几次决策就结束了（买牌 ≤ 金币数、刷新 ≤ 5 次、站位与技能各几次），
/// 40 给够余量；上限过大会让「打转」在训练数据里占绝对多数（256 时一个回合能刷满
/// 两百多次无操作动作，策略学到的全是打转）。
pub const DECISIONS_PER_TURN: usize = 40;

/// 单局最多推进的决策数；正常对局远小于这个上限，超过视为异常并截断。
const STEP_GUARD: usize = 20_000;

/// 评测种子起点：与训练种子（`seed + episode_index`）分开，避免在训练过的
/// 随机流上评测。单座位构筑与八人完整对局共用这一起点。
pub const EVAL_SEED_BASE: u64 = 1_000_000;

/// 从 [`EVAL_SEED_BASE`] 起生成 `count` 个连续评测种子。
pub fn eval_seeds(count: usize) -> Vec<u64> {
    (EVAL_SEED_BASE..EVAL_SEED_BASE + count as u64).collect()
}

pub fn eval_recruit(
    catalog: &Catalog,
    weights: &Weights,
    distribution: &[BoardSample],
    seeds: &[u64],
) -> EvalReport {
    eval_recruit_with_ablation(catalog, weights, distribution, seeds, false)
}

/// 与 [`eval_recruit`] 相同，但可开启扩展特征消融；`ablate` 必须与训练时的开关一致。
pub fn eval_recruit_with_ablation(
    catalog: &Catalog,
    weights: &Weights,
    distribution: &[BoardSample],
    seeds: &[u64],
    ablate: bool,
) -> EvalReport {
    if distribution.is_empty() || seeds.is_empty() {
        return EvalReport {
            win_rate: 0.0,
            mean_margin: 0.0,
            games: 0,
            by_hero: BTreeMap::new(),
        };
    }
    eval_recruit_sharded(
        catalog,
        weights,
        distribution,
        seeds,
        ablate,
        default_threads(),
    )
}

/// 默认评测线程数：`available_parallelism()`，取不到时 1。
fn default_threads() -> usize {
    std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
}

/// 按 `position % threads` 分片并行跑构筑评测；结果与线程数无关。
///
/// 每个分片线程自建 [`RecruitEnv`]，只返回本片各局的最终战斗奖励（按 `position`
/// 升序）；主线程按 `position` 升序累计胜负与奖励，浮点累计顺序与串行一致。
/// `threads == 0` 按 1 处理；线程数按种子数截断，不存在空分片。
fn eval_recruit_sharded(
    catalog: &Catalog,
    weights: &Weights,
    distribution: &[BoardSample],
    seeds: &[u64],
    ablate: bool,
    threads: usize,
) -> EvalReport {
    let seed_count = seeds.len();
    let threads = threads.max(1).min(seed_count.max(1));
    let model = ModelConfig::from_weights(weights).expect("权重应能反推结构");
    let shard_results: Vec<Vec<(String, f32)>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|shard| {
                scope.spawn(move || {
                    let mut env = RecruitEnv::new(catalog, Some(weights.clone()), model);
                    env.set_ablation(ablate);
                    env.set_reward_mode(RewardMode::Combat);
                    let mut results = Vec::new();
                    let mut position = shard;
                    while position < seed_count {
                        let seed = seeds[position];
                        let opponent = &distribution[position % distribution.len()];
                        let reward = eval_one_game(&mut env, weights, &model, seed, opponent);
                        results.push((opponent.hero.clone(), reward));
                        position += threads;
                    }
                    results
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| match handle.join() {
                Ok(results) => results,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });

    let mut slots: Vec<Option<(String, f32)>> = vec![None; seed_count];
    for (shard, results) in shard_results.into_iter().enumerate() {
        for (offset, result) in results.into_iter().enumerate() {
            slots[shard + offset * threads] = Some(result);
        }
    }
    aggregate_results(slots.into_iter().flatten())
}

/// 按局序累计全局与分英雄的胜负；浮点累计顺序与串行一致。
fn aggregate_results(results: impl IntoIterator<Item = (String, f32)>) -> EvalReport {
    let mut games = 0usize;
    let mut wins = 0usize;
    let mut margin = 0.0f64;
    let mut by_hero: BTreeMap<String, (usize, usize, f64)> = BTreeMap::new();
    for (hero, reward) in results {
        games += 1;
        if reward > 0.0 {
            wins += 1;
        }
        margin += f64::from(reward);
        let entry = by_hero.entry(hero).or_insert((0, 0, 0.0));
        entry.0 += 1;
        if reward > 0.0 {
            entry.1 += 1;
        }
        entry.2 += f64::from(reward);
    }
    let by_hero = by_hero
        .into_iter()
        .map(|(hero, (hero_games, hero_wins, hero_margin))| {
            (
                hero,
                HeroEval {
                    games: hero_games,
                    win_rate: hero_wins as f32 / hero_games as f32,
                    mean_margin: (hero_margin / hero_games as f64) as f32,
                },
            )
        })
        .collect();
    EvalReport {
        win_rate: if games == 0 {
            0.0
        } else {
            wins as f32 / games as f32
        },
        mean_margin: if games == 0 {
            0.0
        } else {
            (margin / games as f64) as f32
        },
        games,
        by_hero,
    }
}

/// 跑一局构筑评测：重置后贪心推进到结束，返回本局最终战斗奖励。
fn eval_one_game(
    env: &mut RecruitEnv,
    weights: &Weights,
    model: &ModelConfig,
    seed: u64,
    opponent: &BoardSample,
) -> f32 {
    env.reset(seed, &opponent.hero, opponent)
        .expect("评测重置失败");
    let mut last_reward = 0.0f32;
    let mut steps = 0usize;
    let mut turn = env.turn();
    let mut per_turn = 0usize;
    while !env.is_done() && steps < STEP_GUARD {
        if env.turn() != turn {
            turn = env.turn();
            per_turn = 0;
        }
        let candidates = env.action_candidates();
        let features: Vec<_> = candidates.iter().map(|(_, feature)| *feature).collect();
        let (logits, _) = forward(weights, model, &env.observe(), &features).expect("评测前向");
        let forced = if per_turn >= DECISIONS_PER_TURN {
            candidates
                .iter()
                .position(|(candidate, _)| matches!(candidate, Action::End))
        } else {
            None
        };
        let best = forced.unwrap_or_else(|| argmax(&logits));
        let action = candidates[best].0.clone();
        let stepped = env.step(action).expect("贪心动作应是合法动作");
        if stepped.combat.is_some() {
            last_reward = stepped.reward;
        }
        steps += 1;
        per_turn += 1;
    }
    last_reward
}

fn argmax(logits: &[f32]) -> usize {
    let mut best = 0usize;
    for (index, logit) in logits.iter().enumerate() {
        if *logit > logits[best] {
            best = index;
        }
    }
    best
}

#[cfg(all(test, feature = "train"))]
mod tests {
    use super::*;
    use ai_core::CardIndex;

    use crate::weights_init::seeded_weights;

    fn tiny_catalog() -> Catalog {
        let mut catalog = Catalog::from_json(
            include_str!("../../../data/current/cards.json"),
            include_str!("../../../data/current/heroes.json"),
            include_str!("../../../data/current/skills.json"),
            include_str!("../../../data/current/config.json"),
            include_str!("../../../data/current/taxonomy.json"),
        )
        .expect("卡表");
        catalog.config.turn_limit = 2;
        catalog
    }

    fn weights_for(catalog: &Catalog, seed: u64) -> Weights {
        let index = CardIndex::build(catalog);
        let model = ModelConfig {
            obs_dim: ai_core::OBS_DIM,
            card_emb: 16,
            hidden: 64,
            layers: 2,
        };
        seeded_weights(
            &model,
            index.card_count(),
            index.hero_count(),
            index.skill_count(),
            seed,
        )
    }

    /// 同一分布、同一种子集下 1 线程与多线程的评测报告逐字段相等。
    #[test]
    fn eval_recruit_is_thread_count_invariant() {
        let catalog = tiny_catalog();
        let weights = weights_for(&catalog, 7);
        let hero = catalog.heroes.keys().next().expect("英雄").clone();
        let distribution = vec![BoardSample {
            hero: hero.clone(),
            playstyles: 0,
            turn: 0,
            era: 1,
            board: Vec::new(),
        }];
        let seeds: Vec<u64> = eval_seeds(8);
        let single = eval_recruit_sharded(&catalog, &weights, &distribution, &seeds, false, 1);
        let parallel = eval_recruit_sharded(&catalog, &weights, &distribution, &seeds, false, 4);
        assert_eq!(single, parallel);
    }

    #[test]
    fn aggregate_groups_by_hero_and_keeps_global_totals() {
        let report = aggregate_results(vec![
            ("a".to_string(), 1.0),
            ("b".to_string(), -1.0),
            ("a".to_string(), 0.0),
            ("a".to_string(), 1.0),
        ]);
        assert_eq!(report.games, 4);
        assert!((report.win_rate - 0.5).abs() < 1e-6);
        assert!((report.mean_margin - 0.25).abs() < 1e-6);
        let a = &report.by_hero["a"];
        assert_eq!(a.games, 3);
        assert!((a.win_rate - 2.0 / 3.0).abs() < 1e-6);
        assert!((a.mean_margin - 2.0 / 3.0).abs() < 1e-6);
        let b = &report.by_hero["b"];
        assert_eq!(b.games, 1);
        assert!(b.win_rate.abs() < 1e-6);
    }

    #[test]
    fn aggregate_without_games_is_zero() {
        let report = aggregate_results(Vec::new());
        assert_eq!(report.games, 0);
        assert_eq!(report.win_rate, 0.0);
        assert!(report.by_hero.is_empty());
    }
}
