//! 对局事件：引擎把状态变化以事件形式返回，供协议层同步。

use crate::data::Era;
use crate::state::{InstanceId, Phase, Seat};

/// 一次引擎调用产生的事件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameEvent {
    TurnStarted {
        turn: u8,
    },
    PhaseChanged {
        phase: Phase,
        turn: u8,
    },
    MinionBought {
        seat: Seat,
        slot: u8,
        card_id: String,
    },
    MinionSold {
        seat: Seat,
        minion: InstanceId,
    },
    /// 随从从手牌置入棋盘：入场本身已生效，战吼可能随后进入目标待选。
    MinionPlayed {
        seat: Seat,
        card_id: String,
        minion: InstanceId,
    },
    ShopRolled {
        seat: Seat,
    },
    EraUpgraded {
        seat: Seat,
        era: Era,
    },
    TripleFormed {
        seat: Seat,
        card_id: String,
        /// 合成出的金色随从实例编号。
        golden_instance_id: InstanceId,
        /// 被合成的三张副本实例编号（升序）。
        sources: Vec<InstanceId>,
    },
    CardDiscovered {
        seat: Seat,
        card_id: String,
    },
    /// 手牌已满时科学家获得的效果牌被烧掉：只供引擎与后续机制观测，不下发客户端。
    CardBurned {
        seat: Seat,
        card_id: String,
    },
    DamageTaken {
        seat: Seat,
        amount: i32,
    },
    PlayerEliminated {
        seat: Seat,
        place: u8,
    },
    CombatResolved {
        winner: Seat,
        loser: Seat,
        damage: i32,
    },
    /// 双方同回合清场：平局，只供观测，不对应协议事件。
    CombatDrawn {
        a: Seat,
        b: Seat,
    },
    GameOver {
        ranking: Vec<Seat>,
    },
}
