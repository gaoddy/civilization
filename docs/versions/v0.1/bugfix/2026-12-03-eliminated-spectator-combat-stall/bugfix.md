# 已淘汰观战时卡在「等待战斗动作」，房间整段招募时长停在战斗阶段

状态：已修复待验证

## 现象与复现

- 真人被淘汰后进入观战，对局页停在战斗阶段，对手行一直显示「等待战斗动作…」，界面不再推进。
- 复现：开一间带机器人补位的房间（`bot_fill` 默认开启），真人死亡后存活者只剩服务端机器人；此后每个战斗阶段都停到下一回合招募截止才结算，客户端每回合都要等待约 75–120 秒。

## 影响范围

- 服务端房间推进（`server/crates/room-service/src/game.rs` 的战斗演示回报）。
- 观战者与仍在场的真人客户端只能观察到阶段与回合长时间不推进；不影响规则结算结果、协议字段与产品规则。

## 根因

- 所在层：服务端 `GameTask::enter_combat` 的战斗演示回报收集。
- 服务端机器人座位在进入战斗时即记为已回报（`combat_acks[seat] = true`），`mark_combat_played`、`settle_forfeit`、`mark_disconnect` 都会在补齐回报后检查 `all_combat_played()` 并立即结算。
- `enter_combat` 设置完参战座位与机器人回报后没有做同样的检查：真人被淘汰后存活座位全是机器人，进入战斗时回报就已集齐，却没有调用 `finish_combat`；唯一的推进来自 `tick` 的兜底，而兜底截止 `deadline` 是下一回合招募截止（`now + recruit_seconds(turn + 1)`），不是演示时长。
- 结果是房间每回合空闲等待整整一个招募时长。观战者不参与该场战斗、收不到 `CombatResult`，客户端的 `combat_is_current()` 始终为假，于是整段等待都显示「等待战斗动作…」。

## 修复方案

- `enter_combat` 在写入参战座位、机器人回报并下发本场 `CombatResult` 与视图后，检查 `all_combat_played()`；已集齐时调用 `finish_combat` 立即结算并继续推进，不再等兜底截止。
- 结算后由现有 `finish_combat → drive_bots` 路径继续驱动机器人；存活座位全是机器人时整局会在同一轮任务内打完，不再按招募时长空转。

## 验证方式

- 失败用例（修复前失败、修复后通过）：
  - `game::tests::combat_with_only_bot_participants_does_not_wait_for_deadline`：两个机器人座位参战，`enter_combat` 后阶段不得停在 `Combat`，回合必须推进。
- 回归用例：`cargo test -p room-service`（含 `bots_finish_recruit_without_humans` 改为断言全员机器人时直接打完对局、不再停在 `Combat`）。
- 静态检查：`cargo fmt --check`、`cargo clippy -p room-service --all-targets -- -D warnings`。
