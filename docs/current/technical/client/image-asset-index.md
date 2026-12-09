# 客户端图片素材索引

> 状态：已实现
> 范围：本文登记卡面、售货员头像、英雄头像与立绘之外的客户端图片，按「页面位置 / 文件名 / 尺寸 / 画面目的 / 构图与裁切 / 重新生成方式」给出整包重出所需的全部信息。纹理槽位、铺图组件与自动校验以 [纹理登记册](textures.md) 为准；卡面、售货员头像与英雄头像见 [纹理登记册](textures.md) §1 与 [卡片封面美术生成](card-cover-art.md)。§2.5 另登记导出与商店素材规格，这些素材不进入客户端包。

## 1. 总览

| 名称 | 文件 | 尺寸 | 使用页面与位置 | 画面目的 |
| --- | --- | --- | --- | --- |
| 软件背景 | `client/assets/common/ui/bg/bg_main.png` | 512×512 RGB | 全部页面最底层 `PageBackground` 的通用回退，铺满整个视口 | 统一底色，填充内容框外的背景带 |
| 页面氛围背景（27 张） | `client/assets/<平台>/ui/bg/bg_<page>.png` | 512×512 RGB | 各页 `PageBackground`，路径见 [纹理登记册](textures.md) §1.1 | 每页独有的身份氛围；phone / pad / desktop 各一份 |
| 页面结构框架（20 张） | `client/assets/desktop/ui/bg/bg_<page>_surface.png`、`client/assets/pad/ui/bg/bg_<page>_surface.png`、phone 的大厅与对局两张 | 1280×720 或 960×540 RGB | 各页 `PageSurface`，路径见 [纹理登记册](textures.md) §1.2 | 每页独有的 16:9 结构分区；对局页只提供分区材质，不画分区线 |
| 对局分区背景（桌面） | `client/assets/desktop/ui/bg/bg_game_surface.png` | 1280×720 RGB | 对局页 `PageSurface`，桌面档位 | 干净羊皮纸底 + 顶部窄星空 + 水平直河道；棋盘与英雄行保持干净，座位栏围框与手牌完整卷轴由独立素材合成 |
| 对局分区背景（iPad） | `client/assets/pad/ui/bg/bg_game_surface.png` | 1280×720 RGB | 对局页 `PageSurface`，iPad 档位 | 单独出图；羊皮纸更暖、纹样更疏，构图与桌面同构；座位栏围框同法合成 |
| 对局分区背景（手机） | `client/assets/phone/ui/bg/bg_game_surface.png` | 960×540 RGB | 对局页 `PageSurface`，iPhone 档位 | 单独出图；分区材质对齐手机紧凑布局，座位栏围框同法合成 |
| 对局资源包（水墨、宫阙、古希腊，各 6 张） | `client/assets/packs/<id>/<平台>/ui/bg/bg_game.png`、`bg_game_surface.png`，`<id>` 为 `china_ink`、`china_palace`、`greece_marble` | 氛围图 512×512；分区材质桌面/平板 1280×720、手机 960×540 | 对局页 `PageBackground` 与 `PageSurface`，账号页「外观」选中后生效 | 三种材质方言；座位栏框已合成进分区材质；缺图回退默认包，机制见[决策 0005](../../../decisions/0005-board-resource-packs.md) |
| 手牌卷轴（桌面，各资源包，4 张） | 默认包 `client/assets/desktop/ui/bg/bg_hand_scroll.png`；风格包 `client/assets/packs/<id>/desktop/ui/bg/bg_hand_scroll.png` | 1164×176 RGB | 对局页 `GameHandScroll`，位于 `PageBody` 索引 1 | 从分区材质原足迹拆出的卷轴，开局从中心向两侧展开；分区材质在原位置补成干净纸面 |
| 对局 HUD 贴图（四包，各 12 张 PNG + 1 个 BMFont 描述） | 默认包 `client/assets/common/ui/hud/`；风格包 `client/assets/packs/<id>/common/ui/hud/` | 河流 1408×96；回合/金币/倒计时各 512×256；方形边框 256×256；图标 256×256；指向箭头 256×128；目标框 384×384；数字图集 512×528 | 对局页 `GameRiver`、`RiverGoldPill`、`GameStatus`、`GameIconButton` 与 `GameAimLayer`，经 `Appearance.hud_asset()` 取图；数字经 `GamePackArt.digits_font()` | 四包各自一套材质方言，数字 `0-9 . k` 也随包换材质；缺图回退默认包，再回退代码绘制与主题字体 |
| 大厅主视觉 | `client/assets/common/ui/lobby/lobby_hall.png` | 1600×1000 RGB | 大厅页左栏 `LobbyHallImage` | 大厅的视觉主场 |
| 应用图标 | `client/icon.png` | 1024×1024 RGB（无 alpha） | 导出图标，不进入游戏画面 | 应用与主屏图标；矢量源 `client/icon.svg` |
| 金币图标 | `client/assets/common/ui/icons/coin.png` | 256×256 RGBA | 对局页招募河道金币胶囊 `RiverGoldPill` 的 `RiverGoldCoin` | 12–15 px 下可辨认的金色圆形方孔钱 |

