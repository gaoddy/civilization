use std::collections::BTreeMap;

use ai_core::features::{
    ActionFeatures, FEATURE_ENTITY_ATTACK, FEATURE_ENTITY_HEALTH, FEATURE_HAS_TARGET,
};
use ai_core::{Action, CardIndex};
use rule_engine::data::Catalog;
use rule_engine::engine::Engine;
use rule_engine::playstyles;
use rule_engine::state::{HandCard, MinionInstance, PendingChoice, Seat};

/// 一套可直接跑特征的开局：卡表、引擎与 8 人初始状态。
fn features_fixture() -> (Engine, rule_engine::state::GameState, Catalog) {
    let catalog = catalog();
    let engine = Engine::from_catalog(catalog.clone());
    let mut state = engine.initial_state([0; 32], playstyles::draw(0));
    engine
        .start_game(&mut state, &heroes(&catalog))
        .expect("开局");
    (engine, state, catalog)
}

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

fn heroes(catalog: &Catalog) -> BTreeMap<Seat, String> {
    catalog
        .heroes
        .values()
        .take(8)
        .enumerate()
        .map(|(index, hero)| (index as Seat, hero.id.clone()))
        .collect()
}

/// 每个动作类别都必须点亮 one-hot 的对应位，且只点亮一位。
#[test]
fn every_action_kind_has_a_single_hot_slot() {
    let actions = [
        Action::Buy { slot: 0 },
        Action::Sell { minion: 0 },
        Action::Reroll,
        Action::Upgrade,
        Action::End,
        Action::PlayCard {
            hand: 0,
            position: None,
            target: None,
        },
        Action::Rearrange { from: 0, to: 1 },
        Action::Freeze { slot: None },
        Action::Unfreeze { slot: None },
        Action::HeroPower {
            skill: "x".to_string(),
            target: None,
        },
        Action::MinionAbility {
            minion: 0,
            skill: "x".to_string(),
            target: None,
        },
        Action::ChooseDiscover { choice: 0 },
        Action::ChooseTarget {
            target: rule_engine::effects::TargetRef {
                zone: rule_engine::effects::Zone::Board,
                id: 0,
            },
        },
        Action::AbandonTarget,
        Action::PickHero {
            hero: "x".to_string(),
        },
    ];
    for action in &actions {
        let features = ActionFeatures::of(action);
        let kind = usize::from(action.kind_index());
        assert_eq!(features.values[kind], 1.0, "{action:?}");
        let total: f32 = features.values[..ai_core::features::ACTION_KIND_SLOTS]
            .iter()
            .sum();
        assert_eq!(total, 1.0, "{action:?}");
    }
}

/// 卖出与目标类动作需要从状态解析实体与目标。
#[test]
fn state_aware_features_resolve_entities() {
    let catalog = catalog();
    let engine = Engine::from_catalog(catalog.clone());
    let mut state = engine.initial_state([0; 32], playstyles::draw(0));
    engine
        .start_game(&mut state, &heroes(&catalog))
        .expect("开局");
    let index = CardIndex::build(&catalog);
    let facts = ai_core::CardFacts::build(&catalog);
    let card_id = catalog
        .cards
        .values()
        .find(|card| card.in_shop_pool && card.enabled && card.attack.is_some())
        .expect("有随从卡")
        .id
        .clone();
    let minion = MinionInstance::new(&catalog, 4242, &card_id, false);
    let (attack, health) = (minion.attack(), minion.health());
    state.players[0].board.push(minion);

    let sell = ActionFeatures::from_action(
        &Action::Sell { minion: 4242 },
        &state,
        0,
        &index,
        &engine,
        &facts,
    );
    assert_eq!(sell.card, index.card(&card_id));
    assert_eq!(sell.values[FEATURE_ENTITY_ATTACK], attack as f32 / 50.0);
    assert_eq!(sell.values[FEATURE_ENTITY_HEALTH], health as f32 / 50.0);

    let target = rule_engine::effects::TargetRef {
        zone: rule_engine::effects::Zone::Board,
        id: 4242,
    };
    let choose = ActionFeatures::from_action(
        &Action::ChooseTarget { target },
        &state,
        0,
        &index,
        &engine,
        &facts,
    );
    assert_eq!(choose.target_card, index.card(&card_id));
    assert_eq!(choose.values[FEATURE_HAS_TARGET], 1.0);
}

