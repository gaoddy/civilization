# 组件索引

> 状态：已实现
> 入口：`client/ui/`（跨页共享；`base/` 基础层、`business/` 业务层）与 `client/pages/<页面>/`（单页）

## 三层与依赖

| 层级 | 目录 | 职责 | 可依赖 |
| --- | --- | --- | --- |
| 基础 | `client/ui/base/` | 不认业务概念的通用控件与视觉构件 | 根、基础 |
| 业务 | `client/ui/business/` | 认识卡牌、英雄、玩家、图鉴与好友等业务概念的组件 | 根、基础、业务 |
| 页面 | `client/pages/<页面>/` | 页面骨架与装配，以及只服务该页的区块组件 | 根、基础、业务；只引用本页组件 |

`client/ui/` 根目录放令牌与基础设施。依赖只向下：页面 → 业务 → 基础 → 根；`base/` 不得引用 `business/` 或页面类，业务层不得引用页面类，共享组件不直接引用 `GameStore` / `Net`。检查入口：`make client-check` 运行 `tests/test_client_boundary.py`（层依赖、全局状态直连与单文件单 `class_name`）和 `tests/test_client_style.py`（页面入口无主题覆盖与内联展示区块）；行为回归用 `make client-smoke`。

| 组件 | 层级 | 入口 | 文档 |
| --- | --- | --- | --- |
| 头像块 | 业务 | `Avatar.create`（`client/ui/business/avatar.gd`） | [avatar.md](avatar.md) |
| 玩家头像 | 业务 | `UserAvatar.create`（`client/ui/business/user_avatar.gd`） | [user-avatar.md](user-avatar.md) |
| 框体材质 | 基础 | `FrameMaterial`（`client/ui/base/frame_material.gd`） | [frame-material.md](frame-material.md) |
| 图标格 | 基础 | `IconTile`（`client/ui/base/icon_tile.gd`） | 本文件 |
| 头像框 | 基础 | `AvatarFrame`（`client/ui/base/avatar_frame.gd`） | [avatar-frame.md](avatar-frame.md) |
| 数值胶囊 | 基础 | `UIControls.pill_label`（`client/ui/base/controls.gd`） | [pill.md](pill.md) |
| 文字胶囊按钮 | 基础 | `PillButton`（`client/ui/base/pill_button.gd`） | [pill-button.md](pill-button.md) |
| 按钮 | 基础 | `UIControls.styled_button`（`client/ui/base/controls.gd`） | [button.md](button.md) |
| 方角工具栏按钮 | 基础 | `ToolbarButton`（`client/ui/base/toolbar_button.gd`） | [toolbar-button.md](toolbar-button.md) |
| 卡片容器 | 基础 | `UIControls.card_panel`（`client/ui/base/controls.gd`） | [card-panel.md](card-panel.md) |
| 随从卡行基础组件 | 页面 | `MinionSlotPanel` / `MinionSlotRow` / `MinionSlotCard`（`client/pages/game/`） | [minion-slot.md](minion-slot.md) |
| 商店/棋盘区域提示 | 页面 | `GameLaneBackdrop`（`client/pages/game/game_lane_backdrop.gd`）：页面常驻层，顶车道商店、底车道棋盘，招募与战斗阶段都不消失 | [pages/game.md](../pages/game.md) |
| 卡面四角容器 | 业务 | `CardCornerLayer`（`client/ui/business/card_corner_layer.gd`） | [tokens.md](../tokens.md) |
| 圆形角标 | 基础 | `CornerBadge`（`client/ui/base/corner_badge.gd`）与 `EraGlyph`（时代变体，`client/ui/base/era_glyph.gd`） | 本文件 |
| 可选项框 | 基础 | `SelectableBox`（`client/ui/base/selectable_box.gd`） | [selectable-box.md](selectable-box.md) |
| 可选外圈 | 基础 | `SelectableRim`（`client/ui/base/selectable_rim.gd`） | [selectable-rim.md](selectable-rim.md) |
| 座位项 | 页面 | `GameSeatItem`（`client/pages/game/game_seat_item.gd`） | [game-seat-item.md](game-seat-item.md) |
| 弹出层外壳 | 基础 | `PopupLayer`（`client/ui/base/popup_layer.gd`） | [popup-layer.md](popup-layer.md) |
| 表单行 | 基础 | `FormField`（`client/ui/base/form_field.gd`） | 本文件 |
| 好友入口 | 业务 | `FriendsButton`（`client/ui/business/social/friends_button.gd`） | 本文件 |
| 好友抽屉 | 业务 | `FriendsPanel`（`client/ui/business/social/friends_panel.gd`） | [popup-layer.md](popup-layer.md) |
| 好友行 / 申请行 / 最近队友行 | 业务 | `FriendRow` / `FriendRequestRow` / `RecentPlayerRow`（`client/ui/business/social/`） | 本文件 |
| 断线弹窗 | 业务 | `ConnectionDialog`（`client/ui/business/connection_dialog.gd`） | [popup-layer.md](popup-layer.md) |
| 区块标题 | 基础 | `UIControls.section_title` | 本文件 |
| 空态提示 | 基础 | `UIControls.empty_hint` | 本文件 |
| 血量条 | 基础 | `HpBar.create`（`client/ui/base/hp_bar.gd`） | 本文件 |
| 技能列表 | 业务 | `SkillList.build`（`client/ui/business/skill_list.gd`） | 本文件 |
| 卡牌图鉴 | 业务 | `CardGallery`（`client/ui/business/card_gallery.gd`） | [card-gallery.md](card-gallery.md) |
| 图鉴视图切换 | 业务 | `GalleryModeBar` | [gallery-mode-bar.md](gallery-mode-bar.md) |
| 图鉴筛选下拉 | 业务 | `GalleryFilterSelect` | [gallery-filter-select.md](gallery-filter-select.md) |
| 图鉴筛选面板 | 业务 | `GalleryFilterPanel` | [gallery-filter-panel.md](gallery-filter-panel.md) |
| 图鉴卡面网格 | 业务 | `GalleryGrid` | [gallery-grid.md](gallery-grid.md) |
| 图鉴卡面单元 | 业务 | `GalleryCardTile` | [gallery-card-tile.md](gallery-card-tile.md) |
| 图鉴详情浮层 | 业务 | `GalleryDetailLayer` | [gallery-detail-layer.md](gallery-detail-layer.md) |
| 图鉴详情 | 业务 | `GalleryDetail` | [gallery-detail.md](gallery-detail.md) |
| 建议弹窗 | 业务 | `SuggestionDialog`（`client/ui/business/suggestion_dialog.gd`） | [suggestion-dialog.md](suggestion-dialog.md) |
| 建议对象选择器 | 业务 | `SuggestionTargetPicker`（`client/ui/business/suggestion_target_picker.gd`） | [suggestion-target-picker.md](suggestion-target-picker.md) |
| 详情层 | 业务 | `DetailLayer`（`client/ui/business/detail_layer.gd`） | 本文件 |
| 首局引导 | 页面 | `FirstGameGuide`（`client/pages/game/first_game_guide.gd`） | [first-game-guide.md](first-game-guide.md) |
| 时代转换闪光 | 页面 | `GameEraFlash`（`client/pages/game/game_era_flash.gd`） | 本文件 |
| 技能瞄准层 | 页面 | `GameAimLayer`（`client/pages/game/game_aim_layer.gd`） | [aim-layer.md](aim-layer.md) |
| 棋盘随从技能角标 | 页面 | `BoardAbilityBadge`（`client/pages/game/board_ability_badge.gd`） | [board-ability-badge.md](board-ability-badge.md) |
| 房间准备状态图标 | 页面 | `RoomStatusIcon`（`client/pages/room/room_status_icon.gd`） | [room-status-icon.md](room-status-icon.md) |
| 房间角标图标按钮 | 页面 | `RoomIconButton`（`client/pages/room/room_icon_button.gd`） | [room-icon-button.md](room-icon-button.md) |
| 房间离开确认 | 页面 | `RoomLeaveDialog`（`client/pages/room/room_leave_dialog.gd`） | 本文件 |
| 账号身份区 | 页面 | `AccountNameSection`（`client/pages/account/account_name_section.gd`） | 本文件 |
| 登录表单 | 页面 | `LoginPanel`（`client/pages/login/login_panel.gd`） | 本文件 |
| 结算积分块 | 页面 | `ResultRatingBlock`（`client/pages/result/result_rating_block.gd`） | 本文件 |
| 结算底部操作 | 页面 | `ResultActions`（`client/pages/result/result_actions.gd`） | 本文件 |
| 图鉴内容状态 | 页面 | `GalleryContentStatus`（`client/pages/gallery/gallery_content_status.gd`） | 本文件 |
| 账号头像区 | 页面 | `AccountAvatarSection`（`client/pages/account/account_avatar_section.gd`） | 本文件 |
| 账号手机号区 | 页面 | `AccountPhoneSection`（`client/pages/account/account_phone_section.gd`） | 本文件 |
| 改名弹窗 | 页面 | `AccountNameDialog`（`client/pages/account/account_name_dialog.gd`） | 本文件 |
| 头像选择弹窗 | 页面 | `AccountAvatarDialog`（`client/pages/account/account_avatar_dialog.gd`） | 本文件 |
| 页头 | 基础 | `PageHeader`（`client/ui/base/page_header.gd`） | 本文件 |
| 个人主页身份卡 | 页面 | `ProfileIdentityCard`（`client/pages/profile/profile_identity_card.gd`） | 本文件 |
| 个人主页数据三联 | 页面 | `ProfileStatsRow`（`client/pages/profile/profile_stats_row.gd`） | 本文件 |
| 个人主页最近战绩卡 | 页面 | `ProfileRecentCard`（`client/pages/profile/profile_recent_card.gd`） | 本文件 |
| 个人主页加载态 | 页面 | `ProfileLoadingHint`（`client/pages/profile/profile_loading_hint.gd`） | 本文件 |
| 排行榜行 | 页面 | `LeaderboardRow`（`client/pages/leaderboard/leaderboard_row.gd`） | [pages/leaderboard.md](../pages/leaderboard.md) |
| 结算名次行 / 数据区 / 最终阵容 | 页面 | `ResultRanking` / `ResultStatsSection` / `ResultBoard`（`client/pages/result/`） | [pages/result.md](../pages/result.md) |
| 对局工具组 | 页面 | `GameToolButtons`（`client/pages/game/game_tool_buttons.gd`） | [pages/game.md](../pages/game.md) |
| 被动技能标记 | 页面 | `PassiveSkillChip`（`client/pages/game/passive_skill_chip.gd`） | [pages/game.md](../pages/game.md) |
| 对局状态模态 | 页面 | `GameStatusModal`（`client/pages/game/game_status_modal.gd`） | [game-status-modal.md](game-status-modal.md) |
| 对局状态块 | 页面 | `GameStatus`（`client/pages/game/game_status.gd`） | [game-status.md](game-status.md) |
| 河道回合数 | 页面 | `GameTurnBadge`（`client/pages/game/game_turn_badge.gd`） | [pages/game.md](../pages/game.md) |
| 房间座位矩阵 / 操作栏 / 邀请弹窗 | 页面 | `RoomSeatGrid` / `RoomActionBar` / `RoomInviteDialog`（`client/pages/room/`） | [pages/room.md](../pages/room.md) |
| 大厅页组件 | 页面 | `LobbyHallImage`、`LobbyPlayerCard`、`LobbyRankCard`、`LobbyQueueCard`、`LobbyLeftActions`、`LobbyQuickActions`、`LobbyNoticeDialog`（`client/pages/lobby/`） | [pages/lobby.md](../pages/lobby.md) |
| 选英雄覆盖层 / 候选行 / 详情层 | 页面 | `HeroPickOverlay` / `HeroPickList` / `HeroPickCard` / `HeroPickDetailLayer`（`client/pages/game/`） | [pages/game.md](../pages/game.md) |

