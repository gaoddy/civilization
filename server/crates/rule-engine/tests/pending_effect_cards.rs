mod common;

use common::{effects_of, minion, setup, test_catalog, test_playstyles};
use rule_engine::combat::{CombatSetup, simulate_with};
use rule_engine::data::{Card, CardType, Catalog, Skill};
use rule_engine::engine::Engine;
use rule_engine::intent::Intent;
use rule_engine::rng::RngStreams;
use rule_engine::settle::Pairing;
use rule_engine::state::{HandCard, PendingEffectCard, Phase};

/// 往测试目录里插入一张效果牌，带一条 `OnPlayEffect` 效果串。
fn add_effect_card(catalog: &mut Catalog, id: &str, effects: &str) {
    let skill_id = catalog.insert_skill(Skill {
        id: format!("{id}-skill"),
        keyword: None,
        effects: effects_of(effects),
        cost: None,
        uses_per_turn: None,
        absorb: None,
        kind: None,
    });
    catalog.cards.insert(
        id.to_string(),
        Card {
            id: id.to_string(),
            card_type: CardType::Effect,
            in_shop_pool: false,
            enabled: false,
            aura_core: false,
            taxon: "hominidae".to_string(),
            categories: Vec::new(),
            subtype: None,
            level: 1,
            era: None,
            attack: None,
            health: None,
            skills: vec![skill_id],
            cost: Some(1),
        },
    );
}

/// 往测试目录里插入一张指定攻防的普通随从。
fn add_dummy(catalog: &mut Catalog, id: &str, attack: i32, health: i32) {
    catalog.cards.insert(
        id.to_string(),
        Card {
            id: id.to_string(),
            card_type: CardType::Minion,
            in_shop_pool: false,
            enabled: false,
            aura_core: false,
            taxon: "hominidae".to_string(),
            categories: Vec::new(),
            subtype: None,
            level: 1,
            era: None,
            attack: Some(attack),
            health: Some(health),
            skills: Vec::new(),
            cost: Some(1),
        },
    );
}

fn rng() -> RngStreams {
    RngStreams::from_seed([7; 32])
}

#[test]
fn playing_enemy_effect_card_registers_pending() {
    let (mut engine, mut state) = setup(21);
    add_effect_card(
        &mut engine.catalog,
        "curse",
        "OnPlayEffect|DealDamage|enemy:all|amount=1",
    );
    state.players[0].hand.push(HandCard::Effect {
        instance_id: 1,
        card_id: "curse".to_string(),
        reward_level: Some(2),
    });

    engine
        .apply(
            &mut state,
            0,
            Intent::PlayCard {
                hand_index: 0,
                position: None,
                target: None,
            },
        )
        .expect("打出效果牌应成功");

    assert_eq!(
        state.pending_effect_cards,
        vec![PendingEffectCard {
            seat: 0,
            card_id: "curse".to_string(),
            level_override: Some(2),
        }]
    );
}

#[test]
fn pending_enemy_effect_fires_at_combat_start() {
    let mut catalog = test_catalog();
    add_effect_card(
        &mut catalog,
        "curse",
        "OnPlayEffect|DealDamage|enemy:all|amount=1",
    );
    add_dummy(&mut catalog, "dummy", 0, 10);
    let (engine, _) = Engine::new(catalog.clone(), [7; 32], test_playstyles());
    let pending = vec![PendingEffectCard {
        seat: 0,
        card_id: "curse".to_string(),
        level_override: None,
    }];

    let log = simulate_with(
        &engine,
        &[minion(&catalog, 1, "dummy")],
        &[minion(&catalog, 2, "dummy")],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup {
            attacker_pending_effects: &pending,
            ..Default::default()
        },
    );

    assert_eq!(
        log.defender_final[0].health(),
        9,
        "待结算的敌方效果应在战斗开始时对防守方生效"
    );
}

#[test]
fn friendly_part_is_not_replayed() {
    let mut catalog = test_catalog();
    add_effect_card(
        &mut catalog,
        "curse",
        "OnPlayEffect|DealDamage|enemy:all|amount=1;\
         OnPlayEffect|ModifyStats|friendly:all|attack=1,health=1,duration=combat",
    );
    add_dummy(&mut catalog, "dummy", 0, 10);
    let (engine, _) = Engine::new(catalog.clone(), [7; 32], test_playstyles());
    let pending = vec![PendingEffectCard {
        seat: 0,
        card_id: "curse".to_string(),
        level_override: None,
    }];

    let log = simulate_with(
        &engine,
        &[minion(&catalog, 1, "dummy")],
        &[minion(&catalog, 2, "dummy")],
        0,
        1,
        0,
        &mut rng(),
        CombatSetup {
            attacker_pending_effects: &pending,
            ..Default::default()
        },
    );

    assert_eq!(
        log.defender_final[0].health(),
        9,
        "敌方部分仍应在战斗开始时补算"
    );
    assert_eq!(
        log.attacker_final[0].attack(),
        0,
        "友方部分已在招募期结算，战斗开始时不再重放"
    );
}

