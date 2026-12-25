//! 固定种子评测：每局默认 3 个学习者座位 + 5 个锚点座位，贪心策略，座位轮换。
//!
//! 同一份权重、同一组种子必须逐字段复现；所有随机都从种子派生，不读时钟。
//! 默认锚点是启发式机器人，报告学习者相对锚点的名次优势（配对差的 95% 置信区间）。
//! 学习者座位数由 `EvalConfig::learners` 决定，`--learners 1` 复现历史的「1 学习者 + 7 锚点」口径。
//!
//! 多个锚点按「一个锚点一轮」评测：每轮内所有对手座位使用同一个锚点，种子集与
//! 学习者座位轮换完全一致。这样每个锚点的优势都只与自己的对手配对，不与别的锚点
//! 混算；顶层 `anchor_mean`/`advantage` 取强启发式那一段（验收门槛口径不变），
//! 实际取用的轮次由 `primary_anchor`/`primary_games` 标明。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use ai_core::{
    Action, ActionFeatures, CardIndex, Encoder, MAX_REARRANGE_PER_TURN, dominant_playstyle,
};
use ai_model::{ModelConfig, Weights, forward};
use rule_engine::candidates::{SEAT_COUNT, allocate_candidates};
use rule_engine::data::{Catalog, Era, Playstyle};
use rule_engine::engine::Engine;
use rule_engine::playstyles;
use rule_engine::state::{GameState, Seat};
use serde::Serialize;

use crate::env::PLAYER_COUNT;
use crate::env_full::FullEnv;
use crate::game_detail::{GameDetail, GameTracker, SeatRole, build_detail};
use crate::league::{CURRENT_WEIGHT, League, PolicyId};
use crate::random_policy::RandomPolicy;
use crate::rearrange::{RearrangeGate, prepare_candidates, resulting_key};
use crate::seat_strategy::{SeatStrategy, SeatStrategyConfig, pool_rng};
use crate::value_diag::{ValueDiagnosticReport, ValueGame, ValueSample, build_report};

/// 单局最多推进的决策数；超过视为异常并报错，避免评测挂死。
const GUARD: usize = 200_000;

/// 评测种子起点：与训练种子池（`FullGameConfig::seeds`，默认 `0..100_000`）不相交，
/// 避免「在训练过的种子上评测」。
pub use crate::eval::EVAL_SEED_BASE;

/// 默认每局学习者座位数；与训练默认的势函数个数一致。
pub const DEFAULT_LEARNERS: usize = 3;

/// 评测对手锚点。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// 启发式机器人（`bot_ai::plan`），即验收门槛里的「启发式锚点」。
    Heuristic,
    /// 弱贪心：能买就买最便宜的、棋盘有空位就打出、否则结束回合。
    WeakGreedy,
    /// 联盟里的权重（快照或外部权重）。
    Weights(PolicyId),
}

impl Anchor {
    /// 报告里的锚点标识；权重锚点用联盟下标，保证可序列化且能区分两个外部权重。
    pub fn label(&self) -> String {
        match self {
            Self::Heuristic => "heuristic".to_string(),
            Self::WeakGreedy => "weak_greedy".to_string(),
            Self::Weights(PolicyId::Current) => "current".to_string(),
            Self::Weights(PolicyId::Snapshot(index)) => format!("snapshot-{index}"),
            Self::Weights(PolicyId::Anchor(index)) => format!("anchor-{index}"),
            Self::Weights(PolicyId::Random) => "random".to_string(),
        }
    }
}

/// 评测配置。
#[derive(Debug, Clone)]
pub struct EvalConfig {
    pub seeds: Vec<u64>,
    /// 学习者座位在 `0..learner_seats` 内轮换；默认 8（全部座位）。
    pub learner_seats: usize,
    /// 每局的学习者座位数；默认 3，与训练默认势函数列表长度一致。
    ///
    /// 只在没有按座位配置策略时生效；`1` 复现历史的「1 学习者 + 7 锚点」口径。
    pub learners: usize,
    /// 对手锚点；为空时等价于只有启发式锚点。每个锚点单独跑一轮全部种子。
    pub anchors: Vec<Anchor>,
    /// 每座位每回合的决策上限；到限回退启发式（与 `room-review` 的看门狗同义）。
    pub max_decisions_per_turn: usize,
    /// 单局最多推进的决策数；超过视为截断，该局跳过并计入 `truncated`。
    pub max_steps_per_game: usize,
    /// 学习者的解码配置；默认 `Off`，即沿用贪心 argmax。
    pub decode: bot_ai::search::SearchConfig,
    /// 学习者决策的采样温度；`Some(T)` 且 `decode.mode == Off` 时按
    /// `softmax(logits / T)` 采样而不是 argmax。`None` 保持贪心，默认关闭。
    ///
    /// 选英雄阶段始终贪心：两种解码用同一英雄开局，按局配对可比；搜索解码
    /// 分支也不使用该温度，只对纯策略解码生效。
    pub sample_temperature: Option<f32>,
    /// 按座位覆盖策略；空表示沿用「`learners` 个轮换学习者 + 本轮锚点」默认。配置覆盖全部
    /// 8 个座位：`current` 为被评测权重，`heuristic`/`weak_greedy`/
    /// `random` 为对应对手，`league` 按联盟榜抽样（50% 当前权重，其余均匀取锚点）。
    pub seat_strategies: SeatStrategyConfig,
    /// 是否置零 R1–R6 扩展观测/候选特征；必须与训练时的开关一致。
    pub ablate_features: bool,
    /// 是否记录学习者每步的 `V(s)`；只用于价值头诊断，默认关闭。
    pub record_values: bool,
    /// 逐局明细输出路径；`Some` 时按种子序追加 JSONL。
    pub detail_out: Option<PathBuf>,
    /// 写入明细的 run 标识。
    pub detail_run_id: String,
    /// 写入明细的检查点标识（相对 run 目录）。
    pub detail_checkpoint: Option<String>,
}

impl Default for EvalConfig {
    fn default() -> Self {
        Self {
            seeds: (EVAL_SEED_BASE..EVAL_SEED_BASE + 2000).collect(),
            learner_seats: SEAT_COUNT,
            learners: DEFAULT_LEARNERS,
            anchors: Vec::new(),
            max_decisions_per_turn: 200,
            max_steps_per_game: GUARD,
            decode: bot_ai::search::SearchConfig {
                mode: bot_ai::search::SearchMode::Off,
                end_turn_penalty: 0.0,
            },
            sample_temperature: None,
            seat_strategies: SeatStrategyConfig::default(),
            ablate_features: false,
            record_values: false,
            detail_out: None,
            detail_run_id: String::new(),
            detail_checkpoint: None,
        }
    }
}

/// 单个锚点的评测报告。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AnchorReport {
    /// 锚点标识：`heuristic`、`weak_greedy` 或联盟下标（`anchor-0` 等）。
    pub anchor: String,
    /// 该轮未被截断的局数；整轮都截断时为 0，用来区分「均值 0」与「没有完成局」。
    pub games: usize,
    /// 该轮被步数上限截断、未计入名次的局数。
    pub truncated: usize,
    /// 该锚点座位在各局的平均名次。
    ///
    /// 这是按局配对的座位均值，不是锚点绝对强度：每局所有锚点座位共享同一局，
    /// 名次和恒为 `36 - 学习者名次`，对手越强本值越小，只能与同一评测里的学习者
    /// 名次比较。
    pub mean: f32,
    /// 名次优势：`mean - 学习者平均名次`，按局配对。
    pub advantage: f32,
    /// 名次优势的 95% 置信区间半宽。
    pub advantage_ci95: f32,
    /// 学习者名次优于该锚点均值的局数。
    pub wins: usize,
    /// 学习者名次劣于该锚点均值的局数。
    pub losses: usize,
}

/// 评测报告。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EvalReport {
    /// 全部锚点轮次合计的未截断局数；顶层名次统计的分母是 `primary_games`，两者可能不同。
    pub games: usize,
    /// 学习者平均名次；取强启发式锚点那一轮（没有启发式锚点时取第一轮）。
    pub mean_placement: f32,
    pub win_rate: f32,
    pub top4_rate: f32,
    /// 平均名次的 95% 置信区间半宽（1.96 · sd / √n）。
    pub ci95: f32,
    /// 同桌锚点座位在全部评测局上的平均名次（强启发式锚点轮次）。
    pub anchor_mean: f32,
    /// 名次优势：`anchor_mean - mean_placement`，为正表示比锚点打得好。
    pub advantage: f32,
    /// 名次优势的 95% 置信区间半宽（按局配对差的 1.96 · sd / √n）。
    pub advantage_ci95: f32,
    /// 名次优于同桌锚点均值的局数。
    pub anchor_wins: usize,
    /// 名次劣于同桌锚点均值的局数。
    pub anchor_losses: usize,
    /// 被步数上限截断、未计入名次统计的局数（全部锚点轮次合计）。
    pub truncated: usize,
    /// 顶层名次统计所用轮次的锚点 label。正常为 `heuristic`；没有启发式锚点或该轮
    /// 全部截断时，退回第一条有效轮次并如实填写其 label（`main.rs` 会向 stderr 警告）。
    pub primary_anchor: String,
    /// 顶层名次统计所用轮次的未截断局数，即 `mean_placement`/`ci95`/`win_rate`/
    /// `top4_rate`/`anchor_mean`/`advantage` 的分母。
    pub primary_games: usize,
    /// 主轮次逐种子学习者名次（每局取所有学习者座位名次均值，范围 `1..=8`），按
    /// `EvalConfig::seeds` 顺序给出。
    ///
    /// 长度等于本轮评测的种子数；被截断的局为 `null`，因此两个检查点只要种子集合
    /// 与顺序相同，就能按位置配对相减而不会错位。配对还要求两边 `primary_anchor`
    /// 相同（同名次口径）；2000 局原始数据约 2 KB，JSON 数组约 4–8 KB。
    pub placements: Vec<Option<f32>>,
    /// 名次分布直方图：键为名次 `1..=8`（字符串），值为该名次的局数。
    ///
    /// 取强启发式锚点轮次，只统计未截断的局（与 `mean_placement` 分母一致）。
    /// 比平均名次更细致地展示策略表现：前排集中度、是否稳定吃鸡或垫底等。
    pub placement_distribution: BTreeMap<String, usize>,
    /// 学习者的决策总数（强启发式锚点轮次）。
    pub decisions: usize,
    /// 学习者选择站位的决策数；用来观察站位候选的数量偏置。
    pub rearrange_decisions: usize,
    /// 逐锚点报告，顺序与 `EvalConfig::anchors`（即命令行传入）一致。
    pub anchors: Vec<AnchorReport>,
    /// 按学习者最终棋盘的主导玩法聚合的前四率；键为玩法 id。
    ///
    /// 取顶层实际使用的轮次（正常为强启发式）。主导玩法由
    /// `ai_core::dominant_playstyle` 在最终棋盘上取众数：统计每张卡的全部 `play:`
    /// 归属、不按本局启用玩法集合过滤，并列取 `Playstyle::ALL` 序第一个命中的；
    /// 棋盘没有带玩法归属的随从（含空棋盘、纯中立）时不进入任何桶。
    pub playstyle_top4: BTreeMap<String, f32>,
    /// 学习者达到最高时代（`Era::Future`）的局，首次达到时的平均回合；
    /// 从未达到的局不计入平均（与规格 §5.5.2 的 `avg_era_max_turn` 口径一致），
    /// 没有局达到时为 0。
    pub max_era_mean_turn: f32,
    /// 完成局里学习者终局时代分布（直方图，不是累计到达数）；键为 `Era` 的 serde 名
    /// （`prehistoric`…`future`）。
    ///
    /// 时代单调推进，终局时代即本局达到的最高时代。未截断局才计入（与名次口径一致）。
    pub era_arrivals: BTreeMap<String, usize>,
    /// 达到最高时代（`Era::Future`）的完成局数；`max_era_mean_turn` 为 0 时用它区分
    /// 「没有局到达」与「到达局数为 0 以外」的情况。
    pub max_era_games: usize,
    /// `GameOver` 时学习者商店空槽数的均值，只统计存活到结束的局。
    ///
    /// 口径为规格 §5.5.2「`GameOver` 时存活座位的商店空槽」：被淘汰局的商店已由
    /// `return_shop_to_pool` 归还牌池，不计入分子分母（见 `empty_shop_games`）；
    /// 分母为 0 时本字段为 0。
    pub empty_shop_slots_end: f32,
    /// `empty_shop_slots_end` 的分母：学习者存活到 `GameOver` 的局数。
    pub empty_shop_games: usize,
    /// 代理量：学习者选择重抽时，商店里没有任何当前时代星级卡（卡面
    /// `level == player.era as u8`）的次数均值，按顶层轮次的完成局求平均。
    ///
    /// 规格 §5.5.2 的 `empty_star_rerolls` 要求的是 `rule-engine` `draw_shop_card`
    /// 内部「按星级抽不到卡、内部重抽」、不参与状态哈希与事件流的计数器
    /// （`EMPTY_STAR_RETRIES`）；本任务未实现规则层插桩，本字段只是学习者重抽行为的
    /// 代理，不能区分「池里确实没有当前星级」与「模型放弃购买后重抽」。
    pub empty_level_rerolls: f32,
}

