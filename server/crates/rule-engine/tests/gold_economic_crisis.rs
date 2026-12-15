mod common;

use common::setup_with_gold;
use rule_engine::effects::{
    Effect, EffectCtx, Op, Params, RandomGoldTransferParams, Selector, Trigger, parse_effects,
};
use rule_engine::rng::{RngStreams, Stream};

fn transfer(min: i32, max: i32) -> Effect {
    Effect {
        trigger: Trigger::OnPlayEffect,
        op: Op::RandomGoldTransfer,
        selector: Selector::SelfCard,
        params: Params::RandomGoldTransfer(RandomGoldTransferParams { min, max }),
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
fn positive_roll_steals_from_every_other_seat_including_eliminated() {
    let (engine, mut state) = setup_with_gold(31);
    state.players[1].gold = 3;
    state.players[7].eliminated = true;
    state.players[7].gold = 2;

    engine.apply_op(&mut state, &transfer(5, 5), &ctx(0), None);

    assert_eq!(state.players[1].gold, 0, "不足 5 金时偷到 0");
    assert_eq!(state.players[2].gold, 5, "其余座位各少 5 金");
    assert_eq!(state.players[7].gold, 0, "已淘汰玩家的金币同样可被窃取");
    assert_eq!(state.players[0].gold, 10 + 3 + 5 * 5 + 2);
}

/// 找一个 7 次 `Effects` 都掷 0 的种子，让 -1..0 的转移全部落在负数分支。
fn seed_all_negative() -> u8 {
    (0..=255)
        .find(|seed| {
            let mut rng = RngStreams::from_seed([*seed; 32]);
            (0..7).all(|_| rng.below(Stream::Effects, 2) == 0)
        })
        .expect("应存在 7 次都掷 0 的种子")
}

#[test]
fn negative_roll_pays_other_seats_until_caster_runs_out() {
    let (engine, mut state) = setup_with_gold(seed_all_negative());
    state.players[0].gold = 2;
    for seat in 1..8 {
        state.players[seat].gold = 0;
    }

    engine.apply_op(&mut state, &transfer(-1, 0), &ctx(0), None);

    assert_eq!(state.players[0].gold, 0, "支付下限为 0");
    assert_eq!(state.players[1].gold, 1, "按座位升序先支付 1 号位");
    assert_eq!(state.players[2].gold, 1, "再支付 2 号位");
    assert_eq!(state.players[3].gold, 0, "金币用尽后不再支付");
    assert_eq!(state.players[7].gold, 0);
}

#[test]
fn transfer_conserves_total_gold() {
    let (engine, mut state) = setup_with_gold(33);
    for seat in 0..8 {
        state.players[seat].gold = (seat as u8 + 1) * 2;
    }
    let before: u32 = state
        .players
        .iter()
        .map(|player| u32::from(player.gold))
        .sum();

    engine.apply_op(&mut state, &transfer(-1, 5), &ctx(0), None);

    let after: u32 = state
        .players
        .iter()
        .map(|player| u32::from(player.gold))
        .sum();
    assert_eq!(before, after, "随机转移只改变分布，不增减总金币");
}

#[test]
fn economic_crisis_dsl_parses() {
    let effects =
        parse_effects("OnPlayEffect|RandomGoldTransfer|self|min=-1,max=5").expect("DSL 应可解析");
    assert_eq!(
        effects[0].params,
        Params::RandomGoldTransfer(RandomGoldTransferParams { min: -1, max: 5 })
    );
}