#[test]
fn pending_cleared_at_settle() {
    let (mut engine, mut state) = setup(23);
    add_effect_card(
        &mut engine.catalog,
        "curse",
        "OnPlayEffect|DealDamage|enemy:all|amount=1",
    );
    add_dummy(&mut engine.catalog, "dummy", 0, 10);
    state.players[0].board = vec![minion(&engine.catalog, 1, "dummy")];
    state.players[1].board = vec![minion(&engine.catalog, 2, "dummy")];
    state.pending_effect_cards = vec![PendingEffectCard {
        seat: 0,
        card_id: "curse".to_string(),
        level_override: None,
    }];
    state.phase = Phase::Combat;
    state.pairings = vec![Pairing {
        a: 0,
        b: 1,
        ghost: None,
    }];

    engine.resolve_combat(&mut state).expect("战斗结算应成功");
    engine.resolve_settle(&mut state).expect("结算应成功");

    assert!(state.pending_effect_cards.is_empty());
}

#[test]
fn ghost_battle_uses_only_own_pending() {
    let (mut engine, mut state) = setup(24);
    add_effect_card(
        &mut engine.catalog,
        "curse",
        "OnPlayEffect|DealDamage|enemy:all|amount=10",
    );
    add_dummy(&mut engine.catalog, "wall", 0, 10);
    add_dummy(&mut engine.catalog, "ghost-hit", 10, 1);
    state.players[0].board = vec![minion(&engine.catalog, 1, "wall")];
    state.players[3].eliminated = true;
    state.players[3].board = vec![minion(&engine.catalog, 2, "ghost-hit")];
    state.pending_effect_cards = vec![PendingEffectCard {
        seat: 0,
        card_id: "curse".to_string(),
        level_override: None,
    }];
    state.phase = Phase::Combat;
    state.ranking = vec![3];
    state.pairings = vec![Pairing {
        a: 0,
        b: 0,
        ghost: Some(3),
    }];

    engine.resolve_combat(&mut state).expect("战斗结算应成功");

    assert!(
        state.last_won.contains(&0),
        "落单座位自己的待结算效果应击杀幽灵"
    );
    let wall = &state.players[0].board[0];
    assert_eq!((wall.attack(), wall.health()), (0, 10), "己方持久数值不变");
}

#[test]
fn pending_effect_cards_fire_in_play_order() {
    let mut catalog = test_catalog();
    add_effect_card(
        &mut catalog,
        "grow",
        "OnPlayEffect|Growth|enemy:single|times=1",
    );
    add_effect_card(
        &mut catalog,
        "strip-growth",
        "OnPlayEffect|RemoveGrowth|enemy:single",
    );
    add_dummy(&mut catalog, "target", 0, 10);
    let (engine, _) = Engine::new(catalog.clone(), [7; 32], test_playstyles());
    let grow = PendingEffectCard {
        seat: 0,
        card_id: "grow".to_string(),
        level_override: None,
    };
    let strip = PendingEffectCard {
        seat: 0,
        card_id: "strip-growth".to_string(),
        level_override: None,
    };
    let defenders = [minion(&catalog, 2, "target")];

    let log = simulate_with(
        &engine,
        &[minion(&catalog, 1, "target")],
        &defenders,
        0,
        1,
        0,
        &mut rng(),
        CombatSetup {
            attacker_pending_effects: &[grow.clone(), strip.clone()],
            ..Default::default()
        },
    );
    assert_eq!(
        log.defender_final[0].attack(),
        0,
        "先成长后移除成长：成长应被清除"
    );

    let log = simulate_with(
        &engine,
        &[minion(&catalog, 1, "target")],
        &defenders,
        0,
        1,
        0,
        &mut rng(),
        CombatSetup {
            attacker_pending_effects: &[strip, grow],
            ..Default::default()
        },
    );
    assert_eq!(
        log.defender_final[0].attack(),
        1,
        "先移除成长后成长：后者应正常生效"
    );
}

#[test]
fn ghost_side_permanent_removal_is_not_written_back() {
    let (mut engine, mut state) = setup(25);
    add_effect_card(
        &mut engine.catalog,
        "strip",
        "OnPlayEffect|RemoveKeyword|enemy:single|keyword=taunt,duration=permanent",
    );
    add_dummy(&mut engine.catalog, "wall", 0, 10);
    state.players[0].board = vec![minion(&engine.catalog, 1, "wall")];
    state.players[3].eliminated = true;
    state.players[3].board = vec![minion(&engine.catalog, 2, "knight")];
    state.pending_effect_cards = vec![PendingEffectCard {
        seat: 0,
        card_id: "strip".to_string(),
        level_override: None,
    }];
    state.phase = Phase::Combat;
    state.ranking = vec![3];
    state.pairings = vec![Pairing {
        a: 0,
        b: 0,
        ghost: Some(3),
    }];

    engine.resolve_combat(&mut state).expect("战斗结算应成功");

    assert!(
        state.players[3].board[0].revoked.is_empty(),
        "幽灵克隆上的永久压制不应写回幽灵原棋盘"
    );
    assert!(
        state.players[0].board[0].revoked.is_empty(),
        "敌方目标的压制不应写回攻击方棋盘"
    );
}
