//! 进击（OnAttack）：选目标后、主伤害前结算。

mod common;

use common::{categories_for, effects_of, minion, test_catalog, test_playstyles};
use rule_engine::combat::{CombatAction, CombatLog, CombatSetup, keyword_set, simulate_with};
use rule_engine::data::{Card, CardType, Catalog, Playstyle, Skill};
use rule_engine::engine::Engine;
use rule_engine::keyword::Keyword;
use rule_engine::rng::RngStreams;
use rule_engine::state::InstanceId;

/// 带关键词与一个效果技能的测试卡。
fn add_attack_card(
    catalog: &mut Catalog,
    id: &str,
    attack: i32,
    health: i32,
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
    let effect_id = catalog.insert_skill(Skill {
        id: format!("{id}-attack"),
        keyword: None,
        effects: effects_of(effects),
        cost: None,
        uses_per_turn: None,
        absorb: None,
        kind: None,
    });
    skill_ids.push(effect_id);
    catalog.cards.insert(
        id.to_string(),
        Card {
            id: id.to_string(),
            card_type: CardType::Minion,
            in_shop_pool: true,
            enabled: true,
            aura_core: false,
            taxon: "hominidae".to_string(),
            categories: categories_for(Playstyle::Mammal),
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

fn attacks(log: &CombatLog) -> Vec<(InstanceId, InstanceId, i32, bool)> {
    log.actions
        .iter()
        .filter_map(|action| match action {
            CombatAction::Attack {
                attacker,
                target,
                damage,
                blocked,
            } => Some((*attacker, *target, *damage, *blocked)),
            _ => None,
        })
        .collect()
}

/// 进击加攻在选目标之后生效，主伤害使用加攻后的攻击力。
#[test]
fn attack_trigger_bonus_applies_before_main_damage() {
    let mut catalog = test_catalog();
    add_attack_card(
        &mut catalog,
        "striker",
        2,
        8,
        &[],
        "OnAttack|ModifyStats|self|attack=2,duration=combat",
    );
    add_attack_card(&mut catalog, "wall", 0, 4, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());
    let striker = minion(&engine.catalog, 1, "striker");
    let mut wall = minion(&engine.catalog, 2, "wall");
    wall.cannot_attack = true;

    let log = simulate_with(
        &engine,
        &[striker],
        &[wall],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert_eq!(attacks(&log), vec![(1, 2, 4, false)]);
    assert!(log.defender_survivors.is_empty());
}

/// 进击削减目标攻击力，反击按削减后的数值结算。
#[test]
fn attack_trigger_debuff_lowers_counter_damage() {
    let mut catalog = test_catalog();
    add_attack_card(
        &mut catalog,
        "brute",
        5,
        20,
        &[],
        "OnAttack|ModifyStats|target|attack=-2,duration=combat",
    );
    add_attack_card(&mut catalog, "guard", 5, 5, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());
    let brute = minion(&engine.catalog, 1, "brute");
    let guard = minion(&engine.catalog, 2, "guard");

    let log = simulate_with(
        &engine,
        &[brute],
        &[guard],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert_eq!(
        log.attacker_final[0].stats.health.current, 17,
        "5 点反击被削到 3 点"
    );
    assert!(log.defender_survivors.is_empty());
}

/// 进击获得减伤，参与本次反击结算。
#[test]
fn attack_trigger_armor_blocks_counter_damage() {
    let mut catalog = test_catalog();
    add_attack_card(
        &mut catalog,
        "turtle",
        10,
        10,
        &[],
        "OnAttack|GrantKeyword|self|keyword=armor,value=2,duration=combat",
    );
    add_attack_card(&mut catalog, "guard", 5, 5, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());
    let turtle = minion(&engine.catalog, 1, "turtle");
    let guard = minion(&engine.catalog, 2, "guard");

    let log = simulate_with(
        &engine,
        &[turtle],
        &[guard],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert_eq!(
        log.attacker_final[0].stats.health.current, 7,
        "5 点反击被减伤 2"
    );
    assert!(log.defender_survivors.is_empty());
}

/// 连击的两次攻击各自触发一次进击，加攻逐次累积。
#[test]
fn attack_trigger_fires_once_per_windfury_attack() {
    let mut catalog = test_catalog();
    add_attack_card(
        &mut catalog,
        "runner",
        1,
        50,
        &["windfury"],
        "OnAttack|ModifyStats|self|attack=1,duration=combat",
    );
    add_attack_card(&mut catalog, "wall", 0, 100, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());
    let runner = minion(&engine.catalog, 1, "runner");
    let mut wall = minion(&engine.catalog, 2, "wall");
    wall.cannot_attack = true;

    let log = simulate_with(
        &engine,
        &[runner],
        &[wall],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    let damages: Vec<i32> = attacks(&log)
        .iter()
        .map(|attack| attack.2)
        .take(2)
        .collect();
    assert_eq!(damages, vec![2, 3], "第一次 1+1，第二次再 +1");
}

/// 目标被进击击杀：不推 Attack、没有反击，战斗正常结束。
#[test]
fn attack_trigger_kill_cancels_attack() {
    let mut catalog = test_catalog();
    add_attack_card(
        &mut catalog,
        "assassin",
        1,
        10,
        &[],
        "OnAttack|DealDamage|target|amount=99",
    );
    add_attack_card(&mut catalog, "victim", 0, 3, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());
    let assassin = minion(&engine.catalog, 1, "assassin");
    let mut victim = minion(&engine.catalog, 2, "victim");
    victim.cannot_attack = true;

    let log = simulate_with(
        &engine,
        &[assassin],
        &[victim],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert!(attacks(&log).is_empty(), "攻击作废，不记录 Attack");
    assert!(log.defender_survivors.is_empty());
    assert_eq!(log.attacker_survivors, vec![1]);
    assert!(log.action_count < 200, "令牌消耗后战斗应结束，不空转");
}

/// 攻击者被自身进击反噬死亡：本次攻击作废。
#[test]
fn attack_trigger_self_kill_cancels_attack() {
    let mut catalog = test_catalog();
    add_attack_card(
        &mut catalog,
        "berserker",
        5,
        1,
        &[],
        "OnAttack|DealDamage|self|amount=99",
    );
    add_attack_card(&mut catalog, "wall", 0, 100, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());
    let berserker = minion(&engine.catalog, 1, "berserker");
    let mut wall = minion(&engine.catalog, 2, "wall");
    wall.cannot_attack = true;

    let log = simulate_with(
        &engine,
        &[berserker],
        &[wall],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert!(attacks(&log).is_empty());
    assert!(log.attacker_survivors.is_empty());
}

/// 金色进击数值 ×2，且只结算一次。
#[test]
fn golden_attack_trigger_doubles_values() {
    let mut catalog = test_catalog();
    add_attack_card(
        &mut catalog,
        "striker",
        2,
        10,
        &[],
        "OnAttack|ModifyStats|self|attack=2,duration=combat",
    );
    add_attack_card(&mut catalog, "wall", 0, 6, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());
    let mut striker = minion(&engine.catalog, 1, "striker");
    striker.golden = true;
    let mut wall = minion(&engine.catalog, 2, "wall");
    wall.cannot_attack = true;

    let log = simulate_with(
        &engine,
        &[striker],
        &[wall],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert_eq!(attacks(&log), vec![(1, 2, 6, false)], "基础 2 + 金色进击 4");
}

/// 被攻击方带进击时，反击不会触发它。
#[test]
fn counter_does_not_trigger_attack_skill() {
    let mut catalog = test_catalog();
    add_attack_card(&mut catalog, "soldier", 1, 5, &[], "[]");
    add_attack_card(
        &mut catalog,
        "reactor",
        1,
        1,
        &[],
        "OnAttack|ModifyStats|self|attack=5,duration=combat",
    );
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());
    let soldier = minion(&engine.catalog, 1, "soldier");
    let reactor = minion(&engine.catalog, 2, "reactor");

    let log = simulate_with(
        &engine,
        &[soldier],
        &[reactor],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert_eq!(attacks(&log), vec![(1, 2, 1, false)]);
    assert_eq!(
        log.attacker_final[0].stats.health.current, 4,
        "反击只有 1 点"
    );
    assert!(log.defender_survivors.is_empty());
}

/// 进击里的随机效果走战斗随机流，重复运行结果一致。
#[test]
fn attack_trigger_random_effect_is_deterministic() {
    let mut catalog = test_catalog();
    add_attack_card(
        &mut catalog,
        "caster",
        1,
        10,
        &[],
        "OnAttack|DealDamage|enemy:random|amount=2",
    );
    add_attack_card(&mut catalog, "dummy", 0, 5, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());
    let caster = minion(&engine.catalog, 1, "caster");
    let mut first_a = minion(&engine.catalog, 2, "dummy");
    let mut first_b = minion(&engine.catalog, 3, "dummy");
    let mut second_a = minion(&engine.catalog, 2, "dummy");
    let mut second_b = minion(&engine.catalog, 3, "dummy");
    first_a.cannot_attack = true;
    first_b.cannot_attack = true;
    second_a.cannot_attack = true;
    second_b.cannot_attack = true;

    let log_a = simulate_with(
        &engine,
        std::slice::from_ref(&caster),
        &[first_a, first_b],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );
    let log_b = simulate_with(
        &engine,
        &[caster],
        &[second_a, second_b],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert_eq!(log_a, log_b);
    assert!(
        log_a
            .defender_final
            .iter()
            .any(|minion| minion.stats.health.current < 5)
    );
}

/// 第一次攻击被进击取消后，连击第二次攻击照常发起。
#[test]
fn attack_trigger_cancel_keeps_windfury_second_attack() {
    let mut catalog = test_catalog();
    add_attack_card(
        &mut catalog,
        "runner",
        1,
        10,
        &["windfury"],
        "OnAttack|DealDamage|target|amount=1",
    );
    // 嘲讽保证第一次攻击必打 dummy；它被进击击杀后第二次只能打 tough。
    add_attack_card(&mut catalog, "dummy", 0, 1, &["taunt"], "[]");
    add_attack_card(&mut catalog, "tough", 0, 5, &[], "[]");
    let (engine, _) = Engine::new(catalog, [23u8; 32], test_playstyles());
    let runner = minion(&engine.catalog, 1, "runner");
    let mut first = minion(&engine.catalog, 2, "dummy");
    let mut second = minion(&engine.catalog, 3, "tough");
    assert!(
        keyword_set(&engine.catalog, &first).contains(Keyword::Taunt),
        "dummy 应带嘲讽"
    );
    first.cannot_attack = true;
    second.cannot_attack = true;

    let log = simulate_with(
        &engine,
        &[runner],
        &[first, second],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert!(
        attacks(&log).iter().all(|(_, target, _, _)| *target == 3),
        "第一次攻击被取消，不应出现打 dummy 的 Attack"
    );
    assert_eq!(
        attacks(&log).first().copied(),
        Some((1, 3, 1, false)),
        "第二次攻击重新选目标打 tough"
    );
    assert!(log.action_count < 200);
}

/// 「进击：获得传染」是战斗期限的关键词，不是永久叠层：
/// 本次攻击给目标上传染，自身持久层数不增长。
#[test]
fn attack_contagion_grants_keyword_not_layers() {
    let mut catalog = test_catalog();
    add_attack_card(
        &mut catalog,
        "plaguer",
        1,
        5,
        &[],
        "OnAttack|GrantKeyword|self|keyword=contagion,duration=combat",
    );
    add_attack_card(&mut catalog, "wall", 0, 5, &[], "[]");
    let (engine, _) = Engine::new(catalog, [31u8; 32], test_playstyles());
    let attacker = minion(&engine.catalog, 1, "plaguer");
    let mut wall = minion(&engine.catalog, 2, "wall");
    wall.cannot_attack = true;

    let log = simulate_with(
        &engine,
        &[attacker],
        &[wall],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup::default(),
    );

    assert!(
        log.actions
            .iter()
            .any(|action| matches!(action, CombatAction::ContagionApplied { target: 2 })),
        "进击获得的传染应让本次攻击给目标叠 1 层"
    );
    assert_eq!(
        log.attacker_final[0].contagion, 0,
        "进击不应给攻击者写回持久传染层数"
    );
}