/// 评测错误。
#[derive(Debug)]
pub enum EvalError {
    NoData(String),
    Model(ai_model::ModelError),
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoData(message) => write!(f, "没有可用数据：{message}"),
            Self::Model(error) => write!(f, "模型失败：{error}"),
        }
    }
}

impl std::error::Error for EvalError {}

impl From<ai_model::ModelError> for EvalError {
    fn from(error: ai_model::ModelError) -> Self {
        Self::Model(error)
    }
}

enum Opponent {
    Weights(Box<(Weights, ModelConfig)>),
    Heuristic,
    WeakGreedy,
    Random,
}

impl Opponent {
    fn weights(weights: &Weights) -> Result<Self, EvalError> {
        let model = ModelConfig::from_weights(weights)?;
        Ok(Self::Weights(Box::new((weights.clone(), model))))
    }
}

fn resolve_opponent(league: &League, anchor: Anchor) -> Result<Opponent, EvalError> {
    let policy = match anchor {
        Anchor::Heuristic => return Ok(Opponent::Heuristic),
        Anchor::WeakGreedy => return Ok(Opponent::WeakGreedy),
        Anchor::Weights(policy) => policy,
    };
    Ok(match policy {
        // 当前策略的权重不在联盟里，评测侧没有训练模型，只能落到随机兜底。
        PolicyId::Current | PolicyId::Random => Opponent::Random,
        PolicyId::Snapshot(_) | PolicyId::Anchor(_) => Opponent::weights(
            league
                .weights(policy)
                .ok_or_else(|| EvalError::NoData(format!("联盟缺少对手 {policy:?} 的权重")))?,
        )?,
    })
}

/// 把联盟里的权重锚点逐个解析成对手，供 `seat_strategy=league` 按座位使用。
fn league_anchor_opponents(league: &League) -> Result<Vec<Opponent>, EvalError> {
    league.anchors().iter().map(Opponent::weights).collect()
}

/// 锚点在候选上的选择：意图映射不进候选时 blocked 重试，候选耗尽才退回 `End`。
///
/// 与 `room-service::GameTask::drive_bots` 的重试语义一致：规划函数每次收到累计
/// 的 blocked 列表。这里只处理「意图映射不进候选」，引擎拒绝仍由调用方处理。
fn anchor_choice(
    opponent: &Opponent,
    state: &GameState,
    engine: &Engine,
    seat: Seat,
    candidates: &[(Action, ActionFeatures)],
) -> Option<usize> {
    let actions: Vec<Action> = candidates
        .iter()
        .map(|(action, _)| action.clone())
        .collect();
    let picked = match opponent {
        Opponent::Heuristic => bot_ai::choose_on_candidates(
            |blocked| bot_ai::plan(state, seat, engine, blocked),
            &actions,
        ),
        Opponent::WeakGreedy => bot_ai::choose_on_candidates(
            |blocked| crate::weak_greedy::choose(state, seat, engine, blocked),
            &actions,
        ),
        Opponent::Weights(_) | Opponent::Random => None,
    };
    picked.map(|(index, _)| index)
}

/// 候选中「结束回合」的下标；找不到时退回 0。
fn end_index(candidates: &[(Action, ActionFeatures)]) -> usize {
    candidates
        .iter()
        .position(|(candidate, _)| matches!(candidate, Action::End))
        .unwrap_or(0)
}

/// 评测中一个座位本局解析后的策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EvalSeat {
    /// 被评测权重（学习者）。
    Learner,
    /// 本轮锚点对手（未配置的非学习者座位默认）。
    PassOpponent,
    /// 固定启发式。
    Heuristic,
    /// 固定弱贪心。
    WeakGreedy,
    /// 固定随机。
    Random,
    /// 联盟锚点池中第 `index` 个权重锚点。
    AnchorWeights(usize),
}

impl EvalSeat {
    fn is_learner(self) -> bool {
        matches!(self, Self::Learner)
    }

    fn role(self) -> SeatRole {
        match self {
            Self::Learner => SeatRole::Learner,
            Self::PassOpponent | Self::AnchorWeights(_) => SeatRole::Anchor,
            Self::Heuristic => SeatRole::Heuristic,
            Self::WeakGreedy => SeatRole::WeakGreedy,
            Self::Random => SeatRole::Random,
        }
    }
}

/// 单局解析后的对手视图；`None` 表示该座位是被评测权重。
enum ResolvedOpponent<'a> {
    Weights(&'a (Weights, ModelConfig)),
    Heuristic,
    WeakGreedy,
    Random,
}

fn resolve_seat_opponent<'a>(
    seat: EvalSeat,
    pass_opponent: &'a Opponent,
    league_opponents: &'a [Opponent],
) -> Option<ResolvedOpponent<'a>> {
    let from_pass = match pass_opponent {
        Opponent::Weights(boxed) => Some(ResolvedOpponent::Weights(boxed)),
        Opponent::Heuristic => Some(ResolvedOpponent::Heuristic),
        Opponent::WeakGreedy => Some(ResolvedOpponent::WeakGreedy),
        Opponent::Random => Some(ResolvedOpponent::Random),
    };
    match seat {
        EvalSeat::Learner => None,
        EvalSeat::PassOpponent => from_pass,
        EvalSeat::Heuristic => Some(ResolvedOpponent::Heuristic),
        EvalSeat::WeakGreedy => Some(ResolvedOpponent::WeakGreedy),
        EvalSeat::Random => Some(ResolvedOpponent::Random),
        EvalSeat::AnchorWeights(index) => match league_opponents.get(index) {
            Some(Opponent::Weights(boxed)) => Some(ResolvedOpponent::Weights(boxed)),
            _ => None,
        },
    }
}

/// 按（局种子、种子下标、轮换范围、学习者座位数、座位策略）解析 8 个座位的本局策略。
///
/// 没有按座位配置时沿用默认：`learners` 个学习者座位为 `current`，其余为 `PassOpponent`，
/// 学习者座位在 `0..rotation` 内按 `(种子下标 + 偏移) mod rotation` 轮换。
/// 已配置座位按策略池确定性抽取，配置优先于默认；此时未配置座位保持既有语义
/// （1 个轮换学习者 + 其余 `PassOpponent`），`learners` 不生效。
/// `league` 50% 抽到当前权重，其余均匀取联盟锚点，没有权重锚点时回落到当前权重。
fn resolve_eval_seats(
    seed: u64,
    seed_index: usize,
    rotation: usize,
    learners: usize,
    strategies: &SeatStrategyConfig,
    anchor_count: usize,
) -> [EvalSeat; PLAYER_COUNT] {
    let rotation = rotation.max(1);
    let learners = if strategies.is_empty() {
        learners.min(rotation)
    } else {
        1
    };
    let learner_seats: Vec<Seat> = (0..learners)
        .map(|offset| ((seed_index + offset) % rotation) as Seat)
        .collect();
    std::array::from_fn(|index| {
        let seat = index as Seat;
        let picked = match strategies.get(seat) {
            Some(pool) => pool.pick(&mut pool_rng(seed, seed_index, seat)),
            None if learner_seats.contains(&seat) => SeatStrategy::Current,
            None => return EvalSeat::PassOpponent,
        };
        match picked {
            SeatStrategy::Current => EvalSeat::Learner,
            SeatStrategy::Heuristic => EvalSeat::Heuristic,
            SeatStrategy::WeakGreedy => EvalSeat::WeakGreedy,
            SeatStrategy::Random => EvalSeat::Random,
            SeatStrategy::League => {
                let mut rng = pool_rng(seed ^ 0x5EED_1EA6, seed_index, seat);
                if anchor_count == 0 || rng.below(100) < CURRENT_WEIGHT {
                    EvalSeat::Learner
                } else {
                    EvalSeat::AnchorWeights(rng.below(anchor_count as u64) as usize)
                }
            }
        }
    })
}

/// 单局评测结果；`placement` 为 `None` 表示被步数上限截断。
struct GameOutcome {
    /// 本局所有学习者座位名次的均值。
    placement: Option<f32>,
    /// 编号最小的学习者座位名次；用于价值诊断与主导玩法统计。
    primary_placement: Option<u8>,
    /// 本局每个学习者座位各自的名次。
    learner_placements: Vec<u8>,
    /// 同桌非学习者座位的平均名次。
    anchor_mean: Option<f32>,
    decisions: usize,
    rearrange_decisions: usize,
    /// 学习者最终棋盘的主导玩法 id。
    dominant_playstyle: Option<&'static str>,
    /// 学习者首次达到 `Era::Future` 的回合。
    max_era_turn: Option<u8>,
    /// 学习者终局时代序号（`Era` 的 `repr(u8)`，1–7）；时代单调推进，
    /// 即本局达到的最高时代。
    final_era: u8,
    /// `GameOver` 时学习者商店的空槽数；学习者已被淘汰（商店已归还牌池）时为 `None`。
    empty_shop_slots_end: Option<usize>,
    /// 学习者「商店没有当前时代星级卡却仍重抽」的次数（代理量，见 `EvalReport` 注释）。
    empty_level_rerolls: usize,
    /// 学习者每步决策前的 `V(s)`；`record_values` 关闭时为空。
    value_samples: Vec<ValueSample>,
    /// 逐局终局明细；未配置 `detail_out` 时为 `None`。
    detail: Option<GameDetail>,
}

/// 一个锚点轮次的累计。
#[derive(Default)]
struct PassStats {
    /// 每局学习者座位平均名次。
    placements: Vec<f32>,
    /// 每个学习者座位各自的名次，用于吃鸡率/前四率/名次分布。
    seat_placements: Vec<u8>,
    /// 按种子序保存每局平均名次；截断局为 `None`，供报告做逐种子配对。
    placement_slots: Vec<Option<f32>>,
    anchor_means: Vec<f32>,
    wins: usize,
    losses: usize,
    truncated: usize,
    decisions: usize,
    rearrange_decisions: usize,
    /// 玩法 id → (前四局数, 总局数)。
    playstyle_top4: BTreeMap<&'static str, (usize, usize)>,
    max_era_turns: Vec<f32>,
    /// 时代序号（1–7）→ 终局停在该时代的完成局数。
    era_counts: [usize; 7],
    /// 存活到 `GameOver` 的学习者商店空槽数（只收 `Some`）。
    empty_shop_slots: Vec<usize>,
    empty_level_rerolls_sum: usize,
}

impl PassStats {
    fn record(&mut self, outcome: GameOutcome) {
        self.placement_slots.push(outcome.placement);
        self.decisions += outcome.decisions;
        self.rearrange_decisions += outcome.rearrange_decisions;
        let Some(placement) = outcome.placement else {
            self.truncated += 1;
            return;
        };
        self.placements.push(placement);
        self.seat_placements.extend(outcome.learner_placements);
        if let Some(anchor_mean) = outcome.anchor_mean {
            self.anchor_means.push(anchor_mean);
            if placement < anchor_mean {
                self.wins += 1;
            } else if placement > anchor_mean {
                self.losses += 1;
            }
        }
        if let Some(playstyle) = outcome.dominant_playstyle {
            let bucket = self.playstyle_top4.entry(playstyle).or_insert((0, 0));
            bucket.1 += 1;
            if outcome.primary_placement.is_some_and(|place| place <= 4) {
                bucket.0 += 1;
            }
        }
        if let Some(turn) = outcome.max_era_turn {
            self.max_era_turns.push(f32::from(turn));
        }
        if (1..=7).contains(&outcome.final_era) {
            self.era_counts[usize::from(outcome.final_era) - 1] += 1;
        }
        if let Some(empty) = outcome.empty_shop_slots_end {
            self.empty_shop_slots.push(empty);
        }
        self.empty_level_rerolls_sum += outcome.empty_level_rerolls;
    }

