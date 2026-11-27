#![cfg(feature = "train")]

use ai_core::{ACTION_FEATURE_DIM, Action, ActionFeatures, OBS_DIM, Observation};
use ai_model::ModelConfig;
use ai_train::ppo::{
    Batch, Objective, PpoConfig, TrainModel, annealed_entropy, cosine_lr, log_prob, masked_probs,
    normalise_advantages, sample_action, train_step, value_loss_tensor,
};
use ai_train::random_policy::RandomPolicy;
use candle_core::{DType, Device, Tensor};

fn model_config() -> ModelConfig {
    ModelConfig {
        obs_dim: OBS_DIM,
        card_emb: 4,
        hidden: 16,
        layers: 1,
    }
}

fn zero_obs() -> Observation {
    Observation {
        phase: 1,
        hero: 0,
        ..Observation::default()
    }
}

fn feature(kind: u8) -> ActionFeatures {
    let mut values = [0.0; ACTION_FEATURE_DIM];
    values[usize::from(kind)] = 1.0;
    ActionFeatures {
        kind,
        card: -1,
        target_card: -1,
        skill: -1,
        hero: -1,
        values,
    }
}

/// 两臂老虎机：动作 1 拿 1 分，训练后策略必须收敛到动作 1。
#[test]
fn ppo_learns_two_armed_bandit() {
    let cfg = model_config();
    let mut model = TrainModel::new(&cfg, 2, 1, 1, 7).expect("建模型");
    let obs = zero_obs();
    let candidates = vec![feature(0), feature(1)];
    let ppo = PpoConfig {
        gamma: 1.0,
        lambda: 1.0,
        clip: 0.2,
        lr: 0.01,
        entropy: 0.0,
        epochs: 4,
        value_clip: 0.2,
        objective: Objective::Ppo,
    };
    let mut rng = RandomPolicy::new(3);
    for step in 0..200 {
        let (logits, value) = model.logits(&obs, &candidates).expect("前向");
        let mask = vec![true, true];
        let probs = masked_probs(&logits, &mask);
        let action = sample_action(&probs, &mut rng);
        let batch = Batch {
            obs: vec![obs],
            actions: vec![action],
            masks: vec![mask.clone()],
            logps: vec![log_prob(&logits, &mask, action)],
            values: vec![value],
            rewards: vec![if action == 1 { 1.0 } else { 0.0 }],
            dones: vec![true],
            candidates: vec![candidates.clone()],
            objective: None,
        };
        let metrics = train_step(&mut model, &batch, &ppo).expect("训练步");
        assert!(
            metrics.policy_loss.is_finite() && metrics.value_loss.is_finite(),
            "第 {step} 步损失非有限：{metrics:?}"
        );
    }
    let (logits, _) = model.logits(&obs, &candidates).expect("前向");
    let probs = masked_probs(&logits, &[true, true]);
    assert!(probs[1] > 0.9, "动作 1 的概率只有 {}", probs[1]);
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

/// 训练侧网络与纯 Rust 推理侧必须给出同一组 logit 与价值，权重才能直接迁移。
#[test]
fn training_forward_matches_inference_forward() {
    let cfg = model_config();
    let model = TrainModel::new(&cfg, 5, 4, 3, 11).expect("建模型");
    let weights = model.weights().expect("导出权重");
    let mut obs = zero_obs();
    obs.hero = 3;
    let candidates = vec![
        ActionFeatures {
            kind: 0,
            card: 1,
            target_card: -1,
            skill: 1,
            hero: -1,
            values: {
                let mut values = [0.0; ACTION_FEATURE_DIM];
                values[0] = 1.0;
                values
            },
        },
        ActionFeatures {
            kind: 5,
            card: 4,
            target_card: 2,
            skill: -1,
            hero: 2,
            values: {
                let mut values = [0.0; ACTION_FEATURE_DIM];
                values[5] = 1.0;
                values
            },
        },
    ];
    let (trained_logits, trained_value) = model.logits(&obs, &candidates).expect("训练侧前向");
    let (inference_logits, inference_value) =
        ai_model::forward(&weights, &cfg, &obs, &candidates).expect("推理侧前向");
    assert_eq!(trained_logits.len(), inference_logits.len());
    for (trained, inference) in trained_logits.iter().zip(&inference_logits) {
        assert!(
            (trained - inference).abs() < 1e-5,
            "logit 不一致：训练侧 {trained}，推理侧 {inference}"
        );
    }
    assert!(
        (trained_value - inference_value).abs() < 1e-5,
        "价值不一致：训练侧 {trained_value}，推理侧 {inference_value}"
    );

    // 选英雄整批走独立头（D2）：训练侧与推理侧必须仍然逐值一致。
    let heroes = pick_hero_features();
    let (trained_hero, _) = model.logits(&obs, &heroes).expect("训练侧选英雄前向");
    let (inference_hero, _) =
        ai_model::forward(&weights, &cfg, &obs, &heroes).expect("推理侧选英雄前向");
    for (trained, inference) in trained_hero.iter().zip(&inference_hero) {
        assert!(
            (trained - inference).abs() < 1e-5,
            "选英雄 logit 不一致：训练侧 {trained}，推理侧 {inference}"
        );
    }
}

/// 同一类别有多个候选（组内 softmax）且候选数超过 1（自注意力生效）时，
/// 训练侧与推理侧仍须逐值一致。
#[test]
fn attention_and_group_head_agree_with_inference() {
    let cfg = model_config();
    let model = TrainModel::new(&cfg, 5, 4, 3, 17).expect("建模型");
    let weights = model.weights().expect("导出权重");
    let mut obs = zero_obs();
    obs.hero = 2;
    let candidates: Vec<ActionFeatures> = (0..5)
        .map(|position| {
            let kind = if position < 3 { 7u8 } else { 2u8 };
            let mut values = [0.0; ACTION_FEATURE_DIM];
            values[usize::from(kind)] = 1.0;
            values[position + 16] = 0.1 * position as f32;
            ActionFeatures {
                kind,
                card: position as i32,
                target_card: if position % 2 == 0 { 1 } else { -1 },
                skill: -1,
                hero: -1,
                values,
            }
        })
        .collect();
    let (trained_logits, trained_value) = model.logits(&obs, &candidates).expect("训练侧前向");
    let (inference_logits, inference_value) =
        ai_model::forward(&weights, &cfg, &obs, &candidates).expect("推理侧前向");
    assert_eq!(trained_logits.len(), candidates.len());
    for (position, (trained, inference)) in trained_logits.iter().zip(&inference_logits).enumerate()
    {
        assert!(
            (trained - inference).abs() < 1e-5,
            "第 {position} 个 logit 不一致：训练侧 {trained}，推理侧 {inference}"
        );
    }
    assert!(
        (trained_value - inference_value).abs() < 1e-5,
        "价值不一致：训练侧 {trained_value}，推理侧 {inference_value}"
    );
}

/// 4 个候选英雄的特征，`PickHero` 位点亮。
fn pick_hero_features() -> Vec<ActionFeatures> {
    (0..4)
        .map(|hero| {
            let mut values = [0.0; ACTION_FEATURE_DIM];
            values[usize::from(
                ActionFeatures::of(&Action::PickHero {
                    hero: String::new(),
                })
                .kind,
            )] = 1.0;
            ActionFeatures {
                kind: ActionFeatures::of(&Action::PickHero {
                    hero: String::new(),
                })
                .kind,
                card: -1,
                target_card: -1,
                skill: -1,
                hero,
                values,
            }
        })
        .collect()
}

/// 一个批次里同时有选英雄与招募决策时，混合前向的每一段都与逐条前向一致。
#[test]
fn mixed_batch_forward_matches_single_decisions() {
    let cfg = model_config();
    let model = TrainModel::new(&cfg, 5, 4, 3, 13).expect("建模型");
    let heroes = pick_hero_features();
    let recruits = vec![
        ActionFeatures {
            kind: 0,
            card: 1,
            target_card: -1,
            skill: -1,
            hero: -1,
            values: [0.0; ACTION_FEATURE_DIM],
        },
        ActionFeatures {
            kind: 4,
            card: -1,
            target_card: -1,
            skill: -1,
            hero: -1,
            values: [0.0; ACTION_FEATURE_DIM],
        },
    ];
    let first = zero_obs();
    let second = zero_obs();
    let device = model.device();
    let batch = Tensor::cat(
        &[
            Tensor::from_vec(first.to_vec(), (1, ai_core::OBS_DIM), device).expect("观测"),
            Tensor::from_vec(second.to_vec(), (1, ai_core::OBS_DIM), device).expect("观测"),
        ],
        0,
    )
    .expect("拼批次");
    let candidates: Vec<ActionFeatures> = heroes.iter().chain(recruits.iter()).copied().collect();
    let (logits, _) = model
        .forward(&batch, &[first.hero, second.hero], &candidates, &[0, 4, 6])
        .expect("混合批次前向");
    let logits = logits.to_vec1::<f32>().expect("logits");

    let (hero_only, _) = model.logits(&first, &heroes).expect("选英雄");
    let (recruit_only, _) = model.logits(&second, &recruits).expect("招募");
    for (index, expected) in hero_only.iter().chain(recruit_only.iter()).enumerate() {
        assert!(
            (logits[index] - expected).abs() < 1e-5,
            "第 {index} 个候选：混合批次 {} vs 逐条 {expected}",
            logits[index]
        );
    }
}

/// 层级 log 概率就是「先选类别、再选组内」的分解形式：把 `logits` 直接软最大化，
/// 必须等于 `softmax(类别) × softmax(组内)`，否则训练信号与推理概率会分叉。
#[test]
fn hierarchical_log_prob_matches_declared_decomposition() {
    let cfg = model_config();
    let model = TrainModel::new(&cfg, 5, 4, 3, 23).expect("建模型");
    let weights = model.weights().expect("导出权重");
    let obs = zero_obs();
    let candidates: Vec<ActionFeatures> = (0..5)
        .map(|position| {
            let kind = if position < 3 { 7u8 } else { 2u8 };
            let mut values = [0.0; ACTION_FEATURE_DIM];
            values[usize::from(kind)] = 1.0;
            values[16 + position] = 0.05 * position as f32;
            ActionFeatures {
                kind,
                card: position as i32,
                target_card: -1,
                skill: -1,
                hero: -1,
                values,
            }
        })
        .collect();
    let scored = ai_model::forward_scored(&weights, &cfg, &obs, &candidates).expect("推理侧前向");
    let mask = vec![true; candidates.len()];
    let probs = masked_probs(&scored.logits, &mask);

    let mut present: Vec<usize> = scored
        .groups
        .iter()
        .map(|kind| usize::from(*kind))
        .collect();
    present.sort_unstable();
    present.dedup();
    let kind_values: Vec<f32> = present
        .iter()
        .map(|kind| scored.kind_logits[*kind])
        .collect();
    let kind_probs = masked_probs(&kind_values, &vec![true; kind_values.len()]);
    for (position, feature) in candidates.iter().enumerate() {
        let slot = present
            .iter()
            .position(|kind| *kind == usize::from(feature.kind))
            .expect("类别在场");
        let siblings: Vec<usize> = (0..candidates.len())
            .filter(|index| candidates[*index].kind == feature.kind)
            .collect();
        let group_values: Vec<f32> = siblings
            .iter()
            .map(|index| scored.group_logits[*index])
            .collect();
        let group_probs = masked_probs(&group_values, &vec![true; group_values.len()]);
        let sibling_slot = siblings
            .iter()
            .position(|index| *index == position)
            .expect("自己在组内");
        let expected = kind_probs[slot] * group_probs[sibling_slot];
        assert!(
            (probs[position] - expected).abs() < 1e-5,
            "候选 {position}：平坦概率 {} 与分解概率 {expected} 不一致",
            probs[position]
        );
        assert!(
            (log_prob(&scored.logits, &mask, position) - expected.max(1e-12).ln()).abs() < 1e-4,
            "候选 {position} 的 log_prob 与分解形式不一致"
        );
    }
}

/// 一次更新必须同时改到类别头与组内头：只训练其中一半会让两层分解失效。
#[test]
fn training_step_updates_kind_and_group_heads() {
    let cfg = model_config();
    let mut model = TrainModel::new(&cfg, 2, 1, 1, 29).expect("建模型");
    let before = model.weights().expect("权重");
    let obs = zero_obs();
    let candidates = vec![feature(0), feature(1), feature(0)];
    let (logits, value) = model.logits(&obs, &candidates).expect("前向");
    let mask = vec![true; candidates.len()];
    let action = 2;
    let batch = Batch {
        obs: vec![obs],
        actions: vec![action],
        masks: vec![mask.clone()],
        logps: vec![log_prob(&logits, &mask, action)],
        values: vec![value],
        rewards: vec![1.0],
        dones: vec![true],
        candidates: vec![candidates],
        objective: None,
    };
    train_step(&mut model, &batch, &PpoConfig::default()).expect("训练步");
    let after = model.weights().expect("权重");
    for name in ["kind.weight", "group.1.weight"] {
        let changed = before.get(name) != after.get(name);
        assert!(changed, "{name} 在训练步后没有变化");
    }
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

/// 价值裁剪取「原始损失」与「裁剪后损失」中更差的一个；
/// 旧值 0、新值 1、目标 1 时，裁剪到 0.2 必须把损失抬到 0.64（另存 0.36 的惩罚）。
#[test]
fn value_clipping_caps_worse_updates() {
    let device = Device::Cpu;
    let values = Tensor::from_vec(vec![1.0], 1, &device).expect("张量");
    let old = Tensor::from_vec(vec![0.0], 1, &device).expect("张量");
    let returns = Tensor::from_vec(vec![1.0], 1, &device).expect("张量");
    let clipped = value_loss_tensor(&values, &old, &returns, 0.2)
        .expect("裁剪损失")
        .to_scalar::<f32>()
        .expect("标量");
    assert!(
        (clipped - 0.64).abs() < 1e-6,
        "裁剪后的价值损失应为 0.64，实际 {clipped}"
    );
    let raw = value_loss_tensor(&values, &old, &returns, 0.0)
        .expect("原始损失")
        .to_scalar::<f32>()
        .expect("标量");
    assert!(
        (raw).abs() < 1e-6,
        "不裁剪且预测正确时损失应为 0，实际 {raw}"
    );
}

/// f16 训练只支持 Metal：CPU 上必须显式报错，不允许静默降级。
#[test]
fn f16_training_on_cpu_is_rejected() {
    let error = match TrainModel::new_on(Device::Cpu, DType::F16, &model_config(), 5, 4, 3, 17) {
        Ok(_) => panic!("CPU 上 f16 必须报错"),
        Err(error) => error,
    };
    assert!(
        format!("{error}").contains("Metal"),
        "错误信息应说明只支持 Metal：{error}"
    );
}

/// Metal 上 f16 前向与 f32 同权重数值接近，且能完成一步 PPO 更新。
#[cfg(all(feature = "metal", target_os = "macos"))]
#[test]
fn f16_forward_matches_f32_and_trains() {
    let Ok(metal) = Device::new_metal(0) else {
        return;
    };
    let cfg = model_config();
    let f32_model =
        TrainModel::new_on(metal.clone(), DType::F32, &cfg, 5, 4, 3, 17).expect("建 f32 模型");
    let mut f16_model =
        TrainModel::new_on(metal.clone(), DType::F16, &cfg, 5, 4, 3, 17).expect("建 f16 模型");

    let obs = zero_obs();
    let candidates = vec![feature(0), feature(1), feature(2)];
    let obs_tensor = Tensor::from_vec(obs.to_vec(), (1, OBS_DIM), &metal).expect("观测张量");
    let offsets = vec![0usize, candidates.len()];
    let (logits32, value32) = f32_model
        .forward(&obs_tensor, &[0], &candidates, &offsets)
        .expect("f32 前向");
    let (logits16, value16) = f16_model
        .forward(&obs_tensor, &[0], &candidates, &offsets)
        .expect("f16 前向");
    let a = logits32.to_vec1::<f32>().expect("logits32");
    let b = logits16.to_vec1::<f32>().expect("logits16");
    let diff = a
        .iter()
        .zip(&b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0f32, f32::max);
    assert!(diff < 0.05, "f16 与 f32 logits 偏差 {diff}");
    let dv = (value32.to_vec1::<f32>().expect("value32")[0]
        - value16.to_vec1::<f32>().expect("value16")[0])
        .abs();
    assert!(dv < 0.05, "f16 与 f32 价值偏差 {dv}");

    let batch = Batch {
        obs: vec![obs],
        actions: vec![1],
        masks: vec![vec![true; candidates.len()]],
        logps: vec![0.0],
        values: vec![0.0],
        rewards: vec![1.0],
        dones: vec![true],
        candidates: vec![candidates],
        objective: None,
    };
    let ppo = PpoConfig {
        epochs: 1,
        ..PpoConfig::default()
    };
    let metrics = train_step(&mut f16_model, &batch, &ppo).expect("f16 训练步");
    assert!(
        metrics.policy_loss.is_finite() && metrics.value_loss.is_finite(),
        "f16 训练损失非有限：{metrics:?}"
    );

    // 采样侧固定 CPU f32：f16 训练权重必须能导出成 f32 并装进采样模型。
    let weights = f16_model.weights().expect("导出 f16 权重");
    let mut sampler =
        TrainModel::new_on(Device::Cpu, DType::F32, &cfg, 5, 4, 3, 17).expect("建 CPU 采样模型");
    let loaded = sampler
        .load_matching(&weights)
        .expect("f32 采样模型装载 f16 权重");
    assert!(loaded > 0, "f16 权重没有装进采样模型");
}
