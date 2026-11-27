#![cfg(feature = "train")]

//! PPO 纯计算部分：掩码采样、优势标准化与退火调度。
//!
//! 参数更新与训练侧前向由 Python/MLX 承担，其一致性由 `train/tests` 与
//! golden 夹具覆盖；这里只保留不依赖训练后端的确定性算子。

use ai_train::ppo::{
    annealed_entropy, cosine_lr, masked_probs, normalise_advantages, sample_action,
};
use ai_train::random_policy::RandomPolicy;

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

/// 优势进损失前必须标准化：均值 ~0、标准差 ~1；常数优势没有方向，标准化后全 0 而不是 NaN。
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
