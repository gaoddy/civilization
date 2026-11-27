//! 站位候选去重：按「结果棋盘行为键」丢掉等价或无效的 `Rearrange`。
//!
//! 站位只改顺序，不改任何随从属性；同一回合内大量候选会落到同一个棋盘上：
//! 原地不动、两张同卡同身材互换、以及棋盘中已有相同随从时不同下标得到同一排列。
//! 这里用纯下标模拟计算「执行后棋盘」的行为键，只做候选过滤，不新增动作、
//! 不调用引擎、不消耗随机流。

use std::collections::BTreeSet;

use ai_core::Action;
use rule_engine::state::MinionInstance;

/// 棋盘行为键：按顺序的 `(card_id, golden, attack, health)`，不含实例编号。
pub type BoardKey = Vec<(String, bool, i32, i32)>;

fn minion_key(minion: &MinionInstance) -> (String, bool, i32, i32) {
    (
        minion.card_id.clone(),
        minion.golden,
        minion.attack(),
        minion.health(),
    )
}

/// 当前棋盘的行为键。
pub fn board_key(board: &[MinionInstance]) -> BoardKey {
    board.iter().map(minion_key).collect()
}

/// `remove(from)` 后再 `insert(to)` 的纯下标模拟，与引擎 `rearrange` 语义一致。
///
/// 越界下标返回原棋盘键，不 panic；`from == to` 也自然返回原键。
pub fn resulting_key(board: &[MinionInstance], from: usize, to: usize) -> BoardKey {
    if from >= board.len() || to >= board.len() {
        return board_key(board);
    }
    let mut indexes: Vec<usize> = (0..board.len()).collect();
    let moved = indexes.remove(from);
    indexes.insert(to, moved);
    indexes
        .into_iter()
        .map(|index| minion_key(&board[index]))
        .collect()
}

/// 一个座位在某回合内已经见过的结果棋盘键。
///
/// `reset` 会把当前棋盘键也放进去，因此「原地不动」从第一手就被判为已访问。
#[derive(Debug, Clone, Default)]
pub struct RearrangeGate {
    visited: BTreeSet<BoardKey>,
}

impl RearrangeGate {
    /// 以当前棋盘初始化；当前棋盘本身视为已访问。
    pub fn new(board: &[MinionInstance]) -> Self {
        let mut gate = Self::default();
        gate.reset(board);
        gate
    }

    /// 回合开始时重置：清空历史并记下当前棋盘键。
    pub fn reset(&mut self, board: &[MinionInstance]) {
        self.visited.clear();
        self.visited.insert(board_key(board));
    }

    /// 记下一个已真实执行的结果棋盘键。
    pub fn record(&mut self, key: BoardKey) {
        self.visited.insert(key);
    }

    /// 该结果键是否还没见过（可以保留）。
    pub fn keep(&self, key: &BoardKey) -> bool {
        !self.visited.contains(key)
    }
}

/// 对一批候选逐个判断是否保留；非站位恒保留。
///
/// 同批内也去重：只留第一个产生该结果键的候选，不依赖 `gate` 是否已经记录。
pub(crate) fn keep_flags(
    candidates: &[Action],
    board: &[MinionInstance],
    gate: &RearrangeGate,
) -> Vec<bool> {
    let mut seen: BTreeSet<BoardKey> = BTreeSet::new();
    candidates
        .iter()
        .map(|action| match action {
            Action::Rearrange { from, to } => {
                let key = resulting_key(board, usize::from(*from), usize::from(*to));
                if !gate.keep(&key) {
                    return false;
                }
                seen.insert(key)
            }
            _ => true,
        })
        .collect()
}

