# 对局（china_ink）

> 状态：已生成
> 范围：水墨包对局页的外层氛围图、分区材质、座位栏框合成、商店与棋盘区域提示（可选）、桌面手牌卷轴与验收。通用口径见[页面索引](../README.md)，运行时取图见[纹理登记册](../../../../../textures.md) §1.1、§1.2 与 §1.4；河道见 [hud/tasks.md](../../hud/tasks.md)。

## 参数

| 项 | 外层氛围图 | 分区材质 | 桌面手牌卷轴 |
| --- | --- | --- | --- |
| 平台 | desktop / pad / phone | desktop / pad / phone | desktop |
| 成品尺寸 | 512×512 | 桌面/平板 1280×720；手机 960×540 | 1164×176 |
| 出图画布 | `1:1`、`quality=2K` | 每包 1 张 `16:9`、`quality=2K`（2816×1584）；三端由同一张缩放 | 现有成品从本包分区材质裁出；三段重出时按整数倍画布分别出图 |
| 内容位置 | 整面均匀星图，无主体、无边框、无方向结构 | 整张为一整块连续宣纸，四边等宽材质外缘（约 2.5% 画幅），无夜空、无深色带；棋盘、英雄行与手牌区干净 | 足迹 `(108,544)–(1272,720)`；左轴 `[0,64)`、纸面 `[64,1100)`、右轴 `[1100,1164)` |
| 绿幕/拼图 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪，不拼版 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪；座位栏框单独合成 | 三段分别纯绿 `#00ff00` 底出图，抠绿后严格按 64×176 / 1036×176 / 64×176 裁剪拼接 |
| 成品路径 | `client/assets/packs/china_ink/{desktop,pad,phone}/ui/bg/bg_game.png` | `client/assets/packs/china_ink/{desktop,pad,phone}/ui/bg/bg_game_surface.png` | `client/assets/packs/china_ink/desktop/ui/bg/bg_hand_scroll.png` |
| 后处理 | `sips -z <高> <宽>` 不裁切；`make asset-compress`、`make client-import` | `sips -z` 不裁切；合成座位栏框；`make asset-compress`、`make client-import` | 材质原足迹补干净宣纸；`make asset-compress`、`make client-import` |
| 状态 | 已生成 | 现有图为旧版（2026-12-09，带顶部夜空、无外缘）；prompt 已改为四边等宽外缘，待重出 | 派生生成（现有）；三段出图为可选重出路径 |

## 1. 外层氛围图

```text
Seamless ambient texture, square, outermost background layer of a dark strategy game, Chinese ink-wash dialect. Deep ink-blue black vellum (#0b1116 to #12191d) with very faint ink wash blooms and fine xuan-paper grain. Only tiny scattered dim gold star specks and extremely subtle lunar-mansion hairlines at very low contrast, evenly distributed across the ENTIRE surface. Theme hint, very faint: the Sirius star with a small hunting dog constellation. Absolutely no compass rose, no border, no frame, no emblem, no large object, no horizon, no directional structure, no corner decorations, no bright spots, no focal point, no vignette. Uniform brightness and detail everywhere so any crop from any position looks the same. No text, no letters, no symbols.
```

## 2. 分区材质

对局分区材质整张一整块连续宣纸，四边等宽外缘，无夜空；分区线由控件绘制，河道由 [hud/tasks.md](../../hud/tasks.md) 单独生成。三端由同一张 16:9 缩放，重出后与 `output/wireframes/game.json` 的实测矩形对照，偏差超过约 2% 时重出或调整比例。

