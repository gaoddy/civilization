//! 搜索教师：回合内束搜索 + 跨回合前瞻，产出与 `teacher-demos` 同格式的演示。
//!
//! 与启发式教师（[`crate::teacher`]）的区别只在动作选择：本模块对当前座位
//! 回合内的出牌、站位、顺序做束搜索，并在回合结束后向前看若干回合。
//!
//! 评分口径按课程设计 §6：
//! - 回合内的中间节点用战斗模拟（对当前对局其他座位棋盘的胜率）打分，
//!   不依赖估值；
//! - 回合结束时的棋盘整体强度用已校准的棋盘估值 `board_value`（经
//!   `ai_model` 现有公开 API）打分；
//! - 跨回合前瞻对商店抽牌采样若干组，取均值，后续回合用启发式贪心补全。
//!
//! 所有随机流只由调用方种子推导，同种子同参数输出逐位一致；对局之间用
//! `std::thread` 并行，结果按局号顺序写回，不依赖线程调度。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use ai_core::{Action, CardFacts, CardIndex, Observation};
use ai_model::{ModelConfig, Weights};
use rule_engine::combat::{self, CombatSetup};
use rule_engine::data::Catalog;
use rule_engine::engine::Engine;
use rule_engine::hash::state_hash;
use rule_engine::intent::Intent;
use rule_engine::legal::legal_actions;
use rule_engine::rng::{RngStreams, seed_from_u64};
use rule_engine::state::{GameState, PendingEffectCard, Phase, Seat};

use crate::board_pairs::{BoardSample, board_observation};
use crate::demos_bin::{DemoBinaryWriter, DemoMetadata, FLAG_ABLATE_FEATURES};
use crate::env::{Env, IntentOutcome};
use crate::teacher::DemoRow;

/// 束宽默认值（设计 §6）。
pub const DEFAULT_BEAM_WIDTH: usize = 4;
/// 跨回合前瞻回合数默认值（设计 §6）。
pub const DEFAULT_LOOKAHEAD_TURNS: usize = 2;
/// 商店抽牌采样组数默认值（设计 §6）。
pub const DEFAULT_SHOP_SAMPLES: usize = 8;
/// 战斗评分使用的对手棋盘数上限。
pub const DEFAULT_OPPONENTS: usize = 4;

/// 单个座位回合内最多展开的动作层数；超出后按当前束直接收尾。
const MAX_TURN_ACTIONS: usize = 256;
/// 每个深度保留的终局节点数上限，避免终局列表无限增长。
const MAX_FINALS: usize = 32;
/// 被淘汰座位的估值，低于任何真实棋盘估值。
const ELIMINATED_VALUE: f32 = -1.0e9;

/// 搜索教师配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchTeacherConfig {
    /// 束搜索宽度；至少为 1。
    pub beam_width: usize,
    /// 回合结束后向前看的回合数；0 表示只看当前回合结束的棋盘。
    pub lookahead_turns: usize,
    /// 跨回合前瞻的商店抽牌采样组数；至少为 1。
    pub shop_samples: usize,
    /// 回合内战斗评分使用的对手数；至少为 1。
    pub opponents: usize,
    /// 对局并行线程数；0 表示按可用并行度自动选择。
    pub threads: usize,
    /// 每片局数；0 表示不分片（跑完一次性写到 `--out`）。
    ///
    /// 分片时每完成一片就写 `<stem>-<序号><扩展名>` 并释放该片决策，
    /// 进程中途被杀只丢失当前片。大片搜索（前瞻 2、商店采样 8）单进程
    /// RSS 可达数十 GB，长任务应分片并限制线程数。
    pub shard_episodes: usize,
}

impl Default for SearchTeacherConfig {
    fn default() -> Self {
        Self {
            beam_width: DEFAULT_BEAM_WIDTH,
            lookahead_turns: DEFAULT_LOOKAHEAD_TURNS,
            shop_samples: DEFAULT_SHOP_SAMPLES,
            opponents: DEFAULT_OPPONENTS,
            threads: 0,
            shard_episodes: 0,
        }
    }
}

/// 一次导出的统计。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchTeacherStats {
    pub episodes: usize,
    pub decisions: usize,
}

