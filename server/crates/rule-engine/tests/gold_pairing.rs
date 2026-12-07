mod common;

use std::collections::BTreeSet;

use common::{heroes, setup};
use rule_engine::state::Phase;
use rule_engine::view::view;

fn started(seed: u8) -> (rule_engine::engine::Engine, rule_engine::state::GameState) {
    let (engine, mut state) = setup(seed);
    engine
        .start_game(&mut state, &heroes())
        .expect("开局应成功");
    (engine, state)
}

#[test]
fn first_turn_has_pairings_during_recruit() {
    let (_engine, state) = started(51);

    assert_eq!(state.phase, Phase::Recruit);
    assert_eq!(state.pairings.len(), 4, "8 名玩家生成 4 组配对");
    let mut seats = BTreeSet::new();
    for pairing in &state.pairings {
        assert!(!pairing.is_ghost(), "全员存活时都是真实战");
        seats.insert(pairing.a);
        seats.insert(pairing.b);
    }
    assert_eq!(seats.len(), 8, "每个座位恰好出现在一组配对中");
}

#[test]
fn finish_recruit_keeps_existing_pairings() {
    let (engine, mut state) = started(52);
    let before = state.pairings.clone();

    engine.finish_recruit(&mut state).expect("结束招募应成功");

    assert_eq!(state.phase, Phase::Combat);
    assert_eq!(state.pairings, before, "招募结束不重新配对");
}

#[test]
fn forfeit_turns_real_pairing_into_ghost_battle() {
    let (_engine, mut state) = started(53);
    let target = state.pairings[0];
    let (forfeiter, opponent) = (target.a, target.b);
    let others: Vec<_> = state.pairings[1..].to_vec();

    let events = rule_engine::settle::forfeit(&mut state, forfeiter);
    assert!(!events.is_empty(), "弃权应产生淘汰事件");

    assert_eq!(state.pairings.len(), 4, "配对组数不变，真实战改为幽灵战");
    let adjusted = state
        .pairings
        .iter()
        .find(|pairing| pairing.ghost == Some(forfeiter))
        .expect("应存在弃权者的幽灵战");
    assert_eq!((adjusted.a, adjusted.b), (opponent, opponent));
    assert_eq!(&state.pairings[1..], others.as_slice(), "其余配对原样保留");
}

#[test]
fn forfeit_removes_lone_pairing() {
    // 9 人不可能；用 7 人存活构造落单配对由 `pair_round` 负责，
    // 这里直接构造落单配对的弃权路径。
    let (_engine, mut state) = started(54);
    state.players[7].eliminated = true;
    state.players[7].hp = 0;
    state.pairings = vec![rule_engine::settle::Pairing {
        a: 0,
        b: 0,
        ghost: None,
    }];

    rule_engine::settle::forfeit(&mut state, 0);

    assert!(state.pairings.is_empty(), "弃权者的落单配对直接移除");
}

#[test]
fn view_hides_opponent_during_recruit() {
    let (engine, mut state) = started(55);

    let recruit_view = view(&engine, &state, 0).expect("应能生成座位视图");
    assert_eq!(recruit_view.opponent_seat, None, "招募阶段不公开对手");

    engine.finish_recruit(&mut state).expect("结束招募应成功");
    let combat_view = view(&engine, &state, 0).expect("应能生成座位视图");
    assert!(combat_view.opponent_seat.is_some(), "对局阶段公开对手");
}
