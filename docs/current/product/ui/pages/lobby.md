# 大厅

> 状态：已实现
> 场景：`client/pages/lobby/lobby.tscn`
> 脚本：`client/pages/lobby/lobby.gd`；玩家卡 `lobby_player_card.gd`（`LobbyPlayerCard`）、段位卡 `lobby_rank_card.gd`（`LobbyRankCard`）、排队卡 `lobby_queue_card.gd`（`LobbyQueueCard`）、快捷操作 `lobby_quick_actions.gd`（`LobbyQuickActions`）、左栏底栏 `lobby_left_actions.gd`（`LobbyLeftActions`）、大厅图 `lobby_hall_image.gd`（`LobbyHallImage`）、提示弹窗 `lobby_notice_dialog.gd`（`LobbyNoticeDialog`）
> 公共组件：`FriendsButton`、`FriendsPanel`（`client/ui/business/social/`）、`ConnectionDialog`（`client/ui/business/connection_dialog.gd`）
> 验证：`make client-smoke SMOKE=lobby`、`make ui-preview PAGE=lobby`

## 1. 目的与入口

- 目的：登录后的主界面。内容区按 7:3 分为左右两栏：左栏承载大厅图与图鉴 / 排行榜 / 好友入口，右栏承载玩家身份、段位与积分、天梯排队、匹配与建房入口。
- 入口：登录成功后进入；从图鉴、排行榜返回时回到本页；房间等待区被解散、本人被移出，或接受邀请失败时回到本页。
- 出口：匹配成功或开局后进入对局页；创建房间成功或受邀加入成功后进入房间等待页；点击玩家卡进入本人个人主页（返回本页）；图鉴与排行榜为整页切换；认证类错误回登录页。
- 页面不出现「文明战旗」与「大厅」字样，不做页面标题；连接状态只由断线弹窗表达。

## 2. 结构层级

```text
页面根 Control
├─ PageBackground：大厅氛围图 bg_lobby.png，内容框外整窗铺满
└─ ContentFrame → ContentRoot（设计画布）→ PageBody（PageSurface 结构框架 bg_lobby_surface.png）
   └─ SafeAreaMargin
      ├─ MarginContainer：内边距 space-2xl
      │  └─ LobbyColumns：横向两栏，间距 space-2xl，左右 7:3
      │     ├─ LobbyLeft（7）
      │     │  ├─ LobbyHallImage：大厅图，占满剩余高度，cover 裁切
      │     │  └─ LobbyLeftActions：好友入口（图标 + 在线数）· 卡牌图鉴 · 账号 · 排行榜
      │     └─ LobbyRight（3）
      │        ├─ LobbyPlayerCard：玩家头像 + 名字 + 玩家长编号，整块可点，进入本人个人主页
      │        ├─ LobbyMiddle：占满剩余高度
      │        │  ├─ LobbyRankCard：段位与积分（默认模式）
      │        │  └─ LobbyQueueCard：等待时长与排队人数（排队中替换段位卡）
      │        └─ LobbyQuickActions：开始匹配（主按钮）· 创建房间
      └─ 浮层：FriendsPanel（左侧全高抽屉）、LobbyNoticeDialog、ConnectionDialog、InvitePopup
```

- 左栏只有大厅图与底栏入口两块；大厅图吸收剩余高度，底栏固定为 `lobby-left-action-height`。
- 右栏从上到下为玩家卡、中部卡片区、快捷操作；中部卡片区吸收剩余高度，段位卡与排队卡互斥显示。
- 建房与入房都离开本页进入房间等待页；本页不承载房间成员、准备与房主操作。

## 3. 结构层与模式

### 3.1 默认模式

- 中部显示段位卡：大字段位名与「N 分」，未收到账号视图时显示「暂无段位 / 0 分」，不隐藏卡片。
- 快捷操作显示「开始匹配」主按钮，下一行「创建房间」独占整行。
- 主内容区只有「开始匹配」带引导流光；创建房间、好友、图鉴与排行榜保持静态边框；弹窗与抽屉内的操作按钮维持默认流光。
- 左栏底栏显示好友入口、卡牌图鉴、账号与排行榜，所有构建一致。

