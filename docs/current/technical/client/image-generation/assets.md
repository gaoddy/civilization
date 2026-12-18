# 客户端图片素材索引

> 状态：已实现
> 范围：本文登记卡面、售货员头像、英雄头像与立绘之外的客户端图片，按「页面位置 / 文件名 / 尺寸 / 画面目的 / 构图与裁切 / 重新生成方式」给出整包重出所需的页面位置与构图；尺寸、出图画布与状态以[图片生成需求列表](requirements.md)为准。纹理槽位、铺图组件与自动校验以 [纹理登记册](../textures.md) 为准；卡面、售货员头像与英雄头像见 [纹理登记册](../textures.md) §1 与 [卡面与立绘生成](content/card-covers.md)。§2.5 只登记应用图标入口，导出、验收与商店渠道规格见[应用图标](content/app-icon.md)。

## 1. 总览

| 名称 | 文件 | 尺寸 | 使用页面与位置 | 画面目的 | 资源包 |
| --- | --- | --- | --- | --- | --- |
| 软件背景 | `client/assets/common/ui/bg/bg_main.png` | 512×512 RGB | 全部页面最底层 `PageBackground` 的通用回退，铺满整个视口 | 统一底色，填充内容框外的背景带 | 是（四包各一张） |
| 页面氛围背景（27 张） | `client/assets/<平台>/ui/bg/bg_<page>.png` | 512×512 RGB | 各页 `PageBackground`，路径见 [纹理登记册](../textures.md) §1.1 | 每页独有的身份氛围；phone / pad / desktop 各一份 | 部分（对局页） |
| 页面结构框架（20 张） | `client/assets/desktop/ui/bg/bg_<page>_surface.png`、`client/assets/pad/ui/bg/bg_<page>_surface.png`、phone 的大厅与对局两张 | 1280×720 或 960×540 RGB | 各页 `PageSurface`，路径见 [纹理登记册](../textures.md) §1.2 | 每页独有的 16:9 结构分区；对局页只提供分区材质，不画分区线 | 部分（对局页） |
| 对局分区背景（桌面） | `client/assets/desktop/ui/bg/bg_game_surface.png` | 1280×720 RGB | 对局页 `PageSurface`，桌面档位 | 干净羊皮纸底 + 顶部窄星空；河道由 `river_band.png` 单独提供；棋盘与英雄行保持干净，座位栏围框与手牌完整卷轴由独立素材合成 | 是 |
| 对局分区背景（iPad） | `client/assets/pad/ui/bg/bg_game_surface.png` | 1280×720 RGB | 对局页 `PageSurface`，iPad 档位 | 单独出图；羊皮纸更暖、纹样更疏，构图与桌面同构；座位栏围框同法合成 | 是 |
| 对局分区背景（手机） | `client/assets/phone/ui/bg/bg_game_surface.png` | 960×540 RGB | 对局页 `PageSurface`，iPhone 档位 | 单独出图；分区材质对齐手机紧凑布局，座位栏围框同法合成 | 是 |
| 对局资源包（水墨、宫阙、古希腊，各 6 张） | `client/assets/packs/<id>/<平台>/ui/bg/bg_game.png`、`bg_game_surface.png`，`<id>` 为 `china_ink`、`china_palace`、`greece_marble` | 氛围图 512×512；分区材质桌面/平板 1280×720、手机 960×540 | 对局页 `PageBackground` 与 `PageSurface`，账号页「外观」选中后生效 | 三种材质方言；座位栏框已合成进分区材质；缺图回退默认包，机制见[决策 0005](../../../../decisions/0005-board-resource-packs.md) | 是 |
| 手牌卷轴（三档，各资源包，4 张） | 默认包 `client/assets/common/ui/bg/bg_hand_scroll.png`；风格包 `client/assets/packs/<id>/common/ui/bg/bg_hand_scroll.png` | 1164×176 RGB | 对局页 `GameHandScroll`，位于 `PageBody` 索引 1 | 从桌面分区材质原足迹拆出的卷轴，开局从中心向两侧展开；分区材质在原位置补成干净纸面；手机/平板按同一素材缩放 | 是 |
| 对局 HUD 贴图（四包，各 13 张 PNG + 1 个 BMFont 描述） | 默认包 `client/assets/common/ui/hud/`；风格包 `client/assets/packs/<id>/common/ui/hud/` | 河流 1408×96；回合/金币/倒计时各 512×256；方形边框 256×256；图标 256×256；指向箭头 256×128；目标框 384×384；引导线段 128×40；数字图集 512×528 | 对局页 `GameRiver`、`RiverGoldPill`、`GameStatus`、`GameIconButton` 与 `GameAimLayer`，经 `Appearance.hud_asset()` 取图；数字经 `GamePackArt.digits_font()` | 四包各自一套材质方言，数字 `0-9 . k` 也随包换材质；缺图回退默认包，再回退代码绘制与主题字体 | 是 |
| 角标贴图（四包，各 10 张） | 默认包 `client/assets/common/ui/corner-badges/`；风格包 `client/assets/packs/<id>/common/ui/corner-badges/` | 每张 256×256 RGBA；`cost.png`、`attack.png`、`health.png` 与 `eras/<era>.png` 七个时代 | 卡面四角、图标按钮费用角标与棋盘技能角标；当前仍由 `CornerBadge` / `StatPlate` / `EraGlyph` 代码绘制，位图尚未接入 | 四包各自的金属方言；语义色不换：费用金、攻击铜与暗井、生命红；图为底盘与边框，数字由 Label 叠在中心 | 是（尚未接入运行时） |
| 大厅主视觉 | `client/assets/common/ui/lobby/lobby_hall.png` | 1600×1000 RGB | 大厅页左栏 `LobbyHallImage` | 大厅的视觉主场 | 否 |
| 应用图标 | `client/icon.png` | 1024×1024 RGB（无 alpha） | 导出图标，不进入游戏画面 | 应用与主屏图标；矢量源 `client/icon.svg` | 否 |
| 启动画面 | `client/boot_splash.png` | 640×360 RGBA（透明底） | 应用启动时由 Godot 居中显示，铺深墨底 `#070a0f` | 以品牌主形与字标替代 Godot 默认启动标志；矢量源 `client/boot_splash.svg` | 否 |
| 金币图标 | `client/assets/common/ui/icons/coin.png` | 256×256 RGBA | 对局页招募河道金币胶囊 `RiverGoldPill` 的 `RiverGoldCoin` | 12–15 px 下可辨认的金色圆形方孔钱 | 否（HUD 回退） |

