//! PPO 的纯 Rust 部分：GAE、回报、优势归一化与动作采样。
//!
//! 采样打分由 [`ai_model::forward`] 承担，参数更新由 Python/MLX worker 承担；
//! 本模块只保留训练编排需要的确定性计算，不持有任何模型或优化器状态。
//!
//! 优势口径（Task 6/8 契约）：Rust 写入**原始**优势，Python 每批归一化一次。
//! 因此这里不再对批次做第二次归一化；[`normalise_advantages`] 只作为纯函数
//! 供测试与需要显式标准化的调用方使用。

use ai_core::{ActionFeatures, Observation};

use crate::random_policy::RandomPolicy;

/// 训练目标。
///
/// `Ppo` 用 GAE 优势；`Grpo` 用组内相对优势（同一开局的多个座位轨迹成组），
/// 由训练循环把组内优势写进 `Batch::objective`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Objective {
    #[default]
    Ppo,
    Grpo,
}

impl Objective {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "ppo" => Some(Self::Ppo),
            "grpo" => Some(Self::Grpo),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ppo => "ppo",
            Self::Grpo => "grpo",
        }
    }
}

/// PPO 超参数。
#[derive(Debug, Clone)]
pub struct PpoConfig {
    pub gamma: f32,
    pub lambda: f32,
    pub clip: f32,
    pub lr: f32,
    pub entropy: f32,
    pub epochs: usize,
    /// 价值裁剪半径；`0` 表示不裁剪。
    pub value_clip: f32,
    /// R18：熵奖励系数下限比例（Python worker 使用）。
    pub entropy_floor_ratio: f32,
    /// R17：全局梯度范数裁剪阈值；`<= 0` 表示不裁剪（Python worker 使用）。
    pub grad_clip: f32,
    /// R19：一次更新的最小决策数；不足时跳过（Python worker 使用）。
    pub min_update_decisions: usize,
    /// 优势口径。
    pub objective: Objective,
}

impl Default for PpoConfig {
    fn default() -> Self {
        Self {
            gamma: 0.99,
            lambda: 0.95,
            clip: 0.2,
            lr: 3e-4,
            entropy: 0.01,
            epochs: 4,
            value_clip: 0.2,
            entropy_floor_ratio: 0.1,
            grad_clip: 0.5,
            min_update_decisions: 512,
            objective: Objective::Ppo,
        }
    }
}

/// 一次 PPO 更新的指标；由 Python worker 的 `done.metrics` 解析。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Metrics {
    pub policy_loss: f32,
    pub value_loss: f32,
    pub entropy: f32,
    pub clip_fraction: f32,
    /// 该结果是否因决策数不足/梯度非有限被跳过；跳过项的四项损失/熵数值为 0，
    /// 聚合时必须排除。`decisions` 仍可能记录本批决策数，但不计入训练统计。
    pub skipped: bool,
    /// 本结果训练到的决策数；跳过项的数值不参与任何累计。
    pub decisions: f32,
}

impl Metrics {
    /// 从 worker 指标读取数值项；缺失或 `null` 记 0。
    ///
    /// Python 在跳过或非有限梯度路径把数值项写成 `null`，这里不能把它们当错误。
    /// `skipped` 与 `decision_count` 用来把跳过项从聚合里排除。
    pub fn from_json(metrics: &serde_json::Value) -> Self {
        let read = |key: &str| {
            metrics
                .get(key)
                .and_then(serde_json::Value::as_f64)
                .map_or(0.0, |value| value as f32)
        };
        let read_bool = |key: &str| {
            metrics
                .get(key)
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        };
        Self {
            policy_loss: read("policy_loss"),
            value_loss: read("value_loss"),
            entropy: read("entropy"),
            clip_fraction: read("clip_fraction"),
            skipped: read_bool("skipped"),
            decisions: read("decision_count"),
        }
    }
}

