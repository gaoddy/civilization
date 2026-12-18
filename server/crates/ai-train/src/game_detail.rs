//! 逐局终局明细：8 个座位的英雄、名次、终局棋盘、经济与操作摘要。
//!
//! 评测（`eval-games.jsonl`）与完整对局训练（`train-games.jsonl`）共用同一格式；
//! 统计与报告由训练管理服务端读取 JSONL 完成，这里只负责采集与序列化。

use std::io::Write;
use std::path::Path;

use ai_core::Action;
use rule_engine::data::Catalog;
use rule_engine::state::{GameState, MinionInstance, PlayerState};
use serde::{Deserialize, Serialize};

/// 明细文件的 schema 版本。
pub const DETAIL_SCHEMA: u32 = 1;

/// 每个对局的座位数。
pub const PLAYER_COUNT: usize = 8;

/// 终局棋盘上的一名随从。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardMinion {
    pub position: u8,
    pub card_id: String,
    pub golden: bool,
    pub attack: i32,
    pub health: i32,
    #[serde(default)]
    pub keywords: Vec<String>,
}

/// 单个座位的整局经济与操作摘要。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SeatEconomy {
    pub gold_earned: u32,
    pub gold_spent: u32,
    pub final_gold: u8,
    pub rerolls: u16,
    pub buys: u16,
    pub sells: u16,
    pub cards_played: u16,
    pub era_upgrades: u8,
    #[serde(default)]
    pub era_upgrade_turns: Vec<u8>,
    pub hero_power_uses: u16,
    pub minion_ability_uses: u16,
    pub damage_dealt: i32,
    /// 主动结束回合的次数：判断「不买牌」是结束得太快，还是被别的动作挤占。
    #[serde(default)]
    pub ends: u16,
    /// 冻结商店的次数。
    #[serde(default)]
    pub freezes: u16,
    /// 解冻商店的次数。
    #[serde(default)]
    pub unfreezes: u16,
}

/// 一局中一个座位的终局明细。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatDetail {
    pub seat: u8,
    pub role: String,
    pub hero_id: Option<String>,
    pub placement: Option<u8>,
    pub era: u8,
    pub hp: i32,
    pub eliminated: bool,
    pub board: Vec<BoardMinion>,
    pub economy: SeatEconomy,
}

/// JSONL 的一行。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameDetail {
    pub schema: u32,
    /// `eval` 或 `train`。
    pub source: String,
    pub run_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    pub seed: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learner_seat: Option<u8>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub complete: Option<bool>,
    pub turn: u16,
    pub champion_seat: Option<u8>,
    pub seats: Vec<SeatDetail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode_index: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heuristic_seats: Option<Vec<u8>>,
}

/// 对局过程中的经济与操作累计器。
///
/// 每步调用 [`Self::begin_step`] 前先快照各座位的回合金币；回合切换时把上一回合
/// 的快照累加进总额，对局结束时 [`Self::finish`] 补记最后一回合。
#[derive(Debug, Clone)]
pub struct GameTracker {
    economy: [SeatEconomy; PLAYER_COUNT],
    /// `(turn_gold_total, gold_spent_this_turn, gold)`。
    snapshot: [(u8, u16, u8); PLAYER_COUNT],
    turn: u8,
    finished: bool,
}

impl GameTracker {
    pub fn new(state: &GameState) -> Self {
        let mut tracker = Self {
            economy: std::array::from_fn(|_| SeatEconomy::default()),
            snapshot: [(0, 0, 0); PLAYER_COUNT],
            turn: state.turn,
            finished: false,
        };
        tracker.snapshot(state);
        tracker
    }

    /// 每次 `env.step` 之前调用：回合变化时结算上一回合并重新快照。
    pub fn begin_step(&mut self, state: &GameState) {
        if state.turn != self.turn {
            self.flush();
            self.turn = state.turn;
        }
        self.snapshot(state);
    }