- 尺寸为像素实际尺寸；除金币图标外均为不透明 RGB，金币图标带 alpha、背景透明。
- 页面位置只列为「使用页面 + 节点」，节点创建与铺图参数见 [纹理登记册](textures.md) §2、§3。

## 2. 逐图说明

### 2.1 软件背景

**页面位置**：`UIControls.background()` 创建 `PageBackground`，位于 `ContentFrame` 之外，铺满整个视口；登录、大厅、房间、对局、图鉴、结算、排行榜、账号、个人资料共 9 个页面共用同一张。16:9 设备上几乎完全被内容框遮住，只在超宽、4:3 与 iPhone 刘海侧露出为背景带。

**画面目的**：给所有页面一个统一的近黑底，让 16:9 内容框像浮在同一张桌面上；背景带不能有可辨认主体，避免被裁切后在部分设备上出现半个图形。

**构图**：底色 `#070a0f`，中心椭圆提亮（`#2b3a52` → `#18212f` 渐隐），叠加 ±2 级灰度纸张颗粒。无图形、无文字、无方向性结构。

**重新生成**：由 `scripts/gen_ui_assets.py` 确定性生成，重跑字节一致；颜色与颗粒强度是该脚本的 `BASE`、`GLOW_INNER`、`GLOW_MID`、`NOISE_LEVEL` 常量。改用 AI 出图时保持三条：512×512、无主体、任意裁切都成立。

### 2.1.1 页面专属两层背景

**页面位置**：每个页面的 `PageBackground`（整窗 cover 的外层氛围图）与 `PageSurface`（设计画布内的 16:9 结构框架图）；取图入口见 [纹理登记册](textures.md) §1.1 与 §1.2。图按平台放在 `client/assets/{desktop,phone,pad}/ui/bg/`，同名文件在不同平台目录各一份。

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

**重新生成**：外层与内层均用 EvoLink `doubao-seedream-5.5` 出图（外层 1:1 2K、内层 16:9 2K），提示词写死上述分区比例，原文与筛选规则见[页面背景出图记录](page-background-prompts.md)；出图后按目标尺寸缩放并人工筛选，不合格重出。AI 出图不可确定性复现，成品图即真源，同名覆盖后执行 `make asset-compress` 与 `make client-import`。桌面、手机、平板目录是独立副本，替换其中一份不会自动同步到另外两份。内层图重出后用 `make ui-wireframe PAGE=<页面>` 的实测矩形核对分区，偏移超过约 2% 时重新出图或在提示词中调整比例。

### 2.2 对局分区背景（桌面）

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

**页面位置**：同 2.2，仅 iPhone 档位（`ScreenProfile.device_kind()` 为 `DEVICE_PHONE`）使用，铺满 960×540 内容框，同样是整张拉伸。

**画面目的**：与桌面版承担同一套分区框架，按 960×540 重新排布比例，保证手机档位的控件仍落在对应区域内。