/// 商店抽牌采样的种子：只由对局种子、回合、座位与样本序号推导。
///
/// 同一组输入必然得到同一种子；不同样本序号得到不同种子，供跨回合前瞻
/// 采样不同的商店。混合常数只用于打散相邻序号，不保证统计性质以外的东西。
pub fn shop_sample_seed(seed: u64, turn: u8, seat: Seat, sample: usize) -> u64 {
    seed.wrapping_add(u64::from(turn).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add(u64::from(seat).wrapping_mul(0xBF58_476D_1CE4_E5B9))
        .wrapping_add((sample as u64).wrapping_mul(0xD1B5_4A32_D192_ED03))
}

/// 束搜索中的一个中间节点。
struct BeamItem {
    state: GameState,
    actions: Vec<Action>,
    score: f32,
}

/// 已结束招募的终局节点。
struct FinalItem {
    state: GameState,
    actions: Vec<Action>,
    score: f32,
}

/// 回合内战斗评分的对手快照；本座位行动期间对手棋盘不变。
struct Defender {
    seat: Seat,
    hero: Option<String>,
    board: Vec<rule_engine::state::MinionInstance>,
    pending: Vec<PendingEffectCard>,
    hand: usize,
}

/// 按调用方排好的顺序截断到 `width` 个，同时为含升时代的节点保留一个名额。
///
/// 回合内评分（战斗胜率）对时代无感：升时代当回合只花金币、不改善棋盘，评分必然
/// 落后于买牌与刷新，纯按评分截断会让升时代分支永远进不了 `finals`，跨回合前瞻
/// 因此从未评估过它。保留名额让该分支继续留在束里花掉剩余金币，再由前瞻给出
/// 真实估值。升时代节点本身已在前 `width` 内时不额外占位。
///
/// 调用方需先按评分降序排好 `items`。
fn truncate_keeping_upgrade<T>(items: &mut Vec<T>, width: usize, upgraded: impl Fn(&T) -> bool) {
    if items.len() <= width {
        return;
    }
    // 第一个含升时代节点；升时代分支每回合至多一条，取评分最高的那个。
    let kept = items.iter().position(&upgraded);
    if let Some(index) = kept
        && index >= width
        && width > 0
    {
        // 换到截断线内最后一个位置（评分最低的保留位），再截断。
        items.swap(index, width - 1);
    }
    items.truncate(width);
}

/// 为当前座位规划整轮动作序列（以 `EndRecruit` 结尾）。
#[allow(
    clippy::too_many_arguments,
    reason = "回合规划需要引擎、索引、权重与搜索预算"
)]
pub(crate) fn plan_turn(
    engine: &Engine,
    index: &CardIndex,
    facts: &CardFacts,
    weights: &Weights,
    model: &ModelConfig,
    state: &GameState,
    seat: Seat,
    seed: u64,
    config: &SearchTeacherConfig,
) -> Result<Vec<Action>, String> {
    if config.beam_width == 0 {
        return Err("束宽必须为正".to_string());
    }
    if config.lookahead_turns > 0 && config.shop_samples == 0 {
        return Err("商店采样组数必须为正".to_string());
    }
    if config.opponents == 0 {
        return Err("对手数必须为正".to_string());
    }
    let player = state
        .players
        .get(usize::from(seat))
        .ok_or_else(|| format!("座位 {seat} 不存在"))?;
    if player.eliminated {
        return Ok(vec![Action::End]);
    }

    let playstyles = playstyle_mask_for(state);
    let defenders = collect_defenders(engine, state, seat, config.opponents);
    let mut combat_cache: BTreeMap<String, f32> = BTreeMap::new();

    let mut beam = vec![BeamItem {
        state: state.clone(),
        actions: Vec::new(),
        score: 0.0,
    }];
    let mut finals: Vec<FinalItem> = Vec::new();
    let mut early_end: Option<FinalItem> = None;
    let mut seen: BTreeSet<u64> = BTreeSet::new();

    let mut depth = 0usize;
    while !beam.is_empty() && depth < MAX_TURN_ACTIONS {
        let mut next: Vec<BeamItem> = Vec::new();
        for item in &beam {
            let actions = search_actions(engine, &item.state, seat);
            if actions.is_empty() {
                // 没有可执行动作：按超时语义直接结束本座位。
                let mut child = item.state.clone();
                let mut sequence = item.actions.clone();
                sequence.push(Action::End);
                if engine.apply(&mut child, seat, Intent::EndRecruit).is_ok() {
                    let score =
                        combat_score(engine, &child, seat, &defenders, seed, &mut combat_cache);
                    push_final(&mut finals, &mut early_end, child, sequence, score);
                }
                continue;
            }
            for action in actions {
                let Some(intent) = action.to_intent() else {
                    continue;
                };
                let mut child = item.state.clone();
                match engine.apply(&mut child, seat, intent) {
                    Ok(_) => {}
                    Err(reject) if bot_ai::planning_reject(reject.code) => continue,
                    Err(reject) => {
                        return Err(format!(
                            "座位 {seat} 的搜索动作 {action:?} 被拒绝：{} {}",
                            reject.code.as_str(),
                            reject.message
                        ));
                    }
                }
                let mut sequence = item.actions.clone();
                sequence.push(action.clone());
                let score = combat_score(engine, &child, seat, &defenders, seed, &mut combat_cache);
                if matches!(action, Action::End) || child.phase != Phase::Recruit {
                    push_final(&mut finals, &mut early_end, child, sequence, score);
                } else if seen.insert(state_hash(&child)) {
                    next.push(BeamItem {
                        state: child,
                        actions: sequence,
                        score,
                    });
                }
            }
        }
        next.sort_by(|a, b| b.score.total_cmp(&a.score));
        truncate_keeping_upgrade(&mut next, config.beam_width, |item| {
            item.actions.contains(&Action::Upgrade)
        });
        finals.sort_by(|a, b| b.score.total_cmp(&a.score));
        truncate_keeping_upgrade(&mut finals, MAX_FINALS, |item| {
            item.actions.contains(&Action::Upgrade)
        });
        beam = next;
        depth += 1;
    }

    // 深度耗尽还没结束招募：按当前束补一条 End，保证计划能收尾。
    if finals.is_empty() {
        return Ok(vec![Action::End]);
    }

    let mut eval_items: Vec<FinalItem> = if config.lookahead_turns == 0 {
        std::mem::take(&mut finals)
    } else {
        // 前瞻只评估前 beam_width 个终局节点；含升时代的节点必须在内，否则升时代
        // 分支即使挤进 finals 也拿不到前瞻估值。
        let mut items = finals;
        truncate_keeping_upgrade(&mut items, config.beam_width.max(1), |item| {
            item.actions.contains(&Action::Upgrade)
        });
        items
    };
    if let Some(early) = early_end
        && !eval_items
            .iter()
            .any(|final_item| final_item.actions == early.actions)
    {
        eval_items.push(early);
    }

    let mut best: Option<(Vec<Action>, f32)> = None;
    for final_item in eval_items {
        let leaf = leaf_value(
            engine,
            index,
            facts,
            weights,
            model,
            &final_item.state,
            seat,
            playstyles,
        );
        let value = if config.lookahead_turns == 0 {
            leaf
        } else {
            lookahead_value(
                engine,
                index,
                facts,
                weights,
                model,
                &final_item.state,
                seat,
                seed,
                playstyles,
                config,
            )
            .unwrap_or(leaf)
        };
        let better = best
            .as_ref()
            .is_none_or(|(_, current)| value.total_cmp(current).is_gt());
        if better {
            best = Some((final_item.actions, value));
        }
    }
    Ok(best
        .map(|(actions, _)| actions)
        .unwrap_or_else(|| vec![Action::End]))
}