- 尺寸为像素实际尺寸；除金币图标与启动画面外均为不透明 RGB，两者带 alpha、背景透明。
- 页面位置只列为「使用页面 + 节点」，节点创建与铺图参数见 [纹理登记册](../textures.md) §2、§3。

### 1.1 资源包归属

资源包按 `Appearance.game_asset()` / `hud_asset()` 解析，缺图回退默认包；其余图片走固定路径，不随包切换。清单与切换规则见[决策 0005](../../../../decisions/0005-board-resource-packs.md)。

| 归属 | 图片 |
| --- | --- |
| 进资源包 | 软件背景、对局页氛围图、对局分区材质（桌面/平板/手机）、手牌卷轴（三档共用）、座位栏框、HUD 贴图（河道、回合、金币、倒计时、边框、金币图标、升级/刷新/冻结图标、指向箭头、目标框、数字字形）、角标贴图（费用、攻击、生命与七个时代象形） |
| 不进资源包 | 其余 8 个页面的氛围图与结构框架、大厅主视觉、应用图标、卡面、英雄立绘与头像、售货员头像、玩家头像、技能图标、时代纹样、公共金币图标（仅作 HUD 回退） |

- 软件背景四包各一张：默认包 `client/assets/common/ui/bg/bg_main.png`，风格包 `client/assets/packs/<id>/common/ui/bg/bg_main.png`；当前只有默认包落盘，客户端按包解析待接入，规则见[决策 0007](../../../../decisions/0007-software-background-in-pack.md)。
- 对局页的 `bg_game.png`、`bg_game_surface.png`、`bg_hand_scroll.png` 属于资源包；9 页页面背景里的其余 8 页固定读 `client/assets/<平台>/ui/bg/`。
- `content/` 下的卡面、技能图标、应用图标与 `common/` 下的大厅主视觉、头像、纹样都不进资源包。

## 2. 逐图说明

### 2.1 软件背景