**构图**：顶部窄横条 1.5–6.3%（中央小八角徽记）、左缘竖栏 1.2–4.4%（罗盘徽记列）、商店大区 6.3–42.4%、窄隔离带 42.4–48.4%、棋盘带 48.4–65.1%（双线框 + 左侧装饰框）、英雄带 69.7–81.2%、手牌带 81.2–98.4%；元素与桌面版一一对应，纵向按 540 重排、横向按 960 收窄。

**重新生成**：必须精确 960×540，与桌面版同批出图、各自出图；不通过裁切或缩放桌面版替代，否则分区会与手机档位布局错位。

### 2.3.1 风格资源包与桌面手牌卷轴

**页面位置**：对局页最底层 `PageBackground`（氛围图）与 `PageSurface`（分区材质），三端各一套；账号页「外观」在 `default`、`china_ink`、`china_palace`、`greece_marble` 间切换后经 `Appearance.game_asset()` 取用。桌面档位另有 `GameHandScroll` 卷轴层，挂在 `PageBody` 索引 1；其余页面不受影响。

**画面目的**：在保持对局页分区比例、亮度与安静程度的前提下替换材质方言；卡牌、英雄与文字的可读性优先于装饰。

**构图**：三个风格包的分区比例与同一档位的默认包一致，只替换材质：`china_ink`（水墨）为宣纸、墨晕与深木轴；`china_palace`（宫阙）为宫墙土黄纸、朱红漆轴与金色回纹；`greece_marble`（古希腊大理石神殿）为浅灰米色大理石、平面俯视的神殿台基带（三段横向石阶、浅刻回纹、左右平置圆形柱础）与希腊神话星座星图。座位栏框仍按默认包同一足迹合成进分区材质（框三端）。

**手牌卷轴**：桌面分区材质原有的卷轴足迹 `(108,544)–(1272,720)` 已拆成独立 `bg_hand_scroll.png`（1164×176），材质在原位置补成干净纸面。四个包各一张，颜色随包：默认羊皮纸 + 木轴、水墨宣纸 + 深木轴、宫阙土黄纸 + 朱红漆轴、古希腊纸草 + 青铜轴。开局 0.55 秒内左轴向左、右轴向右展开，纸面从中部露出，结束时回到与整张原图一致。

**重新生成**：每包 7 张分别出图（`bg_game.png` 氛围图 512×512；分区材质桌面/平板 1280×720、手机 960×540；桌面卷轴 1164×176），不通过缩放其他档位替代；座位栏框是独立透明图层，按包存 `docs/current/technical/client/seat-frames/<包>.png`（88×700 RGBA），重出底图后合成到足迹位置（框三端），图层不进客户端包。卷轴从重出的桌面分区材质按同一足迹裁出（裁完把材质该区域补成干净纸面，补丁取足迹上方同尺寸纸面带垂直镜像）。出图提示词与实测偏差记录见[页面背景出图记录](page-background-prompts.md) §3.1 与 §3.2。

### 2.3.2 对局页资源包 HUD 贴图

**页面位置**：对局页河道（河流背景、当下回合、金币胶囊、倒计时）、商店操作行的升级/刷新/冻结按钮（图标与边框），以及战吼与技能瞄准的箭头和目标框。取图入口为 `Appearance.hud_asset()`，当前包缺图回退默认包，默认包也缺图时由组件回退代码绘制。

**画面目的**：让 HUD 与资源包的材质方言一致；底板类素材中间保持安静，文字与数字直接叠在上面，不把可读性交给插画。

**构图**：河道为横向装饰带，中间平直、上下边缘略有起伏；回合为窄缎带，金币为胶囊，倒计时为矩形牌匾，方形边框中心完全透空；四个小图标（方孔钱、升级箭、刷新环、雪花）在 28px 下仍可辨认，且必须是裸字形、不带底板；指向箭头向右、目标框中心透空；数字 `0-9`、`.` 与 `k` 排成 4×3 图集，统一字号与基线。边框与底板都要求闭合边缘、无投影、无发光。

