mod common;

use common::{place, setup};
use rule_engine::effects::{TargetRef, Zone};
use rule_engine::engine::Engine;
use rule_engine::intent::{Intent, RejectCode};
use rule_engine::state::{GameState, HandCard, PendingChoice, Seat};
use rule_engine::view::{PendingChoiceView, view};

const CARD: &str = "quantum-chain";
const STRONG: &str = "boxer";
const WEAK: &str = "carrier-pigeon";

fn board_target(id: u64) -> TargetRef {
    TargetRef {
        zone: Zone::Board,
        id,
    }
}

/// 放置一强一弱两名随从，并把量子链放进手牌。
fn linked_setup() -> (Engine, GameState) {
    let (engine, mut state) = setup(7);
    place(&engine.catalog, &mut state, 0, 100, STRONG);
    place(&engine.catalog, &mut state, 0, 101, WEAK);
    state.players[0].hand.push(HandCard::effect(1, CARD));
    (engine, state)
}

fn play_first(engine: &Engine, state: &mut GameState) {
    engine
        .apply(
            state,
            0,
            Intent::PlayCard {
                hand_index: 0,
                position: None,
                target: Some(board_target(100)),
            },
        )
        .expect("第一次目标应被接受并进入成对选择");
}

fn choose_second(engine: &Engine, state: &mut GameState, id: u64) {
    engine
        .apply(
            state,
            0,
            Intent::ChooseTarget {
                target: board_target(id),
            },
        )
        .expect("第二个目标应被接受");
}

fn stats(state: &GameState, seat: Seat, id: u64) -> (i32, i32) {
    let minion = state.players[usize::from(seat)]
        .board
        .iter()
        .find(|minion| minion.instance_id == id)
        .expect("随从应在棋盘上");
    (minion.attack(), minion.health())
}

#[test]
fn second_target_links_and_shares_higher_stats() {
    let (engine, mut state) = linked_setup();

    play_first(&engine, &mut state);
    assert_eq!(
        state.players[0].hand.len(),
        1,
        "等待第二次选择时卡牌留在手牌"
    );
    assert!(matches!(
        state.pending.front(),
        Some(PendingChoice::PairTarget { first: 100, .. })
    ));

    choose_second(&engine, &mut state, 101);
    assert!(state.pending.is_empty());
    assert_eq!(state.players[0].hand.len(), 0, "结算后卡牌移出手牌");

    // 5/10 带动 2/2：攻击力与生命值上限都取较高值。
    assert_eq!(stats(&state, 0, 100), (5, 10));
    assert_eq!(stats(&state, 0, 101), (5, 10));
    let board = &state.players[0].board;
    let strong = board.iter().find(|m| m.instance_id == 100).unwrap();
    let weak = board.iter().find(|m| m.instance_id == 101).unwrap();
    assert_eq!(strong.chain_with, Some(101));
    assert_eq!(weak.chain_with, Some(100));
}

#[test]
fn abandoning_pair_keeps_card_and_stats() {
    let (engine, mut state) = linked_setup();

    play_first(&engine, &mut state);
    engine
        .apply(&mut state, 0, Intent::AbandonTarget)
        .expect("放弃应成功");

    assert!(state.pending.is_empty());
    assert_eq!(state.players[0].hand.len(), 1, "卡牌退回手牌原位");
    assert_eq!(stats(&state, 0, 100), (5, 10));
    assert_eq!(stats(&state, 0, 101), (2, 2));
    assert!(
        state.players[0]
            .board
            .iter()
            .all(|minion| minion.chain_with.is_none())
    );
}

#[test]
fn pair_card_needs_two_friendly_minions() {
    let (engine, mut state) = setup(7);
    place(&engine.catalog, &mut state, 0, 100, STRONG);
    state.players[0].hand.push(HandCard::effect(1, CARD));

    let reject = engine
        .apply(
            &mut state,
            0,
            Intent::PlayCard {
                hand_index: 0,
                position: None,
                target: Some(board_target(100)),
            },
        )
        .expect_err("只有一个友方随从时不可打出");
    assert_eq!(reject.code, RejectCode::NoValidTarget);
    assert!(state.pending.is_empty());
    assert_eq!(state.players[0].hand.len(), 1);
}

#[test]
fn linked_minion_follows_partner_growth() {
    let (engine, mut state) = linked_setup();
    play_first(&engine, &mut state);
    choose_second(&engine, &mut state, 101);

    // 高值方成长后重算：低值方跟随到新的较高值。
    let strong = state.players[0]
        .board
        .iter_mut()
        .find(|minion| minion.instance_id == 100)
        .unwrap();
    strong.stats.attack.add_growth(2);
    strong.stats.health.add_growth(2);
    engine.recompute_chains_for(&mut state, 0);

    assert_eq!(stats(&state, 0, 100), (7, 12));
    assert_eq!(stats(&state, 0, 101), (7, 12));
}

#[test]
fn leaving_board_breaks_link_and_restores_stats() {
    let (engine, mut state) = linked_setup();
    play_first(&engine, &mut state);
    choose_second(&engine, &mut state, 101);

    engine
        .apply(&mut state, 0, Intent::SellMinion { minion: 100 })
        .expect("出售高值方应成功");

    let weak = state.players[0]
        .board
        .iter()
        .find(|minion| minion.instance_id == 101)
        .expect("低值方仍在棋盘");
    assert_eq!((weak.attack(), weak.health()), (2, 2));
    assert_eq!(weak.chain_with, None);
}

#[test]
fn view_offers_remaining_second_target() {
    let (engine, mut state) = linked_setup();
    play_first(&engine, &mut state);

    let seat_view = view(&engine, &state, 0).expect("座位视图应存在");
    let pending = seat_view
        .self_view
        .pending_choices
        .first()
        .expect("应有成对目标待选");
    let PendingChoiceView::PairTarget { candidates } = pending else {
        panic!("期望成对目标待选，实为 {pending:?}");
    };
    assert_eq!(candidates, &vec![board_target(101)]);
}
