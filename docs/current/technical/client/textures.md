# 纹理登记册

> 状态：已实现

本文登记客户端运行时消费的全部纹理槽，以及每个把纹理铺到界面上的组件；整体替换视觉资源时按本表逐项覆盖。纹理的生成、压缩与导入流程见 [Godot 客户端](client.md#10-美术素材层)。新增或替换纹理后运行 `make data-check`，未登记的源码、资源或槽位会让校验失败。

## 1. 纹理槽

客户端资源按平台分桶：三端共用的资源在 `client/assets/common/`，页面背景按 `desktop` / `phone` / `pad` 分目录；导出预设只打进目标平台需要的目录。

| 槽位 | 资源 | 像素尺寸 | 取用入口 | 无图回退 |
| --- | --- | --- | --- | --- |
| 软件背景 | `client/assets/common/ui/bg/bg_main.png` | 512×512 | `UIControls.background()` | `color-bg` 纯色 |
| 对局分区背景（桌面） | `client/assets/desktop/ui/bg/bg_game_surface.png` | 1280×720 | `game.gd::_page_texture()` → `UILayout.safe_area(page, path)`；不画分区线 | 统一语义面板 `panel_style("page")` |
| 对局分区背景（iPad） | `client/assets/pad/ui/bg/bg_game_surface.png` | 1280×720 | 同上，`ScreenProfile.device_kind()` 为 `DEVICE_TABLET` 时取 `pad/`；单独出图 | 同上 |
| 对局分区背景（手机） | `client/assets/phone/ui/bg/bg_game_surface.png` | 960×540 | 同上，`DEVICE_PHONE` 时取 `phone/`；单独出图 | 同上 |
| 对局资源包（水墨、宫阙、古希腊，桌面/平板/手机） | `client/assets/packs/<id>/<平台>/ui/bg/` 下的 `bg_game.png`、`bg_game_surface.png`，`<id>` 为 `china_ink`、`china_palace`、`greece_marble` | 氛围图 512×512；分区材质桌面/平板 1280×720、手机 960×540 | `Appearance.game_asset()`，经 `PageBackgrounds.ambient/surface("game")`；缺图回退默认包 | 回退默认包同名图 |
| 对局手牌卷轴（三档，各资源包） | 默认包 `client/assets/common/ui/bg/bg_hand_scroll.png`；风格包 `client/assets/packs/<id>/common/ui/bg/bg_hand_scroll.png` | 1164×176 | `Appearance.game_asset("bg_hand_scroll.png")`，由 `GameHandScroll` 自绘，尺寸与轴宽按基准画布等比缩放，中心对齐 `HandStrip` 并允许超出组件与内容框；缺图回退默认包 | `GameHandScroll` 不创建，手牌直接落在纸面上 |
| 大厅主视觉 | `client/assets/common/ui/lobby/lobby_hall.png` | 1600×1000 | `LobbyHallImage.HALL_PATH` | `sunken` 面板底色 |
| 卡面 | 每张卡 `client/assets/common/cards/faces/card_<id>_face.png`，清单键 `card_face` | 448×584 | `CardDB.art_path(id, "card_face")` | 玩法色封面 + 首字 |
| 头像 | 每个英雄 `client/assets/common/characters/avatars/ch_<id>_ava.png`，清单键 `avatar` | 256×256 | `CardDB.art_path(id, "avatar")` | 玩法色封面 + 首字 |
| 售货员头像 | `client/assets/common/characters/avatars/seller_ava.png` | 256×256 | `GameShopView.SELLER_ART` | 玩法色封面 + 首字 |
| 玩家头像 | 每个可选头像 `client/assets/common/characters/user_avatars/ua_<id>.png`，id 清单随 `client-content.json` 下发 | 256×256 | `UserAvatar.path_for(avatar_id)` | 空 id 或文件缺失时回退 `ua_default.png` |
| 立绘（不渲染） | 每个英雄 `client/assets/common/characters/portraits/ch_<id>_full.png`，清单键 `portrait` | 1024×1536 | 运行时不取用；`make assets` 由它派生头像与卡面 | — |
| 时代纹样 | `client/assets/common/patterns/era_1_pattern.png`、`client/assets/common/patterns/era_2_pattern.png`、`client/assets/common/patterns/era_3_pattern.png`、`client/assets/common/patterns/era_4_pattern.png`、`client/assets/common/patterns/era_5_pattern.png`、`client/assets/common/patterns/era_6_pattern.png`、`client/assets/common/patterns/era_7_pattern.png` | 512×512 | `FrameMaterial.ERA_PATTERNS`，按 `era_index` 取用 | 不铺纹样，只保留时代主色描边 |
| 英雄技能图标 | 每个英雄技能 `client/assets/common/ui/skill-icons/<id>.png`（66 个） | 128×128 | `SkillIcons.texture(id)` / `SkillIcons.draw()` | `Icons.draw` 的 `hero_power` / `passive_skill` 通用图标 |
| 金币图标 | `client/assets/common/ui/icons/coin.png` | 256×256 RGBA | `RiverGoldPill.CoinIcon` 内的 `UIArt.texture()` | `Icons.draw` 的 `coin` 矢量圆形方孔钱 |

- 卡面与头像的路径和展示尺寸登记在 `client/assets/common/asset_manifest.json`，`CardDB` 启动时加载为 `art`，提供 `has_art(id)` 与 `art_path(id, kind)`。
- `portrait` 是派生源而非运行时纹理：当前没有组件调用 `art_path(id, "portrait")`；替换源立绘后重跑 `make assets` 即可更新头像与卡面。
- 卡面展示框宽高比固定 112:146，只给宽度时高度由 `UITheme.card_face_height(width)` 计算；头像位不参与卡面比例，方形头像统一由 `AvatarFrame` 按 `radius-md` 裁切。

### 1.1 页面氛围背景

整窗 cover 的最外层图，只给页面身份，不放主体、任意裁切成立。每个页面在 `desktop/`、`phone/`、`pad/` 各有一份同名图 `bg_<page>.png`；当前三份内容相同，之后可以分别替换。

取用入口统一为 `PageBackgrounds.ambient(page)`（`client/ui/page_backgrounds.gd`），路径按设备档位解析：`phone` 取 `phone/`，iPad（`tablet`）取 `pad/`，桌面取 `desktop/`；全部缺失时回退 `client/assets/common/ui/bg/bg_main.png`。

软件背景已纳入资源包分类（四包各一张），见[决策 0007](../../../decisions/0007-software-background-in-pack.md)；当前实现仍是四包共用默认包同一张，客户端按包解析待接入。

| 页面 | 资源 | 像素尺寸 |
| --- | --- | --- |
| 登录 | `client/assets/<平台>/ui/bg/bg_login.png` | 512×512 |
| 大厅 | `client/assets/<平台>/ui/bg/bg_lobby.png` | 512×512 |
| 房间等待区 | `client/assets/<平台>/ui/bg/bg_room.png` | 512×512 |
| 对局 | `client/assets/<平台>/ui/bg/bg_game.png` | 512×512 |
| 结算 | `client/assets/<平台>/ui/bg/bg_result.png` | 512×512 |
| 卡牌图鉴 | `client/assets/<平台>/ui/bg/bg_gallery.png` | 512×512 |
| 排行榜 | `client/assets/<平台>/ui/bg/bg_leaderboard.png` | 512×512 |
| 个人主页 | `client/assets/<平台>/ui/bg/bg_profile.png` | 512×512 |
| 账号 | `client/assets/<平台>/ui/bg/bg_account.png` | 512×512 |

### 1.2 页面结构框架

设计画布内的 16:9 结构框架图，分区边界与页面控件矩形对齐，按容器尺寸整张拉伸。取用入口统一为 `PageBackgrounds.surface(page)`，路径按设备档位解析，文件名固定 `bg_<page>_surface.png`。

- `desktop/`：9 个页面各一张 1280×720。
- `pad/`：9 个页面各一张 1280×720，当前是 `desktop/` 的副本。
- `phone/`：目前只有大厅与对局两张 960×540；其余页面回退到 `pad/` 的同名 1280×720 图。
- 设备回退顺序：`phone` → `pad` → `common`，`tablet` → `pad` → `common`，`desktop` → `desktop` → `common`。
- 因此移动包必须同时带 `phone/` 与 `pad/`：`pad/` 是 `phone` 未单独出图的 7 个页面的框架图回退源，移动预设只排除 `assets/desktop/*`。
- 全部缺失时 `PageBackgrounds.surface()` 返回空串，`UIControls.page_surface("")` 回退统一语义面板。

### 1.3 对局页资源包

对局页的氛围图与分区材质先经资源包解析：`Appearance.game_asset()` 按当前包查 `client/assets/packs/<id>/<平台>/ui/bg/`，包内缺图回退默认包的同一文件名；默认包仍读 `client/assets/<平台>/ui/bg/`。其余 8 个页面固定读默认目录，不随资源包变化。清单、切换与持久化见[决策 0005](../../../decisions/0005-board-resource-packs.md)。

| 资源包 | 目录 | 文件 |
| --- | --- | --- |
| `default`（经典） | `client/assets/<平台>/ui/bg/` | `bg_game.png`、`bg_game_surface.png`；三端共用的 `bg_hand_scroll.png` 在 `client/assets/common/ui/bg/` |
| `china_ink`（水墨） | `client/assets/packs/china_ink/<平台>/ui/bg/` | 同上 |
| `china_palace`（宫阙） | `client/assets/packs/china_palace/<平台>/ui/bg/` | 同上 |
| `greece_marble`（古希腊大理石神殿） | `client/assets/packs/greece_marble/<平台>/ui/bg/` | 同上 |

三个风格包沿用默认包的分区比例，只替换材质方言；座位栏围框仍按默认包同一足迹合成进分区材质（框三端），手牌卷轴拆成独立层 `bg_hand_scroll.png`（放在包内 `common/ui/bg/`，随三端导出）：可从桌面分区材质原足迹裁出并把材质原位置补成干净纸面，也可按左轴 / 纸面 / 右轴三段独立出图后拼接（水墨包为三段独立出图）；开局由 `GameHandScroll` 以左轴向左、右轴向右展开，展开结束回到与整张原图一致。三档都挂卷轴层，尺寸与轴宽按基准画布等比缩放（手机 0.75、平板 1.0），位置取手牌组件 `HandStrip` 中心并允许溢出。出图与提示词见[资源包](image-generation/packs/README.md)与各包 `pages/game/README.md`。

| 页面 | 资源 | 像素尺寸 |
| --- | --- | --- |
| 登录 | `client/assets/<平台>/ui/bg/bg_login_surface.png` | desktop / pad 1280×720，phone 回退 pad |
| 大厅 | `client/assets/<平台>/ui/bg/bg_lobby_surface.png` | desktop / pad 1280×720，phone 960×540 |
| 房间等待区 | `client/assets/<平台>/ui/bg/bg_room_surface.png` | desktop / pad 1280×720，phone 回退 pad |
| 对局 | `client/assets/<平台>/ui/bg/bg_game_surface.png` | desktop / pad 1280×720，phone 960×540 |
| 结算 | `client/assets/<平台>/ui/bg/bg_result_surface.png` | desktop / pad 1280×720，phone 回退 pad |
| 卡牌图鉴 | `client/assets/<平台>/ui/bg/bg_gallery_surface.png` | desktop / pad 1280×720，phone 回退 pad |
| 排行榜 | `client/assets/<平台>/ui/bg/bg_leaderboard_surface.png` | desktop / pad 1280×720，phone 回退 pad |
| 个人主页 | `client/assets/<平台>/ui/bg/bg_profile_surface.png` | desktop / pad 1280×720，phone 回退 pad |
| 账号 | `client/assets/<平台>/ui/bg/bg_account_surface.png` | desktop / pad 1280×720，phone 回退 pad |

### 1.4 对局页资源包 HUD 贴图

HUD 贴图放在 `<包>/common/ui/hud/`，默认包为 `client/assets/common/ui/hud/`；`common/` 一份即可被桌面、平板、手机共用。取图入口为 `Appearance.hud_asset()`，当前包缺图回退默认包，仍缺时由组件回退代码绘制。河道长条按控件矩形整体拉伸；回合绶带、金币胶囊与倒计时牌保留源图约 2:1 比例，用 `PackPlate` 三段绘制——两端随高度等比缩放、中段横向拉伸，避免宽高比变化压扁两端装饰。

| 槽位 | 文件 | 像素尺寸 | 取用入口 | 无图回退 |
| --- | --- | --- | --- | --- |
| 河流背景 | `river_band.png` | 1408×96 | `GamePackArt.plate_style()` → `GameRiver` 面板 | `color-surface-sunken` 半透明面 + 上下细线 |
| 河流样式 | 默认青绿水带；`china_ink` 淡墨水面（长城剪影可保留但不强制）；`china_palace` 汉白玉栏杆御道；`greece_marble` 台基带 | — | 同上；底图不再绘制河道带 | — |
| 商店区域提示 | `shop_region.png` | 928×158 RGBA | `RegionOverlay.setup()` → `GamePackArt.texture()` | 不创建覆盖层 |
| 棋盘区域提示 | `board_region.png` | 928×158 RGBA | 招募：`RegionOverlay.setup()`；战斗：`GameCombatView` 的双方行底板层 → `GamePackArt.texture()` | 不创建覆盖层 |
| 当下回合装饰 | `turn_plate.png` | 512×256 | `GameTurnBadge` 的 `PackPlate` | 不建底板，文字直接居中在组件内 |
| 金币胶囊底板 | `gold_plate.png` | 512×256 | `RiverGoldPill` 的 `PackPlate` | 主题胶囊 + 框体材质 |
| 倒计时周围装饰 | `countdown_plate.png` | 512×256 | `GameStatus` 的 `PackPlate` | 主题胶囊 + 框体材质 |
| 数字字形 | `digits.png` + `digits.fnt` | 512×528，4×3 格（0-9、`.`、`k`）；单色遮罩，em 163 | `GamePackArt.digits_font()`，BMFont 经 `FontFile` 缩放 | 主题字体 |
| 数字单色化 | `scripts/restyle_pack_digits.py` | RGB 置白，alpha 按亮度保留浮雕 | 数字与中文共用 `font_color` | — |
| 底板内容区 | `PLATE_CONTENT` | 回合/金币/倒计时底板的可读区比例 | `GamePackArt.plate_content_rect()` / `plate_content_rect_for()` / `fit_font_size()`；`plate_size_for_content()` 与 `plate_origin_for_content()` 保留为通用底板辅助，回合底板已不再使用 | 缺条目时按整张底板 |
| 底板文字色 | — | — | `GamePackArt.plate_text_color()` | 主题色 |
| 边框材质 | `frame.png` | 256×256，中心透明 | `GamePackArt.apply_frame()` 叠在升级/刷新/冻结按钮上 | `FrameMaterial` 黄铜倒角 |
| 金币图标 | `coin_icon.png` | 256×256 RGBA | `RiverGoldPill.CoinIcon` | `client/assets/common/ui/icons/coin.png`，再回退矢量钱币 |
| 升级图标 | `icon_upgrade.png` | 256×256 RGBA，方形底牌不透明 | `GameIconButton.pack_icon` | `Icons.draw("upgrade")` |
| 刷新图标 | `icon_reroll.png` | 256×256 RGBA，方形底牌不透明 | `GameIconButton.pack_icon` | `Icons.draw("reroll")` |
| 冻结图标 | `icon_freeze.png` | 256×256 RGBA，方形底牌不透明 | `GameIconButton.pack_icon` | `Icons.draw("freeze")` |
| 技能指向箭头 | `aim_arrow.png` | 256×128 RGBA | `GameAimLayer._draw_arrow_head()` | 矢量三角箭头 |
| 指向目标框 | `aim_target_frame.png` | 384×384，四角角标、中心与边中段透明 | `AimMarkStyle.draw_corners()`（`GameAimLayer._draw_candidate_marks()` / `_draw_hover_outline()` 调用） | 四角 L 形线 + 呼吸描边 |
| 指向引导线段 | `aim_guide_line.png` | 128×40 RGBA | `GameAimLayer._draw_guide_line()` | 方言色虚线 |

### 1.5 对局页资源包动画参数

候选角标的动效由包内参数表决定，贴图仍是 `aim_target_frame.png`。默认包 `client/assets/common/ui/hud/aim_marks.json`，风格包 `client/assets/packs/<id>/common/ui/hud/aim_marks.json`；经 `Appearance.hud_asset("aim_marks.json")` 解析，缺文件回退默认包，仍缺时用 `AimMarkStyle.defaults()`。

| 项 | 说明 |
| --- | --- |
| 解析 | `AimMarkStyle.for_pack()`，按解析路径缓存；进入技能、待选与拖拽瞄准时读取 |
| 模式 | `static` / `breath` / `sequence` / `sweep`；本版四包均为 `breath` |
| 字段 | `period`、`alpha_min` / `alpha_max`、`scale_min` / `scale_max`、`stagger`、`width`、`direction`、`hover_scale` / `hover_alpha`；`version` 预留 |
| 回退 | 缺字段、坏 JSON、未知模式与越界值逐项回退默认值；默认值复刻接入前的静态角标 |
| 导出 | `.json` 按资源收集，`all_resources` 即可随包分发，不需要 `include_filter`；已用 `--export-pack` 验证 |

## 2. 组件登记

| 组件 | 入口 | 槽位 | 纹理节点 | 铺法 | 源码 | 使用位置 |
| --- | --- | --- | --- | --- | --- | --- |
| 共享取图 | `UIArt.texture` / `UIArt.layer` | 全部 | 由调用方命名 | 由调用方指定 | `client/ui/art.gd` | 下列所有组件 |
| 软件背景 | `UIControls.background` | 软件背景 | `PageBackground` | `STRETCH_KEEP_ASPECT_COVERED` | `client/ui/base/controls.gd` | 登录、大厅、房间、对局、图鉴、结算、排行榜、账号、个人资料共 9 个页面，路径由 `PageBackgrounds.ambient(page)` 提供 |
| 页面结构框架 | `UIControls.page_surface` | 页面结构框架 | `PageSurface` | `STRETCH_SCALE` | `client/ui/base/controls.gd` | 9 个页面，路径由 `PageBackgrounds.surface(page)` 提供；无图时回退语义面板 |
| 页面背景映射 | `PageBackgrounds.ambient` / `PageBackgrounds.surface` | 软件背景、页面结构框架 | 由调用方传入 | 由调用方指定 | `client/ui/page_backgrounds.gd` | 上述两行的取图入口；按设备目录解析，氛围图缺失回 `bg_main.png`，框架图缺失返回空串；对局页先走资源包解析 |
| 资源包缩略图 | `AccountAppearanceSection._build_card` | 对局分区材质缩略图 | `PackThumb` | `STRETCH_KEEP_ASPECT_COVERED` | `client/pages/account/account_appearance_section.gd` | 账号页外观区块，每个资源包一张 |
| 资源包对局页预览 | `AccountGamePreview` | 对局页静态合成：分区材质、手牌卷轴、区域提示、HUD 底板/图标/数字 | `PreviewSurface`、`PreviewHandScroll`、`PreviewRegion`、`PreviewRiver` 等 | `STRETCH_SCALE`；图标 `STRETCH_KEEP_ASPECT_CENTERED` | `client/pages/account/account_game_preview.gd` | 账号页外观预览弹窗；逐项取所选包的 `Appearance.pack_bg_asset` / `pack_hud_asset`，不读当前选择 |
| 手牌卷轴层 | `GameHandScroll` / `play_open` | 对局手牌卷轴 | 自身 `_draw` | `draw_texture_rect_region` | `client/pages/game/game_hand_scroll.gd` | 对局页三档，`PageBody` 索引 1 |
| 战斗棋盘区域提示 | `GameCombatView._new_region_plate` | 棋盘区域提示 | `CombatOpponentBoardPlate`、`CombatOwnBoardPlate` | `STRETCH_SCALE` | `client/pages/game/game_combat_view.gd` | 战斗阶段双方随从行背后，随行中心居中 |
| 大厅主视觉 | `LobbyHallImage` | 大厅主视觉 | `HallTexture` | `STRETCH_KEEP_ASPECT_COVERED` | `client/pages/lobby/lobby_hall_image.gd` | 大厅左栏 |
| 卡面 | `CardFaceBase.create_face` | 卡面 | `CoverArt` | `STRETCH_KEEP_ASPECT_COVERED` | `client/ui/business/card_face_base.gd` | `ShopCardFace`、`HandCardFace`、`BoardCardFace`、`GalleryCardFace`（图鉴网格与图鉴英雄视图） |
| 图鉴详情封面 | `GalleryDetail._build_preview` | 卡面 | `GalleryDetailArt` | `STRETCH_KEEP_ASPECT_COVERED` | `client/ui/business/gallery_detail.gd` | 图鉴详情浮层 |
| 选英雄候选卡 | `HeroPickCard._build` | 卡面 | `CoverArt` | `STRETCH_KEEP_ASPECT_COVERED` | `client/pages/game/hero_pick_card.gd` | 选英雄覆盖层 |
| 头像框 | `AvatarFrame.set_art` | 头像 | `AvatarFrameArt` | `STRETCH_KEEP_ASPECT_COVERED` | `client/ui/base/avatar_frame.gd` | 以下头像组件 |
| 头像块 | `Avatar.create` | 头像 | `AvatarFrameArt` | `STRETCH_KEEP_ASPECT_COVERED` | `client/ui/business/avatar.gd` | 对局左侧座位列表 |
| 对局英雄卡 | `GameHeroCard.refresh` | 头像 | `AvatarFrameArt` | `STRETCH_KEEP_ASPECT_COVERED` | `client/pages/game/game_hero_card.gd` | 英雄行、战斗对手行 |
| 对局头像块 | `GamePortrait.setup` | 头像 | `AvatarFrameArt` | `STRETCH_KEEP_ASPECT_COVERED` | `client/pages/game/game_portrait.gd` | 战斗开场两侧、商店售货员 |
| 售货员入口 | `GameShopView.SELLER_ART` | 售货员头像 | `AvatarFrameArt` | `STRETCH_KEEP_ASPECT_COVERED` | `client/pages/game/game_shop_view.gd` | 商店操作行 |
| 玩家头像块 | `UserAvatar.create` | 玩家头像 | `AvatarFrameArt` | `STRETCH_KEEP_ASPECT_COVERED` | `client/ui/business/user_avatar.gd` | 大厅玩家卡 `client/pages/lobby/lobby_player_card.gd`、房间座位格、排行榜行、个人主页头部、好友/好友申请/最近对手行 |
| 账号头像区块 | `AccountAvatarSection.setup` | 玩家头像 | `AvatarFrameArt` | `STRETCH_KEEP_ASPECT_COVERED` | `client/pages/account/account_avatar_section.gd` | 账号页头像编辑区块 |
| 技能图标取图 | `SkillIcons.texture` / `SkillIcons.draw` | 英雄技能图标 | 由调用方在 `_draw` 铺图 | `draw_texture_rect` | `client/ui/base/skill_icons.gd` | 对局英雄行主动与被动技能图标、技能列表标题行 |
| 技能图标控件 | `SkillIcon` | 英雄技能图标 | 自身 `_draw` | `draw_texture_rect` | `client/ui/base/skill_icon.gd` | `client/ui/business/skill_list.gd` |
| 图标格专属位图 | `IconTile._build` / `_sync_art` | 英雄技能图标 | `IconArt` | `STRETCH_SCALE` | `client/ui/base/icon_tile.gd` | 商店升级/刷新/冻结、英雄行主动与被动技能 |
| 资源包 HUD 取图 | `GamePackArt.texture` / `plate_style` / `draw_plate` / `digits_font` / `apply_frame` | 对局页资源包 HUD 贴图 | 由调用方命名 | `STRETCH_SCALE` 或 `draw_texture_rect` | `client/pages/game/game_pack_art.gd` | 河道、回合、金币、倒计时、数字字形、商店按钮与瞄准层 |
| 资源包底板 | `PackPlate` | 回合绶带、金币胶囊、倒计时牌 | `PackPlate` | 三段绘制：两端等比、中段横向拉伸 | `client/pages/game/pack_plate.gd` | `GameTurnBadge`、`RiverGoldPill`、`GameStatus` |
| 回合底板 | `GameTurnBadge._build_plate` | 当下回合装饰 | `TurnBadge` | 三段绘制：两端等比、中段横向拉伸 | `client/pages/game/game_turn_badge.gd` | 招募与战斗河道 |
| 金币图标 | `RiverGoldPill.CoinIcon` | 金币图标 | 自身 `_draw` | `draw_texture_rect` | `client/pages/game/river_gold_pill.gd` | 招募河道金币胶囊 |
| 倒计时底板 | `GameStatus._init` | 倒计时周围装饰 | 标签 `normal` 样式 | `StyleBoxTexture` | `client/pages/game/game_status.gd` | 河道右端状态块 |
| 商店按钮包图标与边框 | `IconTile._build` / `GameIconButton._sync_icon` / `GamePackArt.apply_frame` | 升级/刷新/冻结图标、边框材质 | `IconArt` / `PackFrame` | `STRETCH_SCALE` | `client/ui/base/icon_tile.gd` / `client/pages/game/game_icon_button.gd` | 商店升级、刷新、冻结 |
| 瞄准层包贴图 | `GameAimLayer._draw_arrow_head` / `_draw_candidate_marks` / `_draw_hover_outline` | 技能指向箭头、指向目标框 | 自身 `_draw` | `draw_texture_rect` | `client/pages/game/game_aim_layer.gd` | 战吼待选、英雄技能与随从技能瞄准、手牌拖拽视觉 |
| 被动技能图标格 | `PassiveSkillChip._init` | 英雄技能图标 | `IconTile` 的 `IconArt` | `STRETCH_SCALE` | `client/pages/game/passive_skill_chip.gd` | 英雄行被动技能 |
| 金币图标 | `RiverGoldPill.CoinIcon` | 金币图标 | 自身 `_draw` | `draw_texture_rect` | `client/pages/game/river_gold_pill.gd` | 对局招募河道中央的 `RecruitGoldTile`，图标在「剩余/上限」右侧 |

- 卡面纹理向内收 `card-cover-inset`（3px），方形四角落在卡框圆角以内；有卡面纹理时隐藏首字水印，无图时保留玩法色封面与首字。
- 头像纹理由 `AvatarFrame.set_art` 铺在裁切层索引 0，随框的 `radius-md` 一起裁到圆角；有图时隐藏首字，路径为空或加载失败时恢复首字。
- 战斗开场侧栏在 `client/pages/game/combat_intro.gd` 取 `avatar` 并调用 `GamePortrait.setup`。
- 玩家头像由 `UserAvatar.create` 拼 `ua_<id>.png` 后走同一条 `AvatarFrame.set_art` 路径；缺图回退 `ua_default.png`，不显示名字首字。
- 技能图标按技能 id 拼路径，`SkillIcons` 缓存加载结果（含缺图），缺图回退 `Icons` 的 `hero_power` / `passive_skill`；`IconTile` 把位图铺满整枚按钮，放在带 `radius-sm` 圆角裁切的 `IconClip` 内，四角随按钮圆角裁掉、不留内收缝；技能列表图标边长取 `skill-icon-size`。
- 手牌卷轴层三档都创建：贴图按包解析，`_draw` 把它分成左轴 `[0,64)`、纸面 `[64,W-64)`、右轴 `[W-64,W)`（设计画布坐标，运行时按基准画布缩放，手机左轴 48）；开局 0.55 秒内纸面固定、两轴分别向左向右外移，纸面可见区间同步变宽，结束时三段拼接与整张贴图逐像素一致。桌面材质中卷轴足迹已补成干净纸面，动画期间露出的是纸面而不是残影。

## 3. 页面挂载点

| 挂载点 | 纹理节点 | 源码 |
| --- | --- | --- |
| 软件背景 | `PageBackground` | `client/ui/business/card_gallery.gd`、`client/pages/account/account.gd`、`client/pages/gallery/gallery.gd`、`client/pages/game/game.gd`、`client/pages/leaderboard/leaderboard.gd`、`client/pages/lobby/lobby.gd`、`client/pages/login/login.gd`、`client/pages/profile/profile.gd`、`client/pages/result/result.gd`、`client/pages/room/room.gd` |
| 页面容器背景 | `PageSurface` | `client/ui/base/layout.gd` |
| 手牌卷轴层 | `GameHandScroll` | `client/pages/game/game.gd` |

## 4. 替换与新增

1. 换页面氛围背景或页面结构框架：替换 `client/assets/{desktop,phone,pad}/ui/bg/` 下对应 `bg_<page>*.png` → `make asset-compress` → `make client-import`，再按第 2 节对应的使用位置检查。`phone/` 与 `pad/` 是独立副本，替换 `desktop/` 不会自动同步，需要按平台分别覆盖。结构框架图的分区边界必须与该页控件矩形一致，重新出图后按 `output/wireframes/<page>.json` 的实测矩形核对。
2. 换大厅主视觉：替换 `client/assets/common/ui/lobby/lobby_hall.png`，随后 `make asset-compress`、`make client-import`。
3. 换卡面：人物与随从走 `make assets`，效果牌走 `make assets-covers`，两者都会重写 `client/assets/common/asset_manifest.json` 与 PNG；随后 `make asset-compress`、`make client-import`。
4. 换头像：替换 `client/assets/common/characters/avatars/ch_<id>_ava.png`，或替换源立绘后重跑 `make assets`。
5. 换玩家头像：替换 `client/assets/common/characters/user_avatars/ua_<id>.png`；增删头像文件后重跑 `make content` 更新 `client-content.json` 的 `avatars` 清单，再 `make asset-compress`、`make client-import`。
6. 换技能图标：替换 `client/assets/common/ui/skill-icons/<id>.png`（以技能 id 命名），随后 `make asset-compress`、`make client-import`；增删英雄技能后按新增技能补图，缺图自动回退通用图标。
7. 换金币图标：替换 `client/assets/common/ui/icons/coin.png`（256×256 RGBA，透明背景），随后 `make asset-compress`、`make client-import`；缺图回退 `Icons` 的 `coin` 矢量图标。
8. 新增纹理组件或槽位：先在第 1、2、3 节补行，再运行 `make data-check`；校验通过后才算完成。
9. 新增或替换资源包：在 `client/assets/packs/<id>/<平台>/ui/bg/` 放同名图（`bg_game.png`、`bg_game_surface.png`），卷轴放包内 `common/ui/bg/bg_hand_scroll.png`，在该包清单项与决策 0005 的范围内同步；资源包路径由模板拼接，不走 `.png` 字面量，由 `ui_smoke_appearance.gd` 遍历三档设备断言存在与解析结果。卷轴固定 1164×176（设计画布 1280 宽下的原足迹 `(108,544)–(1272,720)`，运行时按基准画布缩放并居中于手牌组件 `HandStrip`），重出桌面分区材质后按同一足迹裁出卷轴并把材质原位补成干净纸面，或按整张独立出图；卷轴中间为纸面、两端轴头，底部 32px 透空；底图足迹不补面，页面纸面/底边外缘原样透出；不要把外缘画进卷轴材质；展开动画期间底边必须连续。

## 5. 自动校验

`scripts/validate_textures.py` 随 `make data-check` 执行，扫描 `client/**/*.gd`（排除 `client/tests/` 与 `client/.godot/`）：

- 纹理入口：`UIArt.texture`、`UIArt.layer`、`UIControls.background`、`UIControls.page_surface`、`CardDB.art_path`、`TextureRect.new`、`set_art`。
- 资源字面量：`res://assets/**/*.png`。
- 清单槽位：`CardDB.art_path(id, "<kind>")` 的 `kind`。

任一源码路径、资源路径或槽位名未出现在本文，脚本以非零退出码结束并列出缺失项；本文登记的源码路径与静态资源路径必须真实存在。`client/tests/` 下的测试与预览脚本不参与登记。

页面背景用模板拼路径，不在代码里写逐张 `.png` 字面量；这部分由 `client/tests/ui_smoke_cards.gd` 的冒烟断言覆盖：遍历 `phone` / `tablet` / `desktop` 三档设备，要求 9 个页面的 `ambient` 与 `surface` 都能解析到真实文件，并校验 phone 缺页回退 `pad/`、iPad 取 `pad/`、桌面取 `desktop/`。

## 相关文档

- [Godot 客户端](client.md)：素材生成、纹理压缩、导入与渲染后端。
- [图片素材索引](image-generation/assets.md)：卡面与头像之外各图的页面位置、尺寸与重新出图要求。
- [卡面与立绘生成](image-generation/content/card-covers.md)：卡面风格基线、prompt 模板与去水印约束。
- [技能图标](image-generation/content/skill-icons.md)：技能图标的风格基线、九宫格生成与后处理。
- [跨设备一致性](cross-device-consistency.md)：页面背景与内容框在多种尺寸下的行为。