**页面位置**：`UIControls.background()` 创建 `PageBackground`，位于 `ContentFrame` 之外，铺满整个视口；登录、大厅、房间、对局、图鉴、结算、排行榜、账号、个人资料共 9 个页面共用同一张。16:9 设备上几乎完全被内容框遮住，只在超宽、4:3 与 iPhone 刘海侧露出为背景带。

**资源包**：是（四包各一张；当前只有默认包落盘，客户端按包解析待接入）。

**画面目的**：给所有页面一个统一的近黑底，让 16:9 内容框像浮在同一张桌面上；背景带不能有可辨认主体，避免被裁切后在部分设备上出现半个图形。

**构图**：底色 `#070a0f`，中心椭圆提亮（`#2b3a52` → `#18212f` 渐隐），叠加 ±2 级灰度纸张颗粒。无图形、无文字、无方向性结构。

**重新生成**：由 `scripts/gen_ui_assets.py` 确定性生成，重跑字节一致；颜色与颗粒强度是该脚本的 `BASE`、`GLOW_INNER`、`GLOW_MID`、`NOISE_LEVEL` 常量。改用 AI 出图时保持三条：512×512、无主体、任意裁切都成立。

### 2.1.1 页面专属两层背景

**页面位置**：每个页面的 `PageBackground`（整窗 cover 的外层氛围图）与 `PageSurface`（设计画布内的 16:9 结构框架图）；取图入口见 [纹理登记册](../textures.md) §1.1 与 §1.2。图按平台放在 `client/assets/{desktop,phone,pad}/ui/bg/`，同名文件在不同平台目录各一份。

**资源包**：对局页是；其余 8 个页面否。

**画面目的**：外层给页面身份、在超宽与 4:3 窗口的内容框外可见；内层给出该页的分区结构，让顶栏、侧栏、主区与底栏在视觉上成区。

**视觉方向**：科学星图——深靛海图底、细经纬网格、黄铜金与青色细线、罗盘与星座点缀，低对比，不压内容。

**外层构图**：512×512，均匀分布的微弱星点与星座线，四周亮度一致；无主体、无边框、无罗盘、无方向性结构，任意位置与比例裁切都成立。

**内层构图**：精确 1280×720（桌面与 iPad；大厅与对局的手机档位 960×540），分区边界按该页真实控件矩形绘制，整张拉伸不裁切；不写文字、不画控件、不放高对比主体。

| 页面 | 外层母题 | 内层分区 |
| --- | --- | --- |
| 登录 | 晨星与薄雾 | 中央 34% 宽竖框 + 顶部横饰 |
| 大厅 | 北极星 | 左 66% 大框 + 右 28% 四段 + 底 6% 操作条 |
| 房间等待区 | 猎户座 | 顶部状态条 + 4×2 座位矩阵 + 底部操作条 |
| 对局 | 天狼星与猎犬座 | 左座位栏 + 顶工具条 + 商店/选秀带/棋盘/英雄/手牌五段（手机档位另出 960×540） |
| 结算 | 天秤座 | 中央 60% 宽竖框，内部分头/身/尾三段 |
| 卡牌图鉴 | 天琴座 | 顶部 6% 工具条 + 整块网格区 |
| 排行榜 | 猎户腰带 | 顶部 6% 头部 + 3% 状态条 + 列表区 |
| 个人主页 | 仙后座 | 顶部 6% 头部 + 3% 状态条 + 内容区 |
| 账号 | 南十字 | 顶部 6% 头部 + 中央 62% 表单列 |

**重新生成**：外层与内层均用 EvoLink `doubao-seedream-5.5` 出图（外层 1:1 2K、内层 16:9 2K），提示词写死上述分区比例，原文与筛选规则见[默认包页面背景](packs/default/pages/README.md)；出图后按目标尺寸缩放并人工筛选，不合格重出。AI 出图不可确定性复现，成品图即真源，同名覆盖后执行 `make asset-compress` 与 `make client-import`。桌面、手机、平板目录是独立副本，替换其中一份不会自动同步到另外两份。内层图重出后用 `make ui-wireframe PAGE=<页面>` 的实测矩形核对分区，偏移超过约 2% 时重新出图或在提示词中调整比例。

### 2.2 对局分区背景（桌面）

**资源包**：是。

**页面位置**：对局页 `PageSurface`，随 `ContentRoot` 缩放到 1280×720 内容框，桌面档位使用（`game.gd::_page_texture()`）；iPad 使用 `pad/` 下的同名副本。铺法是整张拉伸（`STRETCH_SCALE`），不 cover、不 contain，底图坐标与页面画布坐标一一对应。

