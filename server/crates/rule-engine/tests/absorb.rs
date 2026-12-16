//! 「吸收」关键词：相邻离场、击杀、金色、复生取消与完全吸收。

mod common;

use common::{categories_for, effects_of, setup_with_gold, turn_started};
use rule_engine::combat::{CombatLog, CombatSetup, simulate_with};
use rule_engine::data::{AbsorbConfig, Card, CardType, Playstyle, Skill, SkillId};
use rule_engine::effects::{Duration, TargetRef, Zone};
use rule_engine::engine::Engine;
use rule_engine::intent::Intent;
use rule_engine::rng::RngStreams;
use rule_engine::settle::Pairing;
use rule_engine::state::{HandCard, InstanceId, MinionInstance, Phase, Seat};

fn add_card(
    engine: &mut Engine,
    id: &str,
    attack: i32,
    health: i32,
    keywords: &[&str],
    absorb: Option<AbsorbConfig>,
    effects: &str,
) {
    let mut skill_ids: Vec<SkillId> = Vec::new();
    for (index, keyword) in keywords.iter().enumerate() {
        skill_ids.push(engine.catalog.insert_skill(Skill {
            id: format!("{id}-keyword-{index}"),
            keyword: Some((*keyword).to_string()),
            effects: Vec::new(),
            cost: None,
            uses_per_turn: None,
            absorb: None,
            kind: None,
        }));
    }
    if let Some(config) = absorb {
        skill_ids.push(engine.catalog.insert_skill(Skill {
            id: format!("{id}-absorb"),
            keyword: Some("absorb".to_string()),
            effects: Vec::new(),
            cost: None,
            uses_per_turn: None,
            absorb: Some(config),
            kind: None,
        }));
    }
    if !effects.is_empty() {
        skill_ids.push(engine.catalog.insert_skill(Skill {
            id: format!("{id}-effects"),
            keyword: None,
            effects: effects_of(effects),
            cost: None,
            uses_per_turn: None,
            absorb: None,
            kind: None,
        }));
    }
    engine.catalog.cards.insert(
        id.to_string(),
        Card {
            id: id.to_string(),
            card_type: CardType::Minion,
            in_shop_pool: true,
            enabled: true,
            aura_core: false,
            taxon: "hominidae".to_string(),
            categories: categories_for(Playstyle::Machine),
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

fn absorb(full: bool, adjacent: bool, kill: bool, duration: Duration) -> AbsorbConfig {
    AbsorbConfig {
        duration,
        full,
        adjacent,
        kill,
    }
}

fn minion(catalog: &rule_engine::data::Catalog, id: InstanceId, card_id: &str) -> MinionInstance {
    MinionInstance::new(catalog, id, card_id, false)
}

fn golden_minion(
    catalog: &rule_engine::data::Catalog,
    id: InstanceId,
    card_id: &str,
) -> MinionInstance {
    MinionInstance::new(catalog, id, card_id, true)
}

fn battle(
    engine: &Engine,
    attacker: &[MinionInstance],
    defender: &[MinionInstance],
    first: Seat,
) -> CombatLog {
    simulate_with(
        engine,
        attacker,
        defender,
        0,
        1,
        first,
        &mut RngStreams::from_seed([31u8; 32]),
        CombatSetup::default(),
    )
}

fn final_minion(log: &CombatLog, id: InstanceId) -> &MinionInstance {
    log.attacker_final
        .iter()
        .chain(log.defender_final.iter())
        .find(|minion| minion.instance_id == id)
        .expect("战斗结束时随从仍在快照中")
}

#[test]
fn adjacent_death_absorbs_both_sides() {
    let (mut engine, _) = setup_with_gold(31);
    add_card(
        &mut engine,
        "absorber",
        1,
        1,
        &[],
        Some(absorb(false, true, false, Duration::Permanent)),
        "",
    );
    add_card(&mut engine, "middle", 4, 7, &["taunt"], None, "");
    add_card(&mut engine, "big", 7, 1, &[], None, "");

    let attacker = vec![
        minion(&engine.catalog, 1, "absorber"),
        minion(&engine.catalog, 2, "middle"),
        minion(&engine.catalog, 3, "absorber"),
    ];
    let defender = vec![minion(&engine.catalog, 11, "big")];
    let log = battle(&engine, &attacker, &defender, 1);

    for id in [1, 3] {
        let minion = final_minion(&log, id);
        assert_eq!(minion.stats.attack.growth, 4, "吸收攻 {id}");
        assert_eq!(minion.stats.health.growth, 7, "吸收生命 {id}");
        assert_eq!(minion.stats.attack.current, 5);
        assert_eq!(minion.stats.health.current, 8);
        assert!(minion.stat_sources.iter().any(|source| {
            source.attack == 4
                && source.health == 7
                && matches!(
                    &source.origin,
                    rule_engine::state::StatSourceOrigin::Card { card_id: Some(card), .. }
                        if card.as_str() == "middle"
                )
        }));
    }
    assert_eq!(
        log.growth_events
            .iter()
            .filter(|(_, card)| card == "absorber")
            .count(),
        2,
        "两侧各一次成长事件"
    );
}

#[test]
fn kill_absorbs_enemy_target() {
    let (mut engine, _) = setup_with_gold(31);
    add_card(
        &mut engine,
        "killer",
        10,
        10,
        &[],
        Some(absorb(false, false, true, Duration::Permanent)),
        "",
    );
    add_card(&mut engine, "victim", 1, 1, &[], None, "");

    let attacker = vec![minion(&engine.catalog, 1, "killer")];
    let defender = vec![minion(&engine.catalog, 2, "victim")];
    let log = battle(&engine, &attacker, &defender, 0);

    let minion = final_minion(&log, 1);
    assert_eq!(minion.stats.attack.growth, 1);
    assert_eq!(minion.stats.health.growth, 1);
    assert!(log.actions.iter().any(|action| matches!(
        action,
        rule_engine::combat::CombatAction::Absorbed {
            absorber: 1,
            source: 2,
            full: false
        }
    )));
}

#[test]
fn golden_absorbs_two_copies_and_two_growth_events() {
    let (mut engine, _) = setup_with_gold(31);
    add_card(
        &mut engine,
        "killer",
        10,
        10,
        &[],
        Some(absorb(false, false, true, Duration::Permanent)),
        "",
    );
    add_card(&mut engine, "victim", 3, 4, &[], None, "");

    let attacker = vec![golden_minion(&engine.catalog, 1, "killer")];
    let defender = vec![minion(&engine.catalog, 2, "victim")];
    let log = battle(&engine, &attacker, &defender, 0);

    let minion = final_minion(&log, 1);
    assert_eq!(minion.stats.attack.growth, 6);
    assert_eq!(minion.stats.health.growth, 8);
    assert_eq!(
        log.growth_events
            .iter()
            .filter(|(_, card)| card == "killer")
            .count(),
        2
    );
}

#[test]
fn reborn_cancels_absorption() {
    let (mut engine, _) = setup_with_gold(31);
    add_card(
        &mut engine,
        "absorber",
        1,
        1,
        &[],
        Some(absorb(false, true, false, Duration::Permanent)),
        "",
    );
    add_card(
        &mut engine,
        "middle",
        10,
        10,
        &["taunt", "reborn"],
        None,
        "",
    );
    add_card(&mut engine, "big", 20, 1, &[], None, "");

    let attacker = vec![
        minion(&engine.catalog, 1, "absorber"),
        minion(&engine.catalog, 2, "middle"),
        minion(&engine.catalog, 3, "absorber"),
    ];
    let defender = vec![minion(&engine.catalog, 11, "big")];
    let log = battle(&engine, &attacker, &defender, 1);

    assert!(log.actions.iter().any(|action| matches!(
        action,
        rule_engine::combat::CombatAction::Reborn { minion: 2 }
    )));
    for id in [1, 3] {
        let minion = final_minion(&log, id);
        assert_eq!(minion.stats.attack.growth, 0, "复生后不吸收 {id}");
        assert_eq!(minion.stats.health.growth, 0);
    }
}

#[test]
fn full_absorption_transfers_keywords_and_deathrattle() {
    let (mut engine, _) = setup_with_gold(31);
    add_card(
        &mut engine,
        "absorber",
        1,
        1,
        &[],
        Some(absorb(true, true, false, Duration::Permanent)),
        "",
    );
    add_card(
        &mut engine,
        "middle",
        4,
        1,
        &["taunt"],
        None,
        "OnDeath|Growth|self|times=1",
    );
    add_card(&mut engine, "big", 7, 1, &[], None, "");

    let attacker = vec![
        minion(&engine.catalog, 1, "absorber"),
        minion(&engine.catalog, 2, "middle"),
        minion(&engine.catalog, 3, "absorber"),
    ];
    let defender = vec![minion(&engine.catalog, 11, "big")];
    let log = battle(&engine, &attacker, &defender, 1);

    let minion = final_minion(&log, 1);
    assert!(
        minion
            .granted
            .iter()
            .any(|(keyword, _)| { keyword.split_whitespace().next() == Some("taunt") })
    );
    assert!(
        minion
            .granted_skills
            .iter()
            .any(|(skill, _)| { engine.catalog.skill(*skill).id == "middle-effects" }),
        "亡语技能应被转移"
    );
    assert!(minion.stat_sources.iter().any(|source| {
        matches!(
            &source.origin,
            rule_engine::state::StatSourceOrigin::Card { card_id: Some(card), .. }
                if card.as_str() == "middle"
        )
    }));
}

#[test]
fn revoked_absorb_does_not_trigger() {
    let (mut engine, _) = setup_with_gold(31);
    add_card(
        &mut engine,
        "absorber",
        1,
        1,
        &[],
        Some(absorb(false, true, false, Duration::Permanent)),
        "",
    );
    add_card(&mut engine, "middle", 4, 7, &["taunt"], None, "");
    add_card(&mut engine, "big", 7, 1, &[], None, "");

    let mut absorber = minion(&engine.catalog, 1, "absorber");
    absorber
        .revoked
        .push(("absorb".to_string(), Duration::Permanent));
    let attacker = vec![
        absorber,
        minion(&engine.catalog, 2, "middle"),
        minion(&engine.catalog, 3, "absorber"),
    ];
    let defender = vec![minion(&engine.catalog, 11, "big")];
    let log = battle(&engine, &attacker, &defender, 1);

    let minion = final_minion(&log, 1);
    assert_eq!(minion.stats.attack.growth, 0);
    assert_eq!(minion.stats.health.growth, 0);
}

#[test]
fn recruit_sell_adjacent_absorption_is_permanent() {
    let (mut engine, mut state) = turn_started(31);
    add_card(
        &mut engine,
        "absorber",
        1,
        1,
        &[],
        Some(absorb(false, true, false, Duration::Combat)),
        "",
    );
    add_card(&mut engine, "middle", 4, 7, &[], None, "");

    state.players[0]
        .board
        .push(minion(&engine.catalog, 1, "absorber"));
    state.players[0]
        .board
        .push(minion(&engine.catalog, 2, "middle"));
    state.players[0]
        .board
        .push(minion(&engine.catalog, 3, "absorber"));

    engine
        .apply(&mut state, 0, Intent::SellMinion { minion: 2 })
        .expect("出售应成功");

    for id in [1, 3] {
        let minion = state.players[0]
            .board
            .iter()
            .find(|minion| minion.instance_id == id)
            .expect("吸收者仍在场");
        assert_eq!(minion.stats.attack.growth, 4, "招募吸收按永久记录 {id}");
        assert_eq!(minion.stats.health.growth, 7);
    }
}

#[test]
fn triple_does_not_trigger_absorption() {
    let (mut engine, mut state) = turn_started(31);
    add_card(
        &mut engine,
        "absorber",
        1,
        1,
        &[],
        Some(absorb(false, true, false, Duration::Permanent)),
        "",
    );
    add_card(&mut engine, "middle", 4, 7, &[], None, "");

    state.players[0]
        .board
        .push(minion(&engine.catalog, 1, "absorber"));
    state.players[0]
        .board
        .push(minion(&engine.catalog, 2, "middle"));
    state.players[0]
        .board
        .push(minion(&engine.catalog, 3, "absorber"));
    // 三连由购买/合成路径触发，出售与移除之外的离场不接入吸收。
    // 这里直接调用三连检查，确认它不会主动结算吸收。
    let _ = engine.check_triple(&mut state, 0);

    let minion = state.players[0]
        .board
        .iter()
        .find(|minion| minion.instance_id == 1)
        .expect("吸收者仍在场");
    assert_eq!(minion.stats.attack.growth, 0);
    assert_eq!(minion.stats.health.growth, 0);
}

#[test]
fn recruit_contagion_death_uses_pre_kill_health() {
    let (mut engine, mut state) = turn_started(31);
    add_card(
        &mut engine,
        "absorber",
        1,
        1,
        &[],
        Some(absorb(false, true, false, Duration::Permanent)),
        "",
    );
    add_card(&mut engine, "middle", 0, 3, &[], None, "");
    state.players[0]
        .board
        .push(minion(&engine.catalog, 1, "absorber"));
    state.players[0]
        .board
        .push(minion(&engine.catalog, 2, "middle"));
    state.players[0]
        .board
        .push(minion(&engine.catalog, 3, "absorber"));
    state.players[0].board[1].contagion = 4;

    engine.start_turn(&mut state).expect("回合开始应成功");

    for id in [1, 3] {
        let minion = state.players[0]
            .board
            .iter()
            .find(|minion| minion.instance_id == id)
            .expect("吸收者仍在场");
        assert_eq!(minion.stats.attack.growth, 0);
        assert_eq!(minion.stats.health.growth, 3, "按死前 3 点生命吸收 {id}");
    }
}

#[test]
fn permanent_absorb_survives_combat_write_back_with_source() {
    let (mut engine, mut state) = setup_with_gold(31);
    add_card(
        &mut engine,
        "absorber",
        1,
        1,
        &[],
        Some(absorb(false, true, false, Duration::Permanent)),
        "",
    );
    add_card(&mut engine, "middle", 4, 7, &["taunt"], None, "");
    add_card(&mut engine, "big", 7, 1, &[], None, "");
    for (id, card) in [(1, "absorber"), (2, "middle"), (3, "absorber")] {
        state.players[0]
            .board
            .push(minion(&engine.catalog, id, card));
    }
    state.players[1]
        .board
        .push(minion(&engine.catalog, 11, "big"));
    state.phase = Phase::Combat;
    state.pairings = vec![Pairing {
        a: 0,
        b: 1,
        ghost: None,
    }];
    engine.resolve_combat(&mut state).expect("战斗结算应成功");

    let minion = state.players[0]
        .board
        .iter()
        .find(|minion| minion.instance_id == 1)
        .expect("吸收者应回写到持久棋盘");
    assert_eq!(minion.stats.attack.growth, 4);
    assert_eq!(minion.stats.health.growth, 7);
    assert!(minion.stat_sources.iter().any(|source| {
        source.layer == rule_engine::state::StatSourceLayer::Growth
            && matches!(
                &source.origin,
                rule_engine::state::StatSourceOrigin::Card {
                    card_id: Some(card),
                    skill_id: Some(skill),
                } if card == "middle" && engine.catalog.skill(*skill).id == "absorber-absorb"
            )
    }));
}

#[test]
fn recruit_effect_sacrifice_triggers_absorption_after_effect() {
    let (mut engine, mut state) = turn_started(31);
    add_card(
        &mut engine,
        "absorber",
        1,
        1,
        &[],
        Some(absorb(false, true, false, Duration::Permanent)),
        "",
    );
    add_card(&mut engine, "middle", 4, 7, &[], None, "");
    for (id, card) in [(1, "absorber"), (2, "middle"), (3, "absorber")] {
        state.players[0]
            .board
            .push(minion(&engine.catalog, id, card));
    }
    state.players[0]
        .hand
        .push(HandCard::effect(9000, "blood-sacrifice"));

    engine
        .apply(
            &mut state,
            0,
            Intent::PlayCard {
                hand_index: 0,
                position: None,
                target: Some(TargetRef {
                    zone: Zone::Board,
                    id: 2,
                }),
            },
        )
        .expect("献祭效果牌应能打出");

    for id in [1, 3] {
        let minion = state.players[0]
            .board
            .iter()
            .find(|minion| minion.instance_id == id)
            .expect("吸收者仍在场");
        assert_eq!(minion.stats.attack.growth, 4, "摧毁后吸收攻 {id}");
        assert_eq!(minion.stats.health.growth, 7, "摧毁后吸收生命 {id}");
    }
}