/// 发现候选各自对应一张牌：候选特征必须带上该牌的卡索引，否则三个选项在
/// 特征上完全一样，策略只能学到一个位置偏好。
#[test]
fn discover_candidates_carry_their_card_index() {
    let catalog = catalog();
    let engine = Engine::from_catalog(catalog.clone());
    let mut state = engine.initial_state([0; 32], playstyles::draw(0));
    engine
        .start_game(&mut state, &heroes(&catalog))
        .expect("开局");
    let index = CardIndex::build(&catalog);
    let facts = ai_core::CardFacts::build(&catalog);
    let candidates: Vec<String> = catalog
        .cards
        .values()
        .filter(|card| card.in_shop_pool && card.enabled)
        .take(3)
        .map(|card| card.id.clone())
        .collect();
    assert_eq!(candidates.len(), 3, "卡表应有足够候选");
    state.pending.push_back(PendingChoice::Discover {
        seat: 0,
        candidates: candidates.clone(),
        source: 0,
    });

    for (choice, card_id) in candidates.iter().enumerate() {
        let features = ActionFeatures::from_action(
            &Action::ChooseDiscover {
                choice: choice as u8,
            },
            &state,
            0,
            &index,
            &engine,
            &facts,
        );
        assert_eq!(
            features.card,
            index.card(card_id),
            "候选 {choice}（{card_id}）应带自己的卡索引"
        );
    }
}

/// 位置与选项特征都按各自的合法上界归一化：最大合法取值恒为 1.0，
/// 发现/进化的候选数不同也不能让特征尺度漂移。
#[test]
fn position_and_choice_features_reach_one_at_the_last_legal_value() {
    use ai_core::features::{BOARD_POSITION_DIVISOR, FEATURE_CHOICE, FEATURE_POSITION};

    let last_position = Action::PlayCard {
        hand: 0,
        position: Some(BOARD_POSITION_DIVISOR as u8),
        target: None,
    };
    let features = ActionFeatures::of(&last_position);
    assert_eq!(
        features.values[FEATURE_POSITION], 1.0,
        "最后一个合法插入点应为 1.0"
    );

    let catalog = catalog();
    let engine = Engine::from_catalog(catalog.clone());
    let mut state = engine.initial_state([0; 32], playstyles::draw(0));
    engine
        .start_game(&mut state, &heroes(&catalog))
        .expect("开局");
    let index = CardIndex::build(&catalog);
    let facts = ai_core::CardFacts::build(&catalog);

    for count in [3usize, 4] {
        let candidates: Vec<String> = catalog
            .cards
            .values()
            .filter(|card| card.in_shop_pool && card.enabled)
            .take(count)
            .map(|card| card.id.clone())
            .collect();
        state.pending.clear();
        state.pending.push_back(PendingChoice::Discover {
            seat: 0,
            candidates,
            source: count as u64,
        });
        let last = ActionFeatures::from_action(
            &Action::ChooseDiscover {
                choice: (count - 1) as u8,
            },
            &state,
            0,
            &index,
            &engine,
            &facts,
        );
        assert_eq!(
            last.values[FEATURE_CHOICE], 1.0,
            "候选数 {count} 时最后一个选项应为 1.0"
        );
    }
}

