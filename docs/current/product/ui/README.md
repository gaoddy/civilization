# 客户端 UI

> 状态：已实现
> 代码：`client/ui/`（共享 UI 三层：根令牌与基础设施、`base/` 基础层、`business/` 业务层）、`client/pages/`
> 验证：`make client-check`、`make client-smoke`

本文记录客户端已实现的 UI 现状：视觉语言、令牌入口、页面与共享组件索引。设计流程与评审规则见项目 runbook（仓库外）。

## 1. 视觉语言

- 深色酒馆基调：近黑的背景、分层卡片、金色强调，状态色只表达结果（成功、危险、信息）。
- 资源约束：工程没有字体与主题资源文件，界面由 Godot 内置控件与 `StyleBoxFlat` 构建；位图资源只有卡牌立绘、英雄头像、玩家头像、卡面、每页专属的氛围背景与内容区结构框架图、大厅图，槽位、尺寸、使用组件与回退规则见[纹理登记册](../../technical/client/textures.md)。英雄「头像」无素材时仍是玩法色块加名字首字的排版块；玩家头像缺失时回退默认徽记，不显示首字。
- 代码绘制：卡框（`CardFrame`）、顶部星级、圆形角标（`CornerBadge`，费用/时代；时代变体为 `EraGlyph`）与数值牌（`StatPlate`，攻/血）由代码绘制，不占位图；入口见第 4 节组件表。稀有度不是展示维度，卡面以 `level` 的 1–7 星表达成长档位。
- 深浅色：只有深色一套，不实现浅色主题与主题切换，UI 评审不做浅色检查。

## 2. 令牌与共享构件

共享 UI 分三层，依赖只向下：页面 → 业务 → 基础 → 根。

| 层级 | 目录 | 职责 | 可依赖 |
| --- | --- | --- | --- |
| 根（令牌与基础设施） | `client/ui/` | 令牌、格式化、文案、导航、页面背景映射与取图 | 无 |
| 基础 | `client/ui/base/` | 不认业务概念的通用控件与视觉构件 | 根、基础 |
| 业务 | `client/ui/business/` | 认识卡牌、英雄、玩家、图鉴与好友等业务概念的组件 | 根、基础、业务 |
| 页面 | `client/pages/<页面>/` | 页面骨架与装配，以及只服务该页的区块组件 | 根、基础、业务；只引用本页组件 |

`base/` 不得引用 `business/` 或页面类，`business/` 不得引用页面类，共享组件不直接引用 `GameStore` / `Net`（`UINavigation` / `UIWording` 属根基础设施，保留错误码路由与文案所需的全局状态读取）。检查入口：`make client-check` 运行 `tests/test_client_boundary.py` 的 `ClientLayeringTest`（反向依赖、全局状态直连、单文件单 `class_name`）与 `tests/test_client_style.py`（页面入口无主题覆盖与内联展示区块）；行为回归用 `make client-smoke`。

| 入口 | 内容 |
| --- | --- |
| `client/ui/theme.gd`（`UITheme`） | 原子 → 语义 → 组件与场景三层令牌；取值见 [tokens.md](tokens.md) |
| `client/ui/base/controls.gd`（`UIControls`） | 共用控件构造：标签、按钮、输入框、面板与卡片容器、间距 / 网格 / 分隔 / 弹性占位、胶囊、背景、页面容器背景、区块标题与空态 |
| `client/ui/navigation.gd`（`UINavigation`） | 页面路径常量、统一导航入口 `navigate` 与错误码去向 `error_route` |
| `client/ui/wording.gd`（`UIWording`） | 枚举展示与错误文案取用（`enum_text` / `error_text` / `error_detail`） |
| `client/ui/format.gd`（`UIFormat`） | RFC3339 时间格式化 |
| `client/ui/base/layout.gd`（`UILayout`） | 安全区包裹、内容框与共享图层 |
| `client/ui/page_backgrounds.gd`（`PageBackgrounds`） | 页面名到外层氛围图与内容区结构框架图的映射，图片缺失时回退统一底图 |
| `client/ui/art.gd`（`UIArt`） | 图片取用与铺层（`texture` / `layer`） |
| `client/ui/business/avatar.gd`（`Avatar`）、`client/ui/base/hp_bar.gd`（`HpBar`）、`client/ui/business/skill_list.gd`（`SkillList`） | 单组件：头像块、血量条、技能列表 |
| `client/ui/base/selectable_box.gd`（`SelectableBox`） | 可选项框：内容容器、常态 / 悬停 / 选中描边与框内点击；见 [components/selectable-box.md](components/selectable-box.md) |
| `client/ui/base/selectable_rim.gd`（`SelectableRim`） | 可选外圈：内容外侧空隙、可选态呼吸、悬停流光与目标四角角标；见 [components/selectable-rim.md](components/selectable-rim.md) |
| `client/ui/base/icons.gd`（`Icons`） | 代码绘制的矢量图标；清单与绘制约定见 [icons.md](icons.md) |
| `client/text/zh-Hans.csv`、`client/text/en.csv` | 运行时文本表：默认语言含卡牌与技能名称、效果、枚举展示、错误与页面文案；英文只含界面文案，内容文本回退简体中文；来源与取用规则见 [client.md](../../technical/client/client.md)「国际化与文本表」 |

