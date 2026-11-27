//! 搜索解码：在候选上克隆状态、应用动作，再用价值头比较后状态。
//!
//! 与贪心解码的区别只有一个：贪心只信策略 logit，搜索还会看「做完这一步之后
//! 价值头怎么评价」。候选集合仍来自 `rule_engine::legal_actions`，这里不新增
//! 任何动作语义，也不改写真实状态——所有模拟都在克隆出来的 `GameState` 上做。
//!
//! 三种模式：
//! - [`SearchMode::Off`]：与旧路径逐位一致的贪心 argmax；
//! - [`SearchMode::Rerank`]：logit top-k 候选逐个模拟后按价值重排；
//! - [`SearchMode::Puct`]：按策略先验顺序展开候选并回传价值。
//!
//! 一层前瞻的价值是确定值，因此 PUCT 在当前实现下与「按先验展开若干候选、
//! 取其中价值最高者」等价；预算为 1 时即 top-1 重排。再深一层需要真实展开
//! 回合内后续决策，留到价值头标定之后再接。

use ai_core::{Action, ActionFeatures, Encoder, History};
use ai_model::{ModelConfig, Weights, board_value, forward};
use rule_engine::engine::Engine;
use rule_engine::intent::Intent;
use rule_engine::legal::legal_actions;
use rule_engine::state::{GameState, Phase, Seat};
use rule_engine::view::view;

/// 搜索解码的候选评估模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    /// 贪心 argmax，与未接入搜索前的路径一致。
    Off,
    /// logit top-k 候选逐个模拟，按后状态价值重排。
    Rerank {
        /// 参与重排的候选数；至少按 1 处理。
        top_k: usize,
    },
    /// 按策略先验展开候选并回传价值；预算为 0 时退化为贪心。
    Puct {
        /// 模拟（即候选展开）次数。
        simulations: usize,
    },
}

/// 解码配置。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SearchConfig {
    pub mode: SearchMode,
    /// 结束回合候选的固定罚项：`EndRecruit` 没有可模拟的后状态，用当前价值
    /// 减去该值代替，避免策略把所有候选都比成「不如结束」。
    pub end_turn_penalty: f32,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            // 实测：top-k 放宽到 16 会让价值头把无关候选排上来（名次 6.03），
            // 只在最前两个候选之间比较时收益为正（500 种子 3.57 vs 贪心 3.75）。
            mode: SearchMode::Rerank { top_k: 2 },
            end_turn_penalty: 0.0,
        }
    }
}

/// 一次决策的只读环境：权重、编码器、引擎与本人历史。
pub struct SearchContext<'a> {
    pub weights: &'a Weights,
    pub model: &'a ModelConfig,
    pub encoder: &'a Encoder,
    pub engine: &'a Engine,
    pub history: &'a History,
}

