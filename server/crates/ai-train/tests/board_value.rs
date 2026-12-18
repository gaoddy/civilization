#![cfg(feature = "train")]

//! 棋盘估值数据侧：分层切分与留出集校准。
//!
//! 监督训练本身由 Python/MLX（`python -m train.board_value`）承担；这里只验证 Rust
//! 侧读取、切分与校准的口径在任意权重上都能给出有限、可复现的结果。

use ai_core::{CardFacts, CardIndex};
use ai_model::{ModelConfig, Weights};
use ai_train::board_pairs::{BoardPair, BoardSample};
use ai_train::board_value::{BoardValueConfig, calibrate, calibrate_report, split_pairs};
use ai_train::weights_init::seeded_weights;
use rule_engine::data::Catalog;
use rule_engine::state::{MinionInstance, MinionStats};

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

fn minion_card(catalog: &Catalog) -> String {
    catalog
        .cards
        .values()
        .find(|card| card.in_shop_pool && card.enabled && card.attack.is_some())
        .expect("有随从卡")
        .id
        .clone()
}

fn hero_id(catalog: &Catalog) -> String {
    catalog.heroes.keys().next().expect("有英雄").clone()
}

fn board(catalog: &Catalog, hero: &str, playstyles: u16, attack: i32, health: i32) -> BoardSample {
    let card = minion_card(catalog);
    let board = (0..3)
        .map(|index| {
            let mut minion = MinionInstance::new(catalog, index + 1, &card, false);
            minion.stats = MinionStats::new(attack, health);
            minion
        })
        .collect();
    BoardSample {
        hero: hero.to_string(),
        playstyles,
        turn: 0,
        era: 0,
        board,
    }
}

fn pairs(catalog: &Catalog, count: u16) -> Vec<BoardPair> {
    let hero = hero_id(catalog);
    (0..count)
        .map(|playstyles| BoardPair {
            a: board(catalog, &hero, playstyles, 20, 20),
            b: board(catalog, &hero, playstyles, 5, 5),
            a_wins: true,
        })
        .collect()
}

/// 分层切分必须确定、互斥且覆盖全部样本；同一输入两次切分结果一致。
#[test]
fn split_pairs_is_deterministic_and_disjoint() {
    let catalog = catalog();
    let pairs = pairs(&catalog, 10);
    let first = split_pairs(&pairs, 0.2);
    let second = split_pairs(&pairs, 0.2);
    assert_eq!(first.0.len() + first.1.len(), pairs.len(), "切分不得丢样本");
    assert_eq!(first.1.len(), 2, "1/5 留出应取 2 对");
    assert_eq!(
        first.0.len(),
        second.0.len(),
        "同输入两次切分训练集长度应一致"
    );
    assert_eq!(
        first.1.len(),
        second.1.len(),
        "同输入两次切分留出集长度应一致"
    );
    let mut seen: Vec<u16> = first
        .0
        .iter()
        .chain(&first.1)
        .map(|pair| pair.a.playstyles)
        .collect();
    seen.sort_unstable();
    assert_eq!(seen, (0..10).collect::<Vec<u16>>(), "每对只应出现一次");
}

/// 校准只做推理：任意有限权重都应给出 [0, 1] 内的有限 Brier/ECE。
#[test]
fn calibration_is_finite_for_seeded_weights() {
    let catalog = catalog();
    let index = CardIndex::build(&catalog);
    let facts = CardFacts::build(&catalog);
    let pairs = pairs(&catalog, 8);
    let cfg = BoardValueConfig {
        hidden: 8,
        layers: 1,
        card_emb: 1,
        ..BoardValueConfig::default()
    };
    let model = ModelConfig {
        obs_dim: ai_core::OBS_DIM,
        card_emb: cfg.card_emb,
        hidden: cfg.hidden,
        layers: cfg.layers,
    };
    let weights: Weights = seeded_weights(
        &model,
        index.card_count(),
        index.hero_count(),
        index.skill_count(),
        cfg.seed,
    );
    let calibration = calibrate(&weights, &cfg, &index, &catalog, &pairs, false);
    assert!(calibration.brier.is_finite() && (0.0..=1.0).contains(&calibration.brier));
    assert!(calibration.ece.is_finite() && (0.0..=1.0).contains(&calibration.ece));
    // 观测路径必须能用这份权重跑通，避免校准悄悄退化成常数 0.5。
    let obs = ai_train::board_value::board_observation(&pairs[0].a, &index, &facts, &catalog);
    assert!(obs.to_vec().iter().all(|value| value.is_finite()));
}

/// 校准报告：拟合/测量两半互斥覆盖全部有效留出对，温度有限，指标在 [0, 1]。
#[test]
fn calibration_report_splits_fit_and_measure_exclusively() {
    let catalog = catalog();
    let index = CardIndex::build(&catalog);
    let pairs = pairs(&catalog, 64);
    let cfg = BoardValueConfig {
        hidden: 8,
        layers: 1,
        card_emb: 1,
        ..BoardValueConfig::default()
    };
    let model = ModelConfig {
        obs_dim: ai_core::OBS_DIM,
        card_emb: cfg.card_emb,
        hidden: cfg.hidden,
        layers: cfg.layers,
    };
    let weights: Weights = seeded_weights(
        &model,
        index.card_count(),
        index.hero_count(),
        index.skill_count(),
        cfg.seed,
    );
    let report = calibrate_report(&weights, &cfg, &index, &catalog, &pairs, false);
    assert_eq!(
        report.fit_pairs + report.measure_pairs + report.skipped,
        pairs.len(),
        "拟合/测量/跳过必须覆盖全部留出对"
    );
    assert!(report.fit.temperature.is_finite() && report.fit.temperature > 0.0);
    assert!(matches!(
        report.fit.status,
        "ok" | "insufficient" | "degenerate"
    ));
    for calibration in [
        report.raw_full,
        report.measure_raw,
        report.measure_calibrated,
    ] {
        assert!((0.0..=1.0).contains(&calibration.brier));
        assert!((0.0..=1.0).contains(&calibration.ece));
    }
}