    fn anchor_report(&self, anchor: Anchor) -> AnchorReport {
        let diffs: Vec<f32> = self
            .anchor_means
            .iter()
            .zip(&self.placements)
            .map(|(anchor, own)| anchor - own)
            .collect();
        AnchorReport {
            anchor: anchor.label(),
            games: self.placements.len(),
            truncated: self.truncated,
            mean: mean_or_zero(&self.anchor_means),
            advantage: mean_or_zero(&diffs),
            advantage_ci95: half_ci95(&diffs),
            wins: self.wins,
            losses: self.losses,
        }
    }

    fn playstyle_top4_rates(&self) -> BTreeMap<String, f32> {
        self.playstyle_top4
            .iter()
            .map(|(playstyle, (top4, games))| {
                (
                    (*playstyle).to_string(),
                    if *games == 0 {
                        0.0
                    } else {
                        *top4 as f32 / *games as f32
                    },
                )
            })
            .collect()
    }
}

/// 评测进度：每完成一局回调一次，`anchor` 为当前锚点标识。
#[derive(Debug, Clone, Copy)]
pub struct EvalProgress<'a> {
    /// 当前锚点轮次的标识（`Anchor::label`）。
    pub anchor: &'a str,
    /// 已完成的局数（全部锚点轮次合计）。
    pub completed: usize,
    /// 本次评测的局数总数（种子数 × 锚点数）。
    pub total: usize,
}

/// 评测进度回调；每完成一局由任意分片线程调用一次，必须可跨线程共享。
pub type ProgressSink<'a> = dyn Fn(EvalProgress<'_>) + Sync + 'a;

/// 一次锚点轮次共享的进度上下文。
struct ProgressContext<'a> {
    sink: &'a ProgressSink<'a>,
    completed: &'a AtomicUsize,
    total: usize,
    anchor: String,
}

impl ProgressContext<'_> {
    /// 记一局完成并回调；计数用原子量，回调顺序与线程调度无关。
    fn report(&self) {
        let done = self.completed.fetch_add(1, Ordering::Relaxed) + 1;
        (self.sink)(EvalProgress {
            anchor: &self.anchor,
            completed: done,
            total: self.total,
        });
    }
}

/// 用固定种子集评测一份权重。
///
/// 逐局循环按 `seed_index % threads` 分片并行；线程数取机器可用并行度。
/// 结果与线程数无关：同一 `(seed, learner)` 的每局只由种子派生随机，合并时
/// 按 `seed_index` 升序写回后再累计，见 [`eval_full_sharded`]。
pub fn eval_full(
    catalog: &Catalog,
    weights: &Weights,
    league: &League,
    cfg: &EvalConfig,
) -> Result<EvalReport, EvalError> {
    eval_full_sharded(catalog, weights, league, cfg, default_eval_threads())
}

/// 默认评测线程数：`available_parallelism()`，取不到时 1。
fn default_eval_threads() -> usize {
    std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
}

/// 用固定种子集评测一份权重，并显式指定逐局并行的线程数。
///
/// 分片规则为 `seed_index % threads`；每片内部按 `seed_index` 升序返回本片
/// `GameOutcome`，主线程按 `seed_index` 升序写回预分配槽位，再按同一顺序
/// `PassStats::record`。这样浮点累计顺序与串行完全一致，报告逐位相等。
/// `threads == 0` 按 1 处理；线程数按种子数截断，不存在空分片。
pub fn eval_full_sharded(
    catalog: &Catalog,
    weights: &Weights,
    league: &League,
    cfg: &EvalConfig,
    threads: usize,
) -> Result<EvalReport, EvalError> {
    eval_full_sharded_with_progress(catalog, weights, league, cfg, threads, None)
}

/// 带进度回调的评测：回调只影响观测，不参与统计与合并，结果与无回调逐字段一致。
pub fn eval_full_with_progress(
    catalog: &Catalog,
    weights: &Weights,
    league: &League,
    cfg: &EvalConfig,
    progress: &ProgressSink<'_>,
) -> Result<EvalReport, EvalError> {
    eval_full_sharded_with_progress(
        catalog,
        weights,
        league,
        cfg,
        default_eval_threads(),
        Some(progress),
    )
}

/// [`eval_full_sharded`] 的带回调版本；`progress` 在每完成一局时由分片线程调用。
pub fn eval_full_sharded_with_progress(
    catalog: &Catalog,
    weights: &Weights,
    league: &League,
    cfg: &EvalConfig,
    threads: usize,
    progress: Option<&ProgressSink<'_>>,
) -> Result<EvalReport, EvalError> {
    if cfg.seeds.is_empty() {
        return Err(EvalError::NoData("评测种子为空".to_string()));
    }
    if cfg.learner_seats == 0 || cfg.learner_seats > SEAT_COUNT {
        return Err(EvalError::NoData(format!(
            "learner_seats 应在 1..={SEAT_COUNT}，实际 {}",
            cfg.learner_seats
        )));
    }
    if cfg.learners == 0 || cfg.learners > cfg.learner_seats {
        return Err(EvalError::NoData(format!(
            "learners 应在 1..=learner_seats（{}），实际 {}",
            cfg.learner_seats, cfg.learners
        )));
    }
    // 搜索解码在 bot-ai 内部自行编码观测与候选特征，没有消融入口；
    // 开启消融却走搜索会静默使用未消融特征，直接拒绝以免归因实验失真。
    if cfg.ablate_features && !matches!(cfg.decode.mode, bot_ai::search::SearchMode::Off) {
        return Err(EvalError::NoData(format!(
            "消融只支持贪心解码（decode=off），当前为 {:?}",
            cfg.decode.mode
        )));
    }
    let learner_model = ModelConfig::from_weights(weights)?;
    let encoder = Encoder::new(
        CardIndex::build(catalog),
        ai_core::CardFacts::build(catalog),
    );
    let mut anchor_list = cfg.anchors.clone();
    if anchor_list.is_empty() {
        anchor_list.push(Anchor::Heuristic);
    }
    let opponents: Vec<Opponent> = anchor_list
        .iter()
        .map(|anchor| resolve_opponent(league, *anchor))
        .collect::<Result<_, _>>()?;
    let league_opponents = league_anchor_opponents(league)?;

    let mut passes: Vec<PassStats> = Vec::with_capacity(opponents.len());
    let total_progress = cfg.seeds.len().saturating_mul(opponents.len());
    let completed = AtomicUsize::new(0);
    for (index, opponent) in opponents.iter().enumerate() {
        let anchor_label = anchor_list[index].label();
        let context = progress.map(|sink| ProgressContext {
            sink,
            completed: &completed,
            total: total_progress,
            anchor: anchor_label.clone(),
        });
        let outcomes = eval_pass_sharded(
            catalog,
            weights,
            &learner_model,
            &encoder,
            opponent,
            &league_opponents,
            &anchor_label,
            cfg,
            threads,
            context.as_ref(),
        )?;
        let mut stats = PassStats::default();
        // 槽位已按种子序填好，这里保持串行累计顺序。
        for outcome in outcomes {
            if let (Some(path), Some(detail)) = (&cfg.detail_out, outcome.detail.as_ref())
                && let Err(error) = crate::game_detail::append_detail(path, detail)
            {
                return Err(EvalError::NoData(format!(
                    "写入逐局明细失败 {}：{error}",
                    path.display()
                )));
            }
            stats.record(outcome);
        }
        passes.push(stats);
    }

    let total_games: usize = passes.iter().map(|pass| pass.placements.len()).sum();
    let truncated: usize = passes.iter().map(|pass| pass.truncated).sum();
    if total_games == 0 {
        return Err(EvalError::NoData(format!(
            "评测对局全部被截断（{truncated} 局），请提高 max_steps_per_game"
        )));
    }

    // 顶层名次口径固定取强启发式锚点那一轮；没有该锚点（或该轮全被截断）时退回
    // 第一条有有效对局的轮次，避免除零。实际使用的轮次写进 `primary_anchor`，
    // `main.rs` 在回退到非启发式时向 stderr 警告。
    let primary = passes
        .iter()
        .enumerate()
        .find(|(index, pass)| {
            matches!(anchor_list[*index], Anchor::Heuristic) && !pass.placements.is_empty()
        })
        .or_else(|| {
            passes
                .iter()
                .enumerate()
                .find(|(_, pass)| !pass.placements.is_empty())
        })
        .map(|(index, _)| index)
        .expect("至少有一条有效评测轮次");
    let anchor_reports: Vec<AnchorReport> = passes
        .iter()
        .zip(&anchor_list)
        .map(|(pass, anchor)| pass.anchor_report(*anchor))
        .collect();
    Ok(report(
        &passes[primary],
        anchor_list[primary],
        anchor_reports,
        total_games,
        truncated,
    ))
}

/// 跑价值头诊断：固定种子与锚点，记录学习者每步 `V(s)`，按最终名次回报聚合。
///
/// 只支持贪心解码；搜索解码不返回逐步价值读数，无法诊断。`threads == 0`
/// 按机器并行度处理。结果只用于判断价值头的尺度与排序，不替代验收评测。
pub fn value_diagnostic(
    catalog: &Catalog,
    weights: &Weights,
    league: &League,
    cfg: &EvalConfig,
    threads: usize,
) -> Result<ValueDiagnosticReport, EvalError> {
    if !matches!(cfg.decode.mode, bot_ai::search::SearchMode::Off) {
        return Err(EvalError::NoData(
            "价值诊断只支持贪心解码（decode=off）".to_string(),
        ));
    }
    if cfg.seeds.is_empty() {
        return Err(EvalError::NoData("诊断种子为空".to_string()));
    }
    if cfg.learner_seats == 0 || cfg.learner_seats > SEAT_COUNT {
        return Err(EvalError::NoData(format!(
            "learner_seats 应在 1..={SEAT_COUNT}，实际 {}",
            cfg.learner_seats
        )));
    }
    let threads = if threads == 0 {
        default_eval_threads()
    } else {
        threads
    };
    let mut cfg = cfg.clone();
    cfg.record_values = true;
    // 诊断口径是「逐步 V(s) 对最终名次」，固定每局 1 个学习者座位。
    cfg.learners = 1;
    let learner_model = ModelConfig::from_weights(weights)?;
    let encoder = Encoder::new(
        CardIndex::build(catalog),
        ai_core::CardFacts::build(catalog),
    );
    let mut anchor_list = cfg.anchors.clone();
    if anchor_list.is_empty() {
        anchor_list.push(Anchor::Heuristic);
    }
    let opponents: Vec<Opponent> = anchor_list
        .iter()
        .map(|anchor| resolve_opponent(league, *anchor))
        .collect::<Result<_, _>>()?;
    let league_opponents = league_anchor_opponents(league)?;

    let mut games = Vec::new();
    let mut truncated = 0usize;
    for (index, opponent) in opponents.iter().enumerate() {
        let anchor_label = anchor_list[index].label();
        let outcomes = eval_pass_sharded(
            catalog,
            weights,
            &learner_model,
            &encoder,
            opponent,
            &league_opponents,
            &anchor_label,
            &cfg,
            threads,
            None,
        )?;
        for outcome in outcomes {
            if outcome.placement.is_none() {
                truncated += 1;
            }
            games.push(ValueGame {
                placement: outcome.primary_placement,
                samples: outcome.value_samples,
            });
        }
    }
    Ok(build_report(&games, truncated))
}

