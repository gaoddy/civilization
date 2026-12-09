# 房间等待区

> 状态：已实现
> 场景：`client/pages/room/room.tscn`
> 脚本：`client/pages/room/room.gd`；座位矩阵 `room_seat_grid.gd`（`RoomSeatGrid`）、座位格 `room_seat_cell.gd`（`RoomSeatCell`）、底部操作栏 `room_action_bar.gd`（`RoomActionBar`）、邀请弹窗 `room_invite_dialog.gd`（`RoomInviteDialog`）、离开确认 `room_leave_dialog.gd`（`RoomLeaveDialog`）
> 验证：`make client-smoke`

## 1. 目的、入口与返回

- 目的：在房主开始前承载 8 座等待区。房主默认已准备、不显示准备按钮；其他成员准备或取消准备。房主控制开始、机器人补位、移除与解散；所有成员可离开。选英雄不在本页，开始后进入对局页的独立选英雄阶段。
- 入口：创建房间成功或受邀加入成功后收到 `RoomUpdate` 进入；等待房间期间重新登录或客户端接管也直接进入本页，房主与其他成员一致。
- 返回：收到 `HeroPickStarted` 后导航到对局页；`NOT_IN_ROOM` / `ROOM_NOT_FOUND` 回大厅；被房主移出或房间解散时按 `RoomClosed.reason` 提示原因后回大厅；认证类错误回登录。本页提供主动离开房间入口。
- 本页不显示房间码，也不展示任何英雄候选；客户端不展示房间码，也没有手动输入房间码的入口。

## 2. 结构层级

```text
软件背景 PageBackground
└─ 页面容器 PageBody → PageSurface（结构框架 bg_room_surface.png，设计画布尺寸）
   └─ RoomPanel：卡片面板（surface，铺满整屏）
      └─ RoomColumn：纵向容器（内边距 space-lg，间距 space-lg）
         ├─ RoomTopBar：离开房间（左）· 标题与 RoomMeta（中）· 解散房间（右，仅房主）
         ├─ SeatStage：居中舞台，承载固定尺寸的 RoomSeatGrid
         │  └─ RoomSeatGrid：4 列 2 行固定 8 格，按 880×384 居中
         │     └─ RoomSeatCell ×8：头像 48 + 名字 + 房主徽标；左上准备状态图标、右上移除图标按钮
         └─ RoomActionBar：左侧 邀请好友入口 ·（Steam 构建）邀请 Steam 好友 · 状态行；右侧 准备（仅宾客）· 机器人补位 · 开始（仅房主）
离开确认：ConfirmationDialog（标题「离开房间」，确定「离开」，取消「关闭」）
邀请弹窗：RoomInviteDialog（标题「邀请好友」+ 好友列表 + 关闭）
```

- 8 个座位固定按座位号 0–7 升序填充，4 列 2 行；客户端不重排座位。
- 座位矩阵不再拉满整屏：舞台按 880×384 固定尺寸居中，富余高度留在舞台上下，空态不出现过大的座位格。
- 空位显示虚线边框、加号头像与「等待加入」胶囊；已加入成员显示玩家头像、名字与徽标。
- 顶部标题行承载房间标题、准备进度与补位开关状态；离开与解散分列左右两端，不允许房主操作时解散按钮不渲染。
- 底部操作栏左侧是邀请入口与状态行，右侧是准备、补位与开始；状态行吸收剩余宽度。
- 机器人补位人数并入顶部 RoomMeta（房主可见），不再单独占一行；触屏端同样可见。
- 邀请好友只保留入口：点「邀请好友」打开邀请弹窗，好友列表在弹窗内滚动，邀请后关闭弹窗并写状态行。
- 机器人不提前占座：机器人只在房主开始后由服务端补入，开局后显示在对局页；本页不会出现机器人座位。

## 3. 座位格

- 头像为 48×48 的玩家头像（`room-seat-avatar-size`，[头像块](../components/user-avatar.md)），按 `avatarId` 取本地素材，缺失时回退默认头像；本人头像描边使用 `color-accent`，他人使用 `color-border-strong`，空位为透明底加号；头像下依次为名字与房主徽标。
- 本人座位整格使用 2px `color-accent` 描边与 8% 金色底的抬升面板；他人使用普通抬升面板；空位不铺底色、边框为虚线。
- 已加入成员的名字单行居中，超出省略。
- 准备状态改为左上角状态图标（`RoomStatusIcon`，`room-seat-status-size` 18）：已准备为绿色圆章对勾 `check`，未准备为灰色圆章时钟 `pending`；悬停分别提示「已准备」「未准备」，不再显示准备文字胶囊。顶部 RoomMeta 的「已准备 N/8」保持不变。
- 房主徽标为名字下方的「房主」胶囊（accent），空位不显示。
- 房主且阶段为 `Lobby` 时，其他已加入成员的座位格右上角出现移除图标按钮 `Kick_<playerId>`（`RoomIconButton`，视觉边长 26、点击区不小于触控小操作命中值，`remove_member` 图标，「移除」悬停提示）；本人座位、空位与非房主不显示。
- 座位状态共四种：本人、已准备、未准备、空位；本人与其他状态可叠加，本人仍显示准备状态图标。