/// 当前座位在给定状态下的全部合法动作，顺序与 `Env::legal` 一致。
fn search_actions(engine: &Engine, state: &GameState, seat: Seat) -> Vec<Action> {
    let mut actions: Vec<Action> = legal_actions(engine, state, seat)
        .iter()
        .filter_map(Action::from_intent)
        .collect();
    ai_core::append_fizzling_effect_plays(engine, state, seat, &mut actions);
    actions
}

/// 把终局节点放进列表，并单独记住最早结束的那条。
fn push_final(
    finals: &mut Vec<FinalItem>,
    early_end: &mut Option<FinalItem>,
    state: GameState,
    actions: Vec<Action>,
    score: f32,
) {
    if matches!(actions.last(), Some(&Action::End)) {
        let earlier = early_end
            .as_ref()
            .is_none_or(|current| actions.len() < current.actions.len());
        if earlier {
            *early_end = Some(FinalItem {
                state: state.clone(),
                actions: actions.clone(),
                score,
            });
        }
    }
    finals.push(FinalItem {
        state,
        actions,
        score,
    });
}

/// 当前局面按其他座位棋盘算出的战斗胜率；同棋盘与效果牌命中缓存。
///
/// 用引擎自带的战斗模拟而不是只比较棋盘：把本座位当前的已打出效果牌、
/// 手牌数与光环一起带进战斗，站位、出牌顺序与延迟生效的效果牌都会反映到胜率。
fn combat_score(
    engine: &Engine,
    state: &GameState,
    seat: Seat,
    defenders: &[Defender],
    seed: u64,
    cache: &mut BTreeMap<String, f32>,
) -> f32 {
    if defenders.is_empty() {
        return 0.5;
    }
    let Some(player) = state.players.get(usize::from(seat)) else {
        return 0.0;
    };
    if player.eliminated {
        return ELIMINATED_VALUE;
    }
    let Some(hero) = player.hero.as_deref() else {
        return 0.0;
    };
    let pending = pending_for(state, seat);
    let key = format!(
        "{hero}|{:?}|{pending:?}|{}",
        player.board,
        player.hand.len()
    );
    if let Some(score) = cache.get(&key) {
        return *score;
    }
    let attacker = folded_board(engine, state, seat);
    let mut score = 0.0;
    for (index, defender) in defenders.iter().enumerate() {
        let mut rng =
            RngStreams::from_seed(seed_from_u64(crate::board_pairs::pair_seed(seed, index)));
        let setup = CombatSetup {
            attacker_hero: Some(hero),
            defender_hero: defender.hero.as_deref(),
            attacker_hand: player.hand.len(),
            defender_hand: defender.hand,
            hand_slots: engine.catalog.config.hand_slots,
            playstyles: Some(&state.enabled_playstyles),
            attacker_pending_effects: &pending,
            defender_pending_effects: &defender.pending,
            ..CombatSetup::default()
        };
        let log = combat::simulate_with(
            engine,
            &attacker,
            &defender.board,
            seat,
            defender.seat,
            seat,
            &mut rng,
            setup,
        );
        score += match log.winner {
            Some(winner) if winner == seat => 1.0,
            Some(_) => 0.0,
            None => 0.5,
        };
    }
    let score = score / defenders.len() as f32;
    cache.insert(key, score);
    score
}

/// 其他未出局座位的当前战斗快照，按座位顺序取前 `limit` 个。
fn collect_defenders(
    engine: &Engine,
    state: &GameState,
    seat: Seat,
    limit: usize,
) -> Vec<Defender> {
    state
        .players
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != usize::from(seat))
        .filter(|(_, player)| !player.eliminated)
        .take(limit)
        .map(|(index, player)| {
            let opponent = index as Seat;
            Defender {
                seat: opponent,
                hero: player.hero.clone(),
                board: folded_board(engine, state, opponent),
                pending: pending_for(state, opponent),
                hand: player.hand.len(),
            }
        })
        .collect()
}

/// 把光环增量折进棋盘，得到战斗模拟使用的随从属性。
fn folded_board(
    engine: &Engine,
    state: &GameState,
    seat: Seat,
) -> Vec<rule_engine::state::MinionInstance> {
    rule_engine::settle::fold_auras(
        &engine.catalog,
        &state.auras,
        &state.aura_sources,
        &state.players[usize::from(seat)].board,
    )
}

/// 某座位本回合已打出、等待战斗开始补算的敌方效果牌。
fn pending_for(state: &GameState, seat: Seat) -> Vec<PendingEffectCard> {
    state
        .pending_effect_cards
        .iter()
        .filter(|card| card.seat == seat)
        .cloned()
        .collect()
}

/// 本局启用的玩法位掩码。
fn playstyle_mask_for(state: &GameState) -> u16 {
    let ids: Vec<String> = state
        .enabled_playstyles
        .iter()
        .map(|playstyle| playstyle.id().to_string())
        .collect();
    ai_core::playstyle_mask(&ids)
}

