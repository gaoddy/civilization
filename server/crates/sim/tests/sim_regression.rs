//! 启发式行为的特征化回归：整局驱动重构后，同一批种子的对局必须逐位不变。
//!
//! 2026-11-26 重定：手牌已满时发现不再登记待选（原先会让座位卡在无法消费的
//! 待选上），发现触发点与随机流消耗改变，seed 7 与 seed 11 的最终哈希与事件
//! 哈希随之改变。
//!
//! 2026-12-01 重定：完整战术决策系统（`a9c9171d`）与流派转型卖出门槛修复改变
//! 了启发式机器人的卖出与买牌路径，seed 7 与 seed 11 的最终哈希与事件哈希
//! 随之改变。

#[test]
fn heuristic_hashes_are_unchanged() {
    let seed7 = sim::run_games(1, 7, 8).expect("seed 7");
    assert_eq!(seed7.games[0].final_hash, 0xaebc_dd71_43c0_75b3);
    assert_eq!(seed7.games[0].event_hash, 0x6c7f_5a9d_23c0_e9ed);

    let seed11 = sim::run_games(1, 11, 8).expect("seed 11");
    assert_eq!(seed11.games[0].final_hash, 0x805b_356d_d525_003b);
    assert_eq!(seed11.games[0].event_hash, 0x66f3_4cf0_aff2_48f7);
}
