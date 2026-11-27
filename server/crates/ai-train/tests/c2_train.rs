//! C2 训练：演员加载的报错口径、C1 混训配比与短预算冒烟。

#![cfg(feature = "train")]

use ai_core::CardIndex;
use ai_model::{ModelConfig, WEIGHTS_FILE};
use ai_train::ppo::TrainModel;
use ai_train::train_c2::{
    C2Config, EnvMix, MixSampler, STEP_COST, decision_reward, load_actor, train_c2,
};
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

fn tiny_catalog() -> Catalog {
    let mut catalog = catalog();
    catalog.config.turn_limit = 2;
    catalog
}

fn model() -> ModelConfig {
    ModelConfig {
        obs_dim: ai_core::OBS_DIM,
        card_emb: 16,
        hidden: 64,
        layers: 2,
    }
}

/// 只用小模型跑训练循环：默认规模（256×3）在单测里太慢。
fn small_model() -> ModelConfig {
    ModelConfig {
        obs_dim: ai_core::OBS_DIM,
        card_emb: 4,
        hidden: 16,
        layers: 1,
    }
}

#[test]
fn missing_tensor_fails_with_clear_error() {
    let catalog = catalog();
    let index = CardIndex::build(&catalog);
    let mut train = TrainModel::new(
        &model(),
        index.card_count(),
        index.hero_count(),
        index.skill_count(),
        0,
    )
    .expect("模型");
    let mut weights = train.weights().expect("权重");
    assert!(weights.tensors.remove("trunk.0.weight").is_some());

    let error = load_actor(&mut train, &weights).expect_err("缺张量必须报错");
    assert!(
        error.to_string().contains("trunk.0.weight"),
        "报错要指出张量名：{error}"
    );
}

/// 零成本且可逆的动作（站位、冻结、重排）要付时间成本，`End` 免费。
///
/// 没有这一步成本时，策略会在一回合里把 40 次决策全花在站位上调来调去：实测 C2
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
fn c1_mix_ratio_is_honored() {
    let mut sampler = MixSampler::new(0.3);
    let mut c1 = 0usize;
    const ROUNDS: usize = 1000;
    for _ in 0..ROUNDS {
        if sampler.pick() == EnvMix::C1 {
            c1 += 1;
        }
    }
    let ratio = c1 as f32 / ROUNDS as f32;
    assert!((ratio - 0.3).abs() <= 0.02, "C1 占比应为 0.3，实际 {ratio}");
}

#[test]
fn train_c2_runs_a_short_budget_and_returns_weights() {
    let catalog = tiny_catalog();
    let cfg = C2Config {
        episodes: 2,
        batch_episodes: 2,
        c1_mix: 0.0,
        league_size: 2,
        snapshot_every: 1,
        seeds: 0..64,
        seed: 3,
        model: small_model(),
        ..C2Config::default()
    };
    let output = train_c2(&catalog, &[], None, None, &cfg).expect("C2 训练");
    assert_eq!(output.episodes, 2);
    assert!(!output.weights.tensors.is_empty(), "产出权重");
    assert!(
        (1.0..=8.0).contains(&output.mean_placement),
        "名次均值应在 1..=8：{}",
        output.mean_placement
    );
}

