use std::path::PathBuf;

use ai_core::{Action, ActionFeatures, CardIndex, OBS_DIM, Observation};
use ai_model::{ModelConfig, Weights, board_value, forward, forward_hero, forward_scored};
use rule_engine::data::Catalog;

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

fn zero_obs() -> Observation {
    Observation::default()
}

fn test_config(hidden: usize) -> ModelConfig {
    ModelConfig {
        obs_dim: OBS_DIM,
        card_emb: 1,
        hidden,
        layers: 1,
    }
}

/// 构造一份骨架张量全零的权重：卡/英雄/技能表按给定数量置零。
fn zeros(cfg: &ModelConfig, cards: usize, heroes: usize, skills: usize) -> Weights {
    let mut weights = Weights {
        tensors: Default::default(),
        card_count: cards,
        hero_count: heroes,
        skill_count: skills,
    };
    weights.set("card.emb", vec![0.0; cards * cfg.card_emb]);
    weights.set("hero.emb", vec![0.0; heroes * cfg.card_emb]);
    weights.set("skill.emb", vec![0.0; skills * cfg.card_emb]);
    let mut input = cfg.obs_dim;
    for layer in 0..cfg.layers {
        weights.set(
            &format!("trunk.{layer}.weight"),
            vec![0.0; cfg.hidden * input],
        );
        weights.set(&format!("trunk.{layer}.bias"), vec![0.0; cfg.hidden]);
        weights.set(&format!("trunk_norm.{layer}.weight"), vec![1.0; cfg.hidden]);
        weights.set(&format!("trunk_norm.{layer}.bias"), vec![0.0; cfg.hidden]);
        input = cfg.hidden;
    }
    let hidden = cfg.hidden;
    let token = cfg.candidate_token();
    weights.set("cand.0.weight", vec![0.0; hidden * token]);
    weights.set("cand.0.bias", vec![0.0; hidden]);
    for name in ["q", "k", "v", "o"] {
        weights.set(&format!("attn.{name}.weight"), vec![0.0; hidden * hidden]);
        weights.set(&format!("attn.{name}.bias"), vec![0.0; hidden]);
    }
    weights.set("attn.ln.weight", vec![1.0; hidden]);
    weights.set("attn.ln.bias", vec![0.0; hidden]);
    weights.set(
        "kind.weight",
        vec![0.0; ai_core::ACTION_KIND_SLOTS * hidden],
    );
    weights.set("kind.bias", vec![0.0; ai_core::ACTION_KIND_SLOTS]);
    weights.set("group.0.weight", vec![0.0; hidden * hidden]);
    weights.set("group.0.bias", vec![0.0; hidden]);
    weights.set("group.1.weight", vec![0.0; hidden]);
    weights.set("group.1.bias", vec![0.0]);
    weights.set("value.0.weight", vec![0.0; hidden * hidden]);
    weights.set("value.0.bias", vec![0.0; hidden]);
    weights.set("value.1.weight", vec![0.0; hidden]);
    weights.set("value.1.bias", vec![0.0]);
    let hero_inner = cfg.card_emb + hidden;
    weights.set("hero_head.0.weight", vec![0.0; hidden * hero_inner]);
    weights.set("hero_head.0.bias", vec![0.0; hidden]);
    weights.set("hero_head.1.weight", vec![0.0; hidden]);
    weights.set("hero_head.1.bias", vec![0.0]);
    weights
}

/// 把骨架权重填成确定性的非零值：层归一化缩放置 1，其余取 [-0.1, 0.1]。
fn pseudo(cfg: &ModelConfig, weights: &mut Weights) {
    let hidden = cfg.hidden;
    for (name, values) in weights.tensors.iter_mut() {
        if name == "attn.ln.weight" {
            values.fill(1.0);
            continue;
        }
        if name == "attn.ln.bias"
            || name.ends_with(".bias") && values.len() == hidden
            || name == "kind.bias"
        {
            for (position, value) in values.iter_mut().enumerate() {
                *value = (position as f32 - 7.0) / 200.0;
            }
            continue;
        }
        for (position, value) in values.iter_mut().enumerate() {
            let mixed = (position as u64 + 1).wrapping_mul(2654435761) + name.len() as u64;
            *value = ((mixed % 2001) as f32 - 1000.0) / 10_000.0;
        }
    }
}