**画面目的**：把一局对局的纵向分区画在底图上，让左栏、中央舞台与底部区域在视觉上各自成区；控件与卡面叠在上面，底图只提供结构线与氛围。

**构图**（自上而下，百分比为该图纵向位置）：

- 顶部窄横条 2.1–8.4%：细金双线，中央一枚小八角徽记，衬托 `GameTools`
- 左缘竖栏 1.3–8.7%：细金双框内串一排圆形罗盘徽记，衬托 `PlayersPanel`
- 上部大区（商店）8.4–35.7%：开阔星图，无分隔
- 窄隔离带 35.7–40.3%：一行小徽记与星点，对应 `RecruitRiver`
- 棋盘带 42.0–62.9%：双线描边的大框 + 锚形纹，左侧另有约 10.5–71% 宽的装饰框
- 英雄带 63.6–75.3%：63.6–68.5% 一条徽记横带，71.6% 一条细线
- 手牌带 76.4–97.9%：开阔星图，左下与底边有罗盘纹
- 分隔线：横贯细金线，中央一枚小徽章

**重新生成**：必须精确 1280×720；分区边界位置不可移动，否则会与页面上的分区错位。不写文字、不放高对比主体。手机版是重新布局的同构版本，不能由本图裁切或缩放得到。

### 2.3 对局分区背景（手机）

**资源包**：是。

**页面位置**：同 2.2，仅 iPhone 档位（`ScreenProfile.device_kind()` 为 `DEVICE_PHONE`）使用，铺满 960×540 内容框，同样是整张拉伸。

**画面目的**：与桌面版承担同一套分区框架，按 960×540 重新排布比例，保证手机档位的控件仍落在对应区域内。

**构图**：顶部窄横条 1.5–6.3%（中央小八角徽记）、左缘竖栏 1.2–4.4%（罗盘徽记列）、商店大区 6.3–42.4%、窄隔离带 42.4–48.4%、棋盘带 48.4–65.1%（双线框 + 左侧装饰框）、英雄带 69.7–81.2%、手牌带 81.2–98.4%；元素与桌面版一一对应，纵向按 540 重排、横向按 960 收窄。

**重新生成**：必须精确 960×540，与桌面版同批出图、各自出图；不通过裁切或缩放桌面版替代，否则分区会与手机档位布局错位。

### 2.3.1 风格资源包与手牌卷轴

**资源包**：是。

**页面位置**：对局页最底层 `PageBackground`（氛围图）与 `PageSurface`（分区材质），三端各一套；账号页「外观」在 `default`、`china_ink`、`china_palace`、`greece_marble` 间切换后经 `Appearance.game_asset()` 取用。三档都另有 `GameHandScroll` 卷轴层，挂在 `PageBody` 索引 1，素材统一放包内 `common/ui/bg/`；其余页面不受影响。

**画面目的**：在保持对局页分区比例、亮度与安静程度的前提下替换材质方言；卡牌、英雄与文字的可读性优先于装饰。

**构图**：三个风格包的分区比例与同一档位的默认包一致，只替换材质：`china_ink`（水墨）为宣纸、墨晕与深木轴；`china_palace`（宫阙）为宫墙土黄纸、朱红漆轴与金色回纹；`greece_marble`（古希腊大理石神殿）为浅灰米色大理石、平面俯视的神殿台基带（三段横向石阶、浅刻回纹、左右平置圆形柱础）与希腊神话星座星图。座位栏框仍按默认包同一足迹合成进分区材质（框三端）。

**手牌卷轴**：桌面分区材质原有的卷轴足迹 `(108,544)–(1272,720)` 已拆成独立 `bg_hand_scroll.png`（1164×176），材质在原位置补成干净纸面；素材存包内 `common/ui/bg/`，三档共用，手机 960×540 与平板 1280×720 按基准画布等比缩放尺寸与轴宽；运行时中心对齐手牌组件 `HandStrip` 中心，允许超出组件与内容框。四个包各一张，颜色随包：默认羊皮纸 + 木轴、水墨宣纸 + 深木轴、宫阙土黄纸 + 朱红漆轴、古希腊纸草 + 青铜轴。开局 0.55 秒内左轴向左、右轴向右展开，纸面从中部露出，结束时回到与整张原图一致。重出可拆左轴 `[0,64)`、纸面 `[64,1100)`、右轴 `[1100,1164)` 三段分别出图，左右轴可用不同 prompt，拼回 1164×176 后运行时切分不变。