## 4. 顶部标题行与底部操作栏

- 顶部标题行：
  - 离开房间：左上角，所有成员可见；点击先弹二次确认，确认后发送 `LeaveRoom`、清空房间状态并回大厅。
  - 解散房间：右上角，仅房主可见；发送 `DissolveRoom`。
  - 标题与 RoomMeta 居中：RoomMeta 显示「已准备 N/8 · 机器人补位 开/关」，房主额外显示「开始后补入 N 个机器人」。
- 底部操作栏：
  - 邀请好友：左下角入口，所有成员可见；点开邀请弹窗，好友列表在弹窗内滚动，在线好友可点，邀请后关闭弹窗并写状态行。
  - 邀请 Steam 好友：只在 Steam 构建创建，位于邀请入口右侧；已连接、等待区、大厅可用且没有进行中的邀请时可点。点击先向服务端请求邀请 token，再创建 Steam 大厅并打开好友邀请；失败时提示改用其他方式。
  - 状态行：位于邀请入口右侧，吸收剩余宽度：
    - 断线时显示「未连接服务器」。
    - 有真人未准备时显示「等待所有玩家准备」。
    - 补位关闭且真人不足 8 时显示「补位已关闭，还差 N 名玩家」。
    - 开始按钮的禁用原因写入状态行，同时写入按钮无障碍名；不使用原生 tooltip。
    - 错误文案最后写入并在下一次房间状态变化前保持；错误详情写入状态行无障碍名，取协议细分文案。
  - 准备/取消准备：右下角，仅宾客显示；房主默认已准备由服务端保证，等待区不渲染房主准备按钮，也不发送 `Ready`。宾客按钮按 `ready` 切换文案，断线时禁用；每次点击发送 `Ready{ready: !my_ready}`。
  - 机器人补位：右下角，所有成员可见，显示「机器人补位 开/关」，使用金色描边按钮；仅房主可点，非房主禁用。点击发送 `SetBotFill`。
  - 开始：右下角，仅房主可见；按 `room-start-button-height` 固定为 44 高、最小 `room-start-button-width` 168 宽，字号 `font-title`，是等待区唯一放大的主操作；满足开始条件且已连接时可用。点击调用 `GameStore.request_start()` 发送 `StartGame`，不做二次确认。
- 邀请结果、被移出与房间解散提示也写入状态行，然后执行对应导航。

## 5. 状态清单

| 状态 | 触发 | 表现 | 出口 |
| --- | --- | --- | --- |
| 未连接 | `Net` 未连接 | 状态行「未连接服务器」；邀请入口、准备、开始、补位、Steam 邀请禁用 | 自动重连后恢复 |
| 空房间 | 只有房主或成员陆续加入 | 其余座位显示「等待加入」；补位开启时开始可用 | 等待成员加入或房主开始 |
| 本人未准备 | 宾客且 `my_ready` 为假 | 准备按钮显示「准备」；本人左上角状态图标为灰色时钟（未准备） | 点准备或房主开始 |
| 本人已准备 | `my_ready` 为真；房主始终为该状态 | 宾客准备按钮显示「取消准备」；本人左上角状态图标为绿色对勾（已准备）；房主不显示准备按钮 | 点取消准备或房主开始 |
| 有人未准备 | 至少一名真人未准备 | 房主「开始」禁用，状态行「等待所有玩家准备」 | 该成员准备后恢复 |
| 补位关闭且人数不足 | 真人少于 8 且补位关闭 | 「开始」禁用，状态行「补位已关闭，还差 N 名玩家」 | 打开补位或等待成员加入 |
| 可开始 | 真人全部准备且补位开启或已有 8 名真人 | 房主「开始」可用；RoomMeta 显示将补入人数 | 点开始进入对局页选英雄 |
| 非房主 | 本人不是房主 | 不渲染开始与解散按钮；补位开关可见但禁用；其他成员座位无移除按钮 | 等待房主操作 |
| 邀请好友 | 点「邀请好友」打开弹窗 | 弹窗列出好友；在线好友可点，游戏中/离线置灰；无好友时显示「暂无好友可邀请」；邀请后关闭弹窗并写状态行「已邀请 X」 | 服务端回写接受或拒绝结果 |
| Steam 邀请 | Steam 构建点击邀请入口 | 状态行「正在创建邀请…」，按钮置灰；成功后打开 Steam 好友邀请，失败提示不可用 | 邀请完成或失败后恢复 |
| 被移出 | 收到 `RoomClosed{reason:"kicked"}` | 状态行「你已被房主移出房间」，随后回大厅 | 大厅 |
| 房间解散 | 收到 `RoomClosed{reason:"dissolved"}` | 状态行「房间已解散」，随后回大厅 | 大厅 |
| 开始游戏 | 收到 `HeroPickStarted` | 离开 Steam 大厅并导航到对局页 | 对局页选英雄阶段 |
| 错误 | `Error` 消息 | 状态行中文文案，无障碍名为错误详情 | 按错误码留页、回大厅或回登录 |