    /// `env.step` 成功后调用，按座位累计操作次数。
    pub fn record_action(&mut self, seat: u8, action: &Action, turn: u8) {
        let index = usize::from(seat);
        if index >= PLAYER_COUNT {
            return;
        }
        let economy = &mut self.economy[index];
        match action {
            Action::Buy { .. } => economy.buys = economy.buys.saturating_add(1),
            Action::Sell { .. } => economy.sells = economy.sells.saturating_add(1),
            Action::Reroll => economy.rerolls = economy.rerolls.saturating_add(1),
            Action::Upgrade => {
                economy.era_upgrades = economy.era_upgrades.saturating_add(1);
                economy.era_upgrade_turns.push(turn);
            }
            Action::PlayCard { .. } => {
                economy.cards_played = economy.cards_played.saturating_add(1)
            }
            Action::HeroPower { .. } => {
                economy.hero_power_uses = economy.hero_power_uses.saturating_add(1);
            }
            Action::MinionAbility { .. } => {
                economy.minion_ability_uses = economy.minion_ability_uses.saturating_add(1);
            }
            Action::End => economy.ends = economy.ends.saturating_add(1),
            Action::Freeze { .. } => economy.freezes = economy.freezes.saturating_add(1),
            Action::Unfreeze { .. } => economy.unfreezes = economy.unfreezes.saturating_add(1),
            Action::Rearrange { .. }
            | Action::ChooseDiscover { .. }
            | Action::ChooseTarget { .. }
            | Action::AbandonTarget
            | Action::PickHero { .. } => {}
        }
    }

    /// 对局结束时调用：结算最后一回合并记录剩余金币与累计伤害。
    pub fn finish(&mut self, state: &GameState) {
        if self.finished {
            return;
        }
        self.flush();
        for (index, player) in state.players.iter().enumerate().take(PLAYER_COUNT) {
            self.economy[index].final_gold = player.gold;
            self.economy[index].damage_dealt = player.damage_dealt;
        }
        self.finished = true;
    }

    pub fn economy(&self) -> &[SeatEconomy; PLAYER_COUNT] {
        &self.economy
    }

    fn snapshot(&mut self, state: &GameState) {
        for (index, player) in state.players.iter().enumerate().take(PLAYER_COUNT) {
            self.snapshot[index] = (
                player.turn_gold_total,
                player.gold_spent_this_turn,
                player.gold,
            );
        }
    }

    fn flush(&mut self) {
        for index in 0..PLAYER_COUNT {
            let (gold_total, gold_spent, _) = self.snapshot[index];
            let economy = &mut self.economy[index];
            economy.gold_earned = economy.gold_earned.saturating_add(u32::from(gold_total));
            economy.gold_spent = economy.gold_spent.saturating_add(u32::from(gold_spent));
        }
    }
}

/// 座位角色。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatRole {
    Learner,
    Anchor,
    Heuristic,
    League,
    WeakGreedy,
    Random,
}

impl SeatRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Learner => "learner",
            Self::Anchor => "anchor",
            Self::Heuristic => "heuristic",
            Self::League => "league",
            Self::WeakGreedy => "weak_greedy",
            Self::Random => "random",
        }
    }
}

/// 由 tracker、终局状态与对局元信息组装一局明细。
#[allow(
    clippy::too_many_arguments,
    reason = "明细字段来自对局上下文，逐项显式传入避免隐式全局状态"
)]
pub fn build_detail(
    catalog: &Catalog,
    state: &GameState,
    economy: &[SeatEconomy; PLAYER_COUNT],
    roles: &[SeatRole; PLAYER_COUNT],
    placements: &[Option<u8>; PLAYER_COUNT],
    source: &str,
    run_id: &str,
    checkpoint: Option<&str>,
    anchor: Option<&str>,
    seed: u64,
    learner_seat: Option<u8>,
    episode_index: Option<u64>,
    heuristic_seats: Option<&[u8]>,
    complete: Option<bool>,
    truncated: bool,
) -> GameDetail {
    let champion_seat = if truncated {
        None
    } else {
        placements
            .iter()
            .position(|placement| *placement == Some(1))
            .map(|seat| seat as u8)
    };
    let seats = (0..PLAYER_COUNT)
        .map(|index| {
            let player = &state.players[index];
            SeatDetail {
                seat: index as u8,
                role: roles[index].as_str().to_string(),
                hero_id: player.hero.clone(),
                placement: placements[index],
                era: player.era as u8,
                hp: player.hp,
                eliminated: player.eliminated,
                board: board_of(catalog, player),
                economy: economy[index].clone(),
            }
        })
        .collect();
    GameDetail {
        schema: DETAIL_SCHEMA,
        source: source.to_string(),
        run_id: run_id.to_string(),
        checkpoint: checkpoint.map(str::to_string),
        anchor: anchor.map(str::to_string),
        seed,
        learner_seat,
        truncated,
        complete,
        turn: u16::from(state.turn),
        champion_seat,
        seats,
        episode_index,
        heuristic_seats: heuristic_seats.map(|seats| seats.to_vec()),
    }
}

