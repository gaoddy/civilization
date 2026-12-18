//! 棋盘估值数据：从启发式对局采样棋盘，生成带胜负标签的棋盘对。
//!
//! 采样时点为第 5/10/15/20 回合招募开始，取每个存活座位当时的棋盘；
//! 每份样本再补一份「同费用替换一张」的扰动副本，扩大卡牌覆盖。
//! 英雄按局种子从启用英雄里抽取，覆盖全部启用英雄。
//! 配对按采样回合分桶、桶内两两配对，标签只比较同回合棋盘。
//! 标签用 [`rule_engine::combat::simulate`] 逐对模拟，随机流按对种子新建，
//! 不使用对局 `state.rng`。

use std::collections::{BTreeMap, BTreeSet};

use ai_core::{
    BOARD_SLOTS, CardFacts, CardIndex, Observation, Slot, dominant_playstyle, playstyle_mask,
    slot_extended,
};
use rule_engine::combat;
use rule_engine::data::{CardType, Catalog};
use rule_engine::engine::Engine;
use rule_engine::intent::Intent;
use rule_engine::playstyles;
use rule_engine::rng::{RngStreams, seed_from_u64};
use rule_engine::state::{GameState, MinionInstance, MinionStats, Seat};
use serde::{Deserialize, Serialize};
use sim::{HeuristicPolicy, TurnPolicy};

use crate::env::PLAYER_COUNT;
use crate::random_policy::RandomPolicy;

/// 采样回合：招募开始时的棋盘快照。
const SNAPSHOT_TURNS: [u8; 4] = [5, 10, 15, 20];

/// 攻击方实例编号起点。
const ATTACKER_BASE: u64 = 1;
/// 防守方实例编号起点；与攻击方错开，保证一场模拟内编号唯一。
const DEFENDER_BASE: u64 = 1001;

/// 一份棋盘样本：英雄、本局玩法掩码、采样回合与棋盘随从。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardSample {
    pub hero: String,
    pub playstyles: u16,
    /// 采样回合（5/10/15/20）；分层采样与去重都按它区分。
    pub turn: u8,
    /// 采样时的时代（0 起）；估值观测必须感知时代，否则升时代价值恒为 0。
    pub era: u8,
    pub board: Vec<MinionInstance>,
}

/// 一对棋盘与胜负标签：`a_wins` 为真表示攻击方 `a` 获胜。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardPair {
    pub a: BoardSample,
    pub b: BoardSample,
    pub a_wins: bool,
}

/// 棋盘样本的持久化形态：与 `pairs.jsonl` 的样本字段一致，供分批续跑落盘。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleRecord {
    pub hero: String,
    pub playstyles: u16,
    pub turn: u8,
    /// 读取旧 pairs.jsonl 时默认 0（era 0 = 远古时代），保持向后兼容。
    #[serde(default)]
    pub era: u8,
    pub board: Vec<MinionRecord>,
}

/// 随从的持久化形态。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinionRecord {
    pub card: String,
    pub golden: bool,
    pub attack: i32,
    pub health: i32,
}

impl SampleRecord {
    pub fn from_sample(sample: &BoardSample) -> Self {
        Self {
            hero: sample.hero.clone(),
            playstyles: sample.playstyles,
            turn: sample.turn,
            era: sample.era,
            board: sample
                .board
                .iter()
                .map(|minion| MinionRecord {
                    card: minion.card_id.clone(),
                    golden: minion.golden,
                    attack: minion.attack(),
                    health: minion.health(),
                })
                .collect(),
        }
    }

    /// 还原样本；随从用卡表新建后覆盖攻击与生命，与 `read_pairs` 同口径。
    pub fn into_sample(self, catalog: &Catalog, next_id: &mut u64) -> BoardSample {
        let board = self
            .board
            .into_iter()
            .map(|minion| {
                let mut instance =
                    MinionInstance::new(catalog, *next_id, &minion.card, minion.golden);
                *next_id += 1;
                instance.stats = MinionStats::new(minion.attack, minion.health);
                instance
            })
            .collect();
        BoardSample {
            hero: self.hero,
            playstyles: self.playstyles,
            turn: self.turn,
            era: self.era,
            board,
        }
    }
}

