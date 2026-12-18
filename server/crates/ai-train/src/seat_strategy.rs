//! 八人完整对局每局每个座位的训练策略配置。
//!
//! 一个座位可以固定一个策略，也可以给一组候选策略按局确定性抽取（局种子 + 座位 + 局序号）。
//! 没有配置的座位沿用默认安排：势函数列表长度 N 个 `current` 座位按局轮换，`heuristic_seats` 个
//! 座位固定启发式，其余座位走联盟 PFSP 抽样。配置覆盖全部 8 个座位，显式配置优先于默认安排：
//! 可以把多个座位配成 `current` 让同一局有多个座位同时学习，也可以把某座位配成其他策略使其
//! 轮到默认 `current` 座位时也不学习。评测的座位解析沿用同一套配置：`current` 表示被评测权重，
//! `league` 从锚点池抽样；评测未配置任何座位时默认每局 3 个学习者座位。

use std::collections::BTreeMap;

use rule_engine::state::Seat;

use crate::env::PLAYER_COUNT;
use crate::random_policy::RandomPolicy;

/// 一个座位在完整对局里的策略来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SeatStrategy {
    /// 当前策略（训练中为当前训练策略，评测中为被评测权重）；该座位受其控制。
    Current,
    /// 联盟 PFSP 抽样（当前策略 / 快照 / 锚点）；抽到当前策略时同样进入批次。
    League,
    /// 固定启发式机器人（与评测锚点同口径）。
    Heuristic,
    /// 固定弱贪心机器人（能买就买最便宜的、有空位就出牌、否则结束回合）。
    WeakGreedy,
    /// 固定随机动作。
    Random,
}

impl SeatStrategy {
    /// 全部可配置策略，供解析与错误提示使用。
    pub const ALL: [Self; 5] = [
        Self::Current,
        Self::League,
        Self::Heuristic,
        Self::WeakGreedy,
        Self::Random,
    ];

    /// 解析配置字符串；不接受别名与空串。
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "current" => Some(Self::Current),
            "league" => Some(Self::League),
            "heuristic" => Some(Self::Heuristic),
            "weak_greedy" => Some(Self::WeakGreedy),
            "random" => Some(Self::Random),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::League => "league",
            Self::Heuristic => "heuristic",
            Self::WeakGreedy => "weak_greedy",
            Self::Random => "random",
        }
    }
}

/// 一个座位的策略候选池：只有一个元素是固定策略，多个元素按局等概率抽一个。
///
/// 同一策略可以重复写入以加权（例如 `heuristic,heuristic,league`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatStrategyPool {
    strategies: Vec<SeatStrategy>,
}

impl SeatStrategyPool {
    /// 构造非空策略池；空池会报错，避免配置错误在训练时静默回落。
    pub fn new(strategies: Vec<SeatStrategy>) -> Result<Self, String> {
        if strategies.is_empty() {
            return Err("座位策略至少需要一个候选".to_string());
        }
        Ok(Self { strategies })
    }

    /// 单个固定策略。
    pub fn single(strategy: SeatStrategy) -> Self {
        Self {
            strategies: vec![strategy],
        }
    }

    pub fn strategies(&self) -> &[SeatStrategy] {
        &self.strategies
    }

    /// 该局该座位实际使用的策略；多候选时用传入随机流等概率抽取。
    pub fn pick(&self, rng: &mut RandomPolicy) -> SeatStrategy {
        if self.strategies.len() == 1 {
            return self.strategies[0];
        }
        let index = rng.below(self.strategies.len() as u64) as usize;
        self.strategies[index]
    }
}

/// 按座位索引保存的策略覆盖配置；缺失的座位走默认安排。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeatStrategyConfig {
    seats: BTreeMap<Seat, SeatStrategyPool>,
}

impl SeatStrategyConfig {
    /// 设置一个座位的策略池。
    pub fn set(&mut self, seat: Seat, pool: SeatStrategyPool) -> Result<(), String> {
        if usize::from(seat) >= PLAYER_COUNT {
            return Err(format!(
                "座位下标 {seat} 超出范围（应为 0..{PLAYER_COUNT}）"
            ));
        }
        self.seats.insert(seat, pool);
        Ok(())
    }

    /// 覆盖配置的策略池；未配置返回 `None`。
    pub fn get(&self, seat: Seat) -> Option<&SeatStrategyPool> {
        self.seats.get(&seat)
    }

    pub fn is_empty(&self) -> bool {
        self.seats.is_empty()
    }

    /// 规范化的 `座位=策略[,策略...]` 列表，按座位升序；用于签名与展示。
    pub fn to_specs(&self) -> Vec<String> {
        self.seats
            .iter()
            .map(|(seat, pool)| {
                let strategies = pool
                    .strategies()
                    .iter()
                    .map(|strategy| strategy.as_str())
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{seat}={strategies}")
            })
            .collect()
    }