### 3.2 匹配模式

- 点「开始匹配」发送入队；排队中主按钮变为「取消匹配」，创建房间禁用。
- 开始匹配后移除主按钮的引导流光；取消排队回到「开始匹配」时恢复。
- 中部段位卡换成排队卡：等待时长按分:秒刷新（每 0.5 秒），并显示「已凑齐 N/8」；不展示积分匹配范围。
- 匹配成功后排队卡停表显示成功文案，页面随后切到对局页。
- 断线时自动退队并收起排队态；重连后不自动重新排队。

### 3.3 好友抽屉

- 好友入口为公共组件 `FriendsButton`：左侧好友图标、右侧在线好友数，点击打开 `FriendsPanel`。
- 抽屉贴左整高，遮罩透明度 `scrim-alpha-friends`，点遮罩关闭；列表在剩余高度内滚动。
- 没有待处理的好友申请时，申请区标题与列表整块不显示，也不显示空状态提示；有待处理申请时恢复显示。
- 添加好友输入行与状态行固定在抽屉底部，不随列表滚动；列表只在两者之间的剩余高度内滚动。
- 邀请模式下每行好友出现邀请按钮，只有在线好友可用；发送 `InviteToRoom` 后状态行显示已邀请对象。普通模式不出现邀请按钮。
- 抽屉打开期间的服务端错误回填到抽屉状态行，不再叠加提示弹窗。
- 抽屉与邀请弹窗的具体内容见[组件索引](../components/README.md)与[弹出层外壳](../components/popup-layer.md)。

### 3.4 断线

- `Net.disconnected` 时自动退队、暂停快捷操作，并弹出 `ConnectionDialog`：标题「与服务器断开连接」、说明「未连接服务器」、可用的「重新连接」按钮。
- 点重新连接后按钮禁用、标题变为「正在重新连接…」、隐藏说明；`Net.connected` 后收起弹窗并恢复快捷操作。
- 从结算页回大厅会先重新认证，进入大厅时连接句柄已存在但握手未完成：此时不弹断线弹窗，快捷操作暂禁用，`Net.connected` 后恢复；连接尝试从未成功就关闭时按断线处理并补弹窗。
- 大厅不设常驻连接状态文本；除断线弹窗外不以其他形式表达连接状态。

### 3.5 通知

- 被移出、房间解散、一般服务端错误使用居中提示弹窗：标题「提示」+ 一句说明 + 「关闭」；点遮罩也可关闭。
- 认证类错误直接回登录页。
- 房间类错误（`ROUTE_LOBBY`）先清空房间状态，再回默认模式并提示。

## 4. 状态清单

| 状态 | 触发 | 表现 | 出口 |
| --- | --- | --- | --- |
| 未连接 | `Net` 无连接句柄（含尝试失败） | 断线弹窗；快捷操作禁用 | 重连成功后收起弹窗 |
| 回大厅重连 | 结算页返回，`Net` 句柄仍在握手 | 静默等待，快捷操作暂禁用，不弹断线弹窗 | 连接成功后恢复；尝试失败按未连接处理 |
| 重连中 | 点「重新连接」 | 弹窗标题变「正在重新连接…」，按钮禁用 | 连接成功或再次失败 |
| 默认 | 已连接且未排队 | 段位卡 + 快捷操作可见 | 排队、建房或跳转 |
| 排队中 | 点「开始匹配」 | 主按钮变「取消匹配」；段位卡换排队卡；创建房间禁用；等待时长按本地时钟从点按起算 | 取消排队、匹配成功或断线 |
| 匹配成功 | 收到 `MatchFound` | 排队卡停表，显示成功文案 | 进入对局页 |
| 创建中 | 点「创建房间」 | 创建按钮禁用，等待 `RoomUpdate` | 进入房间等待页或收到错误 |
| 好友抽屉 | 点好友入口 | 左侧全高抽屉，点遮罩关闭 | 关闭抽屉 |
| 被移出 | 收到 `RoomClosed{reason:"kicked"}` | 提示「你已被房主移出房间」 | 关闭提示后留在默认模式 |
| 房间解散 | 收到 `RoomClosed{reason:"dissolved"}` | 提示「房间已解散」 | 关闭提示后留在默认模式 |
| 错误 | `Error` 消息 | 提示弹窗显示中文文案 | 按错误码留页、回大厅或回登录 |