/// 第 `pair_index` 对的随机种子；训练侧重新模拟同标签时使用同一推导。
pub fn pair_seed(seed: u64, pair_index: usize) -> u64 {
    seed ^ (pair_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// 跑 `games` 局启发式对局，采样棋盘并生成带标签的棋盘对。
///
/// 返回的每一对都已由战斗模拟给出明确胜者；平局对被丢弃。
pub fn generate_pairs(catalog: &Catalog, games: usize, seed: u64) -> Vec<BoardPair> {
    generate_pairs_sharded(catalog, games, seed, default_threads())
}

/// 默认采样线程数：`available_parallelism()`，取不到时 1。
pub fn default_threads() -> usize {
    std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
}

/// 与 [`generate_pairs`] 相同，但显式指定采样线程数；结果与线程数无关。
///
/// 采样按 `game % threads` 分片并行，各片自建引擎；主线程按 `game` 升序合并
/// 棋盘池后再洗牌与两两成对，与串行口径逐字段一致。`threads == 0` 按 1 处理，
/// 线程数按局数截断，不存在空分片。
fn generate_pairs_sharded(
    catalog: &Catalog,
    games: usize,
    seed: u64,
    threads: usize,
) -> Vec<BoardPair> {
    let pool = sample_games(catalog, seed, 0, games, threads);
    pair_pool(catalog, seed, pool)
}

/// 按采样回合分桶、桶内洗牌并两两配对，返回带胜负标签的棋盘对。
///
/// 同一对只在同一回合的棋盘之间比较，避免标签被回合差主导；每桶至多一张
/// 落单样本被丢弃。与采样分开，供分批续跑在收齐全部批次后按同一随机流收尾。
pub fn pair_pool(catalog: &Catalog, seed: u64, pool: Vec<BoardSample>) -> Vec<BoardPair> {
    let mut rng = RandomPolicy::new(seed ^ 0xC0FF_EE00_1234_5678);
    // 先按持久化形态归一：pairs.jsonl 只保存卡、金色与当前攻血，对照组与续跑还原
    // 也走同一还原口径；不归一时标签与观测会依赖只在内存里的运行时状态。
    let mut next_id = 1u64;
    let mut buckets: BTreeMap<u8, Vec<BoardSample>> = BTreeMap::new();
    for sample in pool {
        if sample.board.is_empty() {
            continue;
        }
        let canonical = SampleRecord::from_sample(&sample).into_sample(catalog, &mut next_id);
        buckets.entry(canonical.turn).or_default().push(canonical);
    }

    let mut pairs = Vec::new();
    for mut bucket in buckets.into_values() {
        for index in (1..bucket.len()).rev() {
            let pick = rng.below((index + 1) as u64) as usize;
            bucket.swap(index, pick);
        }
        for chunk in bucket.as_chunks::<2>().0 {
            let (a, b) = (&chunk[0], &chunk[1]);
            let attacker = renumber(&a.board, ATTACKER_BASE);
            let defender = renumber(&b.board, DEFENDER_BASE);
            let mut sim_rng = RngStreams::from_seed(seed_from_u64(pair_seed(seed, pairs.len())));
            let log = combat::simulate(catalog, &attacker, &defender, 0, 1, 0, &mut sim_rng);
            let Some(winner) = log.winner else {
                continue;
            };
            pairs.push(BoardPair {
                a: a.clone(),
                b: b.clone(),
                a_wins: winner == 0,
            });
        }
    }
    pairs
}

/// 采样第 `start..end` 局（按局号升序）的棋盘样本，等价于整段采样的连续子集。
///
/// 按 `game % threads` 分片并行，各片按 `game` 升序合并；结果与线程数无关。
pub fn sample_games(
    catalog: &Catalog,
    seed: u64,
    start: usize,
    end: usize,
    threads: usize,
) -> Vec<BoardSample> {
    let games = end.saturating_sub(start);
    let threads = threads.max(1).min(games.max(1));
    let shard_games: Vec<Vec<Vec<BoardSample>>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|shard| {
                scope.spawn(move || {
                    let mut engine = Engine::from_catalog(catalog.clone());
                    let mut games_samples = Vec::new();
                    let mut game = shard;
                    while game < games {
                        games_samples.push(sample_game(catalog, &mut engine, seed, start + game));
                        game += threads;
                    }
                    games_samples
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| match handle.join() {
                Ok(samples) => samples,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });

    let mut slots: Vec<Vec<BoardSample>> = (0..games).map(|_| Vec::new()).collect();
    for (shard, games_samples) in shard_games.into_iter().enumerate() {
        for (offset, samples) in games_samples.into_iter().enumerate() {
            slots[shard + offset * threads] = samples;
        }
    }
    slots.into_iter().flatten().collect()
}

/// 跑一局启发式对局，采样该局全部存活座位在快照回合的棋盘并加扰动副本。
fn sample_game(catalog: &Catalog, engine: &mut Engine, seed: u64, game: usize) -> Vec<BoardSample> {
    let game_seed = pair_seed(seed, game);
    let drawn = playstyles::draw(game_seed);
    let playstyle_ids: Vec<String> = drawn.iter().map(|style| style.id().to_string()).collect();
    let mut state = engine.initial_state(seed_from_u64(game_seed), drawn);
    let heroes = crate::heroes::assign_heroes(catalog, game_seed).expect("英雄分配不应失败");
    let mut policy = RecordingPolicy::new(playstyle_mask(&playstyle_ids));
    sim::play_game_with_heroes(
        engine,
        &mut state,
        game_seed,
        PLAYER_COUNT,
        &heroes,
        &mut policy,
    )
    .expect("启发式对局不应失败");

    let mut rng = RandomPolicy::new(game_seed ^ 0xA5A5_5A5A_1234_5678);
    let mut samples = Vec::new();
    for sample in policy.finish() {
        if let Some(perturbed) = perturb(catalog, &sample, &mut rng) {
            samples.push(perturbed);
        }
        samples.push(sample);
    }
    samples
}

/// 把棋盘实例编号重排到互不重叠的区间，供一场独立模拟使用。
fn renumber(board: &[MinionInstance], base: u64) -> Vec<MinionInstance> {
    board
        .iter()
        .enumerate()
        .map(|(index, minion)| {
            let mut minion = minion.clone();
            minion.instance_id = base + index as u64;
            minion
        })
        .collect()
}

/// 同费用替换一张随从，生成扰动样本；没有可替换的卡时返回 `None`。
fn perturb(catalog: &Catalog, sample: &BoardSample, rng: &mut RandomPolicy) -> Option<BoardSample> {
    if sample.board.is_empty() {
        return None;
    }
    let index = rng.below(sample.board.len() as u64) as usize;
    let replaced = &sample.board[index];
    let level = catalog.cards.get(&replaced.card_id)?.level;
    let candidates: Vec<&String> = catalog
        .cards
        .values()
        .filter(|card| {
            card.card_type == CardType::Minion
                && card.in_shop_pool
                && card.enabled
                && card.level == level
                && card.id != replaced.card_id
        })
        .map(|card| &card.id)
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let pick = candidates[rng.below(candidates.len() as u64) as usize];
    let mut board = sample.board.clone();
    board[index] = MinionInstance::new(catalog, 0, pick, replaced.golden);
    Some(BoardSample {
        hero: sample.hero.clone(),
        playstyles: sample.playstyles,
        turn: sample.turn,
        era: sample.era,
        board,
    })
}

/// 包住启发式策略，在指定回合的首次决策前记录全部存活座位的棋盘。
struct RecordingPolicy {
    inner: HeuristicPolicy,
    playstyles: u16,
    seen: BTreeSet<u8>,
    samples: Vec<BoardSample>,
}

impl RecordingPolicy {
    fn new(playstyles: u16) -> Self {
        Self {
            inner: HeuristicPolicy,
            playstyles,
            seen: BTreeSet::new(),
            samples: Vec::new(),
        }
    }

    fn finish(self) -> Vec<BoardSample> {
        self.samples
    }
}

impl TurnPolicy for RecordingPolicy {
    fn plan(
        &mut self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        blocked: &[Intent],
    ) -> Option<Intent> {
        if SNAPSHOT_TURNS.contains(&state.turn) && self.seen.insert(state.turn) {
            for player in &state.players {
                if player.eliminated || player.board.is_empty() {
                    continue;
                }
                let Some(hero) = player.hero.clone() else {
                    continue;
                };
                self.samples.push(BoardSample {
                    hero,
                    playstyles: self.playstyles,
                    turn: state.turn,
                    era: player.era as u8,
                    board: player.board.clone(),
                });
            }
        }
        self.inner.plan(state, seat, engine, blocked)
    }
}

/// 把一份棋盘样本编码成与八人完整对局相同布局的观测：填本人英雄、玩法、回合
/// 与棋盘槽位；其余槽位留空，与在线观测同口径。
///
/// 棋盘估值训练与单座位构筑奖励共用这份编码，避免两边对棋盘的口径漂移。
pub fn board_observation(
    sample: &BoardSample,
    index: &CardIndex,
    facts: &CardFacts,
    catalog: &Catalog,
) -> Observation {
    let mut obs = Observation {
        turn: sample.turn,
        era: sample.era,
        phase: 1,
        hero: index.hero(&sample.hero),
        playstyles: sample.playstyles,
        shop: [empty_slot(); 6],
        hand: [empty_slot(); 10],
        board: [empty_slot(); BOARD_SLOTS],
        ..Observation::default()
    };
    // 份数按同卡全量计数；三连只统计非金色随从副本（含非池召唤物），与在线观测同口径。
    let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
    let mut triple_counts: BTreeMap<&str, u32> = BTreeMap::new();
    for minion in &sample.board {
        let card_id = minion.card_id.as_str();
        if card_id.is_empty() {
            continue;
        }
        *counts.entry(card_id).or_default() += 1;
        let eligible = !minion.golden && facts.get(card_id).is_some_and(|fact| fact.minion);
        if eligible {
            *triple_counts.entry(card_id).or_default() += 1;
        }
    }
    // 主导玩法只看本份棋盘，与在线观测同口径。
    let dominant = dominant_playstyle(
        sample.board.iter().map(|minion| minion.card_id.as_str()),
        facts,
    );
    for (slot, minion) in obs.board.iter_mut().zip(&sample.board) {
        let card_id = minion.card_id.as_str();
        let count = counts.get(card_id).copied().unwrap_or(0);
        let triple_count = triple_counts.get(card_id).copied().unwrap_or(0);
        let extended = slot_extended(card_id, minion.golden, count, triple_count, dominant, facts);
        *slot = Slot {
            card: index.card(&minion.card_id),
            attack: minion.attack() as f32,
            health: minion.health() as f32,
            golden: if minion.golden { 1.0 } else { 0.0 },
            frozen: 0.0,
            valid: extended.valid,
            copies: extended.copies,
            triple_ready: extended.triple_ready,
            aura_core: extended.aura_core,
            value: extended.value,
            playstyle_match: extended.playstyle_match,
        };
    }
    // 关键词与单座位构筑/八人完整对局用同一份编码，棋盘估值的价值头才与后续阶段同口径。
    for (slot, minion) in sample.board.iter().enumerate().take(BOARD_SLOTS) {
        let names = rule_engine::combat::keyword_set(catalog, minion).names();
        let (bits, layers) = ai_core::encode_keywords(&names);
        obs.board_keywords[slot] = bits;
        obs.board_keyword_layers[slot] = layers;
    }
    obs
}

fn empty_slot() -> Slot {
    Slot {
        card: -1,
        ..Slot::default()
    }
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

    /// board_observation 必须把 sample.era 传给 obs.era，否则叶子估值里
    /// era 恒为 0，搜索教师对升时代价值估计为 0，升时代分支永远不被选中。
    #[test]
    fn board_observation_carries_era() {
        let catalog = catalog();
        let index = CardIndex::build(&catalog);
        let facts = CardFacts::build(&catalog);
        let sample = BoardSample {
            hero: "".to_string(),
            playstyles: 0,
            turn: 5,
            era: 3,
            board: vec![],
        };
        let obs = board_observation(&sample, &index, &facts, &catalog);
        assert_eq!(
            obs.era, 3,
            "board_observation 必须透传 sample.era 到 obs.era"
        );
    }

    #[test]
    fn generate_pairs_is_thread_count_invariant() {
        let catalog = catalog();
        let single = generate_pairs_sharded(&catalog, 4, 0, 1);
        let parallel = generate_pairs_sharded(&catalog, 4, 0, 4);
        assert_eq!(single, parallel);
    }
}