/// 单个状态的棋盘估值；被淘汰时返回固定的极低值。
#[allow(
    clippy::too_many_arguments,
    reason = "叶子估值需要引擎、索引、权重与状态"
)]
fn leaf_value(
    engine: &Engine,
    index: &CardIndex,
    facts: &CardFacts,
    weights: &Weights,
    model: &ModelConfig,
    state: &GameState,
    seat: Seat,
    playstyles: u16,
) -> f32 {
    let Some(player) = state.players.get(usize::from(seat)) else {
        return ELIMINATED_VALUE;
    };
    if player.eliminated {
        return ELIMINATED_VALUE;
    }
    let Some(hero) = player.hero.as_deref() else {
        return 0.0;
    };
    let sample = BoardSample {
        hero: hero.to_string(),
        playstyles,
        turn: state.turn,
        era: player.era as u8,
        board: player.board.clone(),
    };
    let observation = board_observation(&sample, index, facts, &engine.catalog);
    ai_model::board_value(weights, model, &observation).unwrap_or(ELIMINATED_VALUE)
}

/// 跨回合前瞻：按商店采样若干组，后续回合只用启发式补全本座位。
#[allow(
    clippy::too_many_arguments,
    reason = "前瞻估值需要引擎、索引、权重与深度配置"
)]
fn lookahead_value(
    engine: &Engine,
    index: &CardIndex,
    facts: &CardFacts,
    weights: &Weights,
    model: &ModelConfig,
    state: &GameState,
    seat: Seat,
    seed: u64,
    playstyles: u16,
    config: &SearchTeacherConfig,
) -> Result<f32, String> {
    let mut total = 0.0;
    let mut count = 0usize;
    for sample in 0..config.shop_samples {
        let mut future = state.clone();
        let shop_seed = shop_sample_seed(seed, state.turn, seat, sample);
        advance_round(engine, &mut future, Some(shop_seed))?;
        for turn in 0..config.lookahead_turns {
            if future.phase == Phase::GameOver || future.players[usize::from(seat)].eliminated {
                break;
            }
            greedy_complete_seat(engine, &mut future, seat)?;
            if turn + 1 == config.lookahead_turns {
                break;
            }
            let next_seed = shop_sample_seed(seed, future.turn, seat, sample);
            advance_round(engine, &mut future, Some(next_seed))?;
        }
        total += leaf_value(
            engine, index, facts, weights, model, &future, seat, playstyles,
        );
        count += 1;
    }
    if count == 0 {
        Ok(0.0)
    } else {
        Ok(total / count as f32)
    }
}

/// 结束当前招募并推进到下一回合；`shop_seed` 只重设商店采样用的随机流。
fn advance_round(
    engine: &Engine,
    state: &mut GameState,
    shop_seed: Option<u64>,
) -> Result<(), String> {
    for player in &mut state.players {
        if !player.eliminated {
            player.recruit_done = true;
        }
    }
    engine
        .finish_recruit(state)
        .map_err(|error| format!("前瞻结束招募失败：{error}"))?;
    engine
        .resolve_combat_with(state, false)
        .map_err(|error| format!("前瞻战斗失败：{error}"))?;
    engine
        .resolve_settle(state)
        .map_err(|error| format!("前瞻结算失败：{error}"))?;
    if state.phase != Phase::GameOver {
        if let Some(seed) = shop_seed {
            state.rng = RngStreams::from_seed(seed_from_u64(seed));
        }
        engine
            .start_turn(state)
            .map_err(|error| format!("前瞻开始回合失败：{error}"))?;
    }
    Ok(())
}

/// 用一个座位的启发式策略把当前招募回合补全（不记录演示行）。
fn greedy_complete_seat(engine: &Engine, state: &mut GameState, seat: Seat) -> Result<(), String> {
    let player = &state.players[usize::from(seat)];
    if player.eliminated || player.recruit_done {
        return Ok(());
    }
    let mut blocked: Vec<Intent> = Vec::new();
    let mut replans = 0usize;
    loop {
        let Some(intent) = bot_ai::plan(state, seat, engine, &blocked) else {
            break;
        };
        if matches!(intent, Intent::EndRecruit) && bot_ai::has_pending_choice(state, seat) {
            if let Some(player) = state.players.get_mut(usize::from(seat)) {
                player.recruit_done = true;
            }
            break;
        }
        let ends = matches!(intent, Intent::EndRecruit);
        match engine.apply(state, seat, intent.clone()) {
            Ok(_) => {
                blocked.clear();
                replans = 0;
                if ends || state.phase != Phase::Recruit {
                    break;
                }
            }
            Err(reject) => {
                if !bot_ai::planning_reject(reject.code) {
                    return Err(format!(
                        "前瞻座位 {seat} 的意图 {intent:?} 被拒绝：{} {}",
                        reject.code.as_str(),
                        reject.message
                    ));
                }
                replans += 1;
                if replans > bot_ai::MAX_REPLANS_PER_SEAT_TURN {
                    return Err(format!(
                        "前瞻座位 {seat} 重规划次数超过 {}，最后拒绝：{} {}",
                        bot_ai::MAX_REPLANS_PER_SEAT_TURN,
                        reject.code.as_str(),
                        reject.message
                    ));
                }
                blocked.push(intent);
            }
        }
    }
    Ok(())
}