/// 跑一个锚点轮次：按 `seed_index % threads` 分片并行，返回按种子序排列的
/// 单局结果。
///
/// 每个分片线程自建 [`FullEnv`]；`catalog`、`weights`、`Encoder`、`Opponent`
/// 与 `cfg` 都是只读借用，经 [`std::thread::scope`] 跨线程共享。分片只返回
/// 本片结果，合并与累计全部由主线程完成。
#[allow(
    clippy::too_many_arguments,
    reason = "并行评测需要目录、权重、锚点、种子与分片参数一并传递"
)]
fn eval_pass_sharded(
    catalog: &Catalog,
    weights: &Weights,
    learner_model: &ModelConfig,
    encoder: &Encoder,
    opponent: &Opponent,
    league_opponents: &[Opponent],
    anchor_label: &str,
    cfg: &EvalConfig,
    threads: usize,
    progress: Option<&ProgressContext<'_>>,
) -> Result<Vec<GameOutcome>, EvalError> {
    let seed_count = cfg.seeds.len();
    let threads = threads.max(1).min(seed_count.max(1));
    // 每片首个失败种子的下标；线程只写自己的槽位，合并后用来按种子序选错误。
    let error_indices: Vec<AtomicUsize> =
        (0..threads).map(|_| AtomicUsize::new(usize::MAX)).collect();
    let shard_results: Vec<Result<Vec<GameOutcome>, EvalError>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|shard| {
                let error_index = &error_indices[shard];
                scope.spawn(move || {
                    let mut env = FullEnv::new(catalog, League::new(0, 0));
                    env.set_ablation(cfg.ablate_features);
                    let mut games = Vec::new();
                    let mut seed_index = shard;
                    while seed_index < seed_count {
                        let seed = cfg.seeds[seed_index];
                        match eval_game(
                            &mut env,
                            weights,
                            learner_model,
                            encoder,
                            seed,
                            seed_index,
                            opponent,
                            league_opponents,
                            anchor_label,
                            cfg,
                        ) {
                            Ok(outcome) => {
                                games.push(outcome);
                                if let Some(progress) = progress {
                                    progress.report();
                                }
                            }
                            Err(error) => {
                                error_index.store(seed_index, Ordering::Relaxed);
                                return Err(error);
                            }
                        }
                        seed_index += threads;
                    }
                    Ok(games)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| match handle.join() {
                Ok(result) => result,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });

    let mut slots: Vec<Option<GameOutcome>> = (0..seed_count).map(|_| None).collect();
    let mut first_error: Option<(usize, EvalError)> = None;
    for (shard, result) in shard_results.into_iter().enumerate() {
        match result {
            Ok(games) => {
                for (offset, outcome) in games.into_iter().enumerate() {
                    slots[shard + offset * threads] = Some(outcome);
                }
            }
            Err(error) => {
                let index = error_indices[shard].load(Ordering::Relaxed);
                let earlier = match &first_error {
                    None => true,
                    Some((first, _)) => index < *first,
                };
                if earlier {
                    first_error = Some((index, error));
                }
            }
        }
    }
    if let Some((_, error)) = first_error {
        return Err(error);
    }
    Ok(slots
        .into_iter()
        .map(|outcome| outcome.expect("分片覆盖全部种子"))
        .collect())
}

/// 跑一局：按座位策略解析出学习座位与各对手；未配置座位沿用本轮 `opponent`。
#[allow(
    clippy::too_many_arguments,
    reason = "对局评测需要环境、权重、锚点与种子等上下文"
)]
fn eval_game(
    env: &mut FullEnv,
    weights: &Weights,
    learner_model: &ModelConfig,
    encoder: &Encoder,
    seed: u64,
    seed_index: usize,
    opponent: &Opponent,
    league_opponents: &[Opponent],
    anchor_label: &str,
    cfg: &EvalConfig,
) -> Result<GameOutcome, EvalError> {
    let seats = resolve_eval_seats(
        seed,
        seed_index,
        cfg.learner_seats,
        cfg.learners,
        &cfg.seat_strategies,
        league_opponents.len(),
    );
    let learner_seats: Vec<Seat> = (0..PLAYER_COUNT as Seat)
        .filter(|seat| seats[usize::from(*seat)].is_learner())
        .collect();
    if learner_seats.is_empty() {
        return Err(EvalError::NoData(format!(
            "种子 {seed}（种子下标 {seed_index}）没有学习者座位：请至少配置一个 current 或 league 座位，或不要覆盖全部座位"
        )));
    }
    let primary_learner = learner_seats[0];
    let candidates = allocate_candidates(seed, &playstyles::draw(seed), &env.engine().catalog);
    env.reset(seed, &candidates)
        .map_err(|error| EvalError::NoData(error.0))?;
    let mut detail_tracker = cfg
        .detail_out
        .as_ref()
        .map(|_| GameTracker::new(env.state()));
    let mut rng = RandomPolicy::new(seed ^ 0xE7A1_0BEE ^ u64::from(primary_learner));
    // 采样解码用独立随机流：与随机对手共用会随座位策略改变抽样序列。
    let mut sample_rng = RandomPolicy::new(seed ^ 0x005A_4D50_4C45 ^ u64::from(primary_learner));

    let mut turn = env.turn();
    let mut per_turn = vec![0usize; PLAYER_COUNT];
    let mut rearrange_used = vec![0usize; PLAYER_COUNT];
    // 每个座位一份站位记录；回合开始（全员同时）按各自棋盘重置。
    let mut gates: Vec<RearrangeGate> = env
        .state()
        .players
        .iter()
        .map(|player| RearrangeGate::new(&player.board))
        .collect();
    let mut steps = 0usize;
    let mut decisions = 0usize;
    let mut rearrange_decisions = 0usize;
    let mut max_era_turn: Option<u8> = None;
    let mut empty_level_rerolls = 0usize;
    let mut value_samples: Vec<ValueSample> = Vec::new();
    while steps < cfg.max_steps_per_game {
        // 选英雄阶段：所有座位先各自选定，再统一应用开局，与房间服务
        // 「暂存选择、阶段结束统一结算」同口径；后选者看不到先选者的状态。
        if !env.started() {
            let mut heroes: BTreeMap<Seat, String> = BTreeMap::new();
            for seat in 0..PLAYER_COUNT as Seat {
                if steps >= cfg.max_steps_per_game {
                    break;
                }
                let candidates = env.action_candidates(seat);
                if candidates.is_empty() {
                    return Err(EvalError::NoData(format!("座位 {seat} 没有英雄候选")));
                }
                let obs = env.observe(seat);
                let stranger =
                    resolve_seat_opponent(seats[usize::from(seat)], opponent, league_opponents);
                let choice = match stranger {
                    None => {
                        let features: Vec<ActionFeatures> =
                            candidates.iter().map(|(_, feature)| *feature).collect();
                        let (logits, value) = forward(weights, learner_model, &obs, &features)?;
                        if cfg.record_values {
                            value_samples.push(ValueSample { turn: 0, value });
                        }
                        argmax(&logits)
                    }
                    Some(ResolvedOpponent::Weights((opp_weights, opp_model))) => {
                        let features: Vec<ActionFeatures> =
                            candidates.iter().map(|(_, feature)| *feature).collect();
                        let (logits, _) = forward(opp_weights, opp_model, &obs, &features)?;
                        argmax(&logits)
                    }
                    // 启发式/弱贪心/随机沿用候选第一张。
                    Some(_) => 0,
                };
                let Action::PickHero { hero } = candidates[choice].0.clone() else {
                    return Err(EvalError::NoData(format!(
                        "座位 {seat} 的英雄候选不是 PickHero"
                    )));
                };
                heroes.insert(seat, hero);
                steps += 1;
                per_turn[usize::from(seat)] += 1;
                if seats[usize::from(seat)].is_learner() {
                    decisions += 1;
                }
            }
            if heroes.len() < PLAYER_COUNT {
                break;
            }
            env.start_with_heroes(&heroes)
                .map_err(|error| EvalError::NoData(error.0))?;
            continue;
        }
        let Some(seat) = env.current_seat() else {
            break;
        };
        if env.turn() != turn {
            turn = env.turn();
            per_turn = vec![0usize; PLAYER_COUNT];
            rearrange_used = vec![0usize; PLAYER_COUNT];
            for (gate, player) in gates.iter_mut().zip(env.state().players.iter()) {
                gate.reset(&player.board);
            }
        }
        let index = usize::from(seat);
        let obs = env.observe(seat);
        // 站位防护与训练采样同一口径：预算上限 + 结果棋盘去重，避免贪心解码在
        // 「换过去再换回来」的无进展站位之间空转。
        let candidates = prepare_candidates(
            env.action_candidates(seat),
            &env.state().players[index].board,
            &gates[index],
            rearrange_used[index],
            MAX_REARRANGE_PER_TURN,
            true,
        );
        if candidates.is_empty() {
            break;
        }
        let features: Vec<ActionFeatures> =
            candidates.iter().map(|(_, feature)| *feature).collect();
        // 看门狗：到限回退启发式，与 `room-review` 到限后回退锚点同义。
        let over_cap = per_turn[index] >= cfg.max_decisions_per_turn;
        let choice = if over_cap {
            anchor_choice(
                &Opponent::Heuristic,
                env.state(),
                env.engine(),
                seat,
                &candidates,
            )
            .unwrap_or_else(|| end_index(&candidates))
        } else if let Some(stranger) =
            resolve_seat_opponent(seats[index], opponent, league_opponents)
        {
            match stranger {
                ResolvedOpponent::Weights((opp_weights, opp_model)) => {
                    let (logits, _) = forward(opp_weights, opp_model, &obs, &features)?;
                    argmax(&logits)
                }
                ResolvedOpponent::Heuristic => anchor_choice(
                    &Opponent::Heuristic,
                    env.state(),
                    env.engine(),
                    seat,
                    &candidates,
                )
                .unwrap_or_else(|| end_index(&candidates)),
                ResolvedOpponent::WeakGreedy => anchor_choice(
                    &Opponent::WeakGreedy,
                    env.state(),
                    env.engine(),
                    seat,
                    &candidates,
                )
                .unwrap_or_else(|| end_index(&candidates)),
                ResolvedOpponent::Random => rng.below(features.len() as u64) as usize,
            }
        } else {
            if matches!(cfg.decode.mode, bot_ai::search::SearchMode::Off) {
                let (logits, value) = forward(weights, learner_model, &obs, &features)?;
                if cfg.record_values {
                    value_samples.push(ValueSample {
                        turn: env.turn(),
                        value,
                    });
                }
                match cfg.sample_temperature {
                    Some(temperature) => sample_index(&logits, &mut sample_rng, temperature),
                    None => argmax(&logits),
                }
            } else {
                let context = bot_ai::search::SearchContext {
                    weights,
                    model: learner_model,
                    encoder,
                    engine: env.engine(),
                    history: env.history(seat),
                    // 候选已由 `prepare_candidates` 按训练口径过滤，这里不重复过滤。
                    rearrange: None,
                };
                match bot_ai::search::choose(&context, env.state(), seat, &[], &cfg.decode) {
                    Some(intent) => candidates
                        .iter()
                        .position(|(candidate, _)| candidate.to_intent().as_ref() == Some(&intent))
                        .unwrap_or_else(|| end_index(&candidates)),
                    // 选英雄等搜索不处理的阶段退回贪心，与线上回退启发式同义。
                    None => {
                        let (logits, value) = forward(weights, learner_model, &obs, &features)?;
                        if cfg.record_values {
                            value_samples.push(ValueSample {
                                turn: env.turn(),
                                value,
                            });
                        }
                        argmax(&logits)
                    }
                }
            }
        };
        let action = candidates[choice].0.clone();
        // 只在动作真实执行时记结果键；候选已按预算过滤，选中站位即未用尽预算。
        let rearrange_key = match &action {
            Action::Rearrange { from, to } => Some(resulting_key(
                &env.state().players[index].board,
                usize::from(*from),
                usize::from(*to),
            )),
            _ => None,
        };
        let is_rearrange = action.is_rearrange();
        if seats[index].is_learner() {
            decisions += 1;
            if is_rearrange {
                rearrange_decisions += 1;
            }
            if matches!(action, Action::Reroll)
                && shop_lacks_current_star(env.state(), seat, env.engine())
            {
                empty_level_rerolls += 1;
            }
        }
        let tracked_action = detail_tracker.as_ref().map(|_| action.clone());
        if let Some(tracker) = detail_tracker.as_mut() {
            tracker.begin_step(env.state());
        }
        env.step(action)
            .map_err(|error| EvalError::NoData(error.0))?;
        if is_rearrange {
            rearrange_used[index] += 1;
        }
        if let Some(key) = rearrange_key {
            gates[index].record(key);
        }
        if let (Some(tracker), Some(action)) = (detail_tracker.as_mut(), tracked_action.as_ref()) {
            tracker.record_action(seat, action, env.turn());
        }
        steps += 1;
        per_turn[index] += 1;
        if max_era_turn.is_none()
            && learner_seats
                .iter()
                .any(|seat| env.state().players[usize::from(*seat)].era == Era::Future)
        {
            max_era_turn = Some(env.turn());
        }
    }

    // 截断局没有名次：跳过该局并计数，不让一局异常把整批评测打掉。
    let learner_placements: Vec<u8> = learner_seats
        .iter()
        .filter_map(|seat| env.placement(*seat))
        .collect();
    if learner_placements.len() < learner_seats.len() {
        let detail = build_tracked_detail(
            env,
            &mut detail_tracker,
            seed,
            &seats,
            primary_learner,
            anchor_label,
            cfg,
            true,
        );
        return Ok(GameOutcome {
            placement: None,
            primary_placement: None,
            learner_placements: Vec::new(),
            anchor_mean: None,
            decisions,
            rearrange_decisions,
            dominant_playstyle: None,
            max_era_turn,
            final_era: env.state().players[usize::from(primary_learner)].era as u8,
            empty_shop_slots_end: None,
            empty_level_rerolls,
            value_samples,
            detail,
        });
    }
    let placement = learner_placements.iter().sum::<u8>() as f32 / learner_placements.len() as f32;
    let primary_placement = env.placement(primary_learner);
    let anchor_placements: Vec<f32> = (0..PLAYER_COUNT as Seat)
        .filter(|seat| !seats[usize::from(*seat)].is_learner())
        .filter_map(|seat| env.placement(seat))
        .map(f32::from)
        .collect();
    let anchor_mean = if anchor_placements.is_empty() {
        None
    } else {
        Some(anchor_placements.iter().sum::<f32>() / anchor_placements.len() as f32)
    };
    let final_era = learner_seats
        .iter()
        .map(|seat| env.state().players[usize::from(*seat)].era as u8)
        .max()
        .unwrap_or(0);
    let player = &env.state().players[usize::from(primary_learner)];
    // 规格 §5.5.2：结束空槽只统计存活座位。被淘汰者的商店已由
    // `return_shop_to_pool` 清空，记 `None`，不进分子分母。
    let empty_shop_slots_end = if player.eliminated {
        None
    } else {
        Some(player.shop.iter().filter(|slot| slot.is_none()).count())
    };
    let board_cards: Vec<&str> = player
        .board
        .iter()
        .map(|minion| minion.card_id.as_str())
        .collect();
    let dominant =
        dominant_playstyle(board_cards, encoder.facts()).map(|index| Playstyle::ALL[index].id());
    let detail = build_tracked_detail(
        env,
        &mut detail_tracker,
        seed,
        &seats,
        primary_learner,
        anchor_label,
        cfg,
        false,
    );
    Ok(GameOutcome {
        placement: Some(placement),
        primary_placement,
        learner_placements,
        anchor_mean,
        decisions,
        rearrange_decisions,
        dominant_playstyle: dominant,
        max_era_turn,
        final_era,
        empty_shop_slots_end,
        empty_level_rerolls,
        value_samples,
        detail,
    })
}

