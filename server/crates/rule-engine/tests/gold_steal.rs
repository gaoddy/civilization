mod common;

use common::setup_with_gold;
use rule_engine::effects::{
    Effect, EffectCtx, Op, Params, Selector, StealGoldParams, StealTarget, Trigger,
};
use rule_engine::settle::Pairing;

fn steal(amount: u8, target: StealTarget, trigger: Trigger) -> Effect {
    Effect {
        trigger,
        op: Op::StealGold,
        selector: Selector::SelfCard,
        params: Params::StealGold(StealGoldParams { amount, target }),
    }
}

fn ctx(seat: u8) -> EffectCtx {
    EffectCtx {
        seat,
        source: None,
        target: None,
        event_target: None,
        secondary_target: None,
        golden: false,
        level_override: None,
    }
}

#[test]
fn steals_from_previous_opponent_not_richest() {
    let (engine, mut state) = setup_with_gold(21);
    state.previous_opponent.insert(0, Some(3));
    state.players[3].gold = 7;
    state.players[2].gold = 50;

    engine.apply_op(
        &mut state,
        &steal(2, StealTarget::Previous, Trigger::OnPlayEffect),
        &ctx(0),
        None,
    );

    assert_eq!(state.players[3].gold, 5, "上一场对手少 2 金");
    assert_eq!(state.players[0].gold, 12, "施放者立即获得 2 金");
    assert_eq!(state.players[2].gold, 50, "金币最多的其他对手不受影响");
}

#[test]
fn no_previous_opponent_steals_nothing() {
    let (engine, mut state) = setup_with_gold(22);
    state.previous_opponent.insert(0, None);
    state.players[2].gold = 50;

    engine.apply_op(
        &mut state,
        &steal(2, StealTarget::Previous, Trigger::OnPlayEffect),
        &ctx(0),
        None,
    );

    assert_eq!(state.players[0].gold, 10, "没有上一场对手时不找替代目标");
    assert_eq!(state.players[2].gold, 50);
}

#[test]
fn eliminated_previous_opponent_steals_nothing() {
    let (engine, mut state) = setup_with_gold(23);
    state.previous_opponent.insert(0, Some(3));
    state.players[3].eliminated = true;
    state.players[3].gold = 7;

    engine.apply_op(
        &mut state,
        &steal(2, StealTarget::Previous, Trigger::OnPlayEffect),
        &ctx(0),
        None,
    );

    assert_eq!(state.players[0].gold, 10);
    assert_eq!(state.players[3].gold, 7, "已淘汰对手的金币不变");
}

#[test]
fn next_target_uses_this_round_pairing() {
    let (engine, mut state) = setup_with_gold(24);
    state.previous_opponent.insert(0, Some(3));
    state.players[3].gold = 7;
    state.players[5].gold = 6;
    state.pairings = vec![Pairing {
        a: 0,
        b: 5,
        ghost: None,
    }];

    engine.apply_op(
        &mut state,
        &steal(3, StealTarget::Next, Trigger::OnPlayEffect),
        &ctx(0),
        None,
    );

    assert_eq!(state.players[5].gold, 3, "本回合配对对手少 3 金");
    assert_eq!(state.players[0].gold, 13, "打出时立即获得");
    assert_eq!(state.players[3].gold, 7, "上一场对手不受影响");
}

#[test]
fn next_target_ghost_steals_nothing() {
    let (engine, mut state) = setup_with_gold(25);
    state.players[4].eliminated = true;
    state.players[4].gold = 9;
    state.pairings = vec![Pairing {
        a: 0,
        b: 0,
        ghost: Some(4),
    }];

    engine.apply_op(
        &mut state,
        &steal(3, StealTarget::Next, Trigger::OnPlayEffect),
        &ctx(0),
        None,
    );

    assert_eq!(state.players[0].gold, 10);
    assert_eq!(state.players[4].gold, 9);
}

#[test]
fn combat_win_steal_defers_gain_to_next_turn() {
    let (engine, mut state) = setup_with_gold(26);
    state.previous_opponent.insert(0, Some(1));
    state.players[1].gold = 8;

    engine.apply_op(
        &mut state,
        &steal(5, StealTarget::Previous, Trigger::OnCombatWin),
        &ctx(0),
        None,
    );

    assert_eq!(state.players[1].gold, 3, "目标余额立即减少");
    assert_eq!(state.players[0].gold, 10, "施放者本期金币不变");
    assert_eq!(
        state.players[0].achievements.next_turn_gold_bonus, 5,
        "所得延迟到下回合发放"
    );
}

#[test]
fn turn_start_steal_defers_gain_until_after_base_gold() {
    let (engine, mut state) = setup_with_gold(27);
    state.previous_opponent.insert(0, Some(1));
    state.players[1].gold = 8;

    engine.apply_op(
        &mut state,
        &steal(2, StealTarget::Previous, Trigger::OnTurnStart),
        &ctx(0),
        None,
    );

    assert_eq!(state.players[1].gold, 6, "目标余额立即减少");
    assert_eq!(state.players[0].gold, 10, "基础金币发放前不直接入账");
    assert_eq!(state.players[0].pending_gold_gain, 2);
}
