//! 单座位构筑评测：在冻结棋盘分布上按固定种子跑贪心打法。
//!
//! 评测只做推理（`ai_model::forward`），与训练后端无关；同一份权重、同一组种子
//! 与同一份分布必须给出同一份报告，用于比较检查点。

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use ai_core::{Action, MAX_REARRANGE_PER_TURN};
use ai_model::{ModelConfig, Weights, forward};
use rule_engine::data::Catalog;
use serde::{Deserialize, Serialize};

use crate::board_pairs::BoardSample;
use crate::env_recruit::{LEARNING_SEAT, RecruitEnv, RewardMode};
use crate::rearrange::{RearrangeGate, prepare_candidates, resulting_key};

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

/// 评测缓存格式版本：结果结构或键口径变化时递增，旧缓存自动失效。
///
/// 2：评测候选接入站位预算与结果棋盘去重（`rearrange::prepare_candidates`）。
pub const EVAL_CACHE_FORMAT_VERSION: u32 = 2;

fn fnv1a(bytes: &[u8], mut hash: u64) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}

/// 权重文件内容哈希（FNV-1a 64 位，16 位十六进制），按字节全量读取。
pub fn weights_content_hash(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path)
        .map_err(|error| format!("打开权重失败 {}：{error}", path.display()))?;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("读取权重失败 {}：{error}", path.display()))?;
        if read == 0 {
            break;
        }
        hash = fnv1a(&buffer[..read], hash);
    }
    Ok(format!("{hash:016x}"))
}

/// 评测缓存键：格式版本、权重内容哈希与规范化评测口径一起做 FNV-1a。
pub fn eval_cache_key(weights_hash: &str, context: &serde_json::Value) -> String {
    let payload = serde_json::json!({
        "format": EVAL_CACHE_FORMAT_VERSION,
        "weights": weights_hash,
        "context": context,
    });
    let bytes = serde_json::to_vec(&payload).unwrap_or_default();
    format!("{:016x}", fnv1a(&bytes, 0xcbf2_9ce4_8422_2325))
}

/// `eval-cache/<key>.json`：单检查点的跨 run 缓存条目。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvalCacheEntry {
    pub schema: u32,
    pub key: String,
    pub weights_hash: String,
    pub context: serde_json::Value,
    /// 检查点评测行（与 `eval.json` 的 `checkpoints` 元素同结构）。
    pub row: serde_json::Value,
    /// 该检查点的逐局明细原始 JSON 行；命中时按当前 run 重写标识后写回。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
}

/// 读取缓存条目；缺失、损坏或版本不符都视为未命中。
pub fn load_eval_cache(cache_dir: &Path, key: &str) -> Option<EvalCacheEntry> {
    let path = cache_dir.join(format!("{key}.json"));
    let data = std::fs::read(&path).ok()?;
    let entry: EvalCacheEntry = serde_json::from_slice(&data).ok()?;
    (entry.schema == EVAL_CACHE_FORMAT_VERSION && entry.key == key).then_some(entry)
}

/// 原子写入缓存条目。
pub fn save_eval_cache(cache_dir: &Path, entry: &EvalCacheEntry) -> Result<(), String> {
    std::fs::create_dir_all(cache_dir)
        .map_err(|error| format!("创建评测缓存目录失败 {}：{error}", cache_dir.display()))?;
    let path = cache_dir.join(format!("{}.json", entry.key));
    let tmp = path.with_extension("json.tmp");
    let data =
        serde_json::to_vec_pretty(entry).map_err(|error| format!("序列化评测缓存失败：{error}"))?;
    std::fs::write(&tmp, data)
        .map_err(|error| format!("写入评测缓存失败 {}：{error}", tmp.display()))?;
    std::fs::rename(&tmp, &path)
        .map_err(|error| format!("替换评测缓存失败 {}：{error}", path.display()))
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
    let mut rearrange_used = 0usize;
    let board = &env.state().players[usize::from(LEARNING_SEAT)].board;
    let mut gate = RearrangeGate::new(board);
    while !env.is_done() && steps < STEP_GUARD {
        if env.turn() != turn {
            turn = env.turn();
            per_turn = 0;
            rearrange_used = 0;
            gate.reset(&env.state().players[usize::from(LEARNING_SEAT)].board);
        }
        // 与训练采样同一口径的站位防护，避免贪心解码在无进展站位之间空转。
        let candidates = prepare_candidates(
            env.action_candidates(),
            &env.state().players[usize::from(LEARNING_SEAT)].board,
            &gate,
            rearrange_used,
            MAX_REARRANGE_PER_TURN,
            true,
        );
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
        let rearrange_key = match &action {
            Action::Rearrange { from, to } => Some(resulting_key(
                &env.state().players[usize::from(LEARNING_SEAT)].board,
                usize::from(*from),
                usize::from(*to),
            )),
            _ => None,
        };
        let is_rearrange = action.is_rearrange();
        let stepped = env.step(action).expect("贪心动作应是合法动作");
        if is_rearrange {
            rearrange_used += 1;
        }
        if let Some(key) = rearrange_key {
            gate.record(key);
        }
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

    fn unique_cache_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ai-train-eval-cache-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("时钟")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("创建临时目录");
        dir
    }

    #[test]
    fn eval_cache_key_changes_with_content_and_context() {
        let dir = unique_cache_dir("key");
        let left = dir.join("a.safetensors");
        let right = dir.join("b.safetensors");
        std::fs::write(&left, b"weights-a").unwrap();
        std::fs::write(&right, b"weights-b").unwrap();
        let hash = weights_content_hash(&left).unwrap();
        assert_eq!(hash.len(), 16);
        assert_ne!(hash, weights_content_hash(&right).unwrap());
        assert_eq!(hash, weights_content_hash(&left).unwrap());

        let context = serde_json::json!({"seeds": 100, "anchors": ["heuristic"]});
        let key = eval_cache_key(&hash, &context);
        assert_eq!(key, eval_cache_key(&hash, &context));
        let other = serde_json::json!({"seeds": 300, "anchors": ["heuristic"]});
        assert_ne!(key, eval_cache_key(&hash, &other));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn eval_cache_roundtrip_and_invalidation() {
        let dir = unique_cache_dir("roundtrip");
        let cache_dir = dir.join("eval-cache");
        let entry = EvalCacheEntry {
            schema: EVAL_CACHE_FORMAT_VERSION,
            key: "abc".to_string(),
            weights_hash: "w".to_string(),
            context: serde_json::json!({"seeds": 100}),
            row: serde_json::json!({"path": "/x", "report": {"mean_placement": 2.0}}),
            details: vec!["{\"seed\":1}".to_string()],
        };
        save_eval_cache(&cache_dir, &entry).unwrap();
        assert_eq!(load_eval_cache(&cache_dir, "abc"), Some(entry));
        assert!(load_eval_cache(&cache_dir, "missing").is_none());

        // 格式版本不符或文件损坏都视为未命中。
        let mut stale = load_eval_cache(&cache_dir, "abc").unwrap();
        stale.schema = EVAL_CACHE_FORMAT_VERSION + 1;
        save_eval_cache(&cache_dir, &stale).unwrap();
        assert!(load_eval_cache(&cache_dir, "abc").is_none());
        std::fs::write(cache_dir.join("abc.json"), b"not json").unwrap();
        assert!(load_eval_cache(&cache_dir, "abc").is_none());
        let _ = std::fs::remove_dir_all(&dir);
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