/// 把对局累计器收尾并组装逐局明细；未开启明细时返回 `None`。
#[allow(
    clippy::too_many_arguments,
    reason = "明细组装需要对局上下文、座位策略与截断标记"
)]
fn build_tracked_detail(
    env: &FullEnv,
    tracker: &mut Option<GameTracker>,
    seed: u64,
    seats: &[EvalSeat; PLAYER_COUNT],
    primary_learner: Seat,
    anchor_label: &str,
    cfg: &EvalConfig,
    truncated: bool,
) -> Option<GameDetail> {
    let tracker = tracker.as_mut()?;
    tracker.finish(env.state());
    let placements: [Option<u8>; PLAYER_COUNT] =
        std::array::from_fn(|seat| env.placement(seat as Seat));
    let roles: [SeatRole; PLAYER_COUNT] = std::array::from_fn(|seat| seats[seat].role());
    Some(build_detail(
        &env.engine().catalog,
        env.state(),
        tracker.economy(),
        &roles,
        &placements,
        "eval",
        &cfg.detail_run_id,
        cfg.detail_checkpoint.as_deref(),
        Some(anchor_label),
        seed,
        Some(primary_learner),
        None,
        None,
        None,
        truncated,
    ))
}

/// 商店里是否没有任何「当前时代星级」的卡。
///
/// 星级即卡面 `level`，当前时代为 `player.era as u8`（`Prehistoric = 1`）。
/// 商店槽位被买走时是 `None`，这里只看仍在售的卡。
fn shop_lacks_current_star(state: &GameState, seat: Seat, engine: &Engine) -> bool {
    let Some(player) = state.players.get(usize::from(seat)) else {
        return false;
    };
    let star = player.era as u8;
    !player.shop.iter().flatten().any(|slot| {
        engine
            .catalog
            .cards
            .get(&slot.card_id)
            .is_some_and(|card| card.level == star)
    })
}

/// 按 `softmax(logits / temperature)` 采样一个候选下标。
///
/// 随机流由调用方按局种子派生，保证同种子同配置逐局可复现；温度非正、非有限或
/// 分布退化（全掩码/含 NaN）时回落 argmax。
fn sample_index(logits: &[f32], rng: &mut RandomPolicy, temperature: f32) -> usize {
    if logits.is_empty() {
        return 0;
    }
    if !temperature.is_finite() || temperature <= 0.0 {
        return argmax(logits);
    }
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if !max.is_finite() {
        return argmax(logits);
    }
    let mut weights = Vec::with_capacity(logits.len());
    let mut total = 0.0f64;
    for logit in logits {
        let scaled = f64::from(*logit - max) / f64::from(temperature);
        let weight = scaled.exp();
        total += weight;
        weights.push(weight);
    }
    if !total.is_finite() || total <= 0.0 {
        return argmax(logits);
    }
    // `RandomPolicy::below` 的有效位宽是 32 位，按 32 位均匀数映射到 [0, 1)。
    let uniform = (rng.below(1u64 << 32) as f64) / f64::from(1u32 << 31) / 2.0;
    let target = uniform * total;
    let mut cumulative = 0.0;
    for (index, weight) in weights.iter().enumerate() {
        cumulative += *weight;
        if target < cumulative {
            return index;
        }
    }
    weights.len() - 1
}

fn argmax(logits: &[f32]) -> usize {
    let mut best = 0usize;
    for (index, value) in logits.iter().enumerate() {
        if *value > logits[best] {
            best = index;
        }
    }
    best
}

/// 半宽 95% 置信区间：`1.96 · sd / √n`（样本标准差）。
fn half_ci95(samples: &[f32]) -> f32 {
    let n = samples.len();
    if n < 2 {
        return 0.0;
    }
    let mean = samples.iter().sum::<f32>() / n as f32;
    let variance = samples
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f32>()
        / (n - 1) as f32;
    1.96 * variance.sqrt() / (n as f32).sqrt()
}

fn mean_or_zero(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        0.0
    } else {
        samples.iter().sum::<f32>() / samples.len() as f32
    }
}

/// 把主轮次累计与逐锚点报告组装成 `EvalReport`。
///
/// `primary` 是顶层名次统计所用的轮次；`games`/`truncated` 是全部轮次的合计，
/// 顶层名次类字段的分母是 `primary.placements.len()`（即 `primary_games`）。
fn report(
    primary: &PassStats,
    primary_anchor: Anchor,
    anchors: Vec<AnchorReport>,
    games: usize,
    truncated: usize,
) -> EvalReport {
    let placements = &primary.placements;
    let n = placements.len();
    let mean = placements.iter().sum::<f32>() / n as f32;
    // 名次优势按局配对：同一局里学习者与锚点共享商店、对局强度等共同方差，
    // 配对差的方差远小于两组独立均值之差。
    let diffs: Vec<f32> = primary
        .anchor_means
        .iter()
        .zip(placements)
        .map(|(anchor, own)| anchor - own)
        .collect();
    let win_rate = if primary.seat_placements.is_empty() {
        0.0
    } else {
        primary
            .seat_placements
            .iter()
            .filter(|place| **place == 1)
            .count() as f32
            / primary.seat_placements.len() as f32
    };
    let top4_rate = if primary.seat_placements.is_empty() {
        0.0
    } else {
        primary
            .seat_placements
            .iter()
            .filter(|place| **place <= 4)
            .count() as f32
            / primary.seat_placements.len() as f32
    };
    let mut placement_distribution = BTreeMap::new();
    for place in &primary.seat_placements {
        if (1..=8).contains(place) {
            *placement_distribution.entry(place.to_string()).or_insert(0) += 1;
        }
    }
    let era_arrivals: BTreeMap<String, usize> = primary
        .era_counts
        .iter()
        .enumerate()
        .filter(|(_, count)| **count > 0)
        .map(|(index, count)| (era_label(index as u8 + 1).to_string(), *count))
        .collect();
    EvalReport {
        games,
        mean_placement: mean,
        win_rate,
        top4_rate,
        ci95: half_ci95(placements),
        anchor_mean: mean_or_zero(&primary.anchor_means),
        advantage: mean_or_zero(&diffs),
        advantage_ci95: half_ci95(&diffs),
        anchor_wins: primary.wins,
        anchor_losses: primary.losses,
        truncated,
        primary_anchor: primary_anchor.label(),
        primary_games: n,
        placements: primary.placement_slots.clone(),
        placement_distribution,
        decisions: primary.decisions,
        rearrange_decisions: primary.rearrange_decisions,
        anchors,
        playstyle_top4: primary.playstyle_top4_rates(),
        max_era_mean_turn: mean_or_zero(&primary.max_era_turns),
        era_arrivals,
        max_era_games: primary.max_era_turns.len(),
        empty_shop_slots_end: mean_usize_or_zero(&primary.empty_shop_slots),
        empty_shop_games: primary.empty_shop_slots.len(),
        empty_level_rerolls: primary.empty_level_rerolls_sum as f32 / n as f32,
    }
}

/// 时代序号到报告标签；与 `Era` 的 serde 命名一致。
fn era_label(era: u8) -> &'static str {
    match era {
        1 => "prehistoric",
        2 => "primitive",
        3 => "classical",
        4 => "feudal",
        5 => "industrial",
        6 => "modern",
        7 => "future",
        _ => "unknown",
    }
}

/// `usize` 样本均值；空样本返回 0。
fn mean_usize_or_zero(samples: &[usize]) -> f32 {
    if samples.is_empty() {
        0.0
    } else {
        samples.iter().sum::<usize>() as f32 / samples.len() as f32
    }
}

#[cfg(all(test, feature = "train"))]
mod tests {
    use ai_core::CardIndex;
    use ai_model::ModelConfig;

    use crate::weights_init::seeded_weights;

    use super::*;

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

    /// 真实走评测循环的夹具：4 个种子、座位轮换、每个锚点各跑一轮。
    fn eval_fixture_with_anchors(anchors: &[Anchor]) -> EvalReport {
        let catalog = tiny_catalog();
        let learner = weights_for(&catalog, 11);
        let league = League::new(0, 0);
        let cfg = EvalConfig {
            seeds: (0..4).collect(),
            learner_seats: 8,
            anchors: anchors.to_vec(),
            max_decisions_per_turn: 16,
            max_steps_per_game: 200_000,
            ..EvalConfig::default()
        };
        eval_full(&catalog, &learner, &league, &cfg).expect("多锚点评测")
    }

    /// 用显式线程数跑同一夹具；除线程数外参数与 [`eval_fixture_with_anchors`] 一致。
    fn eval_fixture_with_threads(anchors: &[Anchor], threads: usize) -> EvalReport {
        let catalog = tiny_catalog();
        let learner = weights_for(&catalog, 11);
        let league = League::new(0, 0);
        let cfg = EvalConfig {
            seeds: (0..8).collect(),
            learner_seats: 8,
            anchors: anchors.to_vec(),
            max_decisions_per_turn: 16,
            max_steps_per_game: 200_000,
            ..EvalConfig::default()
        };
        eval_full_sharded(&catalog, &learner, &league, &cfg, threads).expect("分片评测")
    }