**重新生成**：每包 5 次出图——图标 2×2 拼图、装饰 2×2 拼图、指向 1×2 拼图、河流 16:9 长条、数字 4×3 图集；纯绿底生成后用 `python3 scripts/crop_pack_hud_sheet.py` 抠绿、按象限/网格裁切、按 alpha 收紧（数字不做单格收紧）并缩放到登记尺寸，数字同时生成 `digits.fnt`。重出整个资源包时 HUD 五类必须一起重出。提示词与实测偏差见[页面背景出图记录](page-background-prompts.md) §3.3。

### 2.4 大厅主视觉

**页面位置**：大厅页左栏（左右栏 7:3 中的左栏），由 `LobbyHallImage` 占满标题与操作区之间的剩余高度，按 cover 等比铺满并左右裁切。

**画面目的**：大厅的视觉主场，用「文明史长廊」把时代、科技与对局的卡牌主题串起来；它是页面里面积最大的单张插画，其余界面元素都在它之上或身旁。

**构图**：纵深大厅，拱顶星空，两侧墙面是时代与科技壁画，长桌与烛台居中偏下，尽头彩窗透光；整体仍是深墨底 + 黄铜金，扁平带渐变，无文字。

**裁切约束**：cover 铺满 7:3 左栏时，左右两边各被裁掉约一成；主体与关键细节不要贴左右各 10% 的边缘。上下随栏高裁切，视线重心放在中部。1600×1000 是出图尺寸，不是显示尺寸。

### 2.5 应用图标

**页面位置**：`project.godot` 的 `config/icon` 指向 `res://icon.png`，只用于导出：macOS 与 iOS 的应用图标、主屏图标由 Godot 从这张图缩放生成；游戏内不渲染。

**画面目的**：桌面与移动端主屏上的唯一识别图，需在 64×64 仍能认出「断环、盘面与星」。

**出图方式**：矢量源 `client/icon.svg` 渲染 1024×1024 后去 alpha，覆盖 `client/icon.png` 并随源提交；不再走 AI 出图。导出步骤与版本记录见[应用图标](app-icon.md)。

**设计原则**（出图与验收共用）：

1. **识别性优先**：唯一外框主形是断开的纪年环，断口内一颗四角星；断环读作 C。环占画面不小于 70%，64×64 缩略下盘面细节可糊成金色纹理，环的开口与盘面的圆必须成立。
2. **层次分明**：环最亮、盘面次之、底最暗，三段明度拉开；细线只作纹理，缩小后不能吃掉轮廓。允许金属渐变、投影与细线，用来出材质，不用来出语义。
3. **无文字**：图标内不出现产品名、缩写或标语。
4. **平台规范**：不自行绘制圆角、描边或投影，蒙版由系统裁切；正方形满幅、四边不留空白、无透明边缘。
5. **品牌一致**：颜色取自 UITheme 语义颜色令牌（`color-bg` `#070a0f`、`color-surface-raised` `#121925`、`color-accent` `#f0c66b`、`color-accent-strong` `#b98a2f`、`color-star` `#ffe089`、`color-plate-ring` `#6d4a18`）；渐变与阴影只在令牌之间的金色与深蓝上提亮、压暗，不引入令牌之外的色相。
6. **真实场景验证**：在 64×64 主屏缩略、深色壁纸与商店列表缩略尺寸下逐一确认。

**画面基线**：`#1c2635` → `#080c12` 的径向渐变铺满画幅。断环外径 368、内径 288（1024 网格），在右上（-45°）断开 60°，断口两端为径向直切；环面用金色渐变，外侧高光、内侧压暗，环上七条径向刻度。断口中心、半径 312 处一颗半径 76 的四角星。环内一张半径 200 的暖铜唱片盘面，比环内径小 88 以留出暗色间隙：20 圈音槽按「暗槽 + 外侧亮棱」成对刻画，左上叠模糊柔光与低强度颗粒，盘缘左上受光、右下压暗并压出一圈收尾槽，盘上有脉冲星图、氢原子符号、播放示意图、七条二进制刻线与中心孔，图形用「暗底偏移 + 亮面」两遍描线做蚀刻感。符号外接框约 776×776，四周各留约 124 安全边。无文字。

**出图记录**：矢量源 `client/icon.svg`，2026-11-26 重做为金唱片版；版本与未采用方向见[应用图标](app-icon.md)。