/// 长时间训练要在训练中把权重落盘：崩了还能从最近的检查点接着评测。
#[test]
fn training_writes_periodic_checkpoints() {
    let catalog = tiny_catalog();
    let dir = std::env::temp_dir().join(format!("c2-checkpoints-{}", std::process::id()));
    let cfg = C2Config {
        episodes: 2,
        batch_episodes: 1,
        c1_mix: 0.0,
        league_size: 2,
        snapshot_every: 1,
        seeds: 0..64,
        seed: 3,
        checkpoint_dir: Some(dir.clone()),
        checkpoint_every: 1,
        model: small_model(),
        ..C2Config::default()
    };

    train_c2(&catalog, &[], None, None, &cfg).expect("C2 训练");

    let mut steps: Vec<String> = std::fs::read_dir(&dir)
        .expect("检查点目录应存在")
        .map(|entry| {
            entry
                .expect("目录项")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    steps.sort();
    assert_eq!(steps.len(), 2, "每批次一个检查点，实际 {steps:?}");
    for step in &steps {
        assert!(
            dir.join(step).join(WEIGHTS_FILE).is_file(),
            "检查点 {step} 应有 deploy.safetensors"
        );
    }

    std::fs::remove_dir_all(&dir).expect("清理");
}

/// 一轮更新必须收下该轮所有 C2 局的轨迹。
///
/// 曾经 `traces` 在一轮里共享、每局开局被重置，8 局一轮时只有最后一局的样本
/// 进入更新，其余被静默丢弃；这里用「8 局一轮 vs 1 局一轮的决策条数」把它钉住。
#[test]
fn every_c2_episode_in_a_batch_contributes_transitions() {
    let catalog = tiny_catalog();
    let base = C2Config {
        c1_mix: 0.0,
        league_size: 2,
        seeds: 0..64,
        seed: 5,
        model: small_model(),
        ..C2Config::default()
    };
    let one = train_c2(
        &catalog,
        &[],
        None,
        None,
        &C2Config {
            episodes: 1,
            batch_episodes: 1,
            ..base.clone()
        },
    )
    .expect("1 局训练");
    let eight = train_c2(
        &catalog,
        &[],
        None,
        None,
        &C2Config {
            episodes: 8,
            batch_episodes: 8,
            ..base
        },
    )
    .expect("8 局训练");

    assert!(one.transitions > 0, "单局训练应有样本");
    assert!(
        eight.transitions > 4 * one.transitions,
        "8 局一轮的样本应远多于 1 局：{} vs {}",
        eight.transitions,
        one.transitions
    );
}

/// C1 批次必须逐轮重置：跨轮累加会把历史 C1 局连同旧 logps 反复训练，
/// 总样本量按轮数平方增长，后期更新会被 C1 主导。
#[test]
fn c1_batch_resets_between_updates() {
    use ai_train::data_c0::BoardSample;
    use rule_engine::state::MinionInstance;

    let catalog = tiny_catalog();
    let card = catalog
        .cards
        .values()
        .find(|card| card.in_shop_pool)
        .expect("卡表应有可购买卡")
        .id
        .clone();
    let hero = catalog.heroes.keys().next().expect("英雄").clone();
    let distribution = vec![BoardSample {
        hero,
        playstyles: rule_engine::playstyles::draw(0)
            .iter()
            .fold(0u16, |mask, playstyle| {
                let bit = rule_engine::data::Playstyle::ALL
                    .iter()
                    .position(|candidate| candidate.id() == playstyle.id())
                    .expect("玩法位");
                mask | (1 << bit)
            }),
        board: vec![MinionInstance::new(&catalog, 1, &card, false)],
    }];
    let base = C2Config {
        c1_mix: 1.0,
        league_size: 2,
        seeds: 0..64,
        seed: 5,
        model: small_model(),
        ..C2Config::default()
    };
    let one = train_c2(
        &catalog,
        &distribution,
        None,
        None,
        &C2Config {
            episodes: 8,
            batch_episodes: 8,
            ..base.clone()
        },
    )
    .expect("一轮 C1 训练");
    let two = train_c2(
        &catalog,
        &distribution,
        None,
        None,
        &C2Config {
            episodes: 16,
            batch_episodes: 8,
            ..base
        },
    )
    .expect("两轮 C1 训练");

    assert!(one.transitions > 0, "C1 训练应有样本");
    assert!(
        two.transitions < one.transitions * 5 / 2,
        "两轮样本应约为单轮的两倍；若接近三倍说明 C1 批次跨轮累加：{} vs {}",
        two.transitions,
        one.transitions
    );
}
