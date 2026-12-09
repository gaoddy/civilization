# 对局页资源包 HUD 层技术方案

状态：已实施

## 1. 边界

- 在现有资源包（氛围图、分区材质、桌面手牌卷轴）之外，把对局页 HUD 的视觉也纳入资源包：
  河流背景、当下回合、金币胶囊、倒计时装饰、边框材质、金币图标、升级/刷新/冻结图标、
  数字字形（`0-9`、`.`、`k`），以及战吼与技能指向的箭头和目标框。
- 只影响对局页表现；不改变布局、控件矩形、卡牌尺寸、文字内容、玩法与其它页面。
- 账号页外观区块同步改为完整展示与预览弹窗，预览内容取该包的对局分区材质与 HUD 材质条。
- 卡牌、英雄、商店卡与座位栏继续使用按时代上色的 `FrameMaterial`，不随资源包切换。
- 包内缺图继续回退默认包同一文件；默认包也缺图时回退现有代码绘制。

## 2. 资源槽位

目录：风格包 `client/assets/packs/<id>/common/ui/hud/`；默认包 `client/assets/common/ui/hud/`。
放在 `common/` 下即可被桌面、平板、手机三档共用，运行时按控件矩形拉伸。

| 文件 | 用途 | 素材尺寸 | 绘制矩形 |
| --- | --- | --- | --- |
| `river_band.png` | 河流背景（河道底板） | 1408×96 | `GameRiver` 整条：桌面 1280×44、手机 960×30 |
| `turn_plate.png` | 当下回合装饰 | 512×256 | 文字宽 + 左右内边距，高 36 / 22 |
| `gold_plate.png` | 金币胶囊底板 | 512×256 | 96×24 / 80×20 |
| `countdown_plate.png` | 倒计时周围装饰 | 512×256 | 120×44 / 96×30 |
| `frame.png` | 边框材质 | 256×256 | 升级/刷新/冻结按钮：56×56 / 48×48 |
| `coin_icon.png` | 金币图标 | 256×256 | 金币胶囊内图标边长 |
| `icon_upgrade.png` | 升级图标 | 256×256 | 图标区（按钮边长的 25%–75%） |
| `icon_reroll.png` | 刷新图标 | 256×256 | 同上 |
| `icon_freeze.png` | 冻结图标 | 256×256 | 同上 |
| `aim_arrow.png` | 技能指向箭头 | 256×128 | 弧线末端，按切线旋转 |
| `aim_target_frame.png` | 指向目标框 | 384×384，中心透明 | 候选/命中卡片矩形 |
| `digits.png` + `digits.fnt` | 数字字形 | 512×528，4×3 格（`0-9`、`.`、`k`） | 由 BMFont 渲染到回合、金币与倒计时标签 |

- 底板类素材（`river_band`）直接拉伸到控件矩形；`turn_plate`、`gold_plate` 与
  `countdown_plate` 走三段绘制：左右各 24% 宽度按高度等比缩放，中段横向拉伸，
  避免宽高比变化压扁两端装饰。
- 边框材质只叠加在三个商店操作按钮上；金币、倒计时与回合底板已自带边，不再叠边框，避免双框。
- `frame.png` 与指针目标框中心必须透明，四周为完整闭合边框。

## 3. 解析与组件

- `Appearance` 增加 `hud_asset(file_name)`：按当前包查找 `common/ui/hud/`，
  缺图回退默认包同一文件，仍缺返回空串。缓存键使用解析后的路径。
  另加 `pack_hud_asset(pack_id, file_name)`，供账号页预览非当前包。