- 共享层按 `class_name` 直接实例化：跨两个及以上页面复用的组件放 `client/ui/`，只服务一个页面的组件放 `client/pages/<页面>/`；页面只做骨架与装配，不内联展示区块。
- 通用表单行由 `FormField`（`client/ui/base/form_field.gd`）承担：标题 + 输入框，输入框交给调用方；登录页、账号改名与手机号表单共用。
- 页头由基础层 `PageHeader`（`client/ui/base/page_header.gd`）承担：标题绝对居中、返回按钮贴右，只发 `back_requested`；节点名由调用方传入，个人主页与排行榜共用，两页分别保留 `ProfileHeader` / `LeaderboardHeader` 定位名。
- 登录页表单在 `client/pages/login/login_panel.gd`：`LoginPanel` 按渠道构建开发登录或 Steam 登录区块，只发提交、重试、退出与改名提交信号；连接、取票、顶号与导航仍由 `login.gd` 负责。
- 结算页区块在 `client/pages/result/`：`ResultRatingBlock` 承载天梯积分、段位前后与晋级/降级提示，房间局不创建；`ResultActions` 只承载固定底部的「确定」入口并发 `confirm_pressed`。名次与数据区继续由 `ResultRanking`、`ResultStatsSection` 承担，导航仍由 `result.gd` 负责。
- 图鉴页的内容加载 / 失败提示由 `client/pages/gallery/gallery_content_status.gd` 的 `GalleryContentStatus` 承担：整屏居中提示与失败重试，只发 `retry_requested`，数据请求仍由 `gallery.gd` 转接。
- 账号页区块与弹窗都在 `client/pages/account/`：`AccountNameSection`（展示名与玩家编号）、`AccountAvatarSection`、`AccountPhoneSection` 与 `AccountNameDialog`、`AccountAvatarDialog`。区块组件只发信号、接收页面传入的展示数据；请求仍由 `account.gd` 经 `GameStore` 发出。弹窗按需实例化，关闭即释放。
- 个人主页区块在 `client/pages/profile/`：`ProfileIdentityCard`（头像、显示名与当前段位）、`ProfileStatsRow`（积分 / 最高段位 / 前 4 名比例三联）、`ProfileRecentCard`（最近战绩与单局行）、`ProfileLoadingHint`（加载态）。页头由共享 `PageHeader` 承担；组件只接收页面传入的 `PlayerProfile`，请求仍由 `profile.gd` 经 `GameStore` 发出。
- 框体材质 `FrameMaterial` 是卡面、按钮与面板共用的边框层：卡面按时代取合金色、三连换足金，可操作按钮（`styled_button`、`PillButton`）与商店可购买卡带引导流光，方角工具栏按钮 `ToolbarButton` 与图标按钮 `GameIconButton` 默认关闭流光；对局页工具组、商店图标、英雄技能与棋盘/手牌卡框保持静态。胶囊与数字徽标另铺一层 `surface` 数字底板，页面在 `_ready()` 末尾调用 `dress_page(self)` 补齐静态面板；需要材质的组件清单见 [frame-material.md](frame-material.md#需要材质的组件清单)。
- 圆形角标由 `CornerBadge`（`client/ui/base/corner_badge.gd`）承担：费用变体为不透明金底、2px 深色圆边与白字，时代变体为深底、时代色铜边与顶部受光；底盘、边长→字号档与三种落点（按钮顶边圆心、左上内收、左侧垂直居中）都在组件内。`EraGlyph` 是时代变体子类，只负责画象形；`StatPlate` 只保留攻/血。奖励星级不再出角标，由金框与金色星点表达。
- 卡牌图鉴与 `Gallery*` 组件由 `client/ui/business/` 承载，供大厅图鉴页与对局覆盖层共用；它们的卡牌数据仍来自 `CardDB`。
- `FirstGameGuide` 由对局页实例化并挂载，只服务对局页；高亮层忽略鼠标，提示条自身接收点击。
- `GameEraFlash` 由对局页在首次时代转换时惰性创建并移到最上层：铺一层时代主色，0.12 秒亮起、0.18 秒淡出，本身忽略鼠标。
- `GameAimLayer` 由对局页实例化并挂载，承接技能与战吼的选目标手势；全屏但忽略鼠标，只有瞄准期间临时接管按下与抬起。
- `DetailLayer` 统一承载商店、座位、售货员、英雄与随从详情；对局页选英雄覆盖层的 `HeroPickDetailLayer` 继承它，只覆盖内容与定位。座位详情由 `SeatDetailSection` 渲染身份、叠字的生命条与无标题对战记录，面板宽度按类别取 `seat-detail-width`（座位）或 `detail-panel-width`（其余）。
- 长按判定由 `LongPressTracker`（`client/ui/base/long_press.gd`）承担，详情层与选英雄覆盖层共用同一套 450ms 阈值与 8 画布单位的位移取消距离。
- 可选项框由 `SelectableBox`（`client/ui/base/selectable_box.gd`）承担内容承载、常态 / 悬停 / 选中三态描边与框内点击；`GalleryCardTile` 使用内联选中描边，`HeroPickCard` 使用 `Outline.NONE` 把选中态交给可选外圈。
- 可选外圈由 `SelectableRim`（`client/ui/base/selectable_rim.gd`）承担内容外侧空隙、可选态呼吸、悬停流光与目标态四角角标；对局页经 `GameSelectableRim` 取资源包线色与角标参数，商店 / 棋盘 / 手牌卡、技能与操作按钮、结束招募、工具组、选英雄候选等可点或可触达控件统一使用它。
- 头像框由 `AvatarFrame`（`client/ui/base/avatar_frame.gd`）承担圆角头像裁切、头像之上的圆角描边与首字回退；`GameHeroCard` 继承它，业务内容（生命牌）挂在 `content()`；`Avatar` 与 `GamePortrait` 同样基于它，满宽贴底的名字条挂在 `clipped_content()`。
- 玩家头像由 `UserAvatar`（`client/ui/business/user_avatar.gd`）承担：按头像 id 取 `ua_<id>.png`，空 id 或缺失回退默认头像，不显示名字首字；账号页、大厅玩家卡、房间座位、个人主页、排行榜与社交列表共用。
- 弹出层外壳由 `PopupLayer`（`client/ui/base/popup_layer.gd`）承担遮罩、居中 / 锚点 / 四向贴边定位与点击遮罩关闭；`InvitePopup`、`FriendsPanel`、`GameChoiceOverlay`、`CombatIntro` 与图鉴筛选面板 `GalleryFilterPanel` 继承它，内容仍由各自构建。
- `FriendsButton`（`client/ui/business/social/friends_button.gd`）是大厅好友入口：左侧代码绘制的好友图标，右侧在线好友数；只发 `open_requested`，不携带待处理申请数。
- `FriendsPanel`（`client/ui/business/social/friends_panel.gd`）是公共好友抽屉：`EDGE_LEFT` 贴左整高，宽度贴合内容，以 `lobby-friends-drawer-width` 为上限并夹紧在视口内，点遮罩关闭；普通模式管理好友与申请，邀请模式由房主从大厅座位列表打开，给在线好友出现邀请按钮；没有待处理申请时不显示申请区，添加好友与状态行固定在抽屉底部。`FriendRow`、`FriendRequestRow` 与 `RecentPlayerRow` 只服务该抽屉。
- `ConnectionDialog`（`client/ui/business/connection_dialog.gd`）承担断线提示与重连入口：只发 `reconnect_requested`，由宿主决定重连时机；不直接调用 `Net`。

- `UIControls.section_title(text)`：区块标题，`font-body` 字号、`color-text-dim` 颜色，单行不换行。
- `UIControls.empty_hint(text)`：居中占位提示，`font-body-sm` 字号、`color-text-muted` 颜色，用于无座位、无对手与列表为空等占位场景。
- `HpBar.create(value, cap, width, corner_radius = 0)`：座位使用的血量条，按 `value / cap` 比例填充，不显示数字；`corner_radius` 大于 0 时按圆角绘制，座位行用它做叠在头像底部内侧的胶囊。
- `SkillList.build(parent, skill_ids)`：英雄技能列表，按 `skills` 顺序逐条展示技能名、触发类型、完整文本与主动技能费用/次数。
- 座位项与座位栏、商店、河道、英雄行、对手行、手牌行、选择浮层与随从卡等页面私有结构位于 `client/pages/game/` 的 `game_*` 视图文件（如 `game_seat_item.gd`、`game_players_rail.gd`、`game_shop_view.gd`、`game_river.gd`、`game_hero_row.gd`、`game_hand_row.gd`、`game_choice_overlay.gd`），不进入共享层。座位项 `GameSeatItem` 是座位栏的最小单位，座位栏只负责行序与两两交换的位移补间。
- 卡面按场景拆成独立组件：`shop_card_face.gd`、`hand_card_face.gd`、`board_card_face.gd`（棋盘与战斗只读共用）与 `gallery_card_face.gd`；共享绘制与文本在 `client/ui/business/card_face_base.gd`、`client/ui/business/card_text.gd`。
- 房间等待区由座位矩阵 `RoomSeatGrid`、座位格 `RoomSeatCell`、准备状态图标 `RoomStatusIcon`、角标图标按钮 `RoomIconButton`、底部操作栏 `RoomActionBar`、邀请弹窗 `RoomInviteDialog` 与离开确认 `RoomLeaveDialog` 组成；对局页选英雄由覆盖层 `HeroPickOverlay`、候选行 `HeroPickList`、候选卡 `HeroPickCard` 与悬停详情层 `HeroPickDetailLayer` 组成。它们只服务各自页面，不进入共享层。
