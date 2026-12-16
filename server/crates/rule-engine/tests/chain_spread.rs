//! 链式传播（ChainSpread）：进击对敌方行、亡语对己方行逐跳结算。

mod common;

use common::{categories_for, effects_of, minion, test_catalog, test_playstyles};
use rule_engine::combat::{CombatLog, CombatSetup, simulate_with};
use rule_engine::data::{Card, CardType, Catalog, Playstyle, Skill};
use rule_engine::engine::Engine;
use rule_engine::rng::RngStreams;

/// 带玩法、关键词与一个效果技能的测试卡。
fn add_card(
    catalog: &mut Catalog,
    id: &str,
    attack: i32,
    health: i32,
    play: Playstyle,
    keywords: &[&str],
    effects: &str,
) {
    let mut skill_ids = Vec::new();
    for (index, keyword) in keywords.iter().enumerate() {
        let skill_id = format!("{id}-keyword-{index}");
        skill_ids.push(catalog.insert_skill(Skill {
            id: skill_id,
            keyword: Some((*keyword).to_string()),
            effects: effects_of("[]"),
            cost: None,
            uses_per_turn: None,
            absorb: None,
            kind: None,
        }));
    }
    if effects != "[]" {
        let effect_id = catalog.insert_skill(Skill {
            id: format!("{id}-skill"),
            keyword: None,
            effects: effects_of(effects),
            cost: None,
            uses_per_turn: None,
            absorb: None,
            kind: None,
        });
        skill_ids.push(effect_id);
    }
    catalog.cards.insert(
        id.to_string(),
        Card {
            id: id.to_string(),
            card_type: CardType::Minion,
            in_shop_pool: true,
            enabled: true,
            aura_core: false,
            taxon: "hominidae".to_string(),
            categories: categories_for(play),
            subtype: None,
            level: 1,
            era: None,
            attack: Some(attack),
            health: Some(health),
            skills: skill_ids,
            cost: Some(1),
        },
    );
}

fn rng() -> RngStreams {
    RngStreams::from_seed([19u8; 32])
}

fn final_minion(log: &CombatLog, side: usize, index: usize) -> &rule_engine::state::MinionInstance {
    let board = if side == 0 {
        &log.attacker_final
    } else {
        &log.defender_final
    };
    &board[index]
}

const ATTACK_CHAIN: &str =
    "OnAttack|ChainSpread|enemy:chain:!playstyle=machine|layers=1,layerDelta=0,damage=1";
const DEATH_CHAIN: &str =
    "OnDeath|ChainSpread|friendly:chain:!playstyle=machine|layers=1,layerDelta=0,attack=2";

