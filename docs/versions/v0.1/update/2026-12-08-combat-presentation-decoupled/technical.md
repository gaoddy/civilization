# 战斗演示与服务端开战时刻解耦

分支：`fix/combat-started-at-decouple`
状态：方案已确认，实施完成待验证

## 产品规则（已确认）

- 战斗演示的进度只由客户端自己的帧推进决定，服务端时间字段不得让演示跳过动作、取消开场或改变首帧阵容。
- 重连发生在 `Combat` 阶段时，客户端从本场第一帧重新播放演示（含开战画面与开始音效），播完照常回报 `CombatPlayed`；不再按服务端时间接续。
- 受影响页面与状态：对局页战斗阶段的加载、重连与每场战斗装载；不改变结算结果、动作序列内容与阶段截止。

## 客户端方案

- `GameCombatView._start_combat`：删除 `startedAt` 解析、`elapsed_ms` 计算与 `CombatPlayback.PACE_MS` 门槛，装载后固定播开始音并显示 `CombatIntro`。
- `CombatPlayback`：删除 `started_at_unix`、`seek()` 与 `start()` 的第 4 个入参；演示只经 `advance(delta)` 推进，装载从 0 开始。
- `UIFormat.unix_from_rfc3339`：保留小数秒，供 `phaseDeadline` 等截止时间换算使用（与本次解耦独立，修的是同批缺陷的根因）。
- 重连路径不需要额外标记：只要收到本场 `CombatResult` 且归属当前回合，就从头播放并按现有逻辑回报一次 `CombatPlayed`。

## 协议与服务端

- 从 `protocol/schema/v1/messages.schema.json` 的 `CombatResult` 删除 `startedAt` 及其 required 项；样例同步删除。
- 服务端 `filter::combat_result` 删除 `started_at` 入参；`game.rs` 删除 `combat_started_at_ms` 字段、`combat_started_at()`、进入战斗时的赋值与结算/终局时的复位。
- 重新生成 `protocol/generated/protocol.rs`、`protocol/generated/protocol.gd`、`client/generated/protocol.gd` 与 `docs/current/technical/architecture/protocol-messages.md`。

## 兼容

- 开发阶段不为旧客户端保留字段；客户端与服务端同批发布。
- 服务端仍按原有阶段截止兜底推进，重连从头播放不会延长对局。

## 测试

- `_check_combat_ignores_started_at`、`_check_combat_replays_from_start` 覆盖新行为；旧的两个续播用例删除。
- `cargo test -p room-service --test filter --test game --test reconnect` 覆盖字段删除后的构造与下发。
- `make protocol-check`、`make protocol-rs-check` 校验生成物与契约一致。