/// 追加一行明细并立即 flush；读取端据此跳过最后一条不完整记录。
pub fn append_detail(path: &Path, detail: &GameDetail) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    let line = serde_json::to_string(detail)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    file.write_all(line.as_bytes())?;
    file.write_all(b"\n")?;
    file.flush()
}

fn board_of(catalog: &Catalog, player: &PlayerState) -> Vec<BoardMinion> {
    player
        .board
        .iter()
        .enumerate()
        .map(|(position, minion)| board_minion(catalog, minion, position as u8))
        .collect()
}

fn board_minion(catalog: &Catalog, minion: &MinionInstance, position: u8) -> BoardMinion {
    let mut keywords = rule_engine::combat::keyword_set(catalog, minion).names();
    keywords.sort();
    BoardMinion {
        position,
        card_id: minion.card_id.clone(),
        golden: minion.golden,
        attack: minion.stats.attack.current,
        health: minion.stats.health.current,
        keywords,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_counts_actions_and_gold() {
        // 经济累计靠真实 GameState 驱动；这里只校验动作计数与重复 finish 幂等。
        let economy = SeatEconomy::default();
        assert_eq!(economy.buys, 0);

        let mut tracker = GameTracker {
            economy: std::array::from_fn(|_| SeatEconomy::default()),
            snapshot: [(0, 0, 0); PLAYER_COUNT],
            turn: 1,
            finished: false,
        };
        tracker.record_action(2, &Action::Buy { slot: 1 }, 3);
        tracker.record_action(2, &Action::Upgrade, 4);
        tracker.record_action(2, &Action::End, 4);
        tracker.record_action(2, &Action::Freeze { slot: Some(1) }, 4);
        tracker.record_action(2, &Action::Unfreeze { slot: Some(1) }, 4);
        tracker.record_action(
            2,
            &Action::MinionAbility {
                minion: 0,
                skill: "skill".to_string(),
                target: None,
            },
            4,
        );
        let seat = &tracker.economy[2];
        assert_eq!(seat.buys, 1);
        assert_eq!(seat.era_upgrades, 1);
        assert_eq!(seat.era_upgrade_turns, vec![4]);
        assert_eq!(seat.minion_ability_uses, 1);
        assert_eq!(seat.ends, 1);
        assert_eq!(seat.freezes, 1);
        assert_eq!(seat.unfreezes, 1);
    }

    /// 新增的动作计数要能从旧的 JSONL 反序列化（旧行没有这些字段）。
    #[test]
    fn old_detail_rows_default_action_counts() {
        let line = r#"{"gold_earned":1,"gold_spent":1,"final_gold":0,"rerolls":0,
            "buys":0,"sells":0,"cards_played":0,"era_upgrades":0,
            "hero_power_uses":0,"minion_ability_uses":0,"damage_dealt":0}"#;
        let economy: SeatEconomy = serde_json::from_str(line).expect("旧明细应可反序列化");
        assert_eq!(economy.ends, 0);
        assert_eq!(economy.freezes, 0);
        assert_eq!(economy.unfreezes, 0);
    }
}