/// 进击链从受击目标向右传播；机械阻断，不叠层也不受伤。
#[test]
fn attack_chain_spreads_right_and_stops_at_machine() {
    let mut catalog = test_catalog();
    add_card(
        &mut catalog,
        "plaguer",
        1,
        1,
        Playstyle::Virus,
        &[],
        ATTACK_CHAIN,
    );
    add_card(
        &mut catalog,
        "host-a",
        10,
        10,
        Playstyle::Mammal,
        &["taunt"],
        "[]",
    );
    add_card(&mut catalog, "host-b", 10, 10, Playstyle::Mammal, &[], "[]");
    add_card(&mut catalog, "robot", 10, 10, Playstyle::Machine, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());

    let attacker = minion(&engine.catalog, 1, "plaguer");
    let defenders = vec![
        minion(&engine.catalog, 2, "host-a"),
        minion(&engine.catalog, 3, "host-b"),
        minion(&engine.catalog, 4, "robot"),
    ];

    let log = simulate_with(
        &engine,
        &[attacker],
        &defenders,
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert_eq!(final_minion(&log, 1, 0).contagion, 1);
    assert_eq!(final_minion(&log, 1, 0).stats.health.current, 8);
    assert_eq!(final_minion(&log, 1, 1).contagion, 1);
    assert_eq!(final_minion(&log, 1, 1).stats.health.current, 9);
    assert_eq!(final_minion(&log, 1, 2).contagion, 0);
    assert_eq!(final_minion(&log, 1, 2).stats.health.current, 10);
}

/// 起点不匹配筛选项时整条链不生效。
#[test]
fn attack_chain_on_machine_does_nothing() {
    let mut catalog = test_catalog();
    add_card(
        &mut catalog,
        "plaguer",
        1,
        1,
        Playstyle::Virus,
        &[],
        ATTACK_CHAIN,
    );
    add_card(
        &mut catalog,
        "robot",
        10,
        10,
        Playstyle::Machine,
        &["taunt"],
        "[]",
    );
    add_card(
        &mut catalog,
        "host-a",
        10,
        10,
        Playstyle::Mammal,
        &["taunt"],
        "[]",
    );
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());

    let attacker = minion(&engine.catalog, 1, "plaguer");
    let defenders = vec![
        minion(&engine.catalog, 2, "robot"),
        minion(&engine.catalog, 3, "host"),
    ];

    let log = simulate_with(
        &engine,
        &[attacker],
        &defenders,
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert_eq!(final_minion(&log, 1, 0).contagion, 0);
    assert_eq!(final_minion(&log, 1, 1).contagion, 0);
}

/// 攻击力为 0 的携带者仍会在攻击时触发链。
#[test]
fn attack_chain_triggers_with_zero_attack() {
    let mut catalog = test_catalog();
    add_card(
        &mut catalog,
        "plaguer",
        0,
        1,
        Playstyle::Virus,
        &[],
        ATTACK_CHAIN,
    );
    add_card(&mut catalog, "striker", 1, 10, Playstyle::Mammal, &[], "[]");
    add_card(&mut catalog, "host", 10, 20, Playstyle::Mammal, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());

    let attackers = vec![
        minion(&engine.catalog, 1, "plaguer"),
        minion(&engine.catalog, 2, "striker"),
    ];
    let defender = minion(&engine.catalog, 3, "host");

    let log = simulate_with(
        &engine,
        &attackers,
        &[defender],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    // 首跳由 0 攻携带者触发：1 层传染与 1 点链伤害。
    assert_eq!(final_minion(&log, 1, 0).contagion, 1);
    assert_eq!(final_minion(&log, 1, 0).stats.health.current, 18);
}

/// 护盾抵消链式伤害，但目标仍获得传染层数。
#[test]
fn attack_chain_damage_is_absorbed_by_shield() {
    let mut catalog = test_catalog();
    add_card(
        &mut catalog,
        "plaguer",
        1,
        1,
        Playstyle::Virus,
        &[],
        ATTACK_CHAIN,
    );
    add_card(
        &mut catalog,
        "host-a",
        10,
        10,
        Playstyle::Mammal,
        &["taunt"],
        "[]",
    );
    add_card(
        &mut catalog,
        "shielded",
        10,
        10,
        Playstyle::Mammal,
        &["divine_shield"],
        "[]",
    );
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());

    let attacker = minion(&engine.catalog, 1, "plaguer");
    let defenders = vec![
        minion(&engine.catalog, 2, "host-a"),
        minion(&engine.catalog, 3, "shielded"),
    ];

    let log = simulate_with(
        &engine,
        &[attacker],
        &defenders,
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    // 主伤害落在最左侧 host-a；链传导到护盾随从时整跳伤害被抵消。
    assert_eq!(final_minion(&log, 1, 0).contagion, 1);
    assert_eq!(final_minion(&log, 1, 0).stats.health.current, 8);
    assert_eq!(final_minion(&log, 1, 1).contagion, 1);
    assert_eq!(final_minion(&log, 1, 1).stats.health.current, 10);
}

/// 层数逐跳减少，降到 0 后停止，不再影响后续目标。
#[test]
fn attack_chain_stops_when_layers_reach_zero() {
    let mut catalog = test_catalog();
    add_card(
        &mut catalog,
        "decayer",
        1,
        1,
        Playstyle::Virus,
        &[],
        "OnAttack|ChainSpread|enemy:chain:!playstyle=machine|layers=2,layerDelta=-1,damage=1",
    );
    add_card(
        &mut catalog,
        "host-a",
        10,
        10,
        Playstyle::Mammal,
        &["taunt"],
        "[]",
    );
    add_card(&mut catalog, "host-b", 10, 10, Playstyle::Mammal, &[], "[]");
    add_card(&mut catalog, "host-c", 10, 10, Playstyle::Mammal, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());

    let attacker = minion(&engine.catalog, 1, "decayer");
    let defenders = vec![
        minion(&engine.catalog, 2, "host-a"),
        minion(&engine.catalog, 3, "host-b"),
        minion(&engine.catalog, 4, "host-c"),
    ];

    let log = simulate_with(
        &engine,
        &[attacker],
        &defenders,
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert_eq!(final_minion(&log, 1, 0).contagion, 2);
    assert_eq!(final_minion(&log, 1, 0).stats.health.current, 8);
    assert_eq!(final_minion(&log, 1, 1).contagion, 1);
    assert_eq!(final_minion(&log, 1, 1).stats.health.current, 9);
    // 第三跳层数为 0，直接停止：不叠层、不受伤。
    assert_eq!(final_minion(&log, 1, 2).contagion, 0);
    assert_eq!(final_minion(&log, 1, 2).stats.health.current, 10);
}

/// 金色：基础层数、层数增减与基础伤害全部 ×2。
#[test]
fn golden_chain_doubles_layers_and_damage() {
    let mut catalog = test_catalog();
    add_card(
        &mut catalog,
        "plaguer",
        1,
        1,
        Playstyle::Virus,
        &[],
        ATTACK_CHAIN,
    );
    add_card(
        &mut catalog,
        "host-a",
        10,
        10,
        Playstyle::Mammal,
        &["taunt"],
        "[]",
    );
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());

    let mut attacker = minion(&engine.catalog, 1, "plaguer");
    attacker.golden = true;
    let defender = minion(&engine.catalog, 2, "host-a");

    let log = simulate_with(
        &engine,
        &[attacker],
        &[defender],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert_eq!(final_minion(&log, 1, 0).contagion, 2);
    assert_eq!(final_minion(&log, 1, 0).stats.health.current, 7);
}

/// 亡语链从死亡随从右侧第一个随从开始，叠层并永久加攻。
#[test]
fn death_chain_starts_right_of_source_and_buffs_attack() {
    let mut catalog = test_catalog();
    add_card(
        &mut catalog,
        "bomber",
        1,
        1,
        Playstyle::Bacteria,
        &[],
        DEATH_CHAIN,
    );
    add_card(
        &mut catalog,
        "friend-a",
        0,
        10,
        Playstyle::Bacteria,
        &[],
        "[]",
    );
    add_card(
        &mut catalog,
        "friend-b",
        0,
        10,
        Playstyle::Bacteria,
        &[],
        "[]",
    );
    add_card(&mut catalog, "killer", 10, 20, Playstyle::Mammal, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());

    let bombers = vec![
        minion(&engine.catalog, 1, "bomber"),
        minion(&engine.catalog, 2, "friend-a"),
        minion(&engine.catalog, 3, "friend-b"),
    ];
    let defenders = vec![minion(&engine.catalog, 4, "killer")];

    let log = simulate_with(
        &engine,
        &bombers,
        &defenders,
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert!(log.attacker_final[0].stats.health.current <= 0);
    assert_eq!(log.attacker_final[1].contagion, 1);
    assert_eq!(log.attacker_final[1].stats.attack.current, 2);
    assert_eq!(log.attacker_final[2].contagion, 1);
    // 第二跳在上一跳一半的范围内随机，可能是 2 或 3。
    assert!((2..=3).contains(&log.attacker_final[2].stats.attack.current));
}

/// 亡语携带者右侧没有存活随从时不产生任何效果。
#[test]
fn death_chain_with_no_right_neighbor_does_nothing() {
    let mut catalog = test_catalog();
    add_card(
        &mut catalog,
        "friend",
        0,
        10,
        Playstyle::Bacteria,
        &[],
        "[]",
    );
    add_card(
        &mut catalog,
        "bomber",
        1,
        1,
        Playstyle::Bacteria,
        &[],
        DEATH_CHAIN,
    );
    add_card(&mut catalog, "killer", 10, 20, Playstyle::Mammal, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());

    let attackers = vec![
        minion(&engine.catalog, 1, "friend"),
        minion(&engine.catalog, 2, "bomber"),
    ];
    let defenders = vec![minion(&engine.catalog, 3, "killer")];

    let log = simulate_with(
        &engine,
        &attackers,
        &defenders,
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert_eq!(log.attacker_final[0].contagion, 0);
    assert_eq!(log.attacker_final[0].stats.attack.current, 0);
}

/// 潜行目标不会被单体选目标选中，但链式传播仍按站位命中。
#[test]
fn chain_hits_stealth_target() {
    let mut catalog = test_catalog();
    add_card(
        &mut catalog,
        "plaguer",
        1,
        1,
        Playstyle::Virus,
        &[],
        ATTACK_CHAIN,
    );
    add_card(
        &mut catalog,
        "host-a",
        10,
        10,
        Playstyle::Mammal,
        &["taunt"],
        "[]",
    );
    add_card(
        &mut catalog,
        "host-b",
        10,
        10,
        Playstyle::Mammal,
        &["stealth"],
        "[]",
    );
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());

    let attacker = minion(&engine.catalog, 1, "plaguer");
    let defenders = vec![
        minion(&engine.catalog, 2, "host-a"),
        minion(&engine.catalog, 3, "host-b"),
    ];

    let log = simulate_with(
        &engine,
        &[attacker],
        &defenders,
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert_eq!(final_minion(&log, 1, 1).contagion, 1);
}

/// 首跳击杀不影响后续右侧目标继续结算。
#[test]
fn chain_continues_after_first_target_dies() {
    let mut catalog = test_catalog();
    add_card(
        &mut catalog,
        "plaguer",
        1,
        10,
        Playstyle::Virus,
        &[],
        "OnAttack|ChainSpread|enemy:chain:!playstyle=machine|layers=1,layerDelta=0,damage=9",
    );
    add_card(
        &mut catalog,
        "host-a",
        1,
        1,
        Playstyle::Mammal,
        &["taunt"],
        "[]",
    );
    add_card(&mut catalog, "host-b", 1, 1, Playstyle::Mammal, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());

    let attacker = minion(&engine.catalog, 1, "plaguer");
    let defenders = vec![
        minion(&engine.catalog, 2, "host-a"),
        minion(&engine.catalog, 3, "host-b"),
    ];

    let log = simulate_with(
        &engine,
        &[attacker],
        &defenders,
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert_eq!(final_minion(&log, 1, 0).contagion, 1);
    assert_eq!(final_minion(&log, 1, 1).contagion, 1);
    assert!(final_minion(&log, 1, 0).stats.health.current <= 0);
    assert!(final_minion(&log, 1, 1).stats.health.current <= 0);
}