- 同一时刻以房间状态与连接状态共同决定按钮可用性；页面不自行推断服务端会接受的操作。
- 开始条件只做本地呈现；点击后仍以服务端校验为准，拒绝时按错误码提示。

## 6. 数据来源

| 数据 | 来源 |
| --- | --- |
| 座位号、成员、名字与准备状态 | `GameStore.room_players[]` 的 `seat`、`playerId`、`displayName`、`ready` |
| 房主身份 | `room_players[].isHost`（协议同时下发 `hostId`） |
| 本人身份与准备 | `GameStore.player_id`、`GameStore.am_host()`、`GameStore.my_ready()` |
| 机器人补位开关 | `RoomUpdate.botFill` → `GameStore.room_bot_fill` |
| 当前阶段 | `GameStore.phase`；房主管理控件只在 `Lobby` 渲染 |
| 好友列表与在线状态 | `GameStore.friends`；邀请弹窗按 `status` 置灰 |
| 房间关闭原因 | `GameStore.room_closed_reason` |
| Steam 邀请 token | `GameStore.room_invite` 的 `token`、`roomCode`、`expiresAt` |
| 连接状态 | `Net.is_open()` 与 `Net.connected` / `Net.disconnected` |

- 页面不做座位分配、准备状态或开始条件的服务端规则推导；本地只计算用于禁用按钮与显示原因的即时状态。
- 开始后页面不再显示本局对局数据，全部交给对局页。

## 7. 事件

| 操作 | 请求 |
| --- | --- |
| 点准备/取消准备 | `Ready{ready: !my_ready}`；仅宾客 |
| 点开始 | `GameStore.request_start()` → `StartGame{}`；仅房主 |
| 点机器人补位 | `GameStore.set_bot_fill(!room_bot_fill)` → `SetBotFill{enabled}`；仅房主 |
| 点离开并确认 | `LeaveRoom{}`，随后清空房间并回大厅 |
| 点移除 | `KickMember{targetPlayerId}`；仅房主、仅等待区、不能移除自己 |
| 点解散 | `DissolveRoom{}`；仅房主、仅等待区 |
| 点好友邀请 | `InviteToRoom{friendId}` |
| 点 Steam 邀请 | 创建房间邀请 token，再打开 Steam 好友邀请 |

- 开始、补位、移除、解散与邀请都要求连接可用；断线时按钮禁用，不发送请求。
- 开始后服务端推进到选英雄阶段并下发 `HeroPickStarted`，页面据此导航，不等待 `GameStarted`。

## 8. 适配

- 页面内容固定 16:9 居中，桌面与 iPad 以 1280×720、iPhone 以 960×540 为设计基准；窗口比例变化只在内容框外露出软件背景。
- 座位矩阵固定 880×384 居中，4 列 2 行等分；手机档位沿用同一矩阵，不切换为纵向列表，舞台上下留白随可用高度收缩。
- 触屏端没有 hover：开始禁用原因写入状态行，补位人数并入顶部 RoomMeta 常驻显示；按钮无障碍名同步同一原因，不使用原生 tooltip。座位左上角状态图标以图形与颜色区分已准备/未准备，不依赖悬停；右上角移除按钮视觉边长 26，触控端点击区按小操作命中值抬高。
- 邀请入口与操作按钮在窄屏下按可用宽度压缩，按钮保持可点尺寸；邀请列表在弹窗内滚动。
- 客户端不展示房间码，也没有复制房间码的入口。

## 9. 关联

- 通用交互：[interactions.md](../interactions.md)
- 组件：[pill.md](../components/pill.md)、[button.md](../components/button.md)、[card-panel.md](../components/card-panel.md)、[room-status-icon.md](../components/room-status-icon.md)、[room-icon-button.md](../components/room-icon-button.md)
- 系统规则：[房间与邀请](../../systems/rooms-and-invites.md)
- 对局页：[game.md](game.md)
- 结算页：[result.md](result.md)