- 排队与创建房间互斥：排队中创建禁用，创建中不能排队。
- 建房成功后不在本页停留；进入房间等待页由非空房间的 `RoomUpdate` 触发。

## 5. 数据来源

| 数据 | 来源 |
| --- | --- |
| 显示名与玩家长编号 | `GameStore.display_name`、`GameStore.player_code` |
| 段位与积分 | `GameStore.my_tier()`、`GameStore.my_rating()`；账号视图变化时刷新 |
| 在线好友数 | `GameStore.friends[]` 中 `status == "online"` 的条数 |
| 排队状态与人数 | `GameStore.queueing`、`GameStore.queue_state` |
| 等待时长 | `GameStore.queue_wait_seconds()`：从本地入队时刻起算，与服务端 `QueueState` 下发节奏无关 |
| 房间关闭原因 | `GameStore.room_closed_reason` |
| 最近一次错误 | `GameStore.last_error` |
| 连接状态 | `Net.is_open()` 与 `Net.connected` / `Net.disconnected` |
| 本地联调房间码 | `LocalServer.consume_room_code()`（仅调试包） |

- 页面只做呈现与导航：排队与建房以服务端状态为准，本地不推断服务端会接受的操作。
- 段位卡与排队卡直接读全局状态；好友抽屉由组件自己订阅 `GameStore.social_changed`。

## 6. 事件

| 操作 | 请求 / 导航 |
| --- | --- |
| 点开始匹配 | `GameStore.join_queue()` |
| 点取消匹配 | `GameStore.leave_queue()` |
| 点创建房间 | `CreateRoom{}`；成功后进入房间等待页 |
| 点玩家卡 | 进入本人个人主页；返回页为大厅 |
| 点好友 | 打开好友抽屉 |
| 点重新连接 | `Net.relogin()` |
| 点图鉴 / 排行榜 | 导航到图鉴页 / 排行榜页 |
| 点账号 | 导航到账号页 |
| 收到 `RoomUpdate` 且房间非空 | 导航到房间等待页 |
| 收到匹配成功或开局 | 导航到对局页；`HeroPickStarted` 与 `GameStarted` 只导航一次 |

- 所有发送类操作都要求连接可用；断线时按钮禁用，不发送请求。

## 7. 适配

- 页面内容固定 16:9 居中；桌面与 iPad 以 1280×720、iPhone 以 960×540 为设计基准，比例变化只在内容框外露出软件背景。
- 两栏比例在两种档位都保持 7:3；左栏大厅图随高度缩放，按 cover 裁切，不出现信箱边。
- 手机档位页面内边距取 `lobby-page-margin-compact`（14），桌面取 24；右栏由玩家卡、中部卡片与快捷操作组成。
- 匹配主按钮与创建房间次按钮取 `lobby-primary-action-height` / `lobby-secondary-action-height`，按令牌固定视觉高度，不按触控命中二次抬升。
- 右栏各卡片与快捷操作统一走 `UITheme.stage_metric`：手机取 `<令牌>-compact`，桌面取原值。
- 好友抽屉在两种档位都取 600 宽，并夹紧在 `[360, 视口宽]` 内；抽屉整高，列表滚动。
- 触屏端没有 hover：大厅按钮不依赖 tooltip 传达必要信息，点击不受影响。

## 8. 关联

- 通用交互：[interactions.md](../interactions.md)
- 设计令牌：[tokens.md](../tokens.md)；图标：[icons.md](../icons.md)
- 组件：[popup-layer.md](../components/popup-layer.md)、[button.md](../components/button.md)、[pill.md](../components/pill.md)
- 房间等待区：[room.md](room.md)
- 房间与邀请规则：[rooms-and-invites.md](../../systems/rooms-and-invites.md)
- 美术素材：[纹理登记册](../../../technical/client/textures.md)
