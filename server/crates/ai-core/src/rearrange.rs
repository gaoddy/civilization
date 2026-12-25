//! 站位候选去重：按「结果棋盘行为键」丢掉等价或无效的 `Rearrange`。
//!
//! 站位只改顺序，不改任何随从属性；同一回合内大量候选会落到同一个棋盘上：
//! 原地不动、两张完全相同的随从互换、以及棋盘中已有相同随从时不同下标得到同一
//! 排列。这里用纯下标模拟计算「执行后棋盘」的行为键，只做候选过滤，不新增动作、
//! 不调用引擎、不消耗随机流。
//!
//! 行为键必须能区分「战斗行为不同」的棋盘：除卡与攻防外，还包含已授予关键词与
//! 逐实例战斗状态（护盾/复生/潜行/复苏/潜伏/攻击次数/禁攻等）。宁可少去重，
//! 也不丢弃会改变战斗结果的合法站位。

use std::collections::BTreeSet;

use crate::{Action, ActionFeatures};
use rule_engine::effects::Duration;
use rule_engine::state::MinionInstance;

/// 单个随从的行为签名；不含实例编号。
///
/// `attack` / `health` 取 `StatComponent::current` 原始值，而不是截断到 0 的
/// `attack()` / `health()` 访问器，因此 `-1` 与 `0` 不会被当成同一状态。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct MinionKey {
    pub card_id: String,
    pub golden: bool,
    pub attack: i32,
    pub health: i32,
    /// 已授予关键词的 `(id, 时长档位)`，排序后入键，忽略原顺序差异。
    pub granted: Vec<(String, u8)>,
    pub shield_used: bool,
    pub reborn_used: bool,
    pub stealth_broken: bool,
    pub revive_used: bool,
    pub latent_used: bool,
    pub attacks_left: u8,
    pub cannot_attack: bool,
    pub delayed_battlecry_used: bool,
    pub breed: i32,
    pub breed_applied: i32,
    pub contagion: i32,
}

/// 棋盘行为键：按顺序的随从行为签名，不含实例编号。
pub type BoardKey = Vec<MinionKey>;

/// `Duration` 没有 `Ord`，映射成稳定档位后再排序。
///
/// 引擎的 `granted` 记录的是持续时间类别（不是剩余回合数）；档位只是排序用的
/// 稳定编码，`Instant < Combat < Permanent < Aura`。
fn duration_rank(duration: Duration) -> u8 {
    match duration {
        Duration::Instant => 0,
        Duration::Combat => 1,
        Duration::Permanent => 2,
        Duration::Aura => 3,
    }
}