- 页面通过 `UIControls` 等共享构件与 `UITheme.metric` 取值，不直接写颜色、字号、间距与圆角。
- `UITheme` 的原子层与语义层按刻度扩展，不因单个页面新增。

## 3. 页面

| 页面 | 场景 | 文档 |
| --- | --- | --- |
| 登录 | `pages/login/login.tscn` | [pages/login.md](pages/login.md) |
| 大厅 | `pages/lobby/lobby.tscn` | [pages/lobby.md](pages/lobby.md) |
| 账号 | `pages/account/account.tscn` | 未单独成文 |
| 房间（开局前） | `pages/room/room.tscn` | [pages/room.md](pages/room.md) |
| 对局 | `pages/game/game.tscn` | [pages/game.md](pages/game.md) |
| 结算 | `pages/result/result.tscn` | [pages/result.md](pages/result.md) |
| 卡牌图鉴 | `pages/gallery/gallery.tscn` | [pages/gallery.md](pages/gallery.md) |
| 排行榜 | `pages/leaderboard/leaderboard.tscn` | [pages/leaderboard.md](pages/leaderboard.md) |
| 个人主页 | `pages/profile/profile.tscn` | [pages/profile.md](pages/profile.md) |

## 4. 组件

| 组件 | 层级 | 入口 | 文档 |
| --- | --- | --- | --- |
| 头像块 | 业务 | `Avatar.create`（`client/ui/business/avatar.gd`） | [components/avatar.md](components/avatar.md) |
| 头像框 | 基础 | `AvatarFrame`（`client/ui/base/avatar_frame.gd`） | [components/avatar-frame.md](components/avatar-frame.md) |
| 数值胶囊 | 基础 | `UIControls.pill_label` | [components/pill.md](components/pill.md) |
| 按钮变体 | 基础 | `UIControls.styled_button` | [components/button.md](components/button.md) |
| 胶囊按钮 | 基础 | `PillButton`（`client/ui/base/pill_button.gd`） | [components/pill-button.md](components/pill-button.md) |
| 方角工具栏按钮 | 基础 | `ToolbarButton`（`client/ui/base/toolbar_button.gd`） | [components/toolbar-button.md](components/toolbar-button.md) |
| 卡片容器 | 基础 | `UIControls.card_panel` | [components/card-panel.md](components/card-panel.md) |
| 可选项框 | 基础 | `SelectableBox`（`client/ui/base/selectable_box.gd`） | [components/selectable-box.md](components/selectable-box.md) |
| 可选外圈 | 基础 | `SelectableRim`（`client/ui/base/selectable_rim.gd`） | [components/selectable-rim.md](components/selectable-rim.md) |
| 弹出层外壳 | 基础 | `PopupLayer`（`client/ui/base/popup_layer.gd`） | [components/popup-layer.md](components/popup-layer.md) |
| 表单行 | 基础 | `FormField`（`client/ui/base/form_field.gd`） | [components/README.md](components/README.md) |
| 页头 | 基础 | `PageHeader`（`client/ui/base/page_header.gd`） | [components/README.md](components/README.md) |
| 长按判定 | 基础 | `LongPressTracker`（`client/ui/base/long_press.gd`） | [components/README.md](components/README.md) |
| 拖拽预览 | 基础 | `UIDrag`（`client/ui/base/drag_preview.gd`） | [components/README.md](components/README.md) |
| 好友入口 | 业务 | `FriendsButton`（`client/ui/business/social/friends_button.gd`） | [pages/lobby.md](pages/lobby.md) |
| 好友抽屉 | 业务 | `FriendsPanel`（`client/ui/business/social/friends_panel.gd`） | [pages/lobby.md](pages/lobby.md) |
| 断线弹窗 | 业务 | `ConnectionDialog`（`client/ui/business/connection_dialog.gd`） | [pages/lobby.md](pages/lobby.md) |
| 卡框描边 | 基础 | `CardFrame`（`client/ui/base/card_frame.gd`） | [tokens.md](tokens.md) |
| 框体材质 | 基础 | `FrameMaterial`（`client/ui/base/frame_material.gd`） | [components/frame-material.md](components/frame-material.md) |
| 卡面顶栏 | 业务 | `CardTopRow`（`client/ui/business/card_top_row.gd`） | [tokens.md](tokens.md) |
| 卡面四角容器 | 业务 | `CardCornerLayer`（`client/ui/business/card_corner_layer.gd`） | [tokens.md](tokens.md) |
| 数值牌（攻/血） | 基础 | `StatPlate`（`client/ui/base/stat_plate.gd`） | [tokens.md](tokens.md) |
| 圆形角标（费用/时代） | 基础 | `CornerBadge`（`client/ui/base/corner_badge.gd`）、`EraGlyph`（`client/ui/base/era_glyph.gd`） | [tokens.md](tokens.md) |
| 卡牌图鉴 | 业务 | `CardGallery`（`client/ui/business/card_gallery.gd`） | [components/card-gallery.md](components/card-gallery.md) |
| 图鉴视图切换 | 业务 | `GalleryModeBar` | [components/gallery-mode-bar.md](components/gallery-mode-bar.md) |
| 图鉴筛选下拉 | 业务 | `GalleryFilterSelect` | [components/gallery-filter-select.md](components/gallery-filter-select.md) |
| 图鉴筛选面板 | 业务 | `GalleryFilterPanel` | [components/gallery-filter-panel.md](components/gallery-filter-panel.md) |
| 图鉴卡面网格 | 业务 | `GalleryGrid` | [components/gallery-grid.md](components/gallery-grid.md) |
| 图鉴卡面单元 | 业务 | `GalleryCardTile` | [components/gallery-card-tile.md](components/gallery-card-tile.md) |
| 图鉴详情浮层 | 业务 | `GalleryDetailLayer` | [components/gallery-detail-layer.md](components/gallery-detail-layer.md) |
| 图鉴详情 | 业务 | `GalleryDetail` | [components/gallery-detail.md](components/gallery-detail.md) |
| 建议弹窗 | 业务 | `SuggestionDialog` | [components/suggestion-dialog.md](components/suggestion-dialog.md) |
| 建议对象选择器 | 业务 | `SuggestionTargetPicker` | [components/suggestion-target-picker.md](components/suggestion-target-picker.md) |
| 详情层 | 业务 | `DetailLayer`（`client/ui/business/detail_layer.gd`） | [components/README.md](components/README.md) |
| 首局引导 | 页面 | `FirstGameGuide` | [components/first-game-guide.md](components/first-game-guide.md) |
| 时代转换闪光 | 页面 | `GameEraFlash`（`client/pages/game/game_era_flash.gd`） | [pages/game.md](pages/game.md) |
| 对局工具组 | 页面 | `GameToolButtons`（`client/pages/game/game_tool_buttons.gd`） | [pages/game.md](pages/game.md) |
| 对局状态模态 | 页面 | `GameStatusModal`（`client/pages/game/game_status_modal.gd`） | [components/game-status-modal.md](components/game-status-modal.md) |
| 技能瞄准层 | 页面 | `GameAimLayer`（`client/pages/game/game_aim_layer.gd`） | [components/aim-layer.md](components/aim-layer.md) |
| 座位项 | 页面 | `GameSeatItem`（`client/pages/game/game_seat_item.gd`） | [components/game-seat-item.md](components/game-seat-item.md) |
| 房间座位矩阵 | 页面 | `RoomSeatGrid`（`client/pages/room/room_seat_grid.gd`） | [pages/room.md](pages/room.md) |
| 大厅页组件 | 页面 | `LobbyPlayerCard`、`LobbyRankCard`、`LobbyQueueCard`、`LobbyQuickActions`、`LobbyLeftActions`、`LobbyHallImage`、`LobbyNoticeDialog`（`client/pages/lobby/`） | [pages/lobby.md](pages/lobby.md) |
| 房间座位格 | 页面 | `RoomSeatCell`（`client/pages/room/room_seat_cell.gd`） | [pages/room.md](pages/room.md) |
| 房间准备状态图标 | 页面 | `RoomStatusIcon`（`client/pages/room/room_status_icon.gd`） | [components/room-status-icon.md](components/room-status-icon.md) |
| 房间角标图标按钮 | 页面 | `RoomIconButton`（`client/pages/room/room_icon_button.gd`） | [components/room-icon-button.md](components/room-icon-button.md) |
| 房间操作栏 | 页面 | `RoomActionBar`（`client/pages/room/room_action_bar.gd`） | [pages/room.md](pages/room.md) |
| 房间邀请弹窗 | 页面 | `RoomInviteDialog`（`client/pages/room/room_invite_dialog.gd`） | [pages/room.md](pages/room.md) |
| 房间离开确认 | 页面 | `RoomLeaveDialog`（`client/pages/room/room_leave_dialog.gd`） | [components/README.md](components/README.md) |
| 选英雄覆盖层 | 页面 | `HeroPickOverlay`（`client/pages/game/hero_pick_overlay.gd`） | [pages/game.md](pages/game.md) |
| 选英雄候选行 | 页面 | `HeroPickList`（`client/pages/game/hero_pick_list.gd`）、`HeroPickCard`（`client/pages/game/hero_pick_card.gd`） | [pages/game.md](pages/game.md) |
| 选英雄悬停详情层 | 页面 | `HeroPickDetailLayer`（`client/pages/game/hero_pick_detail_layer.gd`） | [pages/game.md](pages/game.md) |
| 登录表单 | 页面 | `LoginPanel`（`client/pages/login/login_panel.gd`） | [pages/login.md](pages/login.md) |
| 账号页区块 | 页面 | `AccountNameSection`、`AccountAvatarSection`、`AccountPhoneSection`、`AccountNameDialog`、`AccountAvatarDialog`（`client/pages/account/`） | [components/README.md](components/README.md) |
| 个人主页区块 | 页面 | `ProfileIdentityCard`、`ProfileStatsRow`、`ProfileRecentCard`、`ProfileLoadingHint`（`client/pages/profile/`） | [pages/profile.md](pages/profile.md) |
| 排行榜行 | 页面 | `LeaderboardRow`（`client/pages/leaderboard/leaderboard_row.gd`） | [pages/leaderboard.md](pages/leaderboard.md) |
| 结算区块 | 页面 | `ResultRanking`、`ResultStatsSection`、`ResultBoard`、`ResultRatingBlock`、`ResultActions`（`client/pages/result/`） | [pages/result.md](pages/result.md) |
| 图鉴内容状态 | 页面 | `GalleryContentStatus`（`client/pages/gallery/gallery_content_status.gd`） | [components/README.md](components/README.md) |

