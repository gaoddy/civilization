//! 量子链的共享数值重算。
//!
//! 链接写在 [`crate::state::MinionInstance::chain_with`]，双向保存。每次招募
//! 状态变化、回合开始与进入战斗前，从零重算链接双方的 `chain` 层：攻击力取
//! 两者基础层（不含链层）的较高值，生命值上限同样取较高值；关键词、成长层与
//! 光环不共享。战斗快照携带重算后的层，战斗内不再重算；链随从阵亡时由战斗
//! 模块解除链接，并把存活方的链层清零。

use std::collections::BTreeSet;

use crate::engine::Engine;
use crate::state::{GameState, InstanceId, Seat};

impl Engine {
    /// 全量重算未出局玩家的量子链；遍历顺序为座位升序。
    pub fn recompute_chains(&self, state: &mut GameState) {
        let mut seats: Vec<Seat> = state
            .players
            .iter()
            .filter(|player| !player.eliminated)
            .map(|player| player.seat)
            .collect();
        seats.sort_unstable();
        for seat in seats {
            self.recompute_chains_for(state, seat);
        }
    }

    /// 只重算一个座位的量子链。
    ///
    /// 链接只存在于同一玩家的棋盘内，因此先清理伙伴缺失或不再互指的链接，
    /// 再把未链接随从的链层清零，最后按实例编号升序处理每个互链对。
    /// 只读随机流，结果只取决于当前数值。
    pub fn recompute_chains_for(&self, state: &mut GameState, seat: Seat) {
        let Some(player) = state.players.get_mut(usize::from(seat)) else {
            return;
        };
        let alive: BTreeSet<InstanceId> = player
            .board
            .iter()
            .map(|minion| minion.instance_id)
            .collect();
        let links: Vec<(InstanceId, Option<InstanceId>)> = player
            .board
            .iter()
            .map(|minion| (minion.instance_id, minion.chain_with))
            .collect();
        for (id, link) in &links {
            let Some(partner) = *link else {
                continue;
            };
            let mutual = player
                .board
                .iter()
                .any(|minion| minion.instance_id == partner && minion.chain_with == Some(*id));
            if (!alive.contains(&partner) || !mutual)
                && let Some(minion) = player
                    .board
                    .iter_mut()
                    .find(|minion| minion.instance_id == *id)
            {
                minion.chain_with = None;
            }
        }

        for minion in &mut player.board {
            if minion.chain_with.is_none() {
                minion.stats.attack.set_chain(0);
                minion.stats.health.set_chain(0);
            }
        }

        let pairs: Vec<(InstanceId, InstanceId)> = player
            .board
            .iter()
            .filter_map(|minion| {
                let partner = minion.chain_with?;
                (minion.instance_id < partner).then_some((minion.instance_id, partner))
            })
            .collect();
        for (first, second) in pairs {
            let Some(first_index) = player
                .board
                .iter()
                .position(|minion| minion.instance_id == first)
            else {
                continue;
            };
            let Some(second_index) = player
                .board
                .iter()
                .position(|minion| minion.instance_id == second)
            else {
                continue;
            };

            let first_attack = player.board[first_index].stats.attack.layers()
                - player.board[first_index].stats.attack.chain;
            let second_attack = player.board[second_index].stats.attack.layers()
                - player.board[second_index].stats.attack.chain;
            let shared_attack = first_attack.max(second_attack);
            player.board[first_index]
                .stats
                .attack
                .set_chain(shared_attack - first_attack);
            player.board[second_index]
                .stats
                .attack
                .set_chain(shared_attack - second_attack);

            let first_health = player.board[first_index].stats.health.layers()
                - player.board[first_index].stats.health.chain;
            let second_health = player.board[second_index].stats.health.layers()
                - player.board[second_index].stats.health.chain;
            let shared_health = first_health.max(second_health);
            player.board[first_index]
                .stats
                .health
                .set_chain(shared_health - first_health);
            player.board[second_index]
                .stats
                .health
                .set_chain(shared_health - second_health);
        }
    }
}
