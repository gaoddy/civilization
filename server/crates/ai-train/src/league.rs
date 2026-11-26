//! 自博弈联盟：当前策略 + 最近 32 个快照 + 锚点集合。
//!
//! 当前策略在采样里占固定 50%；其余采样走 PFSP：按「对每个对手的历史胜率」
//! 加权，权重集中在 50% 附近——赢得太轻松或总输的对手都学不到东西。
//! 对手池为空时稳定回落到当前策略，不落到随机兜底。

use std::collections::{HashMap, VecDeque};

use ai_model::Weights;
use rule_engine::candidates::SEAT_COUNT;
use rule_engine::state::Seat;

use crate::random_policy::RandomPolicy;

/// 默认保留的快照数（设计 D7：快照池容量 32）。
pub const SNAPSHOT_CAPACITY: usize = 32;
/// 当前策略的采样权重（百分比）；其余落到 PFSP 对手池。
pub const CURRENT_WEIGHT: u64 = 50;
/// PFSP 权重曲线的宽度：胜率偏离 50% 这个量级后权重迅速衰减。
pub const PFSP_SIGMA: f64 = 0.25;
/// PFSP 权重下限，保证每个对手都还有机会被抽到。
pub const PFSP_FLOOR: f64 = 0.05;

/// 联盟给出的对手身份。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PolicyId {
    /// 正在训练的当前策略。
    Current,
    /// 历史快照，`0` 是最早保留的，越大越新。
    Snapshot(usize),
    /// 固定的启发式/历史权重锚点，下标见 [`League::anchors`]。
    Anchor(usize),
    /// 锚点缺席时的随机兜底；PFSP 采样不会产出它。
    Random,
}

/// 一个快照在联盟里的稳定身份。
///
/// `PolicyId::Snapshot` 的下标会随淘汰前移，胜率记账必须按写入时的身份，
/// 否则淘汰一份快照后，统计会错挂到别的快照上。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum OpponentKey {
    Snapshot(u64),
    Anchor(usize),
}

/// 对某个对手的胜负记账。
#[derive(Debug, Clone, Copy, Default)]
struct Stats {
    wins: u32,
    losses: u32,
}

impl Stats {
    fn win_rate(&self) -> f64 {
        let total = self.wins + self.losses;
        if total == 0 {
            0.5
        } else {
            f64::from(self.wins) / f64::from(total)
        }
    }
}

struct Snapshot {
    id: u64,
    weights: Weights,
}

/// 对手池。
pub struct League {
    /// 每个座位一条独立随机流，采样结果与座位决策顺序无关。
    rngs: Vec<RandomPolicy>,
    capacity: usize,
    snapshots: VecDeque<Snapshot>,
    next_snapshot_id: u64,
    anchors: Vec<Weights>,
    stats: HashMap<OpponentKey, Stats>,
}

impl League {
    pub fn new(seed: u64, capacity: usize) -> Self {
        Self {
            rngs: (0..SEAT_COUNT)
                .map(|seat| RandomPolicy::new(seed ^ (seat as u64).wrapping_mul(0x9E37_79B9)))
                .collect(),
            capacity,
            snapshots: VecDeque::new(),
            next_snapshot_id: 0,
            anchors: Vec::new(),
            stats: HashMap::new(),
        }
    }

    /// 加入一份快照；超出容量时丢弃最早的，并清掉它的胜率记录。
    pub fn add_snapshot(&mut self, weights: Weights) {
        if self.capacity == 0 {
            return;
        }
        while self.snapshots.len() >= self.capacity {
            if let Some(evicted) = self.snapshots.pop_front() {
                self.stats.remove(&OpponentKey::Snapshot(evicted.id));
            }
        }
        let id = self.next_snapshot_id;
        self.next_snapshot_id += 1;
        self.snapshots.push_back(Snapshot { id, weights });
    }

    /// 保留中的快照数。
    pub fn snapshot_count(&self) -> usize {
        self.snapshots.len()
    }

    /// 第一个锚点；没有锚点时返回 `None`。
    pub fn anchor(&self) -> Option<&Weights> {
        self.anchors.first()
    }

    /// 锚点集合。
    pub fn anchors(&self) -> &[Weights] {
        &self.anchors
    }

    /// 用单一锚点替换整个锚点集合（评测与旧调用方的入口）。
    pub fn set_anchor(&mut self, weights: Weights) {
        self.anchors.clear();
        self.stats
            .retain(|key, _| !matches!(key, OpponentKey::Anchor(_)));
        self.anchors.push(weights);
    }

    /// 追加一个锚点。
    pub fn add_anchor(&mut self, weights: Weights) {
        self.anchors.push(weights);
    }

    /// 回写一局对某个对手的胜负：`won` 是从当前策略一侧看的。
    pub fn record_outcome(&mut self, policy: PolicyId, won: bool) {
        let Some(key) = self.key(policy) else {
            return;
        };
        let stats = self.stats.entry(key).or_default();
        if won {
            stats.wins += 1;
        } else {
            stats.losses += 1;
        }
    }

    /// 对某个对手的历史胜率；没记过账时按 50% 处理。
    pub fn win_rate(&self, policy: PolicyId) -> f64 {
        self.key(policy)
            .and_then(|key| self.stats.get(&key))
            .map(Stats::win_rate)
            .unwrap_or(0.5)
    }

    /// 已经记过账的对手数（快照淘汰后同步减少）。
    pub fn recorded_opponents(&self) -> usize {
        self.stats.len()
    }

