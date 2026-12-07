mod common;

use std::collections::BTreeMap;

use common::{place, test_catalog, test_playstyles};
use rule_engine::engine::Engine;
use rule_engine::state::{GameState, Phase, Seat};

fn heroes_with_first(first: &str) -> BTreeMap<Seat, String> {
    (0..8)
        .map(|seat| {
            let hero = if seat == 0 { first } else { "beethoven" };
            (seat as Seat, hero.to_string())
        })
        .collect()
}

fn started_with(first: &str, seed: u8) -> (Engine, GameState) {
    let (engine, mut state) = Engine::new(test_catalog(), [seed; 32], test_playstyles());
    engine
        .start_game(&mut state, &heroes_with_first(first))
        .expect("开局应成功");
    (engine, state)
}

#[test]
fn wealth_of_nations_adds_to_base_gold() {
    let (engine, mut state) = started_with("adam-smith", 11);

    engine.start_turn(&mut state).expect("第 2 回合开始应成功");

    assert_eq!(state.players[0].gold, 8, "第 2 回合基础 3 金 + 国富论 5 金");
    assert_eq!(state.players[0].pending_gold_gain, 0);
}

#[test]
fn blood_for_gold_pays_hp_and_adds_gold() {
    let (engine, mut state) = started_with("beethoven", 12);
    place(&engine.catalog, &mut state, 0, 1, "blood-for-gold");
    let hp_before = state.players[0].hp;

    engine.start_turn(&mut state).expect("第 2 回合开始应成功");

    assert_eq!(state.players[0].hp, hp_before - 2, "割股先扣 2 生命");
    assert_eq!(state.players[0].gold, 6, "第 2 回合基础 3 金 + 割股 3 金");
    assert_eq!(state.players[0].pending_gold_gain, 0);
}

#[test]
fn eliminated_player_receives_base_gold_each_turn() {
    let (engine, mut state) = started_with("beethoven", 13);
    state.players[7].eliminated = true;
    state.players[7].gold = 0;
    state.players[7].hp = 0;
    let shop_before = state.players[7].shop.clone();

    engine.start_turn(&mut state).expect("第 2 回合开始应成功");

    assert_eq!(
        state.players[7].gold, 3,
        "已淘汰玩家重置为第 2 回合曲线金币"
    );
    assert_eq!(state.players[7].pending_gold_gain, 0);
    assert_eq!(state.players[7].shop, shop_before, "已淘汰玩家不刷新商店");
}

#[test]
fn eliminated_player_base_gold_is_stealable_next_turn() {
    let (engine, mut state) = started_with("beethoven", 14);
    state.players[7].eliminated = true;
    state.players[7].hp = 0;
    // 跳过第 2 回合，直接看第 3 回合的发放。
    state.turn = 2;
    state.phase = Phase::Recruit;

    engine.start_turn(&mut state).expect("第 3 回合开始应成功");

    assert_eq!(state.players[7].gold, 4, "第 3 回合曲线金币为 4");
}