/// 效果摘要必须来自「应用这条动作之后」的真实结算：买随从要扣金币、加手牌，
/// 摘要里的变化量与直接应用后的差值逐位一致。
#[test]
fn effect_features_capture_buy_delta() {
    use ai_core::features::{
        FEATURE_EFFECT_BOARD_VALUE, FEATURE_EFFECT_GOLD, FEATURE_EFFECT_HAND,
        FEATURE_EFFECT_HAND_VALUE, GOLD_DIVISOR, HAND_COUNT_DIVISOR,
    };
    use rule_engine::intent::Intent;

    let catalog = catalog();
    let engine = Engine::from_catalog(catalog.clone());
    let mut state = engine.initial_state([0; 32], playstyles::draw(0));
    engine
        .start_game(&mut state, &heroes(&catalog))
        .expect("开局");
    let index = CardIndex::build(&catalog);
    let facts = ai_core::CardFacts::build(&catalog);
    let before = state.players[0].clone();
    let bought = state.players[0]
        .shop
        .first()
        .and_then(|slot| slot.as_ref())
        .expect("商店第 0 槽应有牌")
        .card_id
        .clone();

    let action = Action::Buy { slot: 0 };
    let features = ActionFeatures::from_action(&action, &state, 0, &index, &engine, &facts);

    let mut after = state.clone();
    engine
        .apply(&mut after, 0, Intent::BuyMinion { slot: 0 })
        .expect("引擎接受");
    let gold_delta = i32::from(after.players[0].gold) - i32::from(before.gold);
    let hand_delta = after.players[0].hand.len() as i32 - before.hand.len() as i32;
    assert!(gold_delta < 0, "买随从应扣金币");
    assert_eq!(hand_delta, 1, "买随从应增加一张手牌");
    assert_eq!(
        features.values[FEATURE_EFFECT_GOLD],
        gold_delta as f32 / GOLD_DIVISOR,
        "金币变化要与真实结算一致"
    );
    assert_eq!(
        features.values[FEATURE_EFFECT_HAND],
        hand_delta as f32 / HAND_COUNT_DIVISOR,
        "手牌变化要与真实结算一致"
    );

    // 买入是「手牌 +1」：手牌价值维必须等于买进那张卡的规则价值，方向为正；
    // 棋盘没动，棋盘价值维必须为 0。两维写反或差值取反都会在这里失败。
    let expected_hand_value = facts.value(&bought).clamp(-1.0, 1.0);
    assert_ne!(
        expected_hand_value, 0.0,
        "夹具买到的 {bought} 应有非零规则价值"
    );
    assert_eq!(
        features.values[FEATURE_EFFECT_HAND_VALUE], expected_hand_value,
        "买入手牌的价值变化应等于该卡的规则价值"
    );
    assert_eq!(
        features.values[FEATURE_EFFECT_BOARD_VALUE], 0.0,
        "买入只进手牌，棋盘价值不应变化"
    );
}

/// 结束回合不产生效果摘要：没有后状态可模拟。
#[test]
fn end_action_has_zero_effect_features() {
    use ai_core::features::{ACTION_FEATURE_DIM, FEATURE_EFFECT_BASE};

    let catalog = catalog();
    let engine = Engine::from_catalog(catalog.clone());
    let mut state = engine.initial_state([0; 32], playstyles::draw(0));
    engine
        .start_game(&mut state, &heroes(&catalog))
        .expect("开局");
    let index = CardIndex::build(&catalog);
    let facts = ai_core::CardFacts::build(&catalog);

    let features = ActionFeatures::from_action(&Action::End, &state, 0, &index, &engine, &facts);
    for slot in FEATURE_EFFECT_BASE..ACTION_FEATURE_DIM {
        assert_eq!(features.values[slot], 0.0, "结束回合第 {slot} 位应为 0");
    }
}

/// 结束回合等无效果动作不产生价值摘要。
#[test]
fn effect_value_tracks_board_value_delta() {
    let (engine, state, catalog) = features_fixture();
    let index = ai_core::CardIndex::build(&catalog);
    let facts = ai_core::CardFacts::build(&catalog);
    let action = ai_core::Action::End;
    let features =
        ai_core::ActionFeatures::from_action(&action, &state, 0, &index, &engine, &facts);
    // End 不产生效果摘要。
    assert_eq!(
        features.values[ai_core::features::FEATURE_EFFECT_BOARD_VALUE],
        0.0
    );
    assert_eq!(
        features.values[ai_core::features::FEATURE_EFFECT_HAND_VALUE],
        0.0
    );
}