/// 过滤一批候选：非站位原样保留（顺序不变），站位按结果棋盘键去重。
pub fn filter_rearrange(
    candidates: Vec<Action>,
    board: &[MinionInstance],
    gate: &RearrangeGate,
) -> Vec<Action> {
    let flags = keep_flags(&candidates, board, gate);
    candidates
        .into_iter()
        .zip(flags)
        .filter_map(|(action, keep)| keep.then_some(action))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rule_engine::data::Catalog;
    use rule_engine::state::InstanceId;

    fn catalog() -> Catalog {
        Catalog::from_json(
            include_str!("../../../data/v0.1/cards.json"),
            include_str!("../../../data/v0.1/heroes.json"),
            include_str!("../../../data/v0.1/skills.json"),
            include_str!("../../../data/v0.1/config.json"),
            include_str!("../../../data/v0.1/taxonomy.json"),
        )
        .expect("卡表")
    }

    fn board_of(card_ids: &[&str]) -> Vec<MinionInstance> {
        let catalog = catalog();
        card_ids
            .iter()
            .enumerate()
            .map(|(index, card_id)| {
                MinionInstance::new(&catalog, index as InstanceId + 1, card_id, false)
            })
            .collect()
    }

    fn sample_board() -> Vec<MinionInstance> {
        let catalog = catalog();
        let cards: Vec<&str> = catalog.cards.keys().take(3).map(String::as_str).collect();
        board_of(&cards)
    }

    fn sample_board_with_two_identical() -> Vec<MinionInstance> {
        let catalog = catalog();
        let mut cards = catalog.cards.keys();
        let first = cards.next().expect("卡表非空").as_str();
        let second = cards.next().expect("至少两张卡").as_str();
        board_of(&[first, first, second])
    }

    #[test]
    fn no_op_rearrange_is_dropped() {
        let board = sample_board();
        let gate = RearrangeGate::new(&board);
        assert!(!gate.keep(&resulting_key(&board, 0, 0)));
    }

    /// 同批内两条候选得到同一结果键时只留第一个。
    ///
    /// 用 `A A B` 的 `0->2` 与 `1->2`：两者都得到 `[A, B, A]`，且不等于当前棋盘，
    /// 因此验证的是同批 `seen` 集合，而不是 `gate` 里的当前键。
    #[test]
    fn duplicate_result_keys_keep_only_the_first() {
        let board = sample_board_with_two_identical();
        let gate = RearrangeGate::new(&board);
        assert_eq!(resulting_key(&board, 0, 2), resulting_key(&board, 1, 2));
        assert_ne!(resulting_key(&board, 0, 2), board_key(&board));
        let kept = filter_rearrange(
            vec![
                Action::Rearrange { from: 0, to: 2 },
                Action::Rearrange { from: 1, to: 2 },
            ],
            &board,
            &gate,
        );
        assert_eq!(kept, vec![Action::Rearrange { from: 0, to: 2 }]);
    }

    /// 同身材互换的结果键等于当前棋盘，整批都该丢弃（不是只留第一个）。
    #[test]
    fn identical_swap_is_dropped_as_no_op_result() {
        let board = sample_board_with_two_identical();
        let gate = RearrangeGate::new(&board);
        assert_eq!(resulting_key(&board, 0, 1), board_key(&board));
        let kept = filter_rearrange(
            vec![
                Action::Rearrange { from: 0, to: 1 },
                Action::Rearrange { from: 1, to: 0 },
            ],
            &board,
            &gate,
        );
        assert!(kept.is_empty());
    }

    #[test]
    fn visited_states_are_dropped() {
        let board = sample_board();
        let mut gate = RearrangeGate::new(&board);
        let key = resulting_key(&board, 0, 1);
        gate.record(key.clone());
        assert!(!gate.keep(&key));
    }

    #[test]
    fn all_keys_are_order_and_identity_free() {
        let board = sample_board_with_two_identical();
        assert_eq!(board_key(&board), resulting_key(&board, 0, 0));
    }

    /// 越界与空棋盘都必须安全：返回当前棋盘键而不是 panic。
    #[test]
    fn out_of_range_indexes_are_safe() {
        let board = sample_board();
        assert_eq!(resulting_key(&board, 9, 0), board_key(&board));
        assert_eq!(resulting_key(&board, 0, 9), board_key(&board));
        assert!(resulting_key(&[], 0, 0).is_empty());
    }

    /// 非站位动作原样保留且顺序不变；站位只留下不在访问集合里的结果。
    #[test]
    fn non_rearrange_actions_keep_order() {
        let board = sample_board();
        let gate = RearrangeGate::new(&board);
        let kept = filter_rearrange(
            vec![
                Action::End,
                Action::Rearrange { from: 0, to: 1 },
                Action::Reroll,
                Action::Rearrange { from: 0, to: 0 },
                Action::Buy { slot: 0 },
            ],
            &board,
            &gate,
        );
        assert_eq!(
            kept,
            vec![
                Action::End,
                Action::Rearrange { from: 0, to: 1 },
                Action::Reroll,
                Action::Buy { slot: 0 },
            ]
        );
    }

    /// `reset` 后旧回合的记录失效，但当前棋盘本身仍然不可达。
    #[test]
    fn reset_clears_history_but_marks_current_board() {
        let board = sample_board();
        let mut gate = RearrangeGate::new(&board);
        let key = resulting_key(&board, 0, 1);
        gate.record(key.clone());
        assert!(!gate.keep(&key));

        gate.reset(&board);
        assert!(gate.keep(&key), "新回合应重新允许该结果键");
        assert!(
            !gate.keep(&board_key(&board)),
            "当前棋盘（原地不动）仍应被拒绝"
        );
    }
}