/// 跑一局搜索教师，返回按执行顺序排列的演示行。
#[allow(
    clippy::too_many_arguments,
    reason = "示范对局需要目录、索引、权重与采集配置"
)]
fn run_game(
    catalog: &Catalog,
    index: &CardIndex,
    facts: &CardFacts,
    weights: &Weights,
    model: &ModelConfig,
    seed: u64,
    version: &str,
    ablate: bool,
    config: &SearchTeacherConfig,
) -> Result<Vec<DemoRow>, String> {
    let heroes = crate::heroes::assign_heroes(catalog, seed)?;
    let mut env = Env::new(catalog);
    env.set_ablation(ablate);
    env.reset(seed, &heroes)
        .map_err(|error| format!("搜索教师开局失败：{error}"))?;

    let mut rows = Vec::new();
    let mut steps = 0usize;
    while let Some(seat) = env.current_seat() {
        if steps >= sim::MAX_STEPS_PER_GAME {
            return Err(format!("搜索教师超过 {steps} 步仍未结束"));
        }
        let decision_seed =
            crate::board_pairs::pair_seed(seed, usize::from(env.turn()) * 8 + usize::from(seat));
        let plan = plan_turn(
            env.engine(),
            index,
            facts,
            weights,
            model,
            env.state(),
            seat,
            decision_seed,
            config,
        )
        .map_err(|error| format!("回合 {} 座位 {seat} 规划失败：{error}", env.turn()))?;
        let done = apply_plan(&mut env, seat, &plan, version, &mut rows)?;
        steps += 1;
        if done {
            break;
        }
    }
    Ok(rows)
}

/// 把计划逐条执行；动作不可用或被拒时退回启发式贪心，保证整轮能结束。
fn apply_plan(
    env: &mut Env,
    seat: Seat,
    actions: &[Action],
    version: &str,
    rows: &mut Vec<DemoRow>,
) -> Result<bool, String> {
    for action in actions {
        if env.current_seat() != Some(seat) || env.phase() != Phase::Recruit {
            return Ok(env.phase() == Phase::GameOver);
        }
        let observation = env.observe(seat);
        let candidates = env.action_candidates(seat);
        let Some(row) = demo_row(&observation, action, &candidates, version) else {
            return greedy_until_end(env, seat, version, rows);
        };
        let intent = action
            .to_intent()
            .ok_or_else(|| format!("动作 {action:?} 无法转成意图"))?;
        match env
            .apply_intent(seat, intent)
            .map_err(|error| format!("座位 {seat} 执行动作失败：{error}"))?
        {
            IntentOutcome::Applied(step) => {
                rows.push(row);
                if step.done {
                    return Ok(true);
                }
                if env.phase() != Phase::Recruit || env.current_seat() != Some(seat) {
                    return Ok(false);
                }
            }
            IntentOutcome::Rejected(reject) => {
                if !bot_ai::planning_reject(reject.code) {
                    return Err(format!(
                        "座位 {seat} 的搜索动作 {action:?} 被拒绝：{} {}",
                        reject.code.as_str(),
                        reject.message
                    ));
                }
                return greedy_until_end(env, seat, version, rows);
            }
        }
    }
    greedy_until_end(env, seat, version, rows)
}

/// 用启发式策略把当前座位的招募回合补完，并记录每一步演示行。
fn greedy_until_end(
    env: &mut Env,
    seat: Seat,
    version: &str,
    rows: &mut Vec<DemoRow>,
) -> Result<bool, String> {
    let mut blocked: Vec<Intent> = Vec::new();
    let mut replans = 0usize;
    loop {
        if env.phase() != Phase::Recruit || env.current_seat() != Some(seat) {
            return Ok(env.phase() == Phase::GameOver);
        }
        let Some(intent) = bot_ai::plan(env.state(), seat, env.engine(), &blocked) else {
            let step = env
                .timeout_seat(seat)
                .map_err(|error| format!("座位 {seat} 放弃待选失败：{error}"))?;
            return Ok(step.done || env.phase() == Phase::GameOver);
        };
        if matches!(intent, Intent::EndRecruit) && bot_ai::has_pending_choice(env.state(), seat) {
            let step = env
                .timeout_seat(seat)
                .map_err(|error| format!("座位 {seat} 放弃待选失败：{error}"))?;
            return Ok(step.done || env.phase() == Phase::GameOver);
        }
        let action = Action::from_intent(&intent)
            .ok_or_else(|| format!("启发式意图 {intent:?} 无法转成动作"))?;
        let observation = env.observe(seat);
        let candidates = env.action_candidates(seat);
        let Some(row) = demo_row(&observation, &action, &candidates, version) else {
            replans += 1;
            if replans > bot_ai::MAX_REPLANS_PER_SEAT_TURN {
                return Err(format!("座位 {seat} 重规划次数超过上限"));
            }
            blocked.push(intent);
            continue;
        };
        match env
            .apply_intent(seat, intent.clone())
            .map_err(|error| format!("座位 {seat} 执行启发式动作失败：{error}"))?
        {
            IntentOutcome::Applied(step) => {
                rows.push(row);
                blocked.clear();
                replans = 0;
                if step.done {
                    return Ok(true);
                }
                if env.phase() != Phase::Recruit || env.current_seat() != Some(seat) {
                    return Ok(false);
                }
            }
            IntentOutcome::Rejected(reject) => {
                if !bot_ai::planning_reject(reject.code) {
                    return Err(format!(
                        "座位 {seat} 的启发式意图 {intent:?} 被拒绝：{} {}",
                        reject.code.as_str(),
                        reject.message
                    ));
                }
                replans += 1;
                if replans > bot_ai::MAX_REPLANS_PER_SEAT_TURN {
                    return Err(format!(
                        "座位 {seat} 重规划次数超过 {}，最后拒绝：{} {}",
                        bot_ai::MAX_REPLANS_PER_SEAT_TURN,
                        reject.code.as_str(),
                        reject.message
                    ));
                }
                blocked.push(intent);
            }
        }
    }
}

