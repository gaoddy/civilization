//! 候选剪枝过滤器：在 `legal_actions` 之后、特征构造之前丢弃动作。
//!
//! 枚举唯一来源仍是 `rule_engine::legal_actions`；过滤器只回答「这个合法动作
//! 是否进入候选」，不新增也不能新增动作。默认 [`KeepAll`] 不改变任何行为。

use ai_core::{Action, BOARD_SLOTS};
use rule_engine::state::{GameState, Seat};

/// 动作过滤器：只决定一个合法动作是否进入候选。
///
/// 实现必须是纯函数：同一个 `state`、`seat` 与 `action` 永远得到同一个结果，
/// 否则同一 seed 下的训练不可复现。
pub trait CandidateFilter {
    fn keep(&self, state: &GameState, seat: Seat, action: &Action) -> bool;
}

/// 全部保留；默认实现，等价于不剪枝。
pub struct KeepAll;

impl CandidateFilter for KeepAll {
    fn keep(&self, _: &GameState, _: Seat, _: &Action) -> bool {
        true
    }
}

/// 仅在棋盘已满时保留卖牌，这是有意的训练启发式取舍：棋盘未满时卖牌换金币
/// 不参与训练候选。
///
/// S5 归因时须写明该假设，避免把策略退化误读为特征无效。
pub struct BoardFullSellOnly;

impl CandidateFilter for BoardFullSellOnly {
    fn keep(&self, state: &GameState, seat: Seat, action: &Action) -> bool {
        if !matches!(action, Action::Sell { .. }) {
            return true;
        }
        state
            .players
            .get(usize::from(seat))
            .is_some_and(|player| player.board.len() >= BOARD_SLOTS)
    }
}

/// 按开关选择过滤器；关闭时返回 [`KeepAll`]。
pub fn select_filter(prune: bool) -> Box<dyn CandidateFilter> {
    if prune {
        Box::new(BoardFullSellOnly)
    } else {
        Box::new(KeepAll)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rule_engine::data::Catalog;
    use rule_engine::engine::Engine;
    use rule_engine::playstyles;
    use rule_engine::state::InstanceId;
    use rule_engine::state::MinionInstance;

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

    fn sample_state_with_board_len(len: usize) -> GameState {
        let catalog = catalog();
        let mut state =
            Engine::from_catalog(catalog.clone()).initial_state([0; 32], playstyles::draw(0));
        let card_id = catalog.cards.keys().next().expect("卡表非空").to_string();
        state.players[0].board = (0..len as InstanceId)
            .map(|id| MinionInstance::new(&catalog, id + 1, &card_id, false))
            .collect();
        state
    }

    fn sample_state() -> GameState {
        sample_state_with_board_len(3)
    }

    fn some_minion_id(state: &GameState) -> InstanceId {
        state.players[0]
            .board
            .first()
            .map(|minion| minion.instance_id)
            .unwrap_or(1)
    }

    #[test]
    fn keep_all_keeps_every_candidate() {
        let filter = KeepAll;
        let state = sample_state();
        assert!(filter.keep(&state, 0, &Action::End));
        assert!(filter.keep(
            &state,
            0,
            &Action::Sell {
                minion: some_minion_id(&state)
            }
        ));
    }

    #[test]
    fn board_full_filter_drops_sell_when_there_is_space() {
        let filter = BoardFullSellOnly;
        let state = sample_state_with_board_len(3);
        assert!(!filter.keep(
            &state,
            0,
            &Action::Sell {
                minion: some_minion_id(&state)
            }
        ));
        let full = sample_state_with_board_len(BOARD_SLOTS);
        assert!(filter.keep(
            &full,
            0,
            &Action::Sell {
                minion: some_minion_id(&full)
            }
        ));
    }

    #[test]
    fn board_full_filter_keeps_non_sell_actions() {
        let filter = BoardFullSellOnly;
        let state = sample_state_with_board_len(3);
        assert!(filter.keep(&state, 0, &Action::End));
        assert!(filter.keep(&state, 0, &Action::Reroll));
    }

    #[test]
    fn select_filter_maps_switch_to_behavior() {
        let state = sample_state_with_board_len(3);
        let sell = Action::Sell {
            minion: some_minion_id(&state),
        };
        assert!(
            select_filter(false).keep(&state, 0, &sell),
            "默认关闭时全保留"
        );
        assert!(
            !select_filter(true).keep(&state, 0, &sell),
            "开启后未满不卖牌"
        );
    }
}