    /// 按座位策略解析：默认沿用轮换学习者，配置覆盖轮换学习者并可多座位同局学习。
    #[test]
    fn seat_strategy_resolution_covers_learner_and_multi_learner() {
        let default = resolve_eval_seats(123, 0, 8, 1, &SeatStrategyConfig::default(), 0);
        assert_eq!(default[0], EvalSeat::Learner);
        assert!(
            default[1..]
                .iter()
                .all(|seat| *seat == EvalSeat::PassOpponent)
        );

        let mut config = SeatStrategyConfig::default();
        config.apply_assignment("0=heuristic").expect("座位 0");
        config.apply_assignment("2=current").expect("座位 2");
        config
            .apply_assignment("5=current,current")
            .expect("座位 5");
        // 第 0 局默认学习者是座位 0，配置覆盖为启发式；座位 2/5 固定学习。
        let resolved = resolve_eval_seats(123, 0, 8, 1, &config, 0);
        assert_eq!(resolved[0], EvalSeat::Heuristic);
        assert_eq!(resolved[2], EvalSeat::Learner);
        assert_eq!(resolved[5], EvalSeat::Learner);
        assert_eq!(
            resolved.iter().filter(|seat| seat.is_learner()).count(),
            2,
            "多座位 current 同局都算学习者"
        );

        // 多候选与联盟抽样按（种子、种子下标、座位）确定性抽取。
        let mut pool = SeatStrategyConfig::default();
        pool.apply_assignment("3=heuristic,current")
            .expect("座位 3");
        pool.apply_assignment("4=league").expect("座位 4");
        let first = resolve_eval_seats(7, 5, 8, 1, &pool, 0);
        let second = resolve_eval_seats(7, 5, 8, 1, &pool, 0);
        assert_eq!(first, second);
        assert_eq!(
            first[4],
            EvalSeat::Learner,
            "无锚点时 league 回落到当前权重"
        );
    }

    /// 默认安排：每局 3 个学习者座位按种子下标轮换，其余 5 个是本轮锚点。
    #[test]
    fn default_eval_seats_rotate_three_learners() {
        let mut per_seat = [0usize; PLAYER_COUNT];
        for seed_index in 0..PLAYER_COUNT {
            let seats = resolve_eval_seats(
                123,
                seed_index,
                SEAT_COUNT,
                DEFAULT_LEARNERS,
                &SeatStrategyConfig::default(),
                0,
            );
            let mut learners: Vec<Seat> = (0..PLAYER_COUNT as Seat)
                .filter(|seat| seats[usize::from(*seat)].is_learner())
                .collect();
            learners.sort_unstable();
            let mut expected: Vec<Seat> = (0..DEFAULT_LEARNERS)
                .map(|offset| ((seed_index + offset) % SEAT_COUNT) as Seat)
                .collect();
            expected.sort_unstable();
            assert_eq!(learners, expected, "种子下标 {seed_index} 的学习者座位");
            for seat in 0..PLAYER_COUNT as Seat {
                if !learners.contains(&seat) {
                    assert_eq!(seats[usize::from(seat)], EvalSeat::PassOpponent);
                } else {
                    per_seat[usize::from(seat)] += 1;
                }
            }
        }
        assert!(
            per_seat.iter().all(|count| *count == DEFAULT_LEARNERS),
            "8 局里每个座位各当 {DEFAULT_LEARNERS} 次学习者：{per_seat:?}"
        );

        // 有按座位配置时，未配置座位保持既有语义：只有 1 个轮换学习者。
        // 轮换学习者座位被配置成非 current 时没有学习者，沿用既有行为由上层报错。
        let mut config = SeatStrategyConfig::default();
        config.apply_assignment("0=heuristic").expect("座位 0");
        for seed_index in 1..PLAYER_COUNT {
            let seats = resolve_eval_seats(123, seed_index, SEAT_COUNT, 3, &config, 0);
            assert_eq!(seats[0], EvalSeat::Heuristic);
            let learners: Vec<Seat> = (0..PLAYER_COUNT as Seat)
                .filter(|seat| seats[usize::from(*seat)].is_learner())
                .collect();
            assert_eq!(learners, vec![seed_index as Seat]);
        }
        let none = resolve_eval_seats(123, 0, SEAT_COUNT, 3, &config, 0);
        assert!(
            !none.iter().any(|seat| seat.is_learner()),
            "轮换学习者被覆盖时不追加其他学习者"
        );
        // 学习者座位数不超过轮换范围。
        let clipped = resolve_eval_seats(1, 0, 2, 5, &SeatStrategyConfig::default(), 0);
        assert_eq!(clipped.iter().filter(|seat| seat.is_learner()).count(), 2);
    }

    /// 默认评测：3 个学习者座位 × 4 局，名次分布按学习者座位计数。
    #[test]
    fn default_eval_reports_three_learners_per_game() {
        let report = eval_fixture_with_anchors(&[Anchor::Heuristic]);
        assert_eq!(report.primary_games, 4);
        assert_eq!(
            report.placement_distribution.values().sum::<usize>(),
            DEFAULT_LEARNERS * 4,
            "名次分布按学习者座位计数"
        );
        assert!(report.advantage.is_finite() && report.anchor_mean.is_finite());
    }

    /// 偏执站位的贪心策略不能把评测拖进无进展循环：候选须与训练同样受回合
    /// 站位预算与结果棋盘去重约束，不能每回合一路挪到看门狗。
    #[test]
    fn greedy_rearrange_policy_stays_within_turn_budget() {
        let mut catalog = tiny_catalog();
        catalog.config.turn_limit = 6;
        let mut learner = weights_for(&catalog, 7);
        let bias = learner.tensors.get_mut("kind.bias").expect("kind.bias");
        let kind = |index: u8| usize::from(index);
        // 有站位可挪就挪；没有站位时打牌、买牌，最后才结束回合，保证棋盘上有随从。
        bias[kind(Action::Rearrange { from: 0, to: 0 }.kind_index())] = 1_000.0;
        bias[kind(
            Action::PlayCard {
                hand: 0,
                position: None,
                target: None,
            }
            .kind_index(),
        )] = 900.0;
        bias[kind(Action::Buy { slot: 0 }.kind_index())] = 800.0;
        bias[kind(Action::End.kind_index())] = -1_000.0;
        let league = League::new(0, 0);
        let cfg = EvalConfig {
            seeds: (EVAL_SEED_BASE..EVAL_SEED_BASE + 2).collect(),
            learner_seats: 8,
            learners: 1,
            anchors: vec![Anchor::Heuristic],
            max_steps_per_game: 200_000,
            ..EvalConfig::default()
        };
        let report = eval_full(&catalog, &learner, &league, &cfg).expect("站位偏好评测");
        assert_eq!(report.games, 2);
        assert!(report.rearrange_decisions > 0, "夹具应选出站位动作");
        // 每局最多 6 个招募回合、每回合最多 5 次站位。
        assert!(
            report.rearrange_decisions <= ai_core::MAX_REARRANGE_PER_TURN * 6 * 2,
            "站位决策 {} 超出 6 回合 × 2 局的上限",
            report.rearrange_decisions
        );
        assert!(
            report.decisions <= 40 * 6 * 2,
            "决策数 {} 超出每回合余量",
            report.decisions
        );
    }

    /// `--learners 1` 复现历史的「1 学习者 + 7 锚点」口径：名次分布按局计数。
    #[test]
    fn single_learner_reproduces_legacy_layout() {
        let catalog = tiny_catalog();
        let learner = weights_for(&catalog, 11);
        let league = League::new(0, 0);
        let cfg = EvalConfig {
            seeds: (0..4).collect(),
            learner_seats: 8,
            learners: 1,
            anchors: vec![Anchor::Heuristic],
            max_decisions_per_turn: 16,
            max_steps_per_game: 200_000,
            ..EvalConfig::default()
        };
        let report = eval_full(&catalog, &learner, &league, &cfg).expect("单学习者评测");
        assert_eq!(report.primary_games, 4);
        assert_eq!(report.placement_distribution.values().sum::<usize>(), 4);
    }

    /// 采样解码：指数化概率、可复现、极低温度趋近 argmax、掩码（-inf）不会被抽中。
    #[test]
    fn sample_index_follows_temperature_softmax() {
        let logits = [0.0f32, 3.0f32.ln()];
        let mut rng = RandomPolicy::new(7);
        let mut counts = [0usize; 2];
        for _ in 0..4000 {
            counts[sample_index(&logits, &mut rng, 1.0)] += 1;
        }
        assert!(
            counts[1] > counts[0] * 2,
            "3 倍优势候选应明显更常被抽中：{counts:?}"
        );
        let mut first_rng = RandomPolicy::new(7);
        let first: Vec<usize> = (0..16)
            .map(|_| sample_index(&logits, &mut first_rng, 1.0))
            .collect();
        let mut second_rng = RandomPolicy::new(7);
        let second: Vec<usize> = (0..16)
            .map(|_| sample_index(&logits, &mut second_rng, 1.0))
            .collect();
        assert_eq!(first, second, "同种子随机流应复现同一采样序列");
        let mut cold = RandomPolicy::new(7);
        for _ in 0..100 {
            assert_eq!(
                sample_index(&logits, &mut cold, 1e-6),
                1,
                "极低温度应总取 argmax"
            );
        }
        let mut masked = RandomPolicy::new(9);
        for _ in 0..100 {
            assert_eq!(
                sample_index(&[f32::NEG_INFINITY, 0.0], &mut masked, 1.0),
                1,
                "全掩码候选不应被抽中"
            );
        }
    }

    /// 采样解码的整局评测在同种子、同配置下必须逐字段复现。
    #[test]
    fn sample_decode_eval_is_deterministic() {
        let catalog = tiny_catalog();
        let learner = weights_for(&catalog, 11);
        let league = League::new(0, 0);
        let cfg = EvalConfig {
            seeds: (0..3).collect(),
            learner_seats: 8,
            learners: 1,
            anchors: vec![Anchor::Heuristic],
            max_decisions_per_turn: 16,
            max_steps_per_game: 200_000,
            sample_temperature: Some(1.0),
            ..EvalConfig::default()
        };
        let first = eval_full(&catalog, &learner, &league, &cfg).expect("采样评测");
        let second = eval_full(&catalog, &learner, &league, &cfg).expect("重复采样评测");
        assert_eq!(first, second, "同种子采样评测应逐字段一致");
    }

    /// `learners` 超出 `1..=learner_seats` 时拒绝。
    #[test]
    fn learners_out_of_range_is_rejected() {
        let catalog = tiny_catalog();
        let learner = weights_for(&catalog, 11);
        let league = League::new(0, 0);
        for learners in [0usize, 9] {
            let cfg = EvalConfig {
                seeds: (0..2).collect(),
                learner_seats: 8,
                learners,
                anchors: vec![Anchor::Heuristic],
                max_decisions_per_turn: 16,
                max_steps_per_game: 200_000,
                ..EvalConfig::default()
            };
            let error =
                eval_full(&catalog, &learner, &league, &cfg).expect_err("learners 越界应报错");
            assert!(error.to_string().contains("learners"), "{error}");
        }
    }

    /// 评测全座位策略覆盖：多学习者座位取名次均值，吃鸡率/分布按学习者座位计数。
    #[test]
    fn eval_seat_strategies_run_with_multiple_learners() {
        let catalog = tiny_catalog();
        let learner = weights_for(&catalog, 11);
        let league = League::new(0, 0);
        let mut seat_strategies = SeatStrategyConfig::default();
        seat_strategies
            .apply_assignment("0=current")
            .expect("座位 0");
        seat_strategies
            .apply_assignment("1=current")
            .expect("座位 1");
        seat_strategies
            .apply_assignment("2=heuristic")
            .expect("座位 2");
        seat_strategies
            .apply_assignment("3=weak_greedy")
            .expect("座位 3");
        seat_strategies
            .apply_assignment("4=random")
            .expect("座位 4");
        let cfg = EvalConfig {
            seeds: (0..4).collect(),
            learner_seats: 8,
            anchors: vec![Anchor::Heuristic],
            seat_strategies,
            max_decisions_per_turn: 16,
            max_steps_per_game: 200_000,
            ..EvalConfig::default()
        };
        let report = eval_full(&catalog, &learner, &league, &cfg).expect("座位策略评测");
        assert_eq!(report.primary_games, 4, "4 个种子都应完成");
        assert_eq!(report.placements.len(), 4);
        assert!(
            report.placements.iter().all(Option::is_some),
            "tiny_catalog 下不应截断"
        );
        assert_eq!(
            report.placement_distribution.values().sum::<usize>(),
            8,
            "两个学习者座位 × 4 局，名次分布按座位计数"
        );
    }

