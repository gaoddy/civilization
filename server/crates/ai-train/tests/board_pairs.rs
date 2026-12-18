use std::collections::HashSet;

use ai_train::board_pairs::{BoardSample, generate_pairs, pair_seed};
use rule_engine::combat;
use rule_engine::data::Catalog;
use rule_engine::rng::{RngStreams, seed_from_u64};
use rule_engine::state::MinionInstance;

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

/// 与生成器一致的实例编号重排：攻击方从 1 起，防守方从 1001 起。
fn renumber(sample: &BoardSample, base: u64) -> Vec<MinionInstance> {
    sample
        .board
        .iter()
        .enumerate()
        .map(|(index, minion)| {
            let mut minion = minion.clone();
            minion.instance_id = base + index as u64;
            minion
        })
        .collect()
}

#[test]
fn labels_match_combat_simulation() {
    let catalog = catalog();
    // 科学家特性让机器人多打效果牌，5 局的非空棋盘样本降到 79 对；
    // 多跑 1 局维持原有的 >= 80 对覆盖底线。
    let pairs = generate_pairs(&catalog, 6, 2026);
    assert!(pairs.len() >= 80, "样本太少：{}", pairs.len());
    for (index, pair) in pairs.iter().take(100).enumerate() {
        let attacker = renumber(&pair.a, 1);
        let defender = renumber(&pair.b, 1001);
        let mut rng = RngStreams::from_seed(seed_from_u64(pair_seed(2026, index)));
        let log = combat::simulate(&catalog, &attacker, &defender, 0, 1, 0, &mut rng);
        let expected = log.winner.map(|winner| winner == 0);
        assert_eq!(expected, Some(pair.a_wins), "第 {index} 对");
    }
}

#[test]
fn pairs_compare_same_turn_boards_only() {
    let catalog = catalog();
    let pairs = generate_pairs(&catalog, 8, 2026);
    assert!(!pairs.is_empty());
    for (index, pair) in pairs.iter().enumerate() {
        assert_eq!(
            pair.a.turn, pair.b.turn,
            "第 {index} 对跨回合配对：{} vs {}",
            pair.a.turn, pair.b.turn
        );
    }
}

#[test]
fn observation_keeps_sample_turn() {
    let catalog = catalog();
    let index = ai_core::CardIndex::build(&catalog);
    let facts = ai_core::CardFacts::build(&catalog);
    let hero = catalog
        .heroes
        .values()
        .find(|hero| hero.enabled)
        .expect("启用英雄")
        .id
        .clone();
    let sample = BoardSample {
        hero,
        playstyles: 1,
        turn: 15,
        era: 0,
        board: Vec::new(),
    };
    let obs = ai_train::board_pairs::board_observation(&sample, &index, &facts, &catalog);
    assert_eq!(obs.turn, 15, "观测回合应保留样本回合");
    let vector = obs.to_vec();
    assert!(
        (vector[1] - 15.0 / 20.0).abs() < 1e-6,
        "turn 特征 = {}",
        vector[1]
    );
}

#[test]
fn coverage_includes_multiple_heroes_and_playstyles() {
    let catalog = catalog();
    let pairs = generate_pairs(&catalog, 16, 7);
    let heroes: HashSet<&str> = pairs
        .iter()
        .flat_map(|pair| [pair.a.hero.as_str(), pair.b.hero.as_str()])
        .collect();
    let playstyles: HashSet<u16> = pairs
        .iter()
        .flat_map(|pair| [pair.a.playstyles, pair.b.playstyles])
        .collect();
    let enabled: HashSet<&str> = catalog
        .heroes
        .values()
        .filter(|hero| hero.enabled)
        .map(|hero| hero.id.as_str())
        .collect();
    assert!(
        heroes.len() > 8,
        "应覆盖超过固定前 8 个启用英雄：{heroes:?}"
    );
    assert!(
        heroes.iter().all(|hero| enabled.contains(hero)),
        "样本英雄必须是启用英雄：{heroes:?}"
    );
    assert!(
        playstyles.len() >= 10,
        "玩法组合覆盖不足：{} 种",
        playstyles.len()
    );
}

#[test]
fn same_seed_generates_same_pairs() {
    let catalog = catalog();
    let first = generate_pairs(&catalog, 2, 11);
    let second = generate_pairs(&catalog, 2, 11);
    assert_eq!(first, second);
    assert!(!first.is_empty());
}
