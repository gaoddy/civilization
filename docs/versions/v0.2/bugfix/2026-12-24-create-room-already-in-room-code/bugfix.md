# 已在房间中创建房间返回泛化错误码 INVALID_STAGE

状态：已修复（本地测试通过，待 dev 部署后验证）

## 现象与复现

- 现象：账号已有房间时再发 `CreateRoom`，服务端返回 `INVALID_STAGE`，客户端按错误码显示「当前阶段不能执行该操作」，掩盖了真实原因「已在房间中」。
- 复现：建房成功后同一连接再次发送 `CreateRoom`，收到 `Error{code: "INVALID_STAGE", message: "已在房间中", messageId: "error.INVALID_STAGE"}`。
- 触发条件：账号仍属于任何房间（等待房间或进行中对局，含来自其他连接的成员关系）时发送 `CreateRoom`。

## 影响范围

- 大厅创建房间被拒的玩家：只能看到「当前阶段不能执行该操作」，无法判断应等待原对局结束或回到原房间。
- 仅影响错误提示语义；无数据影响。

## 根因

- 所在层：`server/crates/room-service/src/net.rs` 的 `ClientMessage::CreateRoom` 处理分支。
- 机制：`room.is_some()`（账号在房间注册表中）分支用 `INVALID_STAGE` 携带「已在房间中」；紧随其后的 `in_room` 分支与 `JoinRoom` 已使用更准确的 `ALREADY_IN_ROOM`。协议已有 `ALREADY_IN_ROOM` 错误码与中英文文案（`error.ALREADY_IN_ROOM` =「已在房间中」），此处误用了通用的阶段错误码。
- 客户端大厅、房间页把错误码映射为 `error.<CODE>` 文案，`INVALID_STAGE` 的通用文案与「已在房间中」不符。

## 修复方案

- 修复层次：房间连接层错误码映射，不新增错误码、不改客户端文案表。
- `CreateRoom` 的 `room.is_some()` 分支改为返回 `ALREADY_IN_ROOM`（`messageId` 为默认 `error.ALREADY_IN_ROOM`）；`Reconnect` 已挂接同一房间改为幂等忽略、挂接不同房间改为 `ALREADY_IN_ROOM`。
- 客户端大厅、房间页错误提示改用 `UIWording.error_detail`，优先展示服务端 `messageId` 对应的文案，缺省回落到错误码文案，后续细分原因可直接用 `messageId` 区分。
- 兼容：无，错误码取值只增不改，本次改用已存在的 `ALREADY_IN_ROOM`。

## 验证方式

- 失败用例（修复前失败、修复后通过）：`single_session::create_room_while_in_room_returns_already_in_room`（断言 `code == ALREADY_IN_ROOM` 且 `messageId == "error.ALREADY_IN_ROOM"`）。
- 回归点：`single_session` 其余用例、`room` / `e2e` 相关用例（`CreateRoom`、`JoinRoom`、`Reconnect` 错误码）；客户端大厅与房间页错误提示冒烟。
- 需要检查的日志：客户端点击创建房间被拒时弹窗显示「已在房间中」。