/// 用一份观测与候选列表构造演示行；动作不在候选内时返回 `None`。
fn demo_row(
    observation: &Observation,
    action: &Action,
    candidates: &[(Action, ai_core::ActionFeatures)],
    version: &str,
) -> Option<DemoRow> {
    if candidates.is_empty() {
        return None;
    }
    let chosen = candidates
        .iter()
        .position(|(candidate, _)| candidate == action)?;
    let mut features = Vec::with_capacity(candidates.len());
    let mut cards = Vec::with_capacity(candidates.len());
    let mut heroes = Vec::with_capacity(candidates.len());
    let mut skills = Vec::with_capacity(candidates.len());
    let mut targets = Vec::with_capacity(candidates.len());
    let mut kinds = Vec::with_capacity(candidates.len());
    for (_, feature) in candidates {
        features.push(feature.values.to_vec());
        cards.push(feature.card);
        heroes.push(feature.hero);
        skills.push(feature.skill);
        targets.push(feature.target_card);
        kinds.push(i32::from(feature.kind));
    }
    Some(DemoRow {
        obs: observation.to_vec(),
        features,
        cards,
        heroes,
        skills,
        targets,
        kinds,
        chosen,
        strategy_version: version.to_string(),
    })
}

/// 跑 `episodes` 局搜索教师演示并写入 `out`。
#[allow(
    clippy::too_many_arguments,
    reason = "导出需要目录、权重、输出路径与格式参数"
)]
pub fn export(
    catalog: &Catalog,
    weights: &Weights,
    model: &ModelConfig,
    out: &Path,
    episodes: usize,
    seed: u64,
    version: &str,
    ablate: bool,
    config: SearchTeacherConfig,
) -> Result<SearchTeacherStats, String> {
    if episodes == 0 {
        return Err("局数必须为正".to_string());
    }
    if config.beam_width == 0 {
        return Err("束宽必须为正".to_string());
    }
    if config.lookahead_turns > 0 && config.shop_samples == 0 {
        return Err("商店采样组数必须为正".to_string());
    }
    if config.opponents == 0 {
        return Err("对手数必须为正".to_string());
    }
    if let Some(parent) = out.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|error| format!("创建目录失败：{error}"))?;
    }
    let flags = if ablate { FLAG_ABLATE_FEATURES } else { 0 };
    let index = CardIndex::build(catalog);
    let facts = CardFacts::build(catalog);
    let threads = if config.threads == 0 {
        std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(1)
    } else {
        config.threads
    };

    // 分片大小：0 表示整段一次写出；否则每片独立落盘，进程被杀只丢当前片。
    let shard = if config.shard_episodes == 0 {
        episodes
    } else {
        config.shard_episodes.min(episodes)
    };
    let sharded = shard < episodes;

    let mut decisions = 0usize;
    let mut start = 0usize;
    let mut shard_index = 0usize;
    while start < episodes {
        let count = shard.min(episodes - start);
        let path = if sharded {
            shard_path(out, shard_index)
        } else {
            out.to_path_buf()
        };
        let metadata = DemoMetadata {
            strategy_version: version.to_string(),
            catalog_hash: ai_core::catalog_hash(catalog),
            producer: "ai-train search-teacher".to_string(),
            episodes: u32::try_from(count).map_err(|_| "局数超过 2^32".to_string())?,
        };
        let mut writer = DemoBinaryWriter::create(&path, metadata, flags)?;

        let workers = threads.max(1).min(count);
        let next = AtomicUsize::new(start);
        let limit = start + count;
        let mut games: Vec<(usize, Vec<DemoRow>)> = Vec::with_capacity(count);

        std::thread::scope(|scope| -> Result<(), String> {
            let mut handles = Vec::with_capacity(workers);
            for _ in 0..workers {
                let next = &next;
                let index = &index;
                let facts = &facts;
                handles.push(
                    scope.spawn(move || -> Result<Vec<(usize, Vec<DemoRow>)>, String> {
                        let mut local = Vec::new();
                        loop {
                            let game = next.fetch_add(1, Ordering::Relaxed);
                            if game >= limit {
                                break;
                            }
                            let game_seed = sim::derive_seed(seed, game);
                            let rows = run_game(
                                catalog, index, facts, weights, model, game_seed, version, ablate,
                                &config,
                            )
                            .map_err(|error| format!("第 {game} 局：{error}"))?;
                            local.push((game, rows));
                        }
                        Ok(local)
                    }),
                );
            }
            for handle in handles {
                match handle.join() {
                    Ok(Ok(mut local)) => games.append(&mut local),
                    Ok(Err(error)) => return Err(error),
                    Err(_) => return Err("搜索教师线程崩溃".to_string()),
                }
            }
            Ok(())
        })?;

        games.sort_by_key(|(game, _)| *game);
        for (_, rows) in &games {
            for row in rows {
                writer.write_row(row)?;
            }
        }
        let written = writer.finish()?;
        decisions += written.decisions as usize;
        if sharded {
            println!(
                "搜索教师分片 {shard_index} 完成：{} 局，写入 {}",
                count,
                path.display()
            );
        }
        start = limit;
        shard_index += 1;
    }

    Ok(SearchTeacherStats {
        episodes,
        decisions,
    })
}