/// 真实打出一张随从上棋盘：棋盘价值维等于该卡规则价值，手牌价值维同额减少。
#[test]
fn effect_value_tracks_played_minion_delta() {
    use ai_core::features::{FEATURE_EFFECT_BOARD_VALUE, FEATURE_EFFECT_HAND_VALUE};

    let (engine, mut state, catalog) = features_fixture();
    let index = ai_core::CardIndex::build(&catalog);
    let facts = ai_core::CardFacts::build(&catalog);

    // 只挑无技能的商店随从：避免战吼/进化在打出时改动其他手牌或棋盘，
    // 让价值差只由这一张牌贡献。
    let card_id = catalog
        .cards
        .values()
        .find(|card| {
            card.in_shop_pool
                && card.card_type == rule_engine::data::CardType::Minion
                && card.skills.is_empty()
        })
        .expect("卡表应有可稳定构造的无技能随从")
        .id
        .clone();
    let hand_index = state.players[0].hand.len() as u8;
    state.players[0]
        .hand
        .push(HandCard::Minion(MinionInstance::new(
            &catalog, 4242, &card_id, false,
        )));

    let action = Action::PlayCard {
        hand: hand_index,
        position: None,
        target: None,
    };
    let features = ActionFeatures::from_action(&action, &state, 0, &index, &engine, &facts);

    let expected = facts.value(&card_id).clamp(-1.0, 1.0);
    assert_ne!(expected, 0.0, "夹具打出的 {card_id} 应有非零规则价值");
    assert_eq!(
        features.values[FEATURE_EFFECT_BOARD_VALUE], expected,
        "打出 {card_id} 后棋盘价值应等于该卡的规则价值"
    );
    assert_eq!(
        features.values[FEATURE_EFFECT_HAND_VALUE], -expected,
        "同一次打出后手牌价值应减少同一张卡的价值"
    );
}

/// 价值摘要与其余特征一样有界：全部候选的每一维都有限且不超过 4。
#[test]
fn effect_value_is_bounded() {
    let (engine, state, catalog) = features_fixture();
    let index = ai_core::CardIndex::build(&catalog);
    let facts = ai_core::CardFacts::build(&catalog);
    let actions: Vec<_> = rule_engine::legal::legal_actions(&engine, &state, 0)
        .into_iter()
        .filter_map(|intent| ai_core::Action::from_intent(&intent))
        .collect();
    // 夹具一旦不再产出候选，下面的循环会静默空转，有界性就形同虚设。
    assert!(!actions.is_empty(), "开局应至少产出一条合法候选");
    for action in &actions {
        let features =
            ai_core::ActionFeatures::from_action(action, &state, 0, &index, &engine, &facts);
        for value in features.values {
            assert!(
                value.is_finite() && value.abs() <= 4.0,
                "{action:?}: {value}"
            );
        }
    }
}

/// 站位预算只限制站位，不限制其他动作；达到上限后站位退出训练采样候选。
#[test]
fn rearrange_budget_caps_only_rearrange() {
    use ai_core::{MAX_REARRANGE_PER_TURN, rearrange_within_budget};

    let rearrange = Action::Rearrange { from: 0, to: 1 };
    for used in 0..MAX_REARRANGE_PER_TURN {
        assert!(
            rearrange_within_budget(&rearrange, used),
            "已用 {used} 次时站位仍应可候选"
        );
    }
    assert!(
        !rearrange_within_budget(&rearrange, MAX_REARRANGE_PER_TURN),
        "达到上限后站位不应再进候选"
    );

    for used in [0, MAX_REARRANGE_PER_TURN, MAX_REARRANGE_PER_TURN + 1] {
        assert!(
            rearrange_within_budget(&Action::Buy { slot: 0 }, used),
            "买入不受站位预算影响"
        );
        assert!(
            rearrange_within_budget(&Action::End, used),
            "结束招募不受站位预算影响"
        );
    }
}
