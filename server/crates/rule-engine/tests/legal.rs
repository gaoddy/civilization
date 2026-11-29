mod common;

use common::{minion_id, place, set_shop, started, test_catalog};
use rule_engine::engine::Engine;
use rule_engine::intent::Intent;
use rule_engine::legal::legal_actions;
use rule_engine::state::{GameState, HandCard, MinionInstance, PendingChoice, Seat};

/// 枚举出的每条动作都必须能被引擎接受；用克隆状态验证，不污染原状态。
fn assert_every_action_accepted(engine: &Engine, state: &GameState, seat: Seat) {
    for intent in legal_actions(engine, state, seat) {
        let mut clone = state.clone();
        let result = engine.apply(&mut clone, seat, intent.clone());
        assert!(
            result.is_ok(),
            "合法动作被引擎拒绝：{intent:?} -> {:?}",
            result.err()
        );
    }
}

#[test]
fn every_legal_action_is_accepted_by_engine() {
    let (engine, state) = started(7);
    let actions = legal_actions(&engine, &state, 0);
    assert!(!actions.is_empty());
    assert_every_action_accepted(&engine, &state, 0);
}

#[test]
fn order_is_stable() {
    let (engine, state) = started(7);
    assert_eq!(
        legal_actions(&engine, &state, 0),
        legal_actions(&engine, &state, 0)
    );
}

#[test]
fn recruit_done_has_no_actions() {
    let (engine, mut state) = started(7);
    state.players[0].recruit_done = true;
    assert!(legal_actions(&engine, &state, 0).is_empty());
}

#[test]
fn effect_card_with_on_use_responder_needs_no_target() {
    let (engine, mut state) = started(7);
    let catalog = test_catalog();
    // 岩画师：每使用一张效果牌，随机使一个友方随从 +0/+1（含自身），不需要玩家指定目标。
    place(&catalog, &mut state, 0, 9001, "yanhuashi");
    // aolinpike-jidian 自身（friendly:all）与 OnUse 响应都不需要目标。
    state.players[0]
        .hand
        .push(HandCard::effect(9002, "aolinpike-jidian"));

    let actions = legal_actions(&engine, &state, 0);
    assert!(
        actions.iter().any(|action| matches!(
            action,
            Intent::PlayCard {
                target: None,
                ..
            }
        )),
        "岩画师在场时效果牌应无目标直接枚举出来：{actions:?}"
    );
    assert_every_action_accepted(&engine, &state, 0);
}

#[test]
fn discover_pending_with_full_hand_offers_no_choices() {
    let (engine, mut state) = started(7);
    let catalog = test_catalog();
    let hand_slots = engine.catalog.config.hand_slots;
    state.players[0].hand = (0..hand_slots)
        .map(|index| {
            HandCard::Minion(MinionInstance::new(
                &catalog,
                9_100 + index as u64,
                &minion_id(1),
                false,
            ))
        })
        .collect();
    state.pending.push_back(PendingChoice::Discover {
        seat: 0,
        candidates: vec![minion_id(1), minion_id(2), minion_id(3)],
        source: 0,
    });

    let actions = legal_actions(&engine, &state, 0);
    assert!(
        actions.is_empty(),
        "手牌已满时发现无处落手，不应给出任何动作：{actions:?}"
    );
}

#[test]
fn pending_target_offers_only_choices_when_targets_exist() {
    let (engine, mut state) = started(7);
    let catalog = test_catalog();
    // 棋盘上先放一个可被指定的友方随从。
    place(&catalog, &mut state, 0, 9001, &minion_id(1));
    // 手牌放一张带目标战吼的随从（bisheng：战吼使一个友方随从成长一次）。
    state.players[0]
        .hand
        .push(HandCard::Minion(MinionInstance::new(
            &catalog, 9002, "bisheng", false,
        )));
    state.next_instance_id = 9003;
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
        .expect("带目标战吼的随从可以入场");
    assert!(
        matches!(state.pending.front(), Some(PendingChoice::Target { .. })),
        "入场后应留下目标待选"
    );

    let actions = legal_actions(&engine, &state, 0);
    // 放弃目标只是客户端「点错了」的撤销。留在 AI 候选里会和「不带目标出牌」组成
    // 零成本往返（出牌 → 放弃 → 出牌 ……），策略能在一个回合里无限重复。
    assert!(
        !actions.iter().any(|a| matches!(a, Intent::AbandonTarget)),
        "有可选目标时不应把放弃目标放进候选：{actions:?}"
    );
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, Intent::ChooseTarget { .. })),
        "应给出至少一个目标候选"
    );
    assert!(
        actions
            .iter()
            .all(|a| matches!(a, Intent::ChooseTarget { .. }))
    );
    assert_every_action_accepted(&engine, &state, 0);
}

/// 没有任何目标可选时，放弃目标才是离开待选的唯一出路。
#[test]
fn pending_target_without_candidates_offers_abandon() {
    let (engine, mut state) = started(7);
    let catalog = test_catalog();
    // 棋盘上没有友方随从，bisheng 的「使一个友方随从成长」找不到目标。
    state.players[0].hand.clear();
    state.pending.push_back(PendingChoice::Target {
        seat: 0,
        source: 9001,
        hand_card: HandCard::Minion(MinionInstance::new(&catalog, 9002, "bisheng", false)),
        hand_index: 0,
        fire_ally_evolve: false,
    });

    let actions = legal_actions(&engine, &state, 0);
    assert_eq!(
        actions,
        vec![Intent::AbandonTarget],
        "没有目标候选时只能放弃"
    );
}

/// 枚举出来的冻结动作必须真的改变冻结状态，解冻不进候选。
///
/// 冻结已经冻结的槽位是空操作；冻结与解冻还是一对无成本、可逆的动作，留在候选里
/// 策略会在两个状态之间来回切换（贪心解码下表现为一回合全用在冻结/解冻上）。
/// 解冻只是给客户端撤销误点用的，AI 要冻结子集直接逐槽冻结即可。
#[test]
fn freeze_candidates_change_state_and_exclude_unfreeze() {
    let (engine, mut state) = started(7);
    set_shop(&mut state, 0, &[Some(minion_id(1)), Some(minion_id(2))]);

    engine
        .apply(&mut state, 0, Intent::FreezeShop { slot: Some(0) })
        .expect("冻结 0 号应成功");
    let actions = legal_actions(&engine, &state, 0);
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, Intent::FreezeShop { slot: Some(0) })),
        "已冻结的槽位不应再出现在冻结候选里"
    );
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, Intent::FreezeShop { slot: Some(1) })),
        "未冻结的槽位仍应可冻结"
    );
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, Intent::UnfreezeShop { .. })),
        "解冻不应出现在候选里"
    );

    engine
        .apply(&mut state, 0, Intent::FreezeShop { slot: None })
        .expect("冻结全部应成功");
    let actions = legal_actions(&engine, &state, 0);
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, Intent::FreezeShop { .. })),
        "全部冻结后不应再有冻结候选"
    );
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, Intent::UnfreezeShop { .. })),
        "冻结之后也不应出现解冻候选"
    );

    // 意图层仍接受解冻：客户端的撤销误点按钮不受影响。
    engine
        .apply(&mut state, 0, Intent::UnfreezeShop { slot: None })
        .expect("解冻意图仍应被接受");
    let actions = legal_actions(&engine, &state, 0);
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, Intent::FreezeShop { slot: None })),
        "解冻后应重新出现冻结候选"
    );
}
