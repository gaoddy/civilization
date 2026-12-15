mod common;

use common::setup_with_gold;
use rule_engine::effects::{
    Effect, EffectCtx, Op, Params, RefundSpentGoldParams, Selector, Trigger, parse_effects,
};

fn rewind() -> Effect {
    Effect {
        trigger: Trigger::OnPlayEffect,
        op: Op::RefundSpentGold,
        selector: Selector::SelfCard,
        params: Params::RefundSpentGold(RefundSpentGoldParams {}),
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
fn refunds_all_gold_spent_this_turn() {
    let (engine, mut state) = setup_with_gold(41);
    state.players[0].gold = 3;
    state.players[0].gold_spent_this_turn = 7;

    engine.apply_op(&mut state, &rewind(), &ctx(0), None);

    assert_eq!(state.players[0].gold, 10, "返还本回合实际扣掉的 7 金");
    assert_eq!(state.players[0].gold_spent_this_turn, 0, "返还后花费清零");
}

#[test]
fn refund_includes_own_activation_cost() {
    let (engine, mut state) = setup_with_gold(42);
    // 时间倒流自身的购买费同样记在本回合花费里，结算时一并返还。
    state.players[0].gold = 4;
    state.players[0].gold_spent_this_turn = 6;

    engine.apply_op(&mut state, &rewind(), &ctx(0), None);

    assert_eq!(state.players[0].gold, 10);
}

#[test]
fn refund_saturates_at_u8_max() {
    let (engine, mut state) = setup_with_gold(43);
    state.players[0].gold = 0;
    state.players[0].gold_spent_this_turn = 300;

    engine.apply_op(&mut state, &rewind(), &ctx(0), None);

    assert_eq!(state.players[0].gold, u8::MAX, "返还额受 u8 饱和");
    assert_eq!(state.players[0].gold_spent_this_turn, 0);
}

#[test]
fn later_spend_only_refunds_new_gold() {
    let (engine, mut state) = setup_with_gold(44);
    state.players[0].gold = 5;
    state.players[0].gold_spent_this_turn = 5;

    engine.apply_op(&mut state, &rewind(), &ctx(0), None);
    state.players[0].gold_spent_this_turn = 2;
    engine.apply_op(&mut state, &rewind(), &ctx(0), None);

    assert_eq!(state.players[0].gold, 12, "第二次只返还新花费的 2 金");
}

#[test]
fn no_spend_changes_nothing() {
    let (engine, mut state) = setup_with_gold(45);
    state.players[0].gold = 6;

    engine.apply_op(&mut state, &rewind(), &ctx(0), None);

    assert_eq!(state.players[0].gold, 6);
}

#[test]
fn time_rewind_dsl_parses() {
    let effects = parse_effects("OnPlayEffect|RefundSpentGold|self").expect("DSL 应可解析");
    assert_eq!(
        effects[0].params,
        Params::RefundSpentGold(RefundSpentGoldParams {})
    );
}
