//! 固定种子评测：每局 1 个学习者座位 + 7 个锚点座位，贪心策略，座位轮换。
//!
//! 同一份权重、同一组种子必须逐字段复现；所有随机都从种子派生，不读时钟。
//! 默认锚点是启发式机器人，报告学习者相对锚点的名次优势（配对差的 95% 置信区间）。
//!
//! 多个锚点按「一个锚点一轮」评测：每轮内 7 个对手座位使用同一个锚点，种子集与
//! 学习者座位轮换完全一致。这样每个锚点的优势都只与自己的对手配对，不与别的锚点
//! 混算；顶层 `anchor_mean`/`advantage` 取强启发式那一段（验收门槛口径不变）。

use std::collections::BTreeMap;

use ai_core::{Action, ActionFeatures, CardIndex, Encoder, dominant_playstyle};
use ai_model::{ModelConfig, Weights, forward};
use rule_engine::candidates::{SEAT_COUNT, allocate_candidates};
use rule_engine::data::{Catalog, Era, Playstyle};
use rule_engine::engine::Engine;
use rule_engine::playstyles;
use rule_engine::state::{GameState, Seat};
use serde::Serialize;

use crate::env::PLAYER_COUNT;
use crate::env_full::FullEnv;
use crate::eval::DECISIONS_PER_TURN;
use crate::league::{League, PolicyId};
use crate::random_policy::RandomPolicy;

/// 单局最多推进的决策数；超过视为异常并报错，避免评测挂死。
const GUARD: usize = 200_000;

/// 评测种子起点：与训练种子池（`C2Config::seeds`，默认 `0..100_000`）不相交，
/// 避免「在训练过的种子上评测」。
pub const EVAL_SEED_BASE: u64 = 1_000_000;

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
    /// 对手锚点；为空时等价于只有启发式锚点。每个锚点单独跑一轮全部种子。
    pub anchors: Vec<Anchor>,
    /// 每座位每回合的决策上限；超过后强制结束回合（贪心策略会原地打转）。
    pub max_decisions_per_turn: usize,
    /// 单局最多推进的决策数；超过视为截断，该局跳过并计入 `truncated`。
    pub max_steps_per_game: usize,
    /// 学习者的解码配置；默认 `Off`，即沿用贪心 argmax。
    pub decode: bot_ai::search::SearchConfig,
}

impl Default for EvalConfig {
    fn default() -> Self {
        Self {
            seeds: (EVAL_SEED_BASE..EVAL_SEED_BASE + 2000).collect(),
            learner_seats: SEAT_COUNT,
            anchors: Vec::new(),
            max_decisions_per_turn: DECISIONS_PER_TURN,
            max_steps_per_game: GUARD,
            decode: bot_ai::search::SearchConfig {
                mode: bot_ai::search::SearchMode::Off,
                end_turn_penalty: 0.0,
            },
        }
    }
}

/// 单个锚点的评测报告。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AnchorReport {
    /// 锚点标识：`heuristic`、`weak_greedy` 或联盟下标（`anchor-0` 等）。
    pub anchor: String,
    /// 该锚点座位在各局的平均名次。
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
    /// 全部锚点轮次完成后、未被截断的对局总数。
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
    /// 学习者的决策总数（强启发式锚点轮次）。
    pub decisions: usize,
    /// 学习者选择站位的决策数；用来观察站位候选的数量偏置。
    pub rearrange_decisions: usize,
    /// 逐锚点报告，顺序与 `EvalConfig::anchors`（即命令行传入）一致。
    pub anchors: Vec<AnchorReport>,
    /// 按学习者最终棋盘的主导玩法聚合的前四率；键为玩法 id。
    ///
    /// 取强启发式锚点轮次（没有该轮时取第一条有效轮次）。主导玩法由
    /// `ai_core::dominant_playstyle` 计算（并列取 `Playstyle::ALL` 序第一个命中的）；
    /// 棋盘没有带玩法归属的随从时不进入任何桶。
    pub playstyle_top4: BTreeMap<String, f32>,
    /// 学习者达到最高时代（`Era::Future`）的局，首次达到时的平均回合（强启发式轮次）；
    /// 没有局达到时按 0 处理。
    pub max_era_mean_turn: f32,
    /// 结束时学习者商店空槽数均值（强启发式轮次）。
    pub empty_shop_slots_end: f32,
    /// 商店没有当前时代星级卡时，学习者仍重抽的次数均值（强启发式轮次）。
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