## 5. 交互约定

通用交互、状态与无障碍规则见 [interactions.md](interactions.md)；iOS 端的横屏、缩放与触控规则见 [mobile-adaptation.md](mobile-adaptation.md)；页面特有交互写在页面文档内，同一规则只写一处。

## 6. 线框图与运行态预览

- 入口：`make ui-wireframe PAGE=gallery`；`ALL=1` 生成全部页面，`DEVICE=phone` 按手机档位（960×540）生成，产物在 `output/wireframes/<页面>[-<设备>].{json,svg,png}`，该目录不提交。
- 尺寸：SVG 与 PNG 都按设计画布 1:1 输出（桌面/平板 1280×720，手机 960×540），不缩放；PNG 可与同尺寸背景图直接叠加核对。
- 做法：`client/tests/wireframe_probe.tscn` 作为主场景装载页面，等布局解算后导出每个可见 Control 的 `get_global_rect()`；`scripts/ui_wireframe.py` 画成 SVG，再交给本机浏览器截图出 PNG（没有浏览器时退回引擎栅格化，只有框线没有文字）。内容区背景图（`PageSurface`）只画占位层与右下角标注，不嵌入原始位图；氛围图与装饰 `TextureRect` 不进线框。
- 运行态预览：`make ui-preview PAGE=game FIXTURE=game` 用真实窗口装载页面，不截图；`FOCUS=PlayersPanel` 高亮左栏积分榜并打印矩形，`DEVICE=phone` 切手机档位。窗口保持打开，关闭窗口即退出。
- 任意场景与组件：`SCENE=res://...` 直接装载任意场景；没有 `.tscn` 的组件用 `SETUP=res://tests/previews/<名称>.gd` 构建，例如左栏单视图 `make ui-preview SETUP=res://tests/previews/game_rail.gd`。
- 自检：`make ui-preview-check PAGE=game FIXTURE=game FOCUS=PlayersPanel EXPECT=SeatRow=8` 自动退出并按 `VIEW_PREVIEW_OK` / `VIEW_PREVIEW_FAIL` 判定；需要 GUI，不接入 CI。
- 边界：矩形来自真实场景，不是手绘估算；但页面内容依赖服务端状态，`room`、`game`、`lobby` 在无数据时只出加载/空态骨架。预览只注入本地夹具，不连接服务端；`gallery` 用离线卡表，最适合核对布局。
- 线框图与运行态预览只作布局与视觉核对，不替代实机验证；颜色、字体与状态表现仍以 `make client-run` 与页面文档为准。