- 新增 `client/pages/game/game_pack_art.gd`（`GamePackArt`）：
  - `texture(asset)`：加载并缓存 HUD 贴图；
  - `plate_style(asset)`：返回包内贴图构成的 `StyleBoxTexture`（无九宫格、无内容边距）；
  - `draw_plate(canvas, texture, rect)`：三段绘制底板；
  - `digits_font()` / `font_at(path)`：加载 BMFont，开启位图字体缩放并挂项目字体回退；
  - `plate_text_color()` / `plate_text_color_for(pack_id)`：按底板深浅取墨字或浅字；
  - `has(asset)`、`aim_line_color()`、`aim_select_color()`；
  - 包内指向线色：默认包取 `color-accent` / `color-highlight`，水墨取朱砂/墨色，
    宫阙取金/朱砂，古希腊取青铜金/青灰。
- 新增 `client/pages/game/pack_plate.gd`（`PackPlate`）：`Control` 子类，`_draw` 调
  `GamePackArt.draw_plate`，鼠标穿透；替代底板类贴图的整块拉伸。
- `GameRiver`：河道面板优先使用 `river_band.png` 的 `StyleBoxTexture`；
  回合文字后新增仅承担视觉的贴图层，按文字宽度与河道高度定位，不改变标签矩形。
- `RiverGoldPill`：面板优先使用 `gold_plate.png`，此时不叠 `FrameMaterial`；
  金币图标优先取 `coin_icon.png`，再回退公共 `coin.png`，最后回退矢量钱币。
- `GameStatus`：状态标签优先使用 `countdown_plate.png`，此时不叠 `FrameMaterial`；
  `UIControls.pill_label` 增加可选 `framed` 参数，供调用方跳过框体材质。
- `GameIconButton`：新增 `pack_icon` 与 `pack_frame`；`pack_icon` 有图时在图标区铺图、
  缺图回退矢量图标；`pack_frame` 打开且有 `frame.png` 时用贴图层替代 `FrameMaterial`。
  `GameShopView` 为升级、刷新、冻结三个按钮设置包图标与边框。
- `GameAimLayer`：有 `aim_arrow.png` 时按弧线切线绘制箭头；
  有 `aim_target_frame.png` 时用它绘制候选标记与命中描边；线色与选中色取 `GamePackArt`。
- 数字接法：`GameRiver` 的回合标签、`RiverGoldPill` 与 `GameStatus` 的标签覆盖为
  该包 `digits_font()`；中文与 `/` 由项目字体回退，文字色取 `plate_text_color()`。
- 账号页：`AccountAppearanceSection` 改为 2 列完整 16:9 缩略图，点击发 `preview_requested`；
  新增 `AccountPackPreview` 弹窗，展示该包大图（缓慢往返缩放）、HUD 材质条与数字样本，
  确认后由页面调用 `Appearance.select`。

## 4. 出图与裁剪

- 每个包 5 次出图：图标拼图（2×2）、装饰拼图（2×2）、指向拼图（1×2）、河流长条、数字栅格。
- 拼图在透明背景上生成，按象限裁切；数字固定 4 列 × 3 行、不按 alpha 收紧，保证格位对齐。
- 绿幕抠像按主导度 `g - max(r, b)` 计算 alpha，容差 10–48，不要求像素值是纯绿。
- 河流长条用 16:9 生成后裁出中央横向装饰带，缩放到 1408×96。
- 成品 PNG 即真源；拼图源图与临时裁剪产物不入库。
- 提示词、模型参数与实测偏差记录写入 `docs/current/technical/client/image-generation/packs/default/hud/tasks.md`。

## 5. 验证

- `python3 scripts/validate_textures.py`：新增源码、资源路径与槽位均已登记。
- `make data-check-if-changed`：纹理登记与文档校验通过。
- `make client-check`：客户端静态检查通过。
- `make client-smoke SMOKE=appearance`：四个包逐一断言 HUD 文件解析与回退。
- `make client-smoke SMOKE=side`：对局侧栏与商店结构未变。
- `make client-smoke SMOKE=account`：账号页外观区块 2 列与预览弹窗结构。
- `make ui-preview-check PAGE=game FIXTURE=game EXPECT=RecruitGoldTile=1` 或人工预览对局页。
- `make ui-preview-check PAGE=account EXPECT=PackThumb=4` 或人工预览账号页。