/// 启发式锚点把 `bot_ai::plan` 的意图映射成候选下标。
///
/// 计划不可用、或意图不在候选里时退回 `End`（没有就退回第一条候选）：评测
/// 不因某个座位的一次决策失败而中断。
fn heuristic_choice(
    state: &GameState,
    engine: &Engine,
    seat: Seat,
    candidates: &[(Action, ActionFeatures)],
) -> usize {
    if let Some(intent) = bot_ai::plan(state, seat, engine, &[])
        && let Some(action) = Action::from_intent(&intent)
        && let Some(index) = candidates
            .iter()
            .position(|(candidate, _)| *candidate == action)
    {
        return index;
    }
    end_index(candidates)
}

/// 弱贪心锚点把选出的意图映射成候选下标；没有可执行意图时退回 `End`。
fn weak_greedy_choice(
    state: &GameState,
    engine: &Engine,
    seat: Seat,
    candidates: &[(Action, ActionFeatures)],
) -> usize {
    crate::weak_greedy::choose(state, seat, engine)
        .and_then(|intent| {
            candidates
                .iter()
                .position(|(candidate, _)| candidate.to_intent().as_ref() == Some(&intent))
        })
        .unwrap_or_else(|| end_index(candidates))
}

/// 候选中「结束回合」的下标；找不到时退回 0。
fn end_index(candidates: &[(Action, ActionFeatures)]) -> usize {
    candidates
        .iter()
        .position(|(candidate, _)| matches!(candidate, Action::End))
        .unwrap_or(0)
}

/// 单局评测结果；`placement` 为 `None` 表示被步数上限截断。
struct GameOutcome {
    placement: Option<u8>,
    /// 同桌 7 个锚点座位的平均名次。
    anchor_mean: Option<f32>,
    decisions: usize,
    rearrange_decisions: usize,
    /// 学习者最终棋盘的主导玩法 id。
    dominant_playstyle: Option<&'static str>,
    /// 学习者首次达到 `Era::Future` 的回合。
    max_era_turn: Option<u8>,
    /// 结束时学习者商店的空槽数。
    empty_shop_slots_end: usize,
    /// 学习者「商店没有当前时代星级卡却仍重抽」的次数。
    empty_level_rerolls: usize,
}

/// 一个锚点轮次的累计。
#[derive(Default)]
struct PassStats {
    placements: Vec<f32>,
    anchor_means: Vec<f32>,
    wins: usize,
    losses: usize,
    truncated: usize,
    decisions: usize,
    rearrange_decisions: usize,
    /// 玩法 id → (前四局数, 总局数)。
    playstyle_top4: BTreeMap<&'static str, (usize, usize)>,
    max_era_turns: Vec<f32>,
    empty_shop_slots_sum: usize,
    empty_level_rerolls_sum: usize,
}