/// 一批决策：每条记录当次观测、候选动作与采样时的对数概率。
#[derive(Debug, Clone, PartialEq)]
pub struct Batch {
    pub obs: Vec<Observation>,
    /// 动作在 `candidates[i]` 中的下标。
    pub actions: Vec<usize>,
    /// 与 `candidates[i]` 等长；`false` 表示该候选不可选。
    pub masks: Vec<Vec<bool>>,
    /// 采样时的对数概率，用于 importance ratio。
    pub logps: Vec<f32>,
    pub values: Vec<f32>,
    pub rewards: Vec<f32>,
    pub dones: Vec<bool>,
    /// 每次决策的候选特征；训练侧按这份列表逐个打分。
    pub candidates: Vec<Vec<ActionFeatures>>,
    /// 外部给定的优势与价值目标；`None` 表示按 GAE 现算。
    ///
    /// 训练循环按「一条轨迹」分别算好再拼进整轮批次，这样既保留每条轨迹
    /// 独立的 GAE/组内优势，又能合并成一次提交。
    pub objective: Option<BatchObjective>,
}

/// 一批决策的外部优势与价值目标，长度与 `Batch` 等长。
#[derive(Debug, Clone, PartialEq)]
pub struct BatchObjective {
    pub advantages: Vec<f32>,
    pub returns: Vec<f32>,
}

impl Batch {
    pub fn len(&self) -> usize {
        self.obs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.obs.is_empty()
    }
}

/// 按轨迹算 GAE 优势与 λ-回报（不归一化）。
pub fn gae_objective(batch: &Batch, cfg: &PpoConfig) -> BatchObjective {
    let advantages = gae(&batch.values, &batch.rewards, &batch.dones, cfg);
    let returns = advantages
        .iter()
        .zip(&batch.values)
        .map(|(advantage, value)| advantage + value)
        .collect();
    BatchObjective {
        advantages,
        returns,
    }
}

/// λ=1 的折扣回报（蒙特卡洛回报），GRPO 用作价值目标。
///
/// 与 [`gae_objective`] 的回报列同口径：`A_t + V_t` 在 `λ = 1` 时等于
/// 折扣累积奖励。保留 [`monte_carlo_returns`] 作为旧名别名。
pub fn discounted_returns(batch: &Batch, cfg: &PpoConfig) -> Vec<f32> {
    gae_objective(
        batch,
        &PpoConfig {
            lambda: 1.0,
            ..cfg.clone()
        },
    )
    .returns
}

/// 旧名：λ=1 的价值目标。
pub fn monte_carlo_returns(batch: &Batch, cfg: &PpoConfig) -> Vec<f32> {
    discounted_returns(batch, cfg)
}

/// 广义优势估计；`dones` 为真表示该步之后没有后续状态。
pub fn gae(values: &[f32], rewards: &[f32], dones: &[bool], cfg: &PpoConfig) -> Vec<f32> {
    let count = rewards.len();
    let mut advantages = vec![0.0f32; count];
    let mut carried = 0.0f32;
    for step in (0..count).rev() {
        let nonterminal = if dones.get(step).copied().unwrap_or(true) {
            0.0
        } else {
            1.0
        };
        let next_value = if step + 1 < count {
            values.get(step + 1).copied().unwrap_or(0.0) * nonterminal
        } else {
            0.0
        };
        let delta = rewards[step] + cfg.gamma * next_value - values[step];
        carried = delta + cfg.gamma * cfg.lambda * nonterminal * carried;
        advantages[step] = carried;
    }
    advantages
}

/// GRPO 的组内相对优势：`(回报 − 组均值) / 组标准差`。
///
/// 组内回报完全相同时优势为 0——没有可比较的差异就不该造出梯度。
pub fn grpo_advantages(returns: &[f32]) -> Vec<f32> {
    let count = returns.len();
    if count == 0 {
        return Vec::new();
    }
    let count_f = count as f32;
    let mean = returns.iter().sum::<f32>() / count_f;
    let variance = returns
        .iter()
        .map(|value| (value - mean) * (value - mean))
        .sum::<f32>()
        / count_f;
    let std = variance.sqrt();
    if std < 1e-6 {
        return vec![0.0; count];
    }
    returns.iter().map(|value| (value - mean) / std).collect()
}