fn softmax(values: &[f32]) -> Vec<f32> {
    let max = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let exp: Vec<f32> = values.iter().map(|value| (value - max).exp()).collect();
    let total: f32 = exp.iter().sum();
    exp.into_iter().map(|value| value / total).collect()
}

#[test]
fn known_weights_produce_known_logits() {
    let cfg = test_config(4);
    let mut weights = zeros(&cfg, 4, 2, 2);
    // 主干权重全零，观测不影响主干；LayerNorm 缩放置零，输出只剩 beta：输出 relu([1, 0, 0, 0])。
    weights.set("trunk_norm.0.weight", vec![0.0; 4]);
    weights.set("trunk_norm.0.bias", vec![1.0, 0.0, 0.0, 0.0]);
    // 候选 token：[实体, 目标, 技能, 英雄, 数值 40, 主干 4]。
    let token = cfg.candidate_token();
    let mut cand_w = vec![0.0; 4 * token];
    cand_w[4 + usize::from(Action::Reroll.kind_index())] = 1.0;
    cand_w[token + 4 + usize::from(Action::End.kind_index())] = 1.0;
    weights.set("cand.0.weight", cand_w);
    // 层归一化权重置零 → 注意力分支输入全 0，输出只剩残差，隔离出头部权重。
    weights.set("attn.ln.weight", vec![0.0; 4]);
    weights.set(
        "group.0.weight",
        vec![
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
    );
    weights.set("group.1.weight", vec![1.0, 0.0, 0.0, 0.0]);
    let mut kind_bias = vec![0.0; ai_core::ACTION_KIND_SLOTS];
    kind_bias[usize::from(Action::Reroll.kind_index())] = 10.0;
    weights.set("kind.bias", kind_bias);
    weights.set(
        "value.0.weight",
        vec![
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
    );
    weights.set("value.1.weight", vec![1.0, 1.0, 1.0, 1.0]);

    let features = vec![
        ActionFeatures::of(&Action::Reroll),
        ActionFeatures::of(&Action::End),
    ];
    let (logits, value) = forward(&weights, &cfg, &zero_obs(), &features).expect("前向");
    // 候选 logit 是层级 log 概率：softmax 后等于「类别概率 × 组内概率」。
    let probabilities = softmax(&logits);
    // 两个候选各属不同类别，组内只有自己：概率全由类别头决定。
    let expected_first = 1.0 / (1.0 + (-10.0f32).exp());
    assert!(
        (probabilities[0] - expected_first).abs() < 1e-5,
        "第一个候选概率 {} 与期望 {expected_first} 不符",
        probabilities[0]
    );
    assert!((probabilities[1] - (1.0 - expected_first)).abs() < 1e-5);
    assert_eq!(value, 1.0);
}

#[test]
fn empty_candidates_still_produce_value() {
    let cfg = test_config(4);
    let mut weights = zeros(&cfg, 4, 2, 2);
    // LayerNorm 缩放置零，主干输出只剩 beta：relu([1, 2, 3, 4])。
    weights.set("trunk_norm.0.weight", vec![0.0; 4]);
    weights.set("trunk_norm.0.bias", vec![1.0, 2.0, 3.0, 4.0]);
    weights.set("value.0.weight", {
        let mut identity = vec![0.0; 16];
        for row in 0..4 {
            identity[row * 5] = 1.0;
        }
        identity
    });
    weights.set("value.1.weight", vec![1.0, 1.0, 1.0, 1.0]);
    let (logits, value) = forward(&weights, &cfg, &zero_obs(), &[]).expect("前向");
    assert!(logits.is_empty());
    assert_eq!(value, 10.0);
}

#[test]
fn out_of_range_embedding_index_is_error() {
    let cfg = test_config(4);
    let weights = zeros(&cfg, 4, 2, 2);
    let mut features = ActionFeatures::of(&Action::Reroll);
    features.card = 99;
    assert!(forward(&weights, &cfg, &zero_obs(), &[features]).is_err());
}

/// 估值前向必须读取 `Observation.hero` 对应的 `hero.emb` 行：
/// 固定观测、只改英雄嵌入时价值变化；没有英雄时等价于零嵌入。
#[test]
fn board_value_depends_on_observation_hero_embedding() {
    let cfg = test_config(4); // card_emb = 1, hidden = 4。
    let mut weights = zeros(&cfg, 4, 2, 2);
    // LayerNorm 的缩放项置零，主干输出只剩 beta，便于手算 1+2+3+4。
    weights.set("trunk_norm.0.weight", vec![0.0; 4]);
    weights.set("trunk_norm.0.bias", vec![1.0, 2.0, 3.0, 4.0]);
    weights.set("trunk.0.bias", vec![1.0, 2.0, 3.0, 4.0]);
    weights.set(
        "value.0.weight",
        vec![
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
    );
    weights.set("value.0.bias", vec![0.0; 4]);
    weights.set("value.1.weight", vec![1.0; 4]);
    weights.set("value.1.bias", vec![0.0]);

    let hero_zero = Observation {
        hero: 0,
        ..Observation::default()
    };
    let hero_one = Observation {
        hero: 1,
        ..Observation::default()
    };
    let no_hero = Observation {
        hero: -1,
        ..Observation::default()
    };

    // 两张英雄嵌入都是零：基线为 1+2+3+4。
    let base = board_value(&weights, &cfg, &hero_zero).expect("价值");
    assert_eq!(base, 10.0);
    assert_eq!(board_value(&weights, &cfg, &hero_one).expect("价值"), base);
    assert_eq!(board_value(&weights, &cfg, &no_hero).expect("价值"), base);

    // 只给英雄 0 的第 0 维（card_emb=1）加 1：价值应恰好加 1。
    weights.set("hero.emb", vec![1.0, 0.0]);
    let changed = board_value(&weights, &cfg, &hero_zero).expect("价值");
    assert!((changed - (base + 1.0)).abs() < 1e-5, "got {changed}");
    assert_eq!(
        board_value(&weights, &cfg, &hero_one).expect("价值"),
        base,
        "只改英雄 0 的嵌入不能影响英雄 1"
    );
    assert_eq!(
        board_value(&weights, &cfg, &no_hero).expect("价值"),
        base,
        "没有英雄时不得读取嵌入表"
    );
}

/// 缺少 `hero.emb` 的局部权重仍要能算价值：ai-train 的塑形测试只造主干与
/// 价值头。英雄项缺失时按零嵌入处理。
#[test]
fn board_value_tolerates_missing_hero_table() {
    let cfg = test_config(4);
    let mut weights = zeros(&cfg, 4, 2, 2);
    weights.tensors.remove("hero.emb");
    weights.hero_count = 0;

    let obs = Observation {
        hero: 0,
        ..Observation::default()
    };
    let value = board_value(&weights, &cfg, &obs).expect("缺少英雄表时仍应前向");
    assert!(value.is_finite(), "value {value}");
}

#[test]
fn weights_round_trip_and_reject_catalog_mismatch() {
    let cfg = ModelConfig {
        obs_dim: OBS_DIM,
        card_emb: 2,
        hidden: 4,
        layers: 2,
    };
    let mut weights = zeros(&cfg, 8, 3, 5);
    weights.set("cand.0.bias", vec![0.1, 0.2, 0.3, 0.4]);

    let path: PathBuf = std::env::temp_dir().join(format!("ai-model-{}", std::process::id()));
    let manifest = path.join("deploy.safetensors");
    weights.save(&manifest).expect("保存");
    let loaded = Weights::load(&manifest).expect("加载");
    assert_eq!(loaded, weights);

    let index = CardIndex::build(&catalog());
    assert!(loaded.validate(&index).is_err(), "卡表数量不同必须拒绝");

    std::fs::remove_dir_all(&path).expect("清理");
}

#[test]
fn hero_head_scores_candidates_independently() {
    let cfg = test_config(4);
    let mut weights = zeros(&cfg, 4, 2, 2);
    // LayerNorm 缩放置零，主干输出只剩 beta：relu([1, 0, 0, 0])。
    weights.set("trunk_norm.0.weight", vec![0.0; 4]);
    weights.set("trunk_norm.0.bias", vec![1.0, 0.0, 0.0, 0.0]);
    // 英雄嵌入：0 → 1.0，1 → 2.0。
    weights.set("hero.emb", vec![1.0, 2.0]);
    // 英雄头输入 [嵌入 1, 主干 4] = 5 维；只取前两维。
    let mut head = vec![0.0; 4 * 5];
    head[0] = 1.0;
    head[5 + 1] = 1.0;
    weights.set("hero_head.0.weight", head);
    weights.set("hero_head.1.weight", vec![1.0, 1.0, 0.0, 0.0]);
    let logits = forward_hero(&weights, &cfg, &zero_obs(), &[0, 1]).expect("英雄头");
    assert_eq!(logits, vec![2.0, 3.0]);
}

/// 选英雄走独立的 `hero_head`（设计 D2）：只改英雄头的参数，PickHero 候选的
/// logit 必须跟着变，否则说明选英雄仍然走的是通用候选头。
#[test]
fn pick_hero_candidates_are_scored_by_the_hero_head() {
    let cfg = test_config(4);
    let obs = zero_obs();
    let candidates: Vec<ActionFeatures> = (1..=4)
        .map(|hero: i32| {
            let mut features = ActionFeatures::of(&Action::PickHero {
                hero: format!("hero-{hero}"),
            });
            features.hero = hero;
            features
        })
        .collect();

    let weights = zeros(&cfg, 8, 8, 2);
    let (base, _) = forward(&weights, &cfg, &obs, &candidates).expect("前向");

    let mut changed = weights.clone();
    changed.set("hero_head.1.bias", vec![5.0]);
    let (after, _) = forward(&changed, &cfg, &obs, &candidates).expect("前向");

    assert_ne!(
        base, after,
        "PickHero 的 logit 应由 hero_head 决定，改 hero_head 必须改变结果"
    );
}

/// 两层动作头的分解概率必须与「类别 logit + 组内 logit」的平坦 softmax 一致：
/// `p(cand) = softmax(kind)[k] · softmax(group over k)[cand]`，容差 1e-5。
#[test]
fn kind_and_group_logits_compose_flat_logits() {
    let cfg = test_config(4);
    let mut weights = zeros(&cfg, 4, 2, 2);
    pseudo(&cfg, &mut weights);
    let features = vec![
        ActionFeatures::of(&Action::Reroll),
        ActionFeatures::of(&Action::End),
        ActionFeatures::of(&Action::Reroll),
        ActionFeatures::of(&Action::Upgrade),
    ];
    let scored = forward_scored(&weights, &cfg, &zero_obs(), &features).expect("前向");
    assert_eq!(scored.logits.len(), features.len());
    assert_eq!(scored.groups.len(), features.len());
    assert_eq!(scored.kind_logits.len(), ai_core::ACTION_KIND_SLOTS);

    eprintln!(
        "kind={:?} groups={:?} group={:?} logits={:?}",
        &scored.kind_logits[..6],
        scored.groups,
        scored.group_logits,
        scored.logits
    );
    let flat = softmax(&scored.logits);
    // 候选集就是全部合法动作：类别 softmax 只在出现的类别上归一。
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
    let kind = softmax(&kind_values);
    for candidate in 0..features.len() {
        let group = scored.groups[candidate] as usize;
        assert_eq!(group, usize::from(features[candidate].kind));
        let siblings: Vec<usize> = (0..features.len())
            .filter(|index| usize::from(scored.groups[*index]) == group)
            .collect();
        let group_total: f32 = siblings
            .iter()
            .map(|index| scored.group_logits[*index].exp())
            .sum();
        let slot = present
            .iter()
            .position(|kind| *kind == group)
            .expect("类别在场");
        let expected = kind[slot] * scored.group_logits[candidate].exp() / group_total;
        assert!(
            (flat[candidate] - expected).abs() < 1e-5,
            "候选 {candidate}：平坦概率 {} 与分解概率 {expected} 不一致",
            flat[candidate]
        );
    }
}

/// 具体概率由组内 logit 与类别 logit 共同决定：只改组内头，概率分布必须跟着变。
#[test]
fn group_head_changes_probabilities() {
    let cfg = test_config(4);
    let mut weights = zeros(&cfg, 4, 2, 2);
    // 候选 token 只读位置特征：位置 0 → 0，位置 6 → 1。
    let mut cand = vec![0.0; 4 * cfg.candidate_token()];
    for row in 0..4 {
        cand[row * cfg.candidate_token() + 4 + ai_core::features::FEATURE_POSITION] = 1.0;
    }
    weights.set("cand.0.weight", cand);
    // 隔离注意力：层归一化权重置零，输出只剩残差。
    weights.set("attn.ln.weight", vec![0.0; 4]);
    weights.set("group.0.weight", {
        let mut identity = vec![0.0; 16];
        for row in 0..4 {
            identity[row * 5] = 1.0;
        }
        identity
    });
    weights.set("group.1.weight", vec![1.0, 0.0, 0.0, 0.0]);

    let features = vec![
        ActionFeatures::of(&Action::PlayCard {
            hand: 0,
            position: Some(0),
            target: None,
        }),
        ActionFeatures::of(&Action::PlayCard {
            hand: 0,
            position: Some(6),
            target: None,
        }),
    ];
    let before = softmax(
        &forward_scored(&weights, &cfg, &zero_obs(), &features)
            .expect("前向")
            .logits,
    );
    assert!(
        (before[0] - 0.5).abs() > 0.1,
        "组内 logit 有区分度时概率不应是均分：{before:?}"
    );

    let mut changed = weights.clone();
    changed.set("group.1.weight", vec![0.0; 4]);
    let after = softmax(
        &forward_scored(&changed, &cfg, &zero_obs(), &features)
            .expect("前向")
            .logits,
    );
    assert_ne!(before, after, "组内头必须影响候选概率");
}

/// 注意力让一个候选看到同批其它候选：只加候选、不改其自身特征，其分数也会变化。
#[test]
fn attention_mixes_other_candidates_into_scores() {
    use ai_core::features::{FEATURE_CHOICE, FEATURE_POSITION};

    let cfg = test_config(8);
    let hidden = cfg.hidden;
    let mut weights = zeros(&cfg, 8, 2, 2);
    // 候选 token 由位置/选项两维拼出不均匀向量；偏置保证 ReLU 不把差异抹平。
    let token = cfg.candidate_token();
    let mut cand = vec![0.0; hidden * token];
    let rows = [
        (FEATURE_POSITION, 1.0),
        (FEATURE_CHOICE, 1.0),
        (FEATURE_POSITION, 0.5),
        (FEATURE_CHOICE, 0.5),
        (FEATURE_POSITION, -0.5),
        (FEATURE_CHOICE, -0.5),
        (FEATURE_POSITION, 0.25),
        (FEATURE_CHOICE, 0.25),
    ];
    for (row, (slot, coefficient)) in rows.iter().enumerate() {
        cand[row * token + 4 + slot] = *coefficient;
    }
    weights.set("cand.0.weight", cand);
    weights.set("cand.0.bias", vec![0.5; hidden]);
    // 常数投影会把层归一化后的零均值向量映成零向量，必须用带方向的对角投影。
    let scaled_identity = |scale: f32| {
        let mut matrix = vec![0.0; hidden * hidden];
        for row in 0..hidden {
            matrix[row * (hidden + 1)] = scale;
        }
        matrix
    };
    weights.set("attn.q.weight", scaled_identity(0.5));
    weights.set("attn.k.weight", scaled_identity(0.25));
    weights.set("attn.v.weight", scaled_identity(0.75));
    weights.set("attn.o.weight", scaled_identity(0.5));
    weights.set("group.0.weight", {
        let mut identity = vec![0.0; hidden * hidden];
        for row in 0..hidden {
            identity[row * (hidden + 1)] = 1.0;
        }
        identity
    });
    let mut group_out = vec![0.0; hidden];
    group_out[0] = 1.0;
    weights.set("group.1.weight", group_out);

    let features = |position: f32, choice: f32| {
        let mut features = ActionFeatures::of(&Action::PlayCard {
            hand: 0,
            position: None,
            target: None,
        });
        features.values[FEATURE_POSITION] = position;
        features.values[FEATURE_CHOICE] = choice;
        features
    };
    let single = vec![features(0.2, 0.8)];
    let pair = vec![features(0.2, 0.8), features(0.9, 0.1)];
    let alone = forward_scored(&weights, &cfg, &zero_obs(), &single).expect("前向");
    let mixed = forward_scored(&weights, &cfg, &zero_obs(), &pair).expect("前向");
    assert!(
        (alone.group_logits[0] - mixed.group_logits[0]).abs() > 1e-4,
        "加入另一个候选后，同一候选的组内 logit 应因注意力而改变：{:.9} vs {:.9}",
        alone.group_logits[0],
        mixed.group_logits[0]
    );
}