    /// 锚点意图映射不进候选时，必须 blocked 重试，不能直接结束回合。
    ///
    /// 固定种子推进一局，找到启发式首选意图落在候选之外的座位回合，断言共享
    /// 选择函数重试后拿到的是可执行动作而不是 `End`。
    #[test]
    fn heuristic_anchor_never_ends_on_unmapped_intent() {
        let catalog = Catalog::from_json(
            include_str!("../../../data/current/cards.json"),
            include_str!("../../../data/current/heroes.json"),
            include_str!("../../../data/current/skills.json"),
            include_str!("../../../data/current/config.json"),
            include_str!("../../../data/current/taxonomy.json"),
        )
        .expect("卡表");
        let seed = EVAL_SEED_BASE;
        let candidates = allocate_candidates(seed, &playstyles::draw(seed), &catalog);
        let mut env = crate::env::Env::new(&catalog);
        env.reset_with_candidates(seed, &candidates).expect("重置");
        let heroes: BTreeMap<Seat, String> = env
            .candidates()
            .iter()
            .map(|(seat, list)| (*seat, list[0].clone()))
            .collect();
        env.start_with_heroes(&heroes).expect("开局");

        let mut unmapped = 0usize;
        let mut retried = 0usize;
        while let Some(seat) = env.current_seat() {
            let candidates = env.action_candidates(seat);
            if candidates.is_empty() {
                break;
            }
            if let Some(first) = bot_ai::plan(env.state(), seat, env.engine(), &[])
                && Action::from_intent(&first).is_none_or(|action| {
                    !candidates.iter().any(|(candidate, _)| *candidate == action)
                })
            {
                unmapped += 1;
                if let Some(index) = anchor_choice(
                    &Opponent::Heuristic,
                    env.state(),
                    env.engine(),
                    seat,
                    &candidates,
                ) {
                    assert!(
                        !matches!(&candidates[index].0, Action::End),
                        "不可映射时应重试到可执行动作，而不是结束回合"
                    );
                    retried += 1;
                }
            }
            let picked = anchor_choice(
                &Opponent::Heuristic,
                env.state(),
                env.engine(),
                seat,
                &candidates,
            )
            .unwrap_or_else(|| end_index(&candidates));
            if env.step(candidates[picked].0.clone()).is_err() {
                break;
            }
        }
        assert!(unmapped > 0, "该种子下应出现启发式意图不可映射的局面");
        assert!(retried > 0, "不可映射时应至少重试成功一次");
    }

    /// 权重锚点选英雄必须用自己的 `hero_head`，而不是候选第一张；
    /// 启发式/弱贪心没有英雄头，沿用候选第一张（线上 `pick_hero` 的默认值）。
    #[test]
    fn weights_anchor_picks_hero_with_hero_head() {
        let catalog = tiny_catalog();
        let index = CardIndex::build(&catalog);
        let seed = 0;
        let listed = allocate_candidates(seed, &playstyles::draw(seed), &catalog);
        let mut env = FullEnv::new(&catalog, League::new(0, 0));
        env.reset(seed, &listed).expect("重置");
        let seat = 0;
        let options = env.action_candidates(seat);
        assert!(options.len() >= 2, "至少两个英雄候选");
        let Action::PickHero { hero } = options[1].0.clone() else {
            panic!("英雄候选应为 PickHero");
        };

        let model = ModelConfig {
            obs_dim: ai_core::OBS_DIM,
            card_emb: 16,
            hidden: 64,
            layers: 2,
        };
        let mut weights = seeded_weights(
            &model,
            index.card_count(),
            index.hero_count(),
            index.skill_count(),
            11,
        );
        // 让英雄头的输出只取决于「第二张候选英雄」的嵌入：其余候选嵌入全零。
        let inner = model.card_emb + model.hidden;
        let mut hero_in = vec![0.0f32; model.hidden * inner];
        hero_in[..model.card_emb].fill(1.0);
        weights.set("hero_head.0.weight", hero_in);
        weights.set("hero_head.0.bias", vec![0.0; model.hidden]);
        weights.set("hero_head.1.weight", vec![1.0; model.hidden]);
        weights.set("hero_head.1.bias", vec![0.0]);
        let mut emb = vec![0.0f32; index.hero_count() * model.card_emb];
        let hero_index = index.hero(&hero) as usize;
        emb[hero_index * model.card_emb..(hero_index + 1) * model.card_emb].fill(1.0);
        weights.set("hero.emb", emb);

        let opponent = Opponent::weights(&weights).expect("锚点权重");
        let obs = env.observe(seat);
        let features: Vec<ActionFeatures> = options.iter().map(|(_, feature)| *feature).collect();
        let Some(ResolvedOpponent::Weights((opp_weights, opp_model))) =
            resolve_seat_opponent(EvalSeat::PassOpponent, &opponent, &[])
        else {
            panic!("权重锚点应解析为权重对手");
        };
        let (logits, _) = forward(opp_weights, opp_model, &obs, &features).expect("前向");
        assert_eq!(argmax(&logits), 1, "权重锚点应选自己英雄头打分最高的候选");
        assert!(
            matches!(
                resolve_seat_opponent(EvalSeat::Heuristic, &Opponent::Heuristic, &[]),
                Some(ResolvedOpponent::Heuristic)
            ),
            "启发式没有英雄头，沿用候选第一张"
        );
    }

    /// 共享给分片线程的只读输入必须可跨线程共享；任一类型退化为非 `Sync`
    /// 时这里会直接编译失败，而不是等到线上才发现。
    #[test]
    fn shared_eval_inputs_are_sync() {
        fn assert_sync<T: Sync>() {}
        assert_sync::<Catalog>();
        assert_sync::<Encoder>();
        assert_sync::<Weights>();
        assert_sync::<ModelConfig>();
        assert_sync::<Opponent>();
        assert_sync::<EvalConfig>();
    }

    /// 同种子、同锚点下，4 线程与 1 线程的报告必须逐字段（含浮点位）相等。
    /// 覆盖启发式与弱贪心：后者的浮点均值对累计顺序更敏感。
    #[test]
    fn sharded_eval_matches_serial_exactly() {
        for anchor in [Anchor::Heuristic, Anchor::WeakGreedy] {
            let serial = eval_fixture_with_threads(&[anchor], 1);
            let parallel = eval_fixture_with_threads(&[anchor], 4);
            assert_eq!(serial, parallel, "分片评测必须与串行逐字段一致：{anchor:?}");
        }
    }

    /// `threads = 0` 按 1 处理，结果与显式串行相同。
    #[test]
    fn sharded_zero_threads_is_serial() {
        let serial = eval_fixture_with_threads(&[Anchor::WeakGreedy], 1);
        let zero = eval_fixture_with_threads(&[Anchor::WeakGreedy], 0);
        assert_eq!(serial, zero, "threads=0 必须等同 threads=1");
    }

    /// 线程数按种子数截断，不存在空分片；结果仍与串行一致。
    #[test]
    fn sharded_excess_threads_are_truncated_matches_serial() {
        let serial = eval_fixture_with_threads(&[Anchor::Heuristic], 1);
        let wide = eval_fixture_with_threads(&[Anchor::Heuristic], 16);
        assert_eq!(serial, wide, "线程数按种子数截断后也必须与串行一致");
    }

    /// 多锚点时每个锚点轮单独分片并按种子序合并，1 线程与 4 线程仍全等。
    #[test]
    fn sharded_multi_anchor_matches_serial() {
        let anchors = [Anchor::Heuristic, Anchor::WeakGreedy];
        let serial = eval_fixture_with_threads(&anchors, 1);
        let parallel = eval_fixture_with_threads(&anchors, 4);
        assert_eq!(serial.anchors.len(), 2);
        assert_eq!(serial, parallel, "多锚点轮次不得被并行打乱");
    }

    /// 每个锚点单独累计优势与胜负；报告顺序与传入顺序一致，games 是全部轮次合计。
    #[test]
    fn per_anchor_advantages_are_reported_separately() {
        let report = eval_fixture_with_anchors(&[Anchor::Heuristic, Anchor::WeakGreedy]);
        assert_eq!(report.anchors.len(), 2);
        assert_eq!(report.anchors[0].anchor, "heuristic");
        assert_eq!(report.anchors[1].anchor, "weak_greedy");
        for anchor in &report.anchors {
            assert!(anchor.advantage.is_finite());
            assert_eq!(anchor.games, 4, "每个锚点各跑 4 个种子");
            assert_eq!(anchor.truncated, 0, "tiny_catalog 下不应被步数上限截断");
            assert!(anchor.wins + anchor.losses <= anchor.games);
        }
        assert_eq!(report.games, 8, "两个锚点各跑 4 个种子");
        assert_eq!(report.truncated, 0, "tiny_catalog 下不应被步数上限截断");
        assert_eq!(report.primary_anchor, "heuristic");
        assert_eq!(report.primary_games, 4);
        assert_eq!(report.advantage, report.anchors[0].advantage);
        assert_eq!(report.anchor_mean, report.anchors[0].mean);
        assert_eq!(report.anchor_wins, report.anchors[0].wins);
        assert_eq!(report.anchor_losses, report.anchors[0].losses);
    }

    /// 增加弱贪心轮次不能改变启发式轮次的逐字段结果（不与强启发式混算）。
    #[test]
    fn adding_weak_anchor_does_not_change_heuristic_pass() {
        let heuristic_only = eval_fixture_with_anchors(&[Anchor::Heuristic]);
        let both = eval_fixture_with_anchors(&[Anchor::Heuristic, Anchor::WeakGreedy]);
        assert_eq!(heuristic_only.anchors[0], both.anchors[0]);
        assert_eq!(heuristic_only.mean_placement, both.mean_placement);
        assert_eq!(heuristic_only.advantage, both.advantage);
        assert_eq!(heuristic_only.games, 4);
        assert_eq!(both.games, 8);
    }

    /// 顶层统计选强启发式轮次，与它在 `--anchor` 里的位置无关；主锚点与分母如实报告。
    #[test]
    fn primary_anchor_uses_heuristic_regardless_of_order() {
        let report = eval_fixture_with_anchors(&[Anchor::WeakGreedy, Anchor::Heuristic]);
        assert_eq!(report.anchors[0].anchor, "weak_greedy");
        assert_eq!(report.anchors[1].anchor, "heuristic");
        assert_eq!(report.primary_anchor, "heuristic");
        assert_eq!(report.primary_games, report.anchors[1].games);
        assert_eq!(report.advantage, report.anchors[1].advantage);
        assert_eq!(report.anchor_mean, report.anchors[1].mean);
        assert_eq!(report.anchor_wins, report.anchors[1].wins);
        assert_eq!(report.anchor_losses, report.anchors[1].losses);
        assert_eq!(
            report.games,
            report.anchors[0].games + report.anchors[1].games,
            "顶层 games 是全部锚点轮次合计"
        );
        assert!(
            report.empty_shop_games <= report.primary_games,
            "存活局分母不能超过主轮次局数"
        );
    }

    /// 开启消融后整条评测路径仍能跑完，且输入确实改变（报告不再与关闭时相同）。
    ///
    /// 观测置零本身由 `ablation.rs` 的 `Env`/`FullEnv` 用例逐字段断言；这里验证
    /// `EvalConfig::ablate_features` 真的到达评测线程里的 `FullEnv`，模型前向不报错。
    #[test]
    fn ablated_eval_runs_and_changes_reported_results() {
        let catalog = tiny_catalog();
        // 该夹具在 seed 0 下对消融敏感，能证明开关改变了喂给网络的输入。
        let learner = weights_for(&catalog, 0);
        let league = League::new(0, 0);
        let base = EvalConfig {
            seeds: (0..4).collect(),
            learner_seats: 8,
            anchors: vec![Anchor::Heuristic],
            max_decisions_per_turn: 16,
            max_steps_per_game: 200_000,
            ..EvalConfig::default()
        };
        let plain = eval_full(&catalog, &learner, &league, &base).expect("关闭消融的评测");
        let ablated = eval_full(
            &catalog,
            &learner,
            &league,
            &EvalConfig {
                ablate_features: true,
                ..base
            },
        )
        .expect("开启消融的评测");
        assert_eq!(ablated.primary_games, plain.primary_games);
        assert_ne!(
            ablated, plain,
            "消融开关必须到达评测环境并改变喂给网络的输入"
        );
    }