    /// 解析 `座位=策略[,策略...]` 形式的一条配置。
    pub fn parse_assignment(spec: &str) -> Result<(Seat, SeatStrategyPool), String> {
        let (seat_text, strategies_text) = spec
            .split_once('=')
            .ok_or_else(|| format!("--seat-strategy 需要 <座位>=<策略[,策略...]> 形式：{spec}"))?;
        let seat: Seat = seat_text
            .trim()
            .parse()
            .map_err(|_| format!("--seat-strategy 座位不是整数：{seat_text}"))?;
        if usize::from(seat) >= PLAYER_COUNT {
            return Err(format!(
                "座位下标 {seat} 超出范围（应为 0..{PLAYER_COUNT}）"
            ));
        }
        let mut strategies = Vec::new();
        for token in strategies_text.split(',') {
            let token = token.trim();
            let strategy = SeatStrategy::parse(token).ok_or_else(|| {
                let allowed = SeatStrategy::ALL
                    .iter()
                    .map(|strategy| strategy.as_str())
                    .collect::<Vec<_>>()
                    .join("、");
                format!("未知座位策略 {token}，只支持 {allowed}")
            })?;
            strategies.push(strategy);
        }
        Ok((seat, SeatStrategyPool::new(strategies)?))
    }

    /// 把一条 `座位=策略[,策略...]` 配置写入本章配置；同一座位重复配置以后者为准。
    pub fn apply_assignment(&mut self, spec: &str) -> Result<(), String> {
        let (seat, pool) = Self::parse_assignment(spec)?;
        self.set(seat, pool)
    }
}

/// 某局某座位的策略池抽取随机流：由局种子、局序号与座位确定，不依赖线程顺序。
pub(crate) fn pool_rng(seed: u64, episode_index: usize, seat: Seat) -> RandomPolicy {
    RandomPolicy::new(
        seed ^ (episode_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (u64::from(seat)).wrapping_mul(0x5851_F42D_4C95_7F2D),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 单策略固定返回该策略；多策略按（局种子, 局序号, 座位）确定且能覆盖全部候选。
    #[test]
    fn seat_strategy_pool_picks_single_or_deterministic_multi() {
        let single = SeatStrategyPool::single(SeatStrategy::Heuristic);
        let mut rng = pool_rng(7, 0, 1);
        assert_eq!(single.pick(&mut rng), SeatStrategy::Heuristic);
        assert_eq!(single.pick(&mut rng), SeatStrategy::Heuristic);

        let pool = SeatStrategyPool::new(vec![SeatStrategy::Heuristic, SeatStrategy::WeakGreedy])
            .expect("非空策略池");
        let pick = |seed: u64, episode: usize, seat: Seat| {
            let mut rng = pool_rng(seed, episode, seat);
            pool.pick(&mut rng)
        };
        assert_eq!(pick(7, 3, 2), pick(7, 3, 2), "同一局同座位的抽样必须确定");
        let mut seen = std::collections::BTreeSet::new();
        for episode in 0..64 {
            seen.insert(pick(7, episode, 2));
        }
        assert_eq!(seen.len(), 2, "多候选策略池应覆盖全部候选：{seen:?}");
    }

    /// 策略字符串解析只接受固定五种取值；空候选报错。
    #[test]
    fn seat_strategy_parses_names_and_rejects_bad_input() {
        for strategy in SeatStrategy::ALL {
            assert_eq!(SeatStrategy::parse(strategy.as_str()), Some(strategy));
        }
        assert_eq!(SeatStrategy::parse("weak"), None);
        assert_eq!(SeatStrategy::parse(""), None);
        assert!(SeatStrategyPool::new(Vec::new()).is_err());
    }

    /// 座位赋值解析支持多个候选；座位越界与未知策略都给出明确错误。
    #[test]
    fn parse_seat_strategy_assignment_accepts_single_and_multi() {
        let (seat, pool) =
            SeatStrategyConfig::parse_assignment("3=heuristic,weak_greedy").expect("多候选");
        assert_eq!(seat, 3);
        assert_eq!(
            pool.strategies(),
            &[SeatStrategy::Heuristic, SeatStrategy::WeakGreedy]
        );

        let (seat, pool) = SeatStrategyConfig::parse_assignment("0=league").expect("单策略");
        assert_eq!(seat, 0);
        assert_eq!(pool.strategies(), &[SeatStrategy::League]);

        assert!(SeatStrategyConfig::parse_assignment("8=heuristic").is_err());
        assert!(SeatStrategyConfig::parse_assignment("1=unknown").is_err());
        assert!(SeatStrategyConfig::parse_assignment("heuristic").is_err());
        assert!(SeatStrategyConfig::parse_assignment("1=").is_err());
    }

    /// 配置按座位覆盖：设置一个座位不影响其他座位，未配置座位保持为空。
    #[test]
    fn seat_strategy_config_overrides_only_configured_seats() {
        let mut config = SeatStrategyConfig::default();
        config.apply_assignment("6=heuristic").expect("写入座位 6");
        assert_eq!(
            config.get(6).map(|pool| pool.strategies()),
            Some(&[SeatStrategy::Heuristic][..])
        );
        assert!(config.get(5).is_none());
        assert!(!config.is_empty());
    }
}