impl PassStats {
    fn record(&mut self, outcome: GameOutcome) {
        self.decisions += outcome.decisions;
        self.rearrange_decisions += outcome.rearrange_decisions;
        let Some(placement) = outcome.placement else {
            self.truncated += 1;
            return;
        };
        let own = f32::from(placement);
        self.placements.push(own);
        if let Some(anchor_mean) = outcome.anchor_mean {
            self.anchor_means.push(anchor_mean);
            if own < anchor_mean {
                self.wins += 1;
            } else if own > anchor_mean {
                self.losses += 1;
            }
        }
        if let Some(playstyle) = outcome.dominant_playstyle {
            let bucket = self.playstyle_top4.entry(playstyle).or_insert((0, 0));
            bucket.1 += 1;
            if placement <= 4 {
                bucket.0 += 1;
            }
        }
        if let Some(turn) = outcome.max_era_turn {
            self.max_era_turns.push(f32::from(turn));
        }
        self.empty_shop_slots_sum += outcome.empty_shop_slots_end;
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

/// 用固定种子集评测一份权重。
pub fn eval_full(
    catalog: &Catalog,
    weights: &Weights,
    league: &League,
    cfg: &EvalConfig,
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

    let mut env = FullEnv::new(catalog, League::new(0, 0));
    let mut passes: Vec<PassStats> = Vec::with_capacity(opponents.len());
    for opponent in &opponents {
        let mut stats = PassStats::default();
        for (seed_index, seed) in cfg.seeds.iter().copied().enumerate() {
            let learner = (seed_index % cfg.learner_seats) as Seat;
            let outcome = eval_game(
                &mut env,
                weights,
                &learner_model,
                &encoder,
                seed,
                learner,
                opponent,
                cfg,
            )?;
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
    // 第一条有有效对局的轮次，避免除零。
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
        anchor_reports,
        total_games,
        truncated,
    ))
}

/// 跑一局：同一轮次内 7 个对手座位都使用 `opponent`。
#[allow(clippy::too_many_arguments)]
fn eval_game(
    env: &mut FullEnv,
    weights: &Weights,
    learner_model: &ModelConfig,
    encoder: &Encoder,
    seed: u64,
    learner: Seat,
    opponent: &Opponent,
    cfg: &EvalConfig,
) -> Result<GameOutcome, EvalError> {
    let candidates = allocate_candidates(seed, &playstyles::draw(seed), &env.engine().catalog);
    env.reset(seed, &candidates)
        .map_err(|error| EvalError::NoData(error.0))?;
    let mut rng = RandomPolicy::new(seed ^ 0xE7A1_0BEE ^ u64::from(learner));

    let mut turn = env.turn();
    let mut per_turn = vec![0usize; PLAYER_COUNT];
    let mut steps = 0usize;
    let mut decisions = 0usize;
    let mut rearrange_decisions = 0usize;
    let mut max_era_turn: Option<u8> = None;
    let mut empty_level_rerolls = 0usize;
    while steps < cfg.max_steps_per_game {
        let Some(seat) = env.current_seat() else {
            break;
        };
        if env.turn() != turn {
            turn = env.turn();
            per_turn = vec![0usize; PLAYER_COUNT];
        }
        let index = usize::from(seat);
        let obs = env.observe(seat);
        let candidates = env.action_candidates(seat);
        if candidates.is_empty() {
            break;
        }
        let features: Vec<ActionFeatures> =
            candidates.iter().map(|(_, feature)| *feature).collect();
        let forced = if per_turn[index] >= cfg.max_decisions_per_turn {
            candidates
                .iter()
                .position(|(candidate, _)| matches!(candidate, Action::End))
        } else {
            None
        };
        let choice = match forced {
            Some(choice) => choice,
            None if seat == learner => {
                if matches!(cfg.decode.mode, bot_ai::search::SearchMode::Off) {
                    let (logits, _) = forward(weights, learner_model, &obs, &features)?;
                    argmax(&logits)
                } else {
                    let context = bot_ai::search::SearchContext {
                        weights,
                        model: learner_model,
                        encoder,
                        engine: env.engine(),
                        history: env.history(seat),
                    };
                    match bot_ai::search::choose(&context, env.state(), seat, &[], &cfg.decode) {
                        Some(intent) => candidates
                            .iter()
                            .position(|(candidate, _)| {
                                candidate.to_intent().as_ref() == Some(&intent)
                            })
                            .unwrap_or_else(|| end_index(&candidates)),
                        // 选英雄等搜索不处理的阶段退回贪心，与线上回退启发式同义。
                        None => {
                            let (logits, _) = forward(weights, learner_model, &obs, &features)?;
                            argmax(&logits)
                        }
                    }
                }
            }
            None => match opponent {
                Opponent::Weights(boxed) => {
                    let (opp_weights, opp_model) = &**boxed;
                    let (logits, _) = forward(opp_weights, opp_model, &obs, &features)?;
                    argmax(&logits)
                }
                Opponent::Heuristic => {
                    heuristic_choice(env.state(), env.engine(), seat, &candidates)
                }
                Opponent::WeakGreedy => {
                    weak_greedy_choice(env.state(), env.engine(), seat, &candidates)
                }
                Opponent::Random => rng.below(features.len() as u64) as usize,
            },
        };
        let action = candidates[choice].0.clone();
        if seat == learner {
            decisions += 1;
            if action.is_rearrange() {
                rearrange_decisions += 1;
            }
            if matches!(action, Action::Reroll)
                && shop_lacks_current_star(env.state(), learner, env.engine())
            {
                empty_level_rerolls += 1;
            }
        }
        env.step(action)
            .map_err(|error| EvalError::NoData(error.0))?;
        steps += 1;
        per_turn[index] += 1;
        if max_era_turn.is_none() && env.state().players[usize::from(learner)].era == Era::Future {
            max_era_turn = Some(env.turn());
        }
    }

    // 截断局没有名次：跳过该局并计数，不让一局异常把整批评测打掉。
    let Some(placement) = env.placement(learner) else {
        return Ok(GameOutcome {
            placement: None,
            anchor_mean: None,
            decisions,
            rearrange_decisions,
            dominant_playstyle: None,
            max_era_turn,
            empty_shop_slots_end: 0,
            empty_level_rerolls,
        });
    };
    let anchor_placements: Vec<f32> = (0..PLAYER_COUNT as Seat)
        .filter(|seat| *seat != learner)
        .filter_map(|seat| env.placement(seat))
        .map(f32::from)
        .collect();
    let anchor_mean = if anchor_placements.is_empty() {
        None
    } else {
        Some(anchor_placements.iter().sum::<f32>() / anchor_placements.len() as f32)
    };
    let player = &env.state().players[usize::from(learner)];
    let empty_shop_slots_end = player.shop.iter().filter(|slot| slot.is_none()).count();
    let board_cards: Vec<&str> = player
        .board
        .iter()
        .map(|minion| minion.card_id.as_str())
        .collect();
    let dominant =
        dominant_playstyle(board_cards, encoder.facts()).map(|index| Playstyle::ALL[index].id());
    Ok(GameOutcome {
        placement: Some(placement),
        anchor_mean,
        decisions,
        rearrange_decisions,
        dominant_playstyle: dominant,
        max_era_turn,
        empty_shop_slots_end,
        empty_level_rerolls,
    })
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

fn report(
    primary: &PassStats,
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
    let win_rate = placements.iter().filter(|place| **place == 1.0).count() as f32 / n as f32;
    let top4_rate = placements.iter().filter(|place| **place <= 4.0).count() as f32 / n as f32;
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
        decisions: primary.decisions,
        rearrange_decisions: primary.rearrange_decisions,
        anchors,
        playstyle_top4: primary.playstyle_top4_rates(),
        max_era_mean_turn: mean_or_zero(&primary.max_era_turns),
        empty_shop_slots_end: primary.empty_shop_slots_sum as f32 / n as f32,
        empty_level_rerolls: primary.empty_level_rerolls_sum as f32 / n as f32,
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
            include_str!("../../../data/v0.1/cards.json"),
            include_str!("../../../data/v0.1/heroes.json"),
            include_str!("../../../data/v0.1/skills.json"),
            include_str!("../../../data/v0.1/config.json"),
            include_str!("../../../data/v0.1/taxonomy.json"),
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

    /// 每个锚点单独累计优势与胜负；报告顺序与传入顺序一致，games 是全部轮次合计。
    #[test]
    fn per_anchor_advantages_are_reported_separately() {
        let report = eval_fixture_with_anchors(&[Anchor::Heuristic, Anchor::WeakGreedy]);
        assert_eq!(report.anchors.len(), 2);
        assert_eq!(report.anchors[0].anchor, "heuristic");
        assert_eq!(report.anchors[1].anchor, "weak_greedy");
        for anchor in &report.anchors {
            assert!(anchor.advantage.is_finite());
            assert!(anchor.wins + anchor.losses <= report.games);
        }
        assert_eq!(report.games, 8, "两个锚点各跑 4 个种子");
        assert_eq!(report.truncated, 0, "tiny_catalog 下不应被步数上限截断");
        assert_eq!(
            report.advantage, report.anchors[0].advantage,
            "顶层优势必须取强启发式锚点"
        );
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
}