    /// 消融只支持贪心解码：搜索解码走 bot-ai 自己的编码路径，必须显式拒绝。
    #[test]
    fn ablated_eval_rejects_search_decodes() {
        let catalog = tiny_catalog();
        let learner = weights_for(&catalog, 11);
        let league = League::new(0, 0);
        for mode in [
            bot_ai::search::SearchMode::Rerank { top_k: 2 },
            bot_ai::search::SearchMode::Puct { simulations: 4 },
        ] {
            let cfg = EvalConfig {
                seeds: vec![EVAL_SEED_BASE],
                anchors: vec![Anchor::Heuristic],
                ablate_features: true,
                decode: bot_ai::search::SearchConfig {
                    mode,
                    end_turn_penalty: 0.0,
                },
                ..EvalConfig::default()
            };
            let error =
                eval_full(&catalog, &learner, &league, &cfg).expect_err("消融 + 搜索解码必须拒绝");
            let message = error.to_string();
            assert!(
                message.contains("消融只支持贪心解码") && message.contains("decode=off"),
                "{message}"
            );
        }

        // 同为消融开启，贪心解码仍应正常跑完。
        let cfg = EvalConfig {
            seeds: vec![EVAL_SEED_BASE],
            anchors: vec![Anchor::Heuristic],
            ablate_features: true,
            ..EvalConfig::default()
        };
        assert!(eval_full(&catalog, &learner, &league, &cfg).is_ok());
    }

    /// 新增报告字段都有合法取值范围。
    #[test]
    fn extended_report_fields_are_in_range() {
        let report = eval_fixture_with_anchors(&[Anchor::Heuristic, Anchor::WeakGreedy]);
        assert!(
            report
                .playstyle_top4
                .values()
                .all(|rate| (0.0..=1.0).contains(rate))
        );
        assert!((0.0..=2.0).contains(&report.max_era_mean_turn));
        assert!(report.empty_shop_slots_end >= 0.0);
        assert!(report.empty_shop_slots_end <= 6.0);
        assert!(report.empty_level_rerolls >= 0.0);
    }

    /// 直接构造单局结果，测 `PassStats::record` + `report` 的精确取值。
    fn outcome(
        placement: Option<u8>,
        anchor_mean: Option<f32>,
        playstyle: Option<&'static str>,
        max_era_turn: Option<u8>,
        empty_shop_slots_end: Option<usize>,
        empty_level_rerolls: usize,
    ) -> GameOutcome {
        GameOutcome {
            placement: placement.map(f32::from),
            primary_placement: placement,
            learner_placements: placement.into_iter().collect(),
            anchor_mean,
            decisions: 0,
            rearrange_decisions: 0,
            dominant_playstyle: playstyle,
            max_era_turn,
            final_era: if max_era_turn.is_some() {
                Era::Future as u8
            } else {
                Era::Prehistoric as u8
            },
            empty_shop_slots_end,
            empty_level_rerolls,
            value_samples: Vec::new(),
            detail: None,
        }
    }

    fn report_for(stats: &PassStats) -> EvalReport {
        let games = stats.placements.len() + stats.truncated;
        report(
            stats,
            Anchor::Heuristic,
            vec![stats.anchor_report(Anchor::Heuristic)],
            games,
            stats.truncated,
        )
    }

    /// 两局同玩法、一局前四一局非前四 → 前四率 0.5。
    #[test]
    fn playstyle_top4_uses_exact_fractions() {
        let mut stats = PassStats::default();
        stats.record(outcome(
            Some(1),
            Some(4.0),
            Some("mammal"),
            None,
            Some(0),
            0,
        ));
        stats.record(outcome(
            Some(5),
            Some(4.0),
            Some("mammal"),
            None,
            Some(0),
            0,
        ));
        let report = report_for(&stats);
        assert_eq!(report.playstyle_top4.get("mammal"), Some(&0.5));
    }

    /// 只对达到最高时代的局求平均：12 / 20 两局 → 16.0，未达到的局不拉低均值。
    #[test]
    fn max_era_mean_turn_averages_reached_games_only() {
        let mut stats = PassStats::default();
        stats.record(outcome(Some(3), Some(4.0), None, Some(12), Some(0), 0));
        stats.record(outcome(Some(4), Some(4.0), None, Some(20), Some(0), 0));
        stats.record(outcome(Some(6), Some(4.0), None, None, Some(0), 0));
        let report = report_for(&stats);
        assert_eq!(report.max_era_mean_turn, 16.0);
    }

    /// 终局时代分布只统计完成局；截断局不计入。
    #[test]
    fn era_arrivals_counts_completed_games_by_final_era() {
        let mut stats = PassStats::default();
        let mut modern = outcome(Some(1), Some(4.0), None, None, Some(0), 0);
        modern.final_era = Era::Modern as u8;
        stats.record(modern);
        let mut future = outcome(Some(2), Some(4.0), None, Some(15), Some(0), 0);
        future.final_era = Era::Future as u8;
        stats.record(future);
        let mut truncated = outcome(None, None, None, Some(9), None, 0);
        truncated.final_era = Era::Future as u8;
        stats.record(truncated);

        let report = report_for(&stats);
        assert_eq!(report.era_arrivals.get("modern"), Some(&1));
        assert_eq!(report.era_arrivals.get("future"), Some(&1));
        assert!(
            !report.era_arrivals.contains_key("prehistoric"),
            "没有局的终局时代不得出现在分布里"
        );
        assert_eq!(report.max_era_games, 1);
    }

    /// 逐种子名次按种子序输出，截断局保留 `null` 占位，配对不会错位。
    #[test]
    fn placements_are_reported_in_seed_order() {
        let mut stats = PassStats::default();
        for place in [Some(3u8), Some(5), Some(1)] {
            stats.record(outcome(place, Some(4.0), None, None, Some(0), 0));
        }
        let report = report_for(&stats);
        assert_eq!(report.placements, vec![Some(3.0), Some(5.0), Some(1.0)]);
    }

    /// 名次分布按完成局计数：键为名次，截断局不计入，频次之和等于主轮次完成局数。
    #[test]
    fn placement_distribution_counts_completed_games_only() {
        let mut stats = PassStats::default();
        for place in [Some(3u8), Some(3), Some(1), None] {
            stats.record(outcome(place, Some(4.0), None, None, Some(0), 0));
        }
        let report = report_for(&stats);
        let expected: std::collections::BTreeMap<String, usize> =
            [("1".to_string(), 1), ("3".to_string(), 2)]
                .into_iter()
                .collect();
        assert_eq!(report.placement_distribution, expected);
        assert_eq!(
            report.placement_distribution.values().sum::<usize>(),
            report.primary_games
        );
    }

    /// 截断局写成 `null` 而不是被跳过：后续种子仍留在自己的下标上。
    #[test]
    fn truncated_games_keep_a_null_placement_slot() {
        let mut stats = PassStats::default();
        for place in [Some(2u8), None, Some(6)] {
            stats.record(outcome(place, Some(4.0), None, None, Some(0), 0));
        }
        let report = report_for(&stats);
        assert_eq!(report.placements, vec![Some(2.0), None, Some(6.0)]);
        assert_eq!(report.truncated, 1);
        assert_eq!(report.primary_games, 2, "名次均值仍只按完成局算");
    }

    /// 同一 eval 重跑，逐种子名次一致；长度等于主轮次完成局数。
    #[test]
    fn repeat_eval_keeps_per_seed_placements() {
        let first = eval_fixture_with_threads(&[Anchor::Heuristic], 1);
        let again = eval_fixture_with_threads(&[Anchor::Heuristic], 1);
        assert_eq!(first.placements, again.placements);
        assert_eq!(first.placements.len(), first.primary_games);
    }

    /// 进度回调每完成一局调用一次，计数连续，且不改变报告。
    #[test]
    fn progress_callback_reports_every_game_without_changing_report() {
        use std::sync::Mutex;

        let catalog = tiny_catalog();
        let learner = weights_for(&catalog, 11);
        let league = League::new(0, 0);
        let cfg = EvalConfig {
            seeds: (0..8).collect(),
            learner_seats: 8,
            anchors: vec![Anchor::Heuristic],
            max_decisions_per_turn: 16,
            max_steps_per_game: 200_000,
            ..EvalConfig::default()
        };
        let seen = Mutex::new(Vec::new());
        let sink = |progress: EvalProgress<'_>| {
            seen.lock().expect("进度锁").push((
                progress.anchor.to_string(),
                progress.completed,
                progress.total,
            ));
        };
        let report =
            eval_full_with_progress(&catalog, &learner, &league, &cfg, &sink).expect("带进度评测");
        let baseline = eval_fixture_with_threads(&[Anchor::Heuristic], 1);
        assert_eq!(report, baseline, "进度回调不得改变报告");

        let mut seen = seen.into_inner().expect("进度锁");
        seen.sort_by_key(|(_, done, _)| *done);
        let done: Vec<usize> = seen.iter().map(|(_, done, _)| *done).collect();
        assert_eq!(done, (1..=8).collect::<Vec<_>>(), "每局一次且计数连续");
        assert!(
            seen.iter()
                .all(|(anchor, _, total)| anchor == "heuristic" && *total == 8),
            "{seen:?}"
        );
    }

    /// 结束空槽只算存活局：2 / 4 两局存活、一局被淘汰 → 3.0，分母 2。
    #[test]
    fn empty_shop_slots_end_uses_alive_games_only() {
        let mut stats = PassStats::default();
        stats.record(outcome(Some(1), Some(4.0), None, None, Some(2), 0));
        stats.record(outcome(Some(2), Some(4.0), None, None, Some(4), 0));
        stats.record(outcome(Some(8), Some(4.0), None, None, None, 0));
        let report = report_for(&stats);
        assert_eq!(report.empty_shop_slots_end, 3.0);
        assert_eq!(report.empty_shop_games, 2);
    }

    /// 全部被淘汰（没有存活局）时字段为 0、分母为 0。
    #[test]
    fn empty_shop_slots_end_is_zero_when_no_game_survives() {
        let mut stats = PassStats::default();
        stats.record(outcome(Some(8), Some(4.0), None, None, None, 0));
        stats.record(outcome(Some(7), Some(4.0), None, None, None, 0));
        let report = report_for(&stats);
        assert_eq!(report.empty_shop_slots_end, 0.0);
        assert_eq!(report.empty_shop_games, 0);
    }

    /// 空星级重抽按完成局求均值：1 / 3 两局 → 2.0。
    #[test]
    fn empty_level_rerolls_averages_per_game() {
        let mut stats = PassStats::default();
        stats.record(outcome(Some(1), Some(4.0), None, None, Some(0), 1));
        stats.record(outcome(Some(2), Some(4.0), None, None, Some(0), 3));
        let report = report_for(&stats);
        assert_eq!(report.empty_level_rerolls, 2.0);
    }

    /// 锚点报告带本轮局数与截断数；整轮截断时 games=0、均值保持 0 可消歧。
    #[test]
    fn anchor_report_carries_games_and_truncation() {
        let mut stats = PassStats::default();
        stats.record(outcome(Some(3), Some(4.0), None, None, Some(0), 0));
        stats.record(outcome(Some(4), Some(4.0), None, None, Some(0), 0));
        stats.record(outcome(None, None, None, None, None, 0));
        let anchor = stats.anchor_report(Anchor::Heuristic);
        assert_eq!(anchor.games, 2);
        assert_eq!(anchor.truncated, 1);
        assert_eq!(report_for(&stats).primary_games, 2);

        let empty = PassStats::default().anchor_report(Anchor::WeakGreedy);
        assert_eq!(empty.games, 0);
        assert_eq!(empty.truncated, 0);
        assert_eq!(empty.mean, 0.0);
        assert_eq!(empty.advantage, 0.0);
    }
}