**重新生成**：每包 5 张（`bg_game.png` 氛围图三端各 1 张 512×512；分区材质 1 张 16:9 出图，由同一张缩放到桌面/平板 1280×720、手机 960×540；桌面卷轴 1164×176）；座位栏框是独立透明图层，按包存 `docs/current/technical/client/seat-frames/<包>.png`（88×700 RGBA），重出底图后合成到足迹位置（框三端），图层不进客户端包。手牌卷轴可按三段独立出图拼接（水墨包已改为独立出图），分区材质的手牌足迹保持干净纸面，不再裁切或补面；也可继续从分区材质裁出，见各包 `pages/game/README.md` §3。出图提示词见[分区材质](packs/default/pages/game/README.md) §2 与[手牌卷轴](packs/default/pages/game/README.md) §3；各包材质词见[资源包](packs/README.md)。

### 2.3.2 对局页资源包 HUD 贴图

**资源包**：是。

**页面位置**：对局页河道（河流背景、当下回合、金币胶囊、倒计时）、商店操作行的升级/刷新/冻结按钮（图标与边框），以及战吼与技能瞄准的箭头和目标框。取图入口为 `Appearance.hud_asset()`，当前包缺图回退默认包，默认包也缺图时由组件回退代码绘制。

**画面目的**：让 HUD 与资源包的材质方言一致；底板类素材中间保持安静，文字与数字直接叠在上面，不把可读性交给插画。

**构图**：河道为横向装饰带，中间平直、上下边缘略有起伏；回合为窄缎带，金币为胶囊，倒计时为矩形牌匾，方形边框中心完全透空；四个小图标（方孔钱、升级箭、刷新环、雪花）在 28px 下仍可辨认，其中升级、刷新、冻结各自画在一块整块不透明的方形底牌上（底色取本包方言，抠绿后牌面 alpha 全为 255），方孔钱保持裸字形圆币、不带底板；指向箭头为粗实心右向箭头并带深色描边，目标框只由四个粗 L 形角标组成、中心与四边中段全透空，引导线段是粗实心横向笔触并带深色描边，三者都要在花哨卡面上醒目可辨；数字 `0-9`、`.` 与 `k` 排成 4×3 图集，统一字号与基线。边框与底板都要求闭合边缘、无投影、无发光。

**重新生成**：每包 5 次出图——图标 2×2 拼图、装饰 2×2 拼图、指向 1×2 拼图、河流 16:9 长条、数字 4×3 图集；纯绿底生成后用 `python3 scripts/crop_pack_hud_sheet.py` 抠绿、按象限/网格裁切、按 alpha 收紧（数字不做单格收紧）并缩放到登记尺寸，数字同时生成 `digits.fnt`。重出整个资源包时 HUD 五类必须一起重出；只重出升级/刷新/冻结图标或方形边框时，按各包 HUD 任务 §1.1、§2.4 的模板逐枚出图；四包合计 16 张可合成一张 4×4 图，按[资源包](packs/README.md) §2.1 出图后用 `--kind packs` 分发到各包。提示词与实测偏差见[HUD 任务](packs/default/hud/tasks.md)与[资源包](packs/README.md) §3。

### 2.3.3 角标贴图

**资源包**：是（四包各一套），但运行时尚未接入。

**页面位置**：卡面四角（时代、费用、攻击、生命）、图标按钮顶部中央的费用角标、棋盘随从的主动技能角标。当前由 `CornerBadge`（费用与时代底盘）、`StatPlate`（攻击与生命底盘）与 `EraGlyph`（时代象形）在 `_draw()` 里绘制；位图只作为后续替换素材，接入前不生效。

**画面目的**：让角标在 18–20 px 仍能靠形状与颜色区分费用、攻击、生命与七个时代，并随资源包换金属方言；数字仍由运行时 Label 叠加，图片中心必须留空。

**构图**：费用是正圆金底 + 深色圆边；攻击是铜环 + 暗井，左上金色亮弧；生命是深红外缘的正红血滴；时代是近黑圆盘 + 时代色合金细环 + 单一象形（石斧、篝火、神庙、城堡、齿轮、原子、火箭）。全部平视、居中、主体完整落在绿幕内。