    /// 给该座位抽一个对手：50% 当前策略，其余按 PFSP 从对手池里取。
    pub fn sample(&mut self, seat: Seat) -> PolicyId {
        let index = usize::from(seat);
        if self.rngs[index].below(100) < CURRENT_WEIGHT {
            return PolicyId::Current;
        }
        let pool: Vec<PolicyId> = (0..self.snapshots.len())
            .map(PolicyId::Snapshot)
            .chain((0..self.anchors.len()).map(PolicyId::Anchor))
            .collect();
        if pool.is_empty() {
            return PolicyId::Current;
        }
        let weights: Vec<u64> = pool
            .iter()
            .map(|policy| pfsp_weight(self.win_rate(*policy)))
            .collect();
        let total: u64 = weights.iter().sum();
        let mut roll = self.rngs[index].below(total);
        let mut chosen = PolicyId::Current;
        for (policy, weight) in pool.into_iter().zip(weights) {
            chosen = policy;
            if roll < weight {
                return policy;
            }
            roll -= weight;
        }
        chosen
    }

    /// 快照或锚点的权重；当前策略与随机兜底由调用方自己解决。
    pub fn weights(&self, policy: PolicyId) -> Option<&Weights> {
        match policy {
            PolicyId::Snapshot(index) => self.snapshots.get(index).map(|entry| &entry.weights),
            PolicyId::Anchor(index) => self.anchors.get(index),
            PolicyId::Current | PolicyId::Random => None,
        }
    }

    fn key(&self, policy: PolicyId) -> Option<OpponentKey> {
        match policy {
            PolicyId::Snapshot(index) => self
                .snapshots
                .get(index)
                .map(|entry| OpponentKey::Snapshot(entry.id)),
            PolicyId::Anchor(index) if index < self.anchors.len() => {
                Some(OpponentKey::Anchor(index))
            }
            PolicyId::Current | PolicyId::Anchor(_) | PolicyId::Random => None,
        }
    }
}

/// PFSP 采样权重（整数微单位）：胜率越接近 50% 越高。
fn pfsp_weight(win_rate: f64) -> u64 {
    let z = (win_rate - 0.5) / PFSP_SIGMA;
    let weight = (-z * z).exp().max(PFSP_FLOOR);
    (weight * 1_000_000.0).round() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weights(tag: usize) -> Weights {
        Weights {
            tensors: std::collections::BTreeMap::from([("tag".to_string(), vec![tag as f32])]),
            card_count: 0,
            hero_count: 0,
            skill_count: 0,
        }
    }

    /// 对手池为空时不能落到随机兜底：`Random` 与当前策略在训练侧的解析路径不同，
    /// 空联盟必须稳定地自博弈。
    #[test]
    fn empty_pool_falls_back_to_current() {
        let mut league = League::new(0, 8);
        for _ in 0..200 {
            assert_eq!(league.sample(0), PolicyId::Current);
        }
    }

    /// PFSP 权重集中在胜率 50% 附近：0 胜 10 负、10 胜 0 负都不如 5 胜 5 负有价值。
    #[test]
    fn pfsp_prefers_even_winrate_opponents() {
        let mut league = League::new(7, 8);
        league.add_snapshot(weights(0));
        league.add_snapshot(weights(1));
        league.add_snapshot(weights(2));
        for _ in 0..10 {
            league.record_outcome(PolicyId::Snapshot(0), true); // 10 胜 0 负
            league.record_outcome(PolicyId::Snapshot(1), false); // 0 胜 10 负
        }
        for _ in 0..5 {
            league.record_outcome(PolicyId::Snapshot(2), true); // 5 胜 5 负
            league.record_outcome(PolicyId::Snapshot(2), false);
        }

        let mut counts = [0usize; 3];
        for _ in 0..4000 {
            match league.sample(0) {
                PolicyId::Snapshot(index) => counts[index] += 1,
                PolicyId::Current => {}
                other => panic!("不该抽到 {other:?}"),
            }
        }
        assert!(
            counts[2] > counts[0] * 3 && counts[2] > counts[1] * 3,
            "胜率 50% 的对手应被明显优先：{counts:?}"
        );
    }

    /// 锚点集合可以有多个，PFSP 在它们之间也会按胜率分配权重。
    #[test]
    fn two_anchors_both_sampled() {
        let mut league = League::new(3, 8);
        league.add_anchor(weights(0));
        league.add_anchor(weights(1));
        let mut seen = [false; 2];
        for _ in 0..2000 {
            match league.sample(0) {
                PolicyId::Anchor(index) => seen[index] = true,
                PolicyId::Current => {}
                other => panic!("不该抽到 {other:?}"),
            }
        }
        assert_eq!(seen, [true, true], "两个锚点都应被采样到");
    }

    /// 快照被淘汰后它的胜率记录一并清掉，避免统计无限增长。
    #[test]
    fn evicted_snapshot_drops_its_stats() {
        let mut league = League::new(5, 2);
        league.add_snapshot(weights(0));
        league.add_snapshot(weights(1));
        league.record_outcome(PolicyId::Snapshot(0), true);
        league.record_outcome(PolicyId::Snapshot(1), false);
        assert_eq!(league.recorded_opponents(), 2);
        league.add_snapshot(weights(2));
        // 淘汰的是最早那份；只留下另一份快照的统计。
        assert_eq!(league.recorded_opponents(), 1);
    }
}