### 2.1 桌面（1280×720）

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective, Chinese ink-wash dialect. The image is one wide rectangular game board seen straight on, filling the frame to every edge. The board has a raised outer rim on all four sides: a dark ink-blue silk mounting band about 2.5 percent of the image width, identical in width and tone on the top, bottom, left and right edges, mirrored horizontally and vertically, its own outer contour on the image edge. The rim is one step darker and slightly desaturated compared with the field. The boundary between the rim and the field is a clean hard edge: the rim colour stops abruptly at the xuan paper and the two surfaces do not blend — no gradient, no soft transition, no colour bleed, no glow, no shadow spreading from the rim into the paper; the edge is never a drawn line and never a highlight. Inside the rim a broad sheet of cold pale grey xuan paper (#d6d0c2) fills the rest of the image: one continuous painted page with soft black ink wash and visible paper fibres, no inset rectangle, no inner frame, no fold line, no second boundary. Palette: ink-blue black #12191d, cold grey xuan paper #d6d0c2, soft black ink, muted gold, tiny cinnabar red. The paper is smooth and even, fresh rather than aged, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin brush hairlines; no compass, no hills, no trees, no rocks, no relief, no objects. Rolled paper ends only at the two bottom corners, each no wider than 8 percent of the width, lying entirely inside the frame with a strip of flat paper between each rolled end and the bottom rim, curled around dark aged wood rods; the bottom rim stays continuous and is never covered by the rolls. Decoration only just inside the rim, away from it: faint distant ink-wash mountains, tiny gold stars, ink specks and one small cinnabar seal. NO sky, no night sky, no star field, no horizontal band, no band other than the outer rim, no river, no water strip, no wall, no crenellation, no watchtower, no steps, no inner rectangle, no second frame, no corner ornament, no single-side shadow, no drop shadow, no bevel highlight, no glow, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

### 2.2 平板（1280×720）

与桌面同一张缩放，不再单独出图，也不再追加平板变体。

### 2.3 手机（960×540）

与桌面同一张，缩放到 960×540。

### 2.4 座位栏框合成

- 图层：`docs/current/technical/client/seat-frames/china_ink.png`，88×700 RGBA。
- 桌面/平板贴 `(16,12)`；手机纵向缩放到 88×530 贴 `(6,6)`。
- 框两侧柱各 12px、中间内板 64px；`PlayersPanel` 为透明面板。
- 重出底图时先贴框再压缩，不重新生成框。
- 桌面卷轴足迹 `(108,544)–(1272,720)` 含底边外缘一段：卷轴从底图裁出后外缘随卷轴移动，展开动画（0.55s）期间可见；底图补面时底边外缘不补，保证卷轴移开处仍有外缘。

### 2.5 筛选

- 棋盘、英雄行与手牌区无远山、印章、树木、卷轴主体与污渍；装饰只留在外缘内侧，不压外缘。
- 整张整块连续，除四边外缘外无天空、无深色装饰带，禁止横贯装饰带。
- 外缘四边视觉等宽（1280 下 30–36px），无单边暗边、无斜面高光；外缘与纸面硬边相接，无渐变、无渗色、无阴影；外缘是材质收口，不是描边线。
- 与 `make ui-wireframe PAGE=game` 的分区矩形对照，只看材质过渡。

### 2.6 商店与棋盘区域提示（可选，未接入）

商店（`GameShopView`）与棋盘（`GameRecruitView`）各出 1 张宽幅透明覆盖层，压在页面分区材质之上：只在四角与外缘放极低对比的材质提示，中央完全不画，抠绿后透出底图；不改变分区材质本身，也不新增面板底色。

| 项 | 商店区域 | 棋盘区域 |
| --- | --- | --- |
| 成品尺寸 | 1536×192（8:1） | 1536×192（8:1） |
| 取图路径（预留） | `client/assets/packs/china_ink/common/ui/hud/shop_region.png` | `client/assets/packs/china_ink/common/ui/hud/board_region.png` |
| 运行时 | 未接入；接入时按区域矩形拉伸，覆盖层整体透明度建议 0.25–0.35 | 同左 |
| 出图 | 纯绿 `#00ff00` 底，抠绿后按 1536×192 固定画布裁剪，**不按 alpha 收紧** | 同左 |

- 非装饰像素全部透明：只有四角图案与上下短边线本身保留颜料；中央 86%×76%、外缘 7%（宽）/12%（高）带内的其余像素以及图案之间的空隙都必须是纯绿，抠绿后完全透明。
- 不得把外缘带铺成色带、蒙层或半透明底，不画内框、渐隐或图案之外的任何像素。
- 提示要像水印：低对比、低亮度，不与宣纸、卡牌、白字抢视线；外缘线在中点断开，不连成整框。
- 不画文字、数字、图标、主体、渐变、投影、发光；除四角与短边线外没有其他元素。

商店 prompt：

```text
A wide, extremely subtle decorative overlay strip for the shop region of a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 8:1 aspect ratio, flat orthographic front view, no perspective, Chinese ink-wash dialect. Only the four small corner motifs and the two short edge hairlines carry pigment; every pixel that is not part of those ornaments is flat pure green, including the entire central 86 percent wide by 76 percent tall, the rest of the outer 7 percent width band and 12 percent height band, and all space between the motifs, so every non-decorative pixel keys to fully transparent. There is no tint band, no filled panel, no inner frame, no mask, no gradient and no texture behind or between the ornaments. Four corners: a tiny cinnabar seal square with one very short dry-brush ink stroke, mirrored left to right and top to bottom, barely visible, watermark-like. Along the top and bottom edges only: a faint ink hairline with dry-brush breaks that thins into sparse dashes and stops 30 percent from each corner, never meeting in the middle. Palette: ink-blue black #12191d, cold grey xuan paper tone #d6d0c2, soft black ink, tiny cinnabar red, muted gold. No fill, no vignette, no glow, no drop shadow, no bevel, no bright focal point, no text, no letters, no numbers, no UI, no icons, no watermark, no extra objects. Quiet enough to sit over xuan paper without competing with cards or white text. The final asset is exactly 1536 pixels wide and 192 pixels tall; crop strictly to this exact pixel size without scaling or distortion. Crisp clean cut-out edges against the green background.
```

棋盘 prompt：

```text
A wide, extremely subtle decorative overlay strip for the player board region of a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 8:1 aspect ratio, flat orthographic front view, no perspective, Chinese ink-wash dialect. Only the four small corner motifs and the two short edge hairlines carry pigment; every pixel that is not part of those ornaments is flat pure green, including the entire central 86 percent wide by 76 percent tall, the rest of the outer 7 percent width band and 12 percent height band, and all space between the motifs, so every non-decorative pixel keys to fully transparent. There is no tint band, no filled panel, no inner frame, no mask, no gradient and no texture behind or between the ornaments. Four corners: a tiny ink-drawn four-point star with one very short cinnabar seal stroke, mirrored left to right and top to bottom, barely visible, watermark-like. Along the top and bottom edges only: a faint ink-wash hairline broken at the exact middle, stopping 30 percent from each corner, never forming a closed frame. Palette: ink-blue black #12191d, cold grey xuan paper tone #d6d0c2, soft black ink, tiny cinnabar red, muted gold. No fill, no vignette, no glow, no drop shadow, no bevel, no bright focal point, no text, no letters, no numbers, no UI, no icons, no watermark, no extra objects. Quiet enough to sit over xuan paper without competing with cards or white text. The final asset is exactly 1536 pixels wide and 192 pixels tall; crop strictly to this exact pixel size without scaling or distortion. Crisp clean cut-out edges against the green background.
```

## 3. 桌面手牌卷轴

卷轴不单独出图，从分区材质裁出；展开动画由 `GameHandScroll` 负责，运行时见[纹理登记册](../../../../../textures.md) §1.4。

### 3.1 裁切与补面

1. 取 `bg_game_surface.png`，按足迹裁出 1164×176。
2. 原足迹补冷灰宣纸 `#d6d0c2`，补丁取足迹上方同尺寸纸面带垂直镜像，覆盖整块足迹；底边外缘（约 32px）不补，保留分区材质自身的外缘。
3. 卷轴轴为深木色，与分区材质两角的卷轴头一致。

### 3.2 三段出图（可选）

运行时把卷轴切成左轴 `[0,64)`、纸面 `[64,1100)`、右轴 `[1100,1164)`。需要独立设计轴头时，按三段分别出图再横向拼成 1164×176；左右轴可以使用不同提示词。

| 段 | 成品尺寸 | 内容位置 | 提示词 |
| --- | --- | --- | --- |
| 左轴 | 64×176 | `[0,64)` | 下方左轴模板 |
| 纸面 | 1036×176 | `[64,1100)` | 下方纸面模板 |
| 右轴 | 64×176 | `[1100,1164)` | 与左轴同结构，可换 a small cinnabar seal；对称时复用左轴结果水平镜像 |

左轴模板：

```text
A single vertical scroll end cap for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 64:176 aspect ratio, flat orthographic front view, no perspective. The cap is a dark aged wood rod with a muted gold ferrule, one crisp upper-left highlight and a dark lower-right edge, centered, filling the full height, quiet and low-luminance. No text, no letters, no numbers, no watermark, no shadow, no glow, no extra objects. Crisp clean cut-out edges against the green background.
```

纸面模板：

```text
A narrow vertical strip of cold pale grey xuan paper #d6d0c2, exact 1036:176 aspect ratio, flat orthographic, seamless and evenly lit, very faint fibre texture, quiet empty surface, low contrast, no border, no stains, no objects, no text, no letters, no numbers, no watermark, no shadow, no glow. Edges must butt cleanly against the axle strips with no highlight or seam.
```

右轴可直接复用左轴模板，把 `muted gold ferrule` 换成 a small cinnabar seal，即可与左轴不同；不需要差异时水平镜像左轴。

拼接要求：三段等高、接缝无高光与阴影，合成后仍是 1164×176；左侧 `[0,64)` 与右侧 `[1100,1164)` 的宽度必须精确，运行时切分不变。重出后覆盖 `bg_hand_scroll.png`，执行 `make asset-compress` 与 `make client-import`。

## 4. 验收

- 氛围图三端各出一张 512×512，不通过缩放其他档位替代；画面无主体、无边框、无强对比，墨色、朱砂与金色细线不压卡牌与白字。
- 分区材质与 `make ui-wireframe PAGE=game` 的线框叠加，分区边界偏差不超过约 2%；三端同源，不分别出图。
- 外缘四边视觉等宽、与纸面硬边相接；分区内无主体装饰，河道与分区线不由底图承担。
- 卷轴展开结束后的三段拼接与整张贴图逐像素一致。
- 补面与原宣纸无色差、无接缝，动画期间不露出原卷轴残影。