**重新生成**：三张拼图——属性 4×3（行=包，列=费用/攻击/生命）、时代 4×4（史前–封建）、时代 4×3（工业–未来）；纯绿底出图后用 `scripts/crop_pack_hud_sheet.py` 的 `--kind corner-badges`、`--kind corner-eras-four`、`--kind corner-eras` 按格裁切、alpha 收紧、补透明方画布后缩到 256×256。prompt、格序与方言见[角标生成](content/corner-badges.md)。

### 2.4 大厅主视觉

**资源包**：否。

**页面位置**：大厅页左栏（左右栏 7:3 中的左栏），由 `LobbyHallImage` 占满标题与操作区之间的剩余高度，按 cover 等比铺满并左右裁切。

**画面目的**：大厅的视觉主场，用「文明史长廊」把时代、科技与对局的卡牌主题串起来；它是页面里面积最大的单张插画，其余界面元素都在它之上或身旁。

**构图**：纵深大厅，拱顶星空，两侧墙面是时代与科技壁画，长桌与烛台居中偏下，尽头彩窗透光；整体仍是深墨底 + 黄铜金，扁平带渐变，无文字。

**裁切约束**：cover 铺满 7:3 左栏时，左右两边各被裁掉约一成；主体与关键细节不要贴左右各 10% 的边缘。上下随栏高裁切，视线重心放在中部。1600×1000 是出图尺寸，不是显示尺寸。

### 2.5 应用图标

**资源包**：否（导出素材，不进客户端包）。

**页面位置**：`project.godot` 的 `config/icon` 指向 `res://icon.png`，只用于导出：macOS 与 iOS 的应用图标、主屏图标由 Godot 从这张图缩放生成；游戏内不渲染。

**画面目的**：桌面与移动端主屏上的唯一识别图，需在 64×64 仍能认出「断环、盘面与星」。

**出图方式**：矢量源 `client/icon.svg` 渲染 1024×1024 后去 alpha，覆盖 `client/icon.png` 并随源提交；不再走 AI 出图。设计原则、导出步骤、验收、渠道规格与版本记录见[应用图标](content/app-icon.md)。

### 2.6 金币图标

**资源包**：否；对局优先取包内 `coin_icon.png`，这里是公共回退。

**页面位置**：对局页招募河道中央的金币胶囊；`RiverGoldPill.CoinIcon` 用 `UIArt.texture()` 载入后按控件边长铺满，显示在「剩余/上限」文本右侧，缺图回退 `Icons.draw("coin")` 的矢量钱币。

**画面目的**：在 12–15 px 下仍能认出「金色圆形方孔钱」。矢量细线在该尺寸会退成灰环，因此这一枚用位图，是[图标](../../../product/ui/icons.md)里唯一的通用位图例外。

**构图**：正圆金盘 + 深褐外环 + 中心方孔，左上受光、右下压暗的两级平涂，孔沿用深褐倒角。透明背景，无投影、无外发光、无文字、无其它物件。色值 `#ffe7ae`、`#f0c66b`、`#d29e42`、`#7c5117`。

**出图记录**：2026-12-09 用 EvoLink `gpt-image-2.5-flare` 生成，`size 1024x1024`、`quality medium`、`background transparent`、`output_format png`，费用 $0.0126。prompt：

```text
Game UI icon: a single gold coin, front view, perfectly centered. Chinese ancient cash coin: round gold disc with a small square hole punched in the middle, thick dark-brown ink outline ring, flat two-step shading (bright warm gold upper-left, deeper amber lower-right), one crisp highlight along the upper-left rim. Style: flat vector game icon, limited palette of #ffe7ae, #f0c66b, #d29e42, #7c5117, clean silhouette, high contrast, readable when scaled down to 12 pixels. Transparent background, no shadow, no glow, no text, no border, no extra objects.
```

**2026-12-10 prompt 调整（未重出）**：公共回退改按默认包方言「黄铜星图钱」出图，与四包各自的金币图标区分；现有 `coin.png` 仍是 2026-12-09 的方孔钱，运行时视觉不变。重出时用下方 prompt，透明背景与 12 px 可辨要求保持。