/// 批次内标准化优势；单条批次不标准化（标准化会把唯一优势压成 0）。
pub fn normalise_advantages(values: &[f32]) -> Vec<f32> {
    let count = values.len() as f32;
    if values.len() < 2 {
        return values.to_vec();
    }
    let mean = values.iter().sum::<f32>() / count;
    let variance = values
        .iter()
        .map(|value| (value - mean) * (value - mean))
        .sum::<f32>()
        / count;
    let deviation = variance.sqrt();
    if deviation < 1e-6 {
        values.iter().map(|value| value - mean).collect()
    } else {
        values
            .iter()
            .map(|value| (value - mean) / deviation)
            .collect()
    }
}

/// 掩码 softmax：被屏蔽项严格为 0；全部屏蔽时全 0。
/// 温度缩放后的 logits：`logits / temperature`。
///
/// `temperature = 1`（或非法取值）时原样返回，保持旧行为与逐位兼容；小于 1 让
/// 采样分布更尖锐，缩小训练采样与评测/线上 `argmax` 的差距。采样与 log-prob 必须
/// 用同一份缩放结果，否则 PPO 的重要性采样比率不等于真实行为概率。
pub fn scaled_logits(logits: &[f32], temperature: f32) -> Vec<f32> {
    if !temperature.is_finite() || temperature <= 0.0 || (temperature - 1.0).abs() < f32::EPSILON {
        return logits.to_vec();
    }
    logits.iter().map(|value| value / temperature).collect()
}

pub fn masked_probs(logits: &[f32], mask: &[bool]) -> Vec<f32> {
    assert_eq!(logits.len(), mask.len(), "logit 与掩码长度不符");
    let mut probs = vec![0.0f32; logits.len()];
    let mut max = f32::NEG_INFINITY;
    for (logit, valid) in logits.iter().zip(mask) {
        if *valid && *logit > max {
            max = *logit;
        }
    }
    if !max.is_finite() {
        return probs;
    }
    let mut total = 0.0f32;
    for (index, (logit, valid)) in logits.iter().zip(mask).enumerate() {
        if *valid {
            let value = (logit - max).exp();
            probs[index] = value;
            total += value;
        }
    }
    if total > 0.0 {
        for probability in &mut probs {
            *probability /= total;
        }
    }
    probs
}

/// 按概率采样一个下标；概率全 0 时退回 0。
pub fn sample_action(probs: &[f32], rng: &mut RandomPolicy) -> usize {
    let total: f32 = probs.iter().sum();
    if total <= 0.0 {
        return 0;
    }
    let point = (rng.below(1 << 24) as f32 / (1u64 << 24) as f32) * total;
    let mut accumulated = 0.0f32;
    for (index, probability) in probs.iter().enumerate() {
        accumulated += probability;
        if point < accumulated {
            return index;
        }
    }
    probs
        .iter()
        .rposition(|probability| *probability > 0.0)
        .unwrap_or(0)
}

/// 某个动作在掩码 softmax 下的对数概率。
pub fn log_prob(logits: &[f32], mask: &[bool], action: usize) -> f32 {
    let probs = masked_probs(logits, mask);
    probs[action].max(1e-12).ln()
}

/// 采样线程数：`requested=0` 用可用并行度；不超过本批局数。
pub(crate) fn sample_threads(requested: usize, episodes: usize) -> usize {
    let base = if requested > 0 {
        requested
    } else {
        std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(1)
    };
    base.min(episodes).max(1)
}

/// 学习率余弦退火：`progress` 从 0 到 1，从 `base` 降到 `base * floor_ratio`。
pub fn cosine_lr(base: f32, floor_ratio: f32, progress: f32) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    let floor = floor_ratio.clamp(0.0, 1.0);
    let ratio = floor + (1.0 - floor) * (0.5 + 0.5 * (std::f32::consts::PI * progress).cos());
    base * ratio
}