/// 给该座位选一条意图；非招募阶段、候选为空或推理失败都返回 `None`。
///
/// 候选与 `NeuralPolicy` 同口径：`legal_actions` → `Action` → 跳过被屏蔽意图。
pub fn choose(
    ctx: &SearchContext<'_>,
    state: &GameState,
    seat: Seat,
    blocked: &[Intent],
    cfg: &SearchConfig,
) -> Option<Intent> {
    let weights = ctx.weights;
    let model = ctx.model;
    let encoder = ctx.encoder;
    let engine = ctx.engine;
    let history = ctx.history;
    if state.phase != Phase::Recruit {
        return None;
    }
    let seat_view = view(engine, state, seat)?;
    let obs = encoder.encode(&seat_view, history);
    let mut intents = Vec::new();
    let mut features = Vec::new();
    for action in legal_actions(engine, state, seat)
        .iter()
        .filter_map(Action::from_intent)
    {
        let Some(intent) = action.to_intent() else {
            continue;
        };
        if blocked.contains(&intent) {
            continue;
        }
        intents.push(intent);
        features.push(ActionFeatures::from_action(
            &action,
            state,
            seat,
            encoder.index(),
            engine,
            encoder.facts(),
        ));
    }
    if features.is_empty() {
        return None;
    }
    let (logits, _) = forward(weights, model, &obs, &features).ok()?;
    if logits.len() != intents.len() {
        return None;
    }
    match cfg.mode {
        SearchMode::Off => intents.get(argmax(&logits)).cloned(),
        SearchMode::Rerank { top_k } => {
            let evaluator = Evaluator {
                weights,
                model,
                encoder,
                engine,
                state,
                seat,
                history,
                end_turn_penalty: cfg.end_turn_penalty,
                before: board_value(weights, model, &obs).ok()?,
            };
            let order = ranked(&logits);
            let evaluated: Vec<Option<f32>> = order
                .iter()
                .take(top_k.max(1))
                .map(|index| evaluator.value_of(&intents[*index]))
                .collect();
            best_by_value(&order[..evaluated.len()], &evaluated)
                .and_then(|index| intents.get(index).cloned())
        }
        SearchMode::Puct { simulations } => {
            if simulations == 0 {
                return intents.get(argmax(&logits)).cloned();
            }
            let evaluator = Evaluator {
                weights,
                model,
                encoder,
                engine,
                state,
                seat,
                history,
                end_turn_penalty: cfg.end_turn_penalty,
                before: board_value(weights, model, &obs).ok()?,
            };
            let order = ranked(&logits);
            let expanded: Vec<Option<f32>> = order
                .iter()
                .take(simulations.min(order.len()))
                .map(|index| evaluator.value_of(&intents[*index]))
                .collect();
            best_by_value(&order[..expanded.len()], &expanded)
                .and_then(|index| intents.get(index).cloned())
        }
    }
}

/// 后状态估值器：所有候选共用同一份观测上下文与本回合结束的罚项。
struct Evaluator<'a> {
    weights: &'a Weights,
    model: &'a ModelConfig,
    encoder: &'a Encoder,
    engine: &'a Engine,
    state: &'a GameState,
    seat: Seat,
    history: &'a History,
    end_turn_penalty: f32,
    /// 当前状态的估值，用于结束回合的候选。
    before: f32,
}

impl Evaluator<'_> {
    /// 候选的后状态价值；被引擎拒绝、观测失败或推理失败时返回 `None`。
    fn value_of(&self, intent: &Intent) -> Option<f32> {
        if matches!(intent, Intent::EndRecruit) {
            return Some(self.before - self.end_turn_penalty);
        }
        let mut next = self.state.clone();
        self.engine
            .apply(&mut next, self.seat, intent.clone())
            .ok()?;
        if next.phase != Phase::Recruit {
            return Some(self.before - self.end_turn_penalty);
        }
        let seat_view = view(self.engine, &next, self.seat)?;
        let obs = self.encoder.encode(&seat_view, self.history);
        board_value(self.weights, self.model, &obs).ok()
    }
}

/// 候选下标按 logit 从高到低；同值按原下标，保证确定性。
fn ranked(logits: &[f32]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..logits.len()).collect();
    order.sort_by(|left, right| {
        logits[*right]
            .total_cmp(&logits[*left])
            .then_with(|| left.cmp(right))
    });
    order
}

/// 在已估值的候选里取价值最高者；同值按估值顺序（即 logit 顺序），未估值不参与。
fn best_by_value(order: &[usize], values: &[Option<f32>]) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (position, index) in order.iter().enumerate() {
        let Some(value) = values[position] else {
            continue;
        };
        match best {
            Some((_, current)) if value <= current => {}
            _ => best = Some((*index, value)),
        }
    }
    // 全部候选都被引擎拒绝时退回 logit 最高的候选，保证与贪心同样的兜底行为。
    best.map(|(index, _)| index)
        .or_else(|| order.first().copied())
}

/// 取 logit 最大的下标；同值取下标最小者。
fn argmax(logits: &[f32]) -> usize {
    let mut best = 0;
    for index in 1..logits.len() {
        if logits[index].total_cmp(&logits[best]).is_gt() {
            best = index;
        }
    }
    best
}