**出图要求**：1024×1024 正方形、RGB（无 alpha）、满幅无空白、无文字；符号落在 80% 安全区内，缩小时环的开口仍成立。重出后按下方渠道表导出，iOS 营销图标不复用带 alpha 的图。

**各渠道图标**

客户端包内的 macOS、iOS 与 Android 应用图标由 Godot 从 `client/icon.png` 缩放生成；`client/export_presets.cfg` 的 `launcher_icons/main_192x192`、`adaptive_foreground_432x432`、`adaptive_background_432x432`、`adaptive_monochrome_432x432` 为空，Android 未配置自适应图标层。商店后台图标需另行导出，不进入客户端包。

| 渠道 | 素材 | 尺寸 | 格式 | 仓库现状 |
| --- | --- | --- | --- | --- |
| iOS | App Store 营销图标 | 1024×1024 | PNG，无 alpha 通道 | 源图已是 RGB（无 alpha），可直接使用 |
| iOS | 应用内图标档位 | 由 1024 源图按倍率生成 | — | 已实现 |
| Android | 传统 launcher 图标 | 192×192 | PNG | 由 `client/icon.png` 缩放生成 |
| Android | 自适应图标前景 / 背景 / 单色层 | 每层 432×432（108dp） | PNG | 预设字段为空，未配置 |
| Android | Google Play 商店图标 | 512×512 | 32-bit PNG（允许 alpha，≤1024KB） | 待 [Google Play 发布配置](../../../requirements/google-play-release.md) |
| Android | Google Play Feature Graphic | 1024×500 | JPEG 或 24-bit PNG，无 alpha | 待 [Google Play 发布配置](../../../requirements/google-play-release.md) |
| Steam | Shortcut Icon | 256×256 或 512×512 | ICO 或 PNG | 待 [Steamworks 后台与商店页](../../../requirements/steamworks-store.md) |
| Steam | macOS 快捷方式图标 | 由 1024 源图生成 | ICNS | 待 [Steamworks 后台与商店页](../../../requirements/steamworks-store.md) |
| Steam | App Icon | 184×184 | JPG | 待 [Steamworks 后台与商店页](../../../requirements/steamworks-store.md) |

- Android 自适应图标以 432×432 为画布，主体放在中央 264×264（66dp）安全区内，外圈 18dp 用于系统裁切与视差；主体不得小于 192×192（48dp），也不得超出 264×264。
- Android 商店图标允许 alpha；Feature Graphic 与商店截图不允许 alpha。iOS 营销图标不允许 alpha。三者不能共用同一张带 alpha 的导出图。
- Steam Shortcut Icon 传 PNG 时由 Steam 自动转 ICO；macOS 还需单独提供 ICNS，否则快捷方式使用默认 Steam 图标。

**Steam 商店与库素材**

以下素材在 Steamworks 后台按位图上传，不经过客户端导出流程，状态均为待 [Steamworks 后台与商店页](../../../requirements/steamworks-store.md)。

| 素材 | 尺寸 | 要求 |
| --- | --- | --- |
| Header Capsule | 920×430 | 必需 |
| Small Capsule | 462×174 | 必需，Steam 自动派生 120×45 与 184×69 |
| Main Capsule | 1232×706 | 必需 |
| Vertical Capsule | 748×896 | 必需，用于季节性促销页 |
| Page Background | 1438×810 | 可选，不传时由最后一张截图生成 |
| 截图 | ≥1920×1080，16:9 | 至少 5 张，必须是真实游戏画面 |
| Library Capsule | 600×900 | 必需 |
| Library Header | 920×430 | 必需 |
| Library Hero | 3840×1240 | 必需，主体放在中央 860×380 安全区 |
| Library Logo | 宽 1280 / 高 720 以内 | 必需，PNG 透明背景，只放 logo |

### 2.6 金币图标

**页面位置**：对局页招募河道中央的金币胶囊；`RiverGoldPill.CoinIcon` 用 `UIArt.texture()` 载入后按控件边长铺满，显示在「剩余/上限」文本右侧，缺图回退 `Icons.draw("coin")` 的矢量钱币。