/// 熵系数线性退火：`progress` 从 0 到 1，从 `base` 降到 `final_coefficient`。
pub fn annealed_entropy(base: f32, final_coefficient: f32, progress: f32) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    base + (final_coefficient - base) * progress
}

/// 退火进度：用 worker 报告的**优化器实际步数**除以**全局累计计划步数**，
/// 截断到 `[0, 1]`。
///
/// 续训时 `optimizer_step` 从检查点恢复，分母也必须包含检查点起点步数
/// （见 [`total_planned_optimizer_steps`]），否则首个更新会被算成「本次会话已
/// 全部完成」，LR 与熵瞬间跳到终点。被跳过的更新不推进优化器步数，进度也自然
/// 停在原处。计划步数为 0 时视为已完成。
pub fn annealing_progress(optimizer_step: u64, planned_steps: u64) -> f32 {
    if planned_steps == 0 {
        return 1.0;
    }
    (optimizer_step.min(planned_steps) as f32 / planned_steps as f32).clamp(0.0, 1.0)
}

/// 全局退火计划：检查点已有的优化器步数 + 本次会话的计划步数。
///
/// spec §5.4 E1 要求 LR/熵退火只由 `step / total_updates` 的确定性函数重算，
/// 因此续训的分母必须是全局累计口径：起点步数来自检查点（无检查点为 0），
/// 本次计划由 `planned_optimizer_steps` 即时算出，不新增检查点字段。
///
/// 本次会话的 episodes/配置与上次不同时，按新的全局总计划归一，进度允许一次性
/// 跳变；这是用户显式改变计划的结果，不是续训回退。
pub fn total_planned_optimizer_steps(start_optimizer_step: u64, session_planned_steps: u64) -> u64 {
    start_optimizer_step.saturating_add(session_planned_steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 温度缩放：1 与非法值原样返回；小于 1 放大 logits 差值、提高最大项概率。
    #[test]
    fn scaled_logits_sharpens_sampling() {
        let logits = [2.0f32, 1.0, 0.0];
        assert_eq!(scaled_logits(&logits, 1.0), logits.to_vec());
        assert_eq!(scaled_logits(&logits, 0.0), logits.to_vec());
        assert_eq!(scaled_logits(&logits, f32::NAN), logits.to_vec());
        assert_eq!(scaled_logits(&logits, 0.5), vec![4.0, 2.0, 0.0]);
        let mask = [true, true, true];
        let base = masked_probs(&logits, &mask);
        let sharp = masked_probs(&scaled_logits(&logits, 0.5), &mask);
        assert!(
            sharp[0] > base[0],
            "温度小于 1 时最大项概率应更高：{} vs {}",
            sharp[0],
            base[0]
        );
    }

    /// GRPO：优势是组内相对值（回报减组均值再除以组标准差），组均值本身不进梯度。
    #[test]
    fn grpo_advantage_uses_group_mean() {
        let advantages = grpo_advantages(&[1.0, 2.0, 3.0]);
        let sum: f32 = advantages.iter().sum();
        assert!(sum.abs() < 1e-5, "组内优势均值为 0，实际 {sum}");
        assert!(
            advantages[0] < 0.0 && advantages[2] > 0.0,
            "优势应按回报排序：{advantages:?}"
        );
        assert!(
            advantages[1].abs() < 1e-6,
            "居中样本优势为 0，实际 {}",
            advantages[1]
        );
        // 完全相同的一组没有可比较的差异，优势必须是 0，否则会凭空造出梯度。
        assert_eq!(grpo_advantages(&[2.0, 2.0, 2.0]), vec![0.0; 3]);
        assert!(grpo_advantages(&[]).is_empty());
    }

    /// λ=1 时 `A + V` 就是折扣累积奖励；终局之后不再 bootstrap。
    #[test]
    fn discounted_returns_are_monte_carlo_up_to_lambda_one() {
        let batch = Batch {
            obs: vec![Observation::default(); 3],
            actions: vec![0; 3],
            masks: vec![vec![true]; 3],
            logps: vec![0.0; 3],
            values: vec![0.1, 0.2, 0.3],
            rewards: vec![1.0, 2.0, 3.0],
            dones: vec![false, false, true],
            candidates: vec![Vec::new(); 3],
            objective: None,
        };
        let cfg = PpoConfig {
            gamma: 0.5,
            ..PpoConfig::default()
        };
        let returns = discounted_returns(&batch, &cfg);
        // 倒推：G_2 = 3；G_1 = 2 + 0.5 * 3 = 3.5；G_0 = 1 + 0.5 * 3.5 = 2.75。
        let expected = [2.75f32, 3.5, 3.0];
        for (found, wanted) in returns.iter().zip(expected) {
            assert!(
                (found - wanted).abs() < 1e-6,
                "折扣回报 {found} 应为 {wanted}"
            );
        }
        assert_eq!(returns, monte_carlo_returns(&batch, &cfg), "旧名别名同口径");
    }

    /// GAE 在 λ=0、γ=1 时退化为一步 TD 误差。
    #[test]
    fn gae_with_zero_lambda_is_one_step_td_error() {
        let cfg = PpoConfig {
            gamma: 1.0,
            lambda: 0.0,
            ..PpoConfig::default()
        };
        let advantages = gae(&[0.5, 0.25], &[1.0, 0.0], &[false, true], &cfg);
        assert!((advantages[0] - 0.75).abs() < 1e-6, "{advantages:?}");
        assert!((advantages[1] + 0.25).abs() < 1e-6, "{advantages:?}");
    }

    /// 优势进损失前必须标准化：均值 ~0、标准差 ~1；常数优势没有方向，标准化后全 0。
    #[test]
    fn advantages_are_normalized() {
        let normalized = normalise_advantages(&[1.0, 2.0, 3.0, 4.0]);
        let mean: f32 = normalized.iter().sum::<f32>() / 4.0;
        let variance: f32 = normalized
            .iter()
            .map(|value| (value - mean).powi(2))
            .sum::<f32>()
            / 4.0;
        assert!(mean.abs() < 1e-6, "标准化后均值应为 0，实际 {mean}");
        assert!(
            (variance.sqrt() - 1.0).abs() < 1e-5,
            "标准化后标准差应为 1，实际 {}",
            variance.sqrt()
        );
        assert!(
            normalise_advantages(&[2.0; 5])
                .iter()
                .all(|value| *value == 0.0),
            "常数优势应标准化成全 0"
        );
    }

    /// 被掩码的动作概率严格为 0，其余按 softmax 归一。
    #[test]
    fn masked_actions_get_zero_probability() {
        let logits = vec![0.5, 1.5, -0.5];
        let probs = masked_probs(&logits, &[true, false, true]);
        assert_eq!(probs[1], 0.0);
        assert!((probs[0] + probs[2] - 1.0).abs() < 1e-6);
        assert!(probs[0] > 0.0 && probs[2] > 0.0);

        let none_valid = masked_probs(&logits, &[false, false, false]);
        assert!(none_valid.iter().all(|probability| *probability == 0.0));
        assert_eq!(sample_action(&none_valid, &mut RandomPolicy::new(1)), 0);
    }

    /// 熵系数线性退火：起点是基准值，最后一次更新为 0，全程不回升。
    #[test]
    fn entropy_schedule_reaches_zero_at_last_update() {
        let base = 0.01;
        assert!((annealed_entropy(base, 0.0, 0.0) - base).abs() < 1e-9);
        assert_eq!(annealed_entropy(base, 0.0, 1.0), 0.0);
        let mut previous = f32::INFINITY;
        for step in 0..=10 {
            let value = annealed_entropy(base, 0.0, step as f32 / 10.0);
            assert!(
                value <= previous + 1e-9,
                "熵系数应单调不增：{value} > {previous}"
            );
            previous = value;
        }
    }

    /// 续训后进度必须由恢复的优化器步数算出，而不是进程内从 0 开始。
    #[test]
    fn annealing_progress_uses_absolute_optimizer_step() {
        assert_eq!(annealing_progress(0, 100), 0.0);
        assert!((annealing_progress(25, 100) - 0.25).abs() < 1e-6);
        assert_eq!(annealing_progress(100, 100), 1.0);
        assert_eq!(annealing_progress(250, 100), 1.0, "超出计划时截断到 1");
        assert_eq!(annealing_progress(0, 0), 1.0, "没有计划步数视为已完成");
        // 恢复到的步数非零时，首个更新的退火值不应是起点。
        let resumed = annealing_progress(40, 160);
        assert!(resumed > 0.0, "续训进度不应从 0 重启：{resumed}");
        assert!((resumed - 0.25).abs() < 1e-6);
    }

    /// 续训时退火分母必须是「检查点起点步数 + 本次会话计划」。
    ///
    /// 训练到一半保存检查点、再用相同计划续训时，续训首个更新（尚未推进优化器）
    /// 的 LR 与熵目标，必须等于不中断训练在同一全局 step 上的值。分母漏掉起点
    /// 步数（退化成本次会话计划）会把这个更新直接推到终点。
    #[test]
    fn resumed_schedule_matches_uninterrupted_run() {
        let base_lr = 3e-4;
        let floor = 0.1;
        let entropy_base = 0.01;
        let start_step = 50;
        let session_planned = 50;

        let total = total_planned_optimizer_steps(start_step, session_planned);
        assert_eq!(total, 100, "全局计划应含检查点起点步数");

        // 不中断路径在全局 step 50 的进度；续训首个更新也用 step 50 求进度。
        let uninterrupted = annealing_progress(start_step, 100);
        let resumed = annealing_progress(start_step, total);
        assert_eq!(resumed, uninterrupted);
        assert_eq!(
            cosine_lr(base_lr, floor, resumed),
            cosine_lr(base_lr, floor, uninterrupted),
            "续训首个更新的 LR 必须与不中断路径同一步一致"
        );
        assert_eq!(
            annealed_entropy(entropy_base, 0.0, resumed),
            annealed_entropy(entropy_base, 0.0, uninterrupted),
            "续训首个更新的熵目标必须与不中断路径同一步一致"
        );

        // 分母漏掉起点步数时，首个更新会被算成「本次会话已全部完成」。
        let broken = annealing_progress(start_step, session_planned);
        assert_eq!(broken, 1.0, "不含起点步数时分母只剩余本次计划，进度到终点");
        assert_ne!(
            cosine_lr(base_lr, floor, broken),
            cosine_lr(base_lr, floor, uninterrupted),
            "起点步数被置 0 时这条断言必须变红"
        );
        // 没有检查点的新训练，行为不变。
        assert_eq!(total_planned_optimizer_steps(0, 50), 50);
        // 本次计划与上次不同时，按新的全局总计划归一，允许一次性跳变。
        assert_eq!(total_planned_optimizer_steps(50, 100), 150);
    }

    /// 学习率余弦退火：第一个更新是基准值，最后一个更新降到下限倍率。
    #[test]
    fn cosine_lr_ends_at_floor() {
        let base = 3e-4;
        assert!((cosine_lr(base, 0.1, 0.0) - base).abs() < 1e-9);
        assert!((cosine_lr(base, 0.1, 1.0) - base * 0.1).abs() < 1e-9);
        let mut previous = f32::INFINITY;
        for step in 0..=10 {
            let value = cosine_lr(base, 0.1, step as f32 / 10.0);
            assert!(
                value <= previous + 1e-12,
                "学习率应单调不增：{value} > {previous}"
            );
            previous = value;
        }
    }
}
