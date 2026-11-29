//! 八人完整对局训练的纯逻辑：时间成本、单座位构筑混训配比与演员装载的报错口径。
//!
//! 完整训练循环需要启动 Python/MLX worker，放在 `make ai-test` 的端到端
//! 冒烟之外；本文件只覆盖不依赖训练后端的确定性部分。

#![cfg(feature = "train")]

use ai_core::CardIndex;
use ai_model::ModelConfig;
use ai_train::train_full_game::{
    EnvMix, FullGameConfig, MixSampler, STEP_COST, decision_reward, load_actor,
    planned_optimizer_steps,
};
use ai_train::weights_init::seeded_weights;
use rule_engine::data::Catalog;

fn catalog() -> Catalog {
    Catalog::from_json(
        include_str!("../../../data/v0.1/cards.json"),
        include_str!("../../../data/v0.1/heroes.json"),
        include_str!("../../../data/v0.1/skills.json"),
        include_str!("../../../data/v0.1/config.json"),
        include_str!("../../../data/v0.1/taxonomy.json"),
    )
    .expect("卡表")
}

fn model() -> ModelConfig {
    ModelConfig {
        obs_dim: ai_core::OBS_DIM,
        card_emb: 16,
        hidden: 64,
        layers: 2,
    }
}

#[test]
fn missing_tensor_fails_with_clear_error() {
    let catalog = catalog();
    let index = CardIndex::build(&catalog);
    let weights = seeded_weights(
        &model(),
        index.card_count(),
        index.hero_count(),
        index.skill_count(),
        0,
    );
    let mut actor = weights.clone();
    actor.tensors.remove("trunk.0.weight");

    let error = load_actor(&mut weights.clone(), &actor).expect_err("缺张量必须报错");
    assert!(
        error.to_string().contains("trunk.0.weight"),
        "报错要指出张量名：{error}"
    );
}

/// 退火分母按「逻辑更新 × 提交批数 × epochs」换算成优化器步数。
#[test]
fn planned_optimizer_steps_counts_epochs_and_submissions() {
    assert_eq!(planned_optimizer_steps(10, 0.0, 4), 40);
    assert_eq!(
        planned_optimizer_steps(10, 0.3, 4),
        80,
        "开启单座位构筑混训时一次逻辑更新会提交两批"
    );
    assert_eq!(
        planned_optimizer_steps(10, 0.0, 0),
        10,
        "epochs 至少按 1 算"
    );
}

/// 零成本且可逆的动作（站位、冻结、重排）要付时间成本，`End` 免费。
///
/// 没有这一步成本时，策略会在一回合里把 40 次决策全花在站位上调来调去：实测八人完整对局
/// 快照的动作分布里 `Rearrange` 占八成以上，训练数据被无效动作淹没。
#[test]
fn step_cost_is_charged_for_every_action_but_end() {
    assert_eq!(decision_reward(0.0, true), 0.0, "End 不应付费");
    assert!(
        (decision_reward(0.0, false) + STEP_COST).abs() < 1e-7,
        "非 End 决策应扣 {STEP_COST}"
    );
    assert!(
        (decision_reward(0.5, false) - (0.5 - STEP_COST)).abs() < 1e-7,
        "名次奖励与时间成本应叠加"
    );
}

#[test]
fn recruit_mix_ratio_is_honored() {
    let mut sampler = MixSampler::new(0.3);
    let mut recruit = 0usize;
    const ROUNDS: usize = 1000;
    for _ in 0..ROUNDS {
        if sampler.pick() == EnvMix::Recruit {
            recruit += 1;
        }
    }
    let ratio = recruit as f32 / ROUNDS as f32;
    assert!(
        (ratio - 0.3).abs() <= 0.02,
        "单座位构筑占比应为 0.3，实际 {ratio}"
    );
}

/// 默认结构固定为 512×4，棋盘估值/单座位构筑/八人完整对局三阶段才能直接互装权重。
#[test]
fn default_model_matches_board_value_shape() {
    let cfg = FullGameConfig::default();
    assert_eq!(cfg.model.hidden, 512);
    assert_eq!(cfg.model.layers, 4);
    assert_eq!(cfg.model.card_emb, 32);
}
