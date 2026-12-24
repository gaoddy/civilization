# 令牌续登不接管房间，客户端重启后卡在大厅且无法创建房间

状态：已修复（本地测试通过，待 dev 部署后验证）

## 现象与复现

- 现象：客户端重启后停在登录页续登直接进入大厅，此时点「创建房间」提示「当前阶段不能执行该操作」；服务端日志显示账号仍属于一局进行中的房间，等该局自然结束（实测约 20 分钟）后才恢复。
- 复现：
  1. 同一账号开一局房间局（1 真人 + 7 机器人补位）并开始。
  2. 关闭客户端后在新进程启动，本机保存的续登令牌自动登录进入大厅。
  3. 点击「创建房间」，服务端拒绝，客户端提示通用文案，无法进入房间。
- 触发条件：账号在服务端仍有活跃房间（等待房间或进行中对局）时，以 `AuthRequest{token}` 令牌续登建立新连接。
- 影响版本：dev 环境 `2026-12-24` 构建（`e3189e6f`）；影响所有非 Steam 平台客户端重启场景。

## 影响范围

- 重启前在对局中的账号：无法回到对局，也无法创建房间、加入或匹配，直到原局结束；原对局无真人操作继续按阶段截止推进，浪费约 20 分钟。
- 重启前在等待房间的账号：无法回到原房间，同样被挡住创建房间。
- 无脏数据；房间只在服务端内存，对局结束销毁后恢复。

## 根因

- 所在层：`server/crates/room-service/src/net.rs` 的 `establish_session`。
- 机制：房间接管 `takeover_room` 被 `is_new_login` 门控，而 `AuthRequest{token}` 被判为 `is_new_login = false`（为不轮换令牌、不对旧连接发 `SESSION_REPLACED`）。令牌续登因此跳过接管，新连接只收到 `AuthResult`，账号仍登记在房间内；客户端本地也没有房间状态，落到大厅；随后 `CreateRoom` 命中 `room.is_some()` 被拒。
- 产品规则（`docs/current/product/accounts-and-distribution.md` §4、`docs/current/product/ui/pages/login.md`）要求续登成功后进入账号当前状态（大厅、房间或对局）；实现把「不顶号」与「不接管」耦合到了同一个标志上。
- 证据：dev 服务端日志 `17:21:00 start room=room_3`，客户端 `17:38:14` 启动续登，`17:40:51 game_over roomId=room_3`；期间 `CreateRoom` 被拒（服务端 `room.is_some()` 分支返回 `INVALID_STAGE`），对局结束后恢复。

## 修复方案

- 修复层次：连接认证层（`establish_session`），不改房间 actor 与对局逻辑。
- 把「接管活跃房间」从 `is_new_login` 解耦：认证成功（含令牌续登）后统一按 `RoomRegistry::room_of_player` 探测座位并走 `RoomMessage::Reconnect` 接管；`SessionReplaced` 顶号通知与令牌轮换仍只对新登录生效，续登仍不顶号。
- 客户端重连后仍会补发 `Reconnect{roomId, lastSeq}`：当连接已挂接同一房间时按幂等处理，不返回错误，也不重复登记发送端；挂接不同房间时返回 `ALREADY_IN_ROOM`。
- 兼容：无，当前处于开发阶段。

## 验证方式

- 失败用例（修复前失败、修复后通过）：`single_session::token_relogin_takes_over_waiting_room`、`e2e::reconnect_with_token_returns_snapshot`（token 续登直接收到房间状态，无需先补发 `Reconnect`）。
- 回归点：`single_session::token_relogin_does_not_kick_previous_connection`、`single_session::second_login_takes_over_lobby_room`、`reconnect::reconnect_during_pick_returns_hero_pick`、`reconnect::reconnect_after_start_returns_snapshot`、`e2e::stale_disconnect_does_not_release_reconnected_seat`、`e2e::lobby_disconnect_keeps_seat_within_grace`。
- 需要检查的日志：dev 部署后，账号在活跃房间时重启客户端应自动回到房间或对局页，不再停留在大厅。
