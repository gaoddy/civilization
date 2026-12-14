mod common;

use common::{place, setup_with_catalog, test_catalog};
use rule_engine::data::{CardType, Catalog, Playstyle, card_has_playstyle};
use rule_engine::events::GameEvent;
use rule_engine::state::{GameState, HandCard};

fn catalog_with_scientist(id: &str) -> Catalog {
    let mut catalog = test_catalog();
    catalog.scientists.clear();
    catalog.scientists.insert(id.to_string());
    catalog
}

fn enable(state: &mut GameState, plays: &[Playstyle]) {
    state.enabled_playstyles = plays.iter().copied().collect();
}

fn effect_in_hand(state: &GameState, seat: usize) -> &str {
    state.players[seat]
        .hand
        .iter()
        .find_map(|card| match card {
            HandCard::Effect { card_id, .. } => Some(card_id.as_str()),
            HandCard::Minion(_) => None,
        })
        .expect("手牌中应有发放的效果牌")
}

#[test]
fn scientist_hero_grants_one_effect_card() {
    let (engine, mut state) = setup_with_catalog(catalog_with_scientist("einstein"), 1);
    enable(&mut state, &[Playstyle::Mammal, Playstyle::Bird]);
    state.players[0].hero = Some("einstein".to_string());

    engine.start_turn(&mut state).expect("开始回合应成功");

    assert_eq!(state.players[0].hand.len(), 1);
    let card = &engine.catalog.cards[effect_in_hand(&state, 0)];
    assert_eq!(card.card_type, CardType::Effect);
    assert!(card.in_shop_pool, "只发放进池效果牌");
    assert!(
        card_has_playstyle(card, Playstyle::Mammal) || card_has_playstyle(card, Playstyle::Bird),
        "发放的牌应命中卡自身的玩法"
    );
}

#[test]
fn non_scientist_hero_grants_nothing() {
    let mut catalog = test_catalog();
    catalog.scientists.clear();
    let (engine, mut state) = setup_with_catalog(catalog, 1);
    enable(&mut state, &[Playstyle::Mammal, Playstyle::Bird]);
    state.players[0].hero = Some("einstein".to_string());

    engine.start_turn(&mut state).expect("开始回合应成功");

    assert!(state.players[0].hand.is_empty());
}

#[test]
fn each_scientist_minion_grants_one_and_golden_grants_two() {
    let mut catalog = catalog_with_scientist("newton");
    catalog.scientists.insert("einstein".to_string());
    let (engine, mut state) = setup_with_catalog(catalog, 1);
    enable(&mut state, &[Playstyle::Mammal, Playstyle::Bird]);
    place(&engine.catalog, &mut state, 0, 1, "newton");
    place(&engine.catalog, &mut state, 0, 2, "einstein");

    engine.start_turn(&mut state).expect("开始回合应成功");

    assert_eq!(state.players[0].hand.len(), 2, "每张科学家随从各发 1 张");

    state.players[0].hand.clear();
    state.players[0].board[0].golden = true;
    engine.start_turn(&mut state).expect("开始回合应成功");

    assert_eq!(
        state.players[0].hand.len(),
        3,
        "金色随从触发两次，另一张仍发 1 张"
    );
}

#[test]
fn non_scientist_minion_grants_nothing() {
    let (engine, mut state) = setup_with_catalog(catalog_with_scientist("newton"), 1);
    enable(&mut state, &[Playstyle::Mammal]);
    place(&engine.catalog, &mut state, 0, 1, "archer");

    engine.start_turn(&mut state).expect("开始回合应成功");

    assert!(state.players[0].hand.is_empty());
}

#[test]
fn mult_play_card_only_draws_from_enabled_play() {
    let (engine, mut state) = setup_with_catalog(catalog_with_scientist("einstein"), 1);
    enable(&mut state, &[Playstyle::Bird]);
    state.players[0].hero = Some("einstein".to_string());

    engine.start_turn(&mut state).expect("开始回合应成功");

    let card = &engine.catalog.cards[effect_in_hand(&state, 0)];
    // 多归属卡可以同时带启用与未启用玩法；抽取只要求至少命中一个启用玩法。
    assert!(card_has_playstyle(card, Playstyle::Bird));
    assert!(
        card.categories.iter().any(|category| {
            category.kind == rule_engine::data::CategoryKind::Play
                && state
                    .enabled_playstyles
                    .contains(&Playstyle::from_id(&category.value).unwrap_or(Playstyle::Neutral))
        }),
        "抽到的效果牌必须命中至少一个启用玩法"
    );
}

#[test]
fn full_hand_emits_card_burned_without_adding_card() {
    let (engine, mut state) = setup_with_catalog(catalog_with_scientist("newton"), 1);
    enable(&mut state, &[Playstyle::Mammal]);
    state.players[0].hero = Some("newton".to_string());

    let slots = engine.catalog.config.hand_slots;
    let filler = engine
        .catalog
        .cards
        .values()
        .find(|card| card.card_type == CardType::Effect)
        .expect("数据中应有进池效果牌")
        .id
        .clone();
    for index in 0..slots {
        state.players[0]
            .hand
            .push(HandCard::effect(9_000 + index as u64, &filler));
    }

    let events = engine.start_turn(&mut state).expect("开始回合应成功");

    assert_eq!(state.players[0].hand.len(), slots, "手牌不应溢出");
    assert!(
        events
            .iter()
            .any(|event| matches!(event, GameEvent::CardBurned { seat: 0, .. })),
        "满手时应产生爆牌事件"
    );
}

#[test]
fn grant_does_not_deduct_shared_pool() {
    let (engine, mut state) = setup_with_catalog(catalog_with_scientist("newton"), 1);
    let mut plain_catalog = test_catalog();
    plain_catalog.scientists.clear();
    let (plain_engine, mut plain_state) = setup_with_catalog(plain_catalog, 1);
    enable(&mut state, &[Playstyle::Mammal]);
    enable(&mut plain_state, &[Playstyle::Mammal]);
    state.players[0].hero = Some("newton".to_string());
    plain_state.players[0].hero = Some("newton".to_string());

    engine.start_turn(&mut state).expect("开始回合应成功");
    plain_engine
        .start_turn(&mut plain_state)
        .expect("开始回合应成功");

    assert_eq!(state.players[0].hand.len(), 1, "科学家英雄应发牌");
    assert!(plain_state.players[0].hand.is_empty(), "非科学家不发牌");
    // 商店抽取按同一随机顺序扣池；两边牌池一致即证明发牌不扣共享牌池。
    assert_eq!(state.pool, plain_state.pool, "发放不扣共享牌池");
}

#[test]
fn departed_scientist_minion_no_longer_triggers() {
    let (engine, mut state) = setup_with_catalog(catalog_with_scientist("newton"), 1);
    enable(&mut state, &[Playstyle::Mammal]);
    place(&engine.catalog, &mut state, 0, 1, "newton");
    state.players[0].board.clear();

    engine.start_turn(&mut state).expect("开始回合应成功");

    assert!(state.players[0].hand.is_empty());
}