/// 分片路径：`<父目录>/<stem>-<序号><扩展名>`，与教师演示分片命名一致。
fn shard_path(out: &std::path::Path, index: usize) -> std::path::PathBuf {
    let parent = out.parent().unwrap_or_else(|| std::path::Path::new(""));
    let stem = out
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "demos".to_string());
    let extension = out
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    parent.join(format!("{stem}-{index}{extension}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    use ai_core::OBS_DIM;

    use crate::env::Env;
    use crate::weights_init::seeded_weights;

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

    fn small_model() -> ModelConfig {
        ModelConfig {
            obs_dim: OBS_DIM,
            card_emb: 4,
            hidden: 8,
            layers: 1,
        }
    }

    fn weights(model: &ModelConfig, catalog: &Catalog) -> Weights {
        let index = CardIndex::build(catalog);
        seeded_weights(
            model,
            index.card_count(),
            index.hero_count(),
            index.skill_count(),
            0,
        )
    }

    fn env(catalog: &Catalog, seed: u64) -> Env {
        let heroes = crate::heroes::assign_heroes(catalog, seed).expect("分配英雄");
        let mut env = Env::new(catalog);
        env.reset(seed, &heroes).expect("开局");
        env
    }

    /// 测试产物放在仓库 `output/scratch/2026-12-04-search-teacher/tests/` 下。
    fn scratch_root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../output/scratch/2026-12-04-search-teacher/tests")
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = scratch_root().join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("创建临时目录");
        dir
    }

    #[test]
    fn shop_sample_seed_is_stable_and_varies_by_input() {
        let base = shop_sample_seed(7, 3, 2, 0);
        assert_eq!(base, shop_sample_seed(7, 3, 2, 0));
        assert_ne!(base, shop_sample_seed(7, 3, 2, 1));
        assert_ne!(base, shop_sample_seed(7, 4, 2, 0));
        assert_ne!(base, shop_sample_seed(7, 3, 3, 0));
        assert_ne!(base, shop_sample_seed(8, 3, 2, 0));
    }

    #[test]
    fn plan_turn_is_deterministic_and_starts_with_a_legal_action() {
        let catalog = catalog();
        let model = small_model();
        let weights = weights(&model, &catalog);
        let index = CardIndex::build(&catalog);
        let facts = CardFacts::build(&catalog);
        let env = env(&catalog, 0);
        let seat = env.current_seat().expect("应有待决策座位");
        let cfg = SearchTeacherConfig {
            beam_width: 2,
            lookahead_turns: 0,
            shop_samples: 1,
            opponents: 2,
            threads: 1,
            shard_episodes: 0,
        };

        let first = plan_turn(
            env.engine(),
            &index,
            &facts,
            &weights,
            &model,
            env.state(),
            seat,
            123,
            &cfg,
        )
        .expect("首次规划");
        let second = plan_turn(
            env.engine(),
            &index,
            &facts,
            &weights,
            &model,
            env.state(),
            seat,
            123,
            &cfg,
        )
        .expect("重复规划");

        assert_eq!(first, second, "同状态同配置必须给出同一计划");
        assert!(!first.is_empty(), "计划不能为空");
        assert!(
            env.legal(seat).contains(&first[0]),
            "计划首个动作必须合法：{first:?}"
        );
        assert_eq!(first.last(), Some(&Action::End), "计划应以结束招募收尾");
    }

    /// 跨回合前瞻路径要能完整跑通，并仍以合法的结束招募收尾。
    #[test]
    fn plan_turn_with_lookahead_finishes_legal_turn() {
        let catalog = catalog();
        let model = small_model();
        let weights = weights(&model, &catalog);
        let index = CardIndex::build(&catalog);
        let facts = CardFacts::build(&catalog);
        let env = env(&catalog, 2);
        let seat = env.current_seat().expect("应有待决策座位");
        let cfg = SearchTeacherConfig {
            beam_width: 1,
            lookahead_turns: 1,
            shop_samples: 1,
            opponents: 1,
            threads: 1,
            shard_episodes: 0,
        };

        let plan = plan_turn(
            env.engine(),
            &index,
            &facts,
            &weights,
            &model,
            env.state(),
            seat,
            7,
            &cfg,
        )
        .expect("带前瞻的规划");
        assert!(!plan.is_empty(), "计划不能为空");
        assert!(
            env.legal(seat).contains(&plan[0]),
            "计划首个动作必须合法：{plan:?}"
        );
        assert_eq!(plan.last(), Some(&Action::End), "计划应以结束招募收尾");
    }

    #[test]
    fn plan_turn_rejects_zero_beam_width() {
        let catalog = catalog();
        let model = small_model();
        let weights = weights(&model, &catalog);
        let index = CardIndex::build(&catalog);
        let facts = CardFacts::build(&catalog);
        let env = env(&catalog, 1);
        let seat = env.current_seat().expect("应有待决策座位");
        let cfg = SearchTeacherConfig {
            beam_width: 0,
            ..SearchTeacherConfig::default()
        };
        let error = plan_turn(
            env.engine(),
            &index,
            &facts,
            &weights,
            &model,
            env.state(),
            seat,
            1,
            &cfg,
        )
        .expect_err("束宽为 0 必须报错");
        assert!(error.contains("束宽"), "{error}");
    }

    /// 同种子、不同线程数必须逐位一致：结果按局号排序写回，不依赖线程调度。
    #[test]
    fn export_same_seed_is_bitwise_identical_across_thread_counts() {
        let catalog = catalog();
        let model = small_model();
        let weights = weights(&model, &catalog);
        let dir = temp_dir("determinism");
        let first = dir.join("first.bin");
        let second = dir.join("second.bin");
        let single = SearchTeacherConfig {
            beam_width: 1,
            lookahead_turns: 0,
            shop_samples: 1,
            opponents: 1,
            threads: 1,
            shard_episodes: 0,
        };
        let parallel = SearchTeacherConfig {
            threads: 2,
            ..single
        };

        let first_stats = export(
            &catalog, &weights, &model, &first, 2, 7, "v-test", false, single,
        )
        .expect("单线程导出");
        let second_stats = export(
            &catalog, &weights, &model, &second, 2, 7, "v-test", false, parallel,
        )
        .expect("双线程导出");

        assert_eq!(first_stats, second_stats);
        assert!(first_stats.decisions > 0, "整局应产出演示行");
        assert_eq!(
            fs::read(&first).expect("读第一个文件"),
            fs::read(&second).expect("读第二个文件"),
            "同种子导出必须逐位一致"
        );

        let file = crate::demos_bin::read_all(&first).expect("读取演示");
        assert_eq!(file.rows.len(), first_stats.decisions);
        for row in &file.rows {
            assert!(!row.features.is_empty());
            assert!(row.chosen < row.features.len(), "chosen 必须落在候选内");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// 分片：每片独立落盘，拼接后与整段导出逐行一致；不写多余空片。
    #[test]
    fn shard_outputs_match_single_run() {
        let catalog = catalog();
        let model = small_model();
        let weights = weights(&model, &catalog);
        let dir = temp_dir("shards");
        let full = dir.join("full.bin");
        let sharded = dir.join("demos.bin");
        let cfg = SearchTeacherConfig {
            beam_width: 1,
            lookahead_turns: 0,
            shop_samples: 1,
            opponents: 1,
            threads: 1,
            shard_episodes: 0,
        };
        let sharded_cfg = SearchTeacherConfig {
            shard_episodes: 2,
            ..cfg
        };

        let full_stats = export(
            &catalog, &weights, &model, &full, 4, 3, "v-test", false, cfg,
        )
        .expect("整段导出");
        let shard_stats = export(
            &catalog,
            &weights,
            &model,
            &sharded,
            4,
            3,
            "v-test",
            false,
            sharded_cfg,
        )
        .expect("分片导出");

        assert_eq!(full_stats, shard_stats, "统计应与整段导出一致");
        let mut rows = crate::demos_bin::read_all(&dir.join("demos-0.bin"))
            .expect("读取首片")
            .rows;
        rows.extend(
            crate::demos_bin::read_all(&dir.join("demos-1.bin"))
                .expect("读取次片")
                .rows,
        );
        assert_eq!(
            crate::demos_bin::read_all(&full).expect("读取整段").rows,
            rows,
            "分片拼接应与整段导出逐行一致"
        );
        assert!(
            !dir.join("demos-2.bin").exists(),
            "4 局分两片不应写出第三片"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_rejects_zero_episodes_and_zero_beam() {
        let catalog = catalog();
        let model = small_model();
        let weights = weights(&model, &catalog);
        let path = scratch_root().join("unused.bin");
        let error = export(
            &catalog,
            &weights,
            &model,
            &path,
            0,
            0,
            "v-test",
            false,
            SearchTeacherConfig::default(),
        )
        .expect_err("0 局必须拒绝");
        assert!(error.contains("局数"), "{error}");

        let error = export(
            &catalog,
            &weights,
            &model,
            &path,
            1,
            0,
            "v-test",
            false,
            SearchTeacherConfig {
                beam_width: 0,
                ..SearchTeacherConfig::default()
            },
        )
        .expect_err("束宽为 0 必须拒绝");
        assert!(error.contains("束宽"), "{error}");
    }

    /// 截断必须为含升时代的节点保留一个名额：战斗评分对时代无感，升时代分支
    /// 当回合必然落后于买牌/刷新，没有保留名额就永远进不了 finals，前瞻评估不到。
    #[test]
    fn truncate_keeps_one_upgraded_node_when_scores_rank_it_last() {
        // 调用方已按评分降序排好；升时代节点评分最低，按纯评分截断会被淘汰。
        let mut items = vec![(0.9_f32, false), (0.8, false), (0.7, false), (0.1, true)];
        truncate_keeping_upgrade(&mut items, 3, |item| item.1);

        assert_eq!(items.len(), 3, "截断后仍应只有 3 个节点");
        assert!(
            items.iter().any(|item| item.1),
            "含升时代的节点必须保留：{items:?}"
        );
    }

    /// 没有升时代节点时截断行为不变：纯按原顺序保留前 `width` 个。
    #[test]
    fn truncate_without_upgrade_keeps_top_scores() {
        let mut items = vec![(0.9_f32, false), (0.8, false), (0.7, false)];
        truncate_keeping_upgrade(&mut items, 2, |item| item.1);

        assert_eq!(items, vec![(0.9, false), (0.8, false)]);
    }

    /// 升时代节点本就在前 `width` 内时，不应被额外名额挤掉别的节点。
    #[test]
    fn truncate_keeps_upgraded_node_without_extra_slot() {
        let mut items = vec![(0.9_f32, true), (0.8, false), (0.7, false)];
        truncate_keeping_upgrade(&mut items, 2, |item| item.1);

        assert_eq!(items, vec![(0.9, true), (0.8, false)]);
    }

    /// 数量不超过 `width` 时不动任何节点。
    #[test]
    fn truncate_below_width_is_noop() {
        let mut items = vec![(0.9_f32, false), (0.1, true)];
        truncate_keeping_upgrade(&mut items, 5, |item| item.1);

        assert_eq!(items, vec![(0.9, false), (0.1, true)]);
    }
}