```text
Game UI icon: a single brass star-chart coin, front view, perfectly centered. Round muted-brass disc with a small square hole punched in the middle, one thin engraved ring of four compass points around the hole, a deep indigo shadow ring and a thick dark-brown outline ring, flat two-step shading (bright muted brass upper-left, deeper amber lower-right), one crisp highlight along the upper-left rim. Style: antique parchment and indigo star-chart game icon, limited palette of #f0c66b, #d29e42, #7c5117, #2b3a52, clean silhouette, high contrast, readable when scaled down to 12 pixels. Transparent background, no shadow, no glow, no text, no border, no extra objects.
```

**后处理**：按 alpha > 8 求内容外接框（1024 画布上约 780×785），以框心裁 1.06 倍边长的正方形，再按面积平均（子采样 4×4、alpha 加权）降到 256×256，透明背景保持透明。

**重新生成**：替换 `client/assets/common/ui/icons/coin.png` 后执行 `make asset-compress` 与 `make client-import`；验收看桌面 96×24 与手机 80×20 胶囊里的实际显示，不只看放大图。

### 2.7 启动画面

**资源包**：否（导出素材，不进客户端包）。

**页面位置**：`project.godot` 的 `application/boot_splash/image` 指向 `res://boot_splash.png`；Godot 启动时居中显示，背景铺 `application/boot_splash/bg_color`（`#070a0f`，与页面背景同色），主场景加载后消失。

**画面目的**：接替 Godot 默认启动标志，启动瞬间即传达「文明战旗」品牌：断环托星、暖铜盘面与金色字标，整体气质与登录页的深墨底 + 黄铜金一致。

**出图方式**：矢量源 `client/boot_splash.svg`，渲染 640×360 透明底 PNG 覆盖 `client/boot_splash.png` 并随源提交；不叠颗粒层（透明底上会露出矩形噪点），文字已转为轮廓路径。构图与导出步骤见[启动画面](content/boot-splash.md)。

## 3. 排除项

| 图片 | 数量与路径 | 说明文档 |
| --- | --- | --- |
| 卡面 | 每张卡 `client/assets/common/cards/faces/card_<id>_face.png`，448×584 | [纹理登记册](../textures.md) §1、[卡面与立绘生成](content/card-covers.md) |
| 售货员头像 | `client/assets/common/characters/avatars/seller_ava.png`，256×256 | [纹理登记册](../textures.md) §1 |
| 英雄头像 | 每个英雄 `client/assets/common/characters/avatars/ch_<id>_ava.png`，256×256 | [纹理登记册](../textures.md) §1 |
| 英雄立绘 | 每个英雄 `client/assets/common/characters/portraits/ch_<id>_full.png`，1024×1536 | [纹理登记册](../textures.md) §1（派生源，运行时不渲染） |
| 英雄技能图标 | 每个英雄技能 `client/assets/common/ui/skill-icons/<id>.png`，128×128，共 66 张 | [纹理登记册](../textures.md) §1、[技能图标生成](content/skill-icons.md) |

## 4. 整包重新生成

1. 程序化背景图重跑脚本：`python3 scripts/gen_ui_assets.py`；应用图标按 §2.5 以 `client/icon.svg` 重新渲染，金币图标按 §2.6 重新出图并裁切降采样，同名覆盖原文件。
2. 三张插画按第 2 节逐张出图，同名覆盖原文件；对局两张必须同批出图并各自保持档位尺寸。
3. 重出桌面分区材质后，分区材质的手牌足迹保持干净纸面；卷轴按整张出图，保留中间纸面与两端轴头，底部 32px 透空；底图足迹不补面，页面纸面/外缘原样透出；不要把外缘画进卷轴材质，否则会多出一条素材上没有的深色带。详见各包 `pages/game/README.md`。
4. 覆盖后按 [纹理登记册](../textures.md) §4 的替换流程执行：`make asset-compress` → `make client-import`；应用图标不在压缩范围内，替换后直接重跑导出。
5. 运行 `make data-check`，确认纹理登记与实际资源一致。

## 相关文档

- [纹理登记册](../textures.md)：纹理槽位、铺图组件与校验规则
- [卡面与立绘生成](content/card-covers.md)：卡面风格基线与 prompt 模板
- [跨设备一致性](../cross-device-consistency.md)：内容框、背景带与页面背景分层
- [Godot 客户端](../client.md) §10：素材目录、加载与回退