**画面目的**：在 12–15 px 下仍能认出「金色圆形方孔钱」。矢量细线在该尺寸会退成灰环，因此这一枚用位图，是[图标](../../product/ui/icons.md)里唯一的通用位图例外。

**构图**：正圆金盘 + 深褐外环 + 中心方孔，左上受光、右下压暗的两级平涂，孔沿用深褐倒角。透明背景，无投影、无外发光、无文字、无其它物件。色值 `#ffe7ae`、`#f0c66b`、`#d29e42`、`#7c5117`。

**出图记录**：2026-12-09 用 EvoLink `gpt-image-2.5-flare` 生成，`size 1024x1024`、`quality medium`、`background transparent`、`output_format png`，费用 $0.0126。prompt：

```text
Game UI icon: a single gold coin, front view, perfectly centered. Chinese ancient cash coin: round gold disc with a small square hole punched in the middle, thick dark-brown ink outline ring, flat two-step shading (bright warm gold upper-left, deeper amber lower-right), one crisp highlight along the upper-left rim. Style: flat vector game icon, limited palette of #ffe7ae, #f0c66b, #d29e42, #7c5117, clean silhouette, high contrast, readable when scaled down to 12 pixels. Transparent background, no shadow, no glow, no text, no border, no extra objects.
```

**后处理**：按 alpha > 8 求内容外接框（1024 画布上约 780×785），以框心裁 1.06 倍边长的正方形，再按面积平均（子采样 4×4、alpha 加权）降到 256×256，透明背景保持透明。

**重新生成**：替换 `client/assets/common/ui/icons/coin.png` 后执行 `make asset-compress` 与 `make client-import`；验收看桌面 96×24 与手机 80×20 胶囊里的实际显示，不只看放大图。

## 3. 排除项

| 图片 | 数量与路径 | 说明文档 |
| --- | --- | --- |
| 卡面 | 每张卡 `client/assets/common/cards/faces/card_<id>_face.png`，448×584 | [纹理登记册](textures.md) §1、[卡片封面美术生成](card-cover-art.md) |
| 售货员头像 | `client/assets/common/characters/avatars/seller_ava.png`，256×256 | [纹理登记册](textures.md) §1 |
| 英雄头像 | 每个英雄 `client/assets/common/characters/avatars/ch_<id>_ava.png`，256×256 | [纹理登记册](textures.md) §1 |
| 英雄立绘 | 每个英雄 `client/assets/common/characters/portraits/ch_<id>_full.png`，1024×1536 | [纹理登记册](textures.md) §1（派生源，运行时不渲染） |
| 英雄技能图标 | 每个英雄技能 `client/assets/common/ui/skill-icons/<id>.png`，128×128，共 66 张 | [纹理登记册](textures.md) §1、[技能图标生成](skill-icon-art.md) |

## 4. 整包重新生成

1. 程序化背景图重跑脚本：`python3 scripts/gen_ui_assets.py`；应用图标按 §2.5 以 `client/icon.svg` 重新渲染，金币图标按 §2.6 重新出图并裁切降采样，同名覆盖原文件。
2. 三张插画按第 2 节逐张出图，同名覆盖原文件；对局两张必须同批出图并各自保持档位尺寸。
3. 重出桌面分区材质后，按 `(108,544)–(1272,720)` 裁出各包 `bg_hand_scroll.png`，并把材质该区域原位补成干净纸面（补丁取足迹上方同尺寸纸面带垂直镜像），否则开局展开动画会露出残影。
4. 覆盖后按 [纹理登记册](textures.md) §4 的替换流程执行：`make asset-compress` → `make client-import`；应用图标不在压缩范围内，替换后直接重跑导出。
5. 运行 `make data-check`，确认纹理登记与实际资源一致。

## 相关文档

- [纹理登记册](textures.md)：纹理槽位、铺图组件与校验规则
- [卡片封面美术生成](card-cover-art.md)：卡面风格基线与 prompt 模板
- [跨设备一致性](cross-device-consistency.md)：内容框、背景带与页面背景分层
- [Godot 客户端](client.md) §10：素材目录、加载与回退