fn minion_key(minion: &MinionInstance) -> MinionKey {
    let mut granted: Vec<(String, u8)> = minion
        .granted
        .iter()
        .map(|(keyword, duration)| (keyword.clone(), duration_rank(*duration)))
        .collect();
    granted.sort();
    MinionKey {
        card_id: minion.card_id.clone(),
        golden: minion.golden,
        attack: minion.stats.attack.current,
        health: minion.stats.health.current,
        granted,
        shield_used: minion.shield_used,
        reborn_used: minion.reborn_used,
        stealth_broken: minion.stealth_broken,
        revive_used: minion.revive_used,
        latent_used: minion.latent_used,
        attacks_left: minion.attacks_left,
        cannot_attack: minion.cannot_attack,
        delayed_battlecry_used: minion.delayed_battlecry_used,
        breed: minion.breed,
        breed_applied: minion.breed_applied,
        contagion: minion.contagion,
    }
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

/// 站位预算过滤 + 结果棋盘去重，作用在候选上、不进引擎。
///
/// 训练采样、完整对局评测、单座位构筑评测与线上神经解码共用这道防护：只允许
/// 本回合未用尽的站位预算，并按结果棋盘行为键去掉同批重复与已访问结果，避免
/// 贪心解码在「换过去再换回来」的无进展站位之间空转。开关关闭时只做预算过滤，
/// 顺序与数量不变。
pub fn prepare_candidates(
    candidates: Vec<(Action, ActionFeatures)>,
    board: &[MinionInstance],
    gate: &RearrangeGate,
    used: usize,
    max_rearrange: usize,
    dedupe: bool,
) -> Vec<(Action, ActionFeatures)> {
    let candidates: Vec<(Action, ActionFeatures)> = candidates
        .into_iter()
        .filter(|(action, _)| crate::rearrange_within_limit(action, used, max_rearrange))
        .collect();
    if !dedupe {
        return candidates;
    }
    let actions: Vec<Action> = candidates
        .iter()
        .map(|(action, _)| action.clone())
        .collect();
    let keep = keep_flags(&actions, board, gate);
    candidates
        .into_iter()
        .zip(keep)
        .filter_map(|(candidate, keep)| keep.then_some(candidate))
        .collect()
}

/// 只保留动作的版本，供线上解码在构造特征前过滤候选。
pub fn filter_actions(
    actions: Vec<Action>,
    board: &[MinionInstance],
    gate: &RearrangeGate,
    used: usize,
    max_rearrange: usize,
) -> Vec<Action> {
    let actions: Vec<Action> = actions
        .into_iter()
        .filter(|action| crate::rearrange_within_limit(action, used, max_rearrange))
        .collect();
    let keep = keep_flags(&actions, board, gate);
    actions
        .into_iter()
        .zip(keep)
        .filter_map(|(action, keep)| keep.then_some(action))
        .collect()
}

/// 一个座位在一个回合内的站位防护状态：已用次数与已访问结果棋盘。
#[derive(Debug, Clone, Default)]
pub struct RearrangeGuard {
    used: usize,
    gate: RearrangeGate,
}

impl RearrangeGuard {
    /// 以当前棋盘初始化（视为新回合，已访问集合只含当前棋盘）。
    pub fn new(board: &[MinionInstance]) -> Self {
        Self {
            used: 0,
            gate: RearrangeGate::new(board),
        }
    }

    /// 回合变化时重置：次数清零，已访问集合只含当前棋盘。
    pub fn reset(&mut self, board: &[MinionInstance]) {
        self.used = 0;
        self.gate.reset(board);
    }

    /// 本回合已执行的站位次数。
    pub fn used(&self) -> usize {
        self.used
    }

    /// 按默认口径（[`crate::MAX_REARRANGE_PER_TURN`] + 结果棋盘去重）过滤候选。
    pub fn filter(&self, actions: Vec<Action>, board: &[MinionInstance]) -> Vec<Action> {
        filter_actions(
            actions,
            board,
            &self.gate,
            self.used,
            crate::MAX_REARRANGE_PER_TURN,
        )
    }

    /// 站位成功执行后记录结果棋盘键并累加次数；非站位忽略。
    ///
    /// `board` 是执行前的棋盘；调用方只在引擎接受动作后调用。
    pub fn record(&mut self, board: &[MinionInstance], action: &Action) {
        if let Action::Rearrange { from, to } = action {
            self.record_key(resulting_key(board, usize::from(*from), usize::from(*to)));
        }
    }

    /// 站位成功执行后按结果棋盘键记录（调用方已算好键时使用）。
    pub fn record_key(&mut self, key: BoardKey) {
        self.used += 1;
        self.gate.record(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rule_engine::data::Catalog;
    use rule_engine::effects::Duration;
    use rule_engine::state::InstanceId;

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

    /// 两张同名同身材、仅一张带 `granted taunt` 的互换会改变战斗行为，必须保留。
    #[test]
    fn granted_keyword_difference_is_not_treated_as_no_op() {
        let mut board = sample_board_with_two_identical();
        board[0]
            .granted
            .push(("taunt".to_string(), Duration::Combat));
        let gate = RearrangeGate::new(&board);

        assert_ne!(resulting_key(&board, 0, 1), board_key(&board));
        assert_ne!(resulting_key(&board, 1, 0), board_key(&board));

        let kept = filter_rearrange(
            vec![
                Action::Rearrange { from: 0, to: 1 },
                Action::Rearrange { from: 1, to: 0 },
            ],
            &board,
            &gate,
        );
        // 两个方向得到同一结果键，同批只留第一个；但绝不能整批丢弃。
        assert_eq!(kept, vec![Action::Rearrange { from: 0, to: 1 }]);
    }

    /// `granted` 排序后入键：原顺序不同不算不同，时长档位不同必须区分。
    #[test]
    fn granted_signature_is_order_insensitive() {
        let mut first = sample_board();
        first[0].granted = vec![
            ("taunt".to_string(), Duration::Combat),
            ("poison".to_string(), Duration::Permanent),
        ];
        let mut second = first.clone();
        second[0].granted.reverse();
        assert_eq!(
            board_key(&first),
            board_key(&second),
            "granted 顺序不同不应造成假不同"
        );

        second[0].granted[0].1 = Duration::Instant;
        assert_ne!(
            board_key(&first),
            board_key(&second),
            "同一关键词的时长档位不同必须区分"
        );
    }

    /// 逐实例战斗状态必须进键；只差其中一个字段的互换不能被当成空操作。
    #[test]
    fn per_instance_combat_state_is_part_of_key() {
        fn assert_distinguishes(mutate: impl Fn(&mut MinionInstance)) {
            let base_board = sample_board_with_two_identical();
            let base = board_key(&base_board);
            let mut changed = base_board;
            mutate(&mut changed[0]);
            assert_ne!(board_key(&changed), base);
        }

        assert_distinguishes(|minion| minion.shield_used = true);
        assert_distinguishes(|minion| minion.reborn_used = true);
        assert_distinguishes(|minion| minion.stealth_broken = true);
        assert_distinguishes(|minion| minion.revive_used = true);
        assert_distinguishes(|minion| minion.latent_used = true);
        assert_distinguishes(|minion| minion.attacks_left = 1);
        assert_distinguishes(|minion| minion.cannot_attack = true);
        assert_distinguishes(|minion| minion.delayed_battlecry_used = true);
        assert_distinguishes(|minion| minion.breed = 1);
        assert_distinguishes(|minion| minion.breed_applied = 1);
        assert_distinguishes(|minion| minion.contagion = 1);
    }

    /// 原始攻防参与建键：`-1` 与 `0` 的战斗含义不同，截断到非负会误判等价。
    #[test]
    fn raw_stats_distinguish_negative_from_zero() {
        let mut zeroed = sample_board();
        for minion in &mut zeroed {
            minion.stats.attack.current = 0;
            minion.stats.health.current = 0;
        }
        let mut negative = zeroed.clone();
        negative[0].stats.health.current = -1;
        assert_ne!(board_key(&zeroed), board_key(&negative), "-1 与 0 不能同键");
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
