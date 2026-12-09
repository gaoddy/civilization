# 对局（default）

> 状态：已生成
> 范围：经典包对局页的外层氛围图、分区材质、座位栏框合成、商店与棋盘区域提示（可选）、桌面手牌卷轴与验收。通用口径见[页面索引](../README.md)，运行时取图见[纹理登记册](../../../../../textures.md) §1.1、§1.2 与 §1.4；河道见 [hud/tasks.md](../../hud/tasks.md)。

## 参数

| 项 | 外层氛围图 | 分区材质 | 桌面手牌卷轴 |
| --- | --- | --- | --- |
| 平台 | desktop / pad / phone | desktop / pad / phone | desktop |
| 成品尺寸 | 512×512 | 桌面/平板 1280×720；手机 960×540 | 1164×176 |
| 出图画布 | `1:1`、`quality=2K` | 每包 1 张 `16:9`、`quality=2K`（2816×1584）；三端由同一张缩放 | 现有成品从分区材质裁出；三段重出时按整数倍画布分别出图 |
| 内容位置 | 整面均匀星图，无主体、无边框、无方向结构 | 整张为一整块连续纸面，四边等宽材质外缘（约 2.5% 画幅），无夜空、无深色带；棋盘、英雄行与手牌区保持干净 | 足迹 `(108,544)–(1272,720)`；左轴 `[0,64)`、纸面 `[64,1100)`、右轴 `[1100,1164)` |
| 绿幕/拼图 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪，不拼版 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪；座位栏框单独合成 | 三段分别纯绿 `#00ff00` 底出图，抠绿后严格按 64×176 / 1036×176 / 64×176 裁剪拼接 |
| 成品路径 | `client/assets/{desktop,pad,phone}/ui/bg/bg_game.png` | `client/assets/{desktop,pad,phone}/ui/bg/bg_game_surface.png` | `client/assets/common/ui/bg/bg_hand_scroll.png` |
| 后处理 | `sips -z <高> <宽>` 不裁切；`make asset-compress`、`make client-import` | `sips -z <高> <宽>` 不裁切；合成座位栏框；`make asset-compress`、`make client-import` | 裁切后把材质原足迹补成干净纸面；`make asset-compress`、`make client-import` |
| 状态 | 已生成（2026-11-27） | 现有图为旧版（2026-12-09，带顶部夜空、无外缘）；prompt 已改为四边等宽外缘，待重出 | 派生生成（现有）；三段出图为可选重出路径 |

## 1. 外层氛围图

```text
Seamless ambient texture, square, outermost background layer of a dark strategy game. Deep indigo navy vellum (#070d18 to #0e1c30) with very faint watercolor staining and fine aged-paper grain. Only tiny scattered dim star specks and extremely subtle constellation hairlines at very low contrast, evenly distributed across the ENTIRE surface. Theme hint, very faint: the Sirius star with a small hunting dog constellation. Absolutely no compass rose, no border, no frame, no emblem, no large object, no horizon, no directional structure, no corner decorations, no bright spots, no focal point, no vignette. Uniform brightness and detail everywhere so any crop from any position looks the same. No text, no letters, no symbols.
```

## 2. 分区材质

对局分区材质整张一整块连续纸面，四边等宽外缘，无夜空；分区线由控件绘制，河道由 [hud/tasks.md](../../hud/tasks.md) 单独生成。三端由同一张 16:9 缩放，重出后与 `output/wireframes/game.json` 的实测矩形对照，偏差超过约 2% 时重出或调整比例。

### 2.1 桌面（1280×720）

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. The image is one wide rectangular game board seen straight on, filling the frame to every edge. The board has a raised outer rim on all four sides: a dark indigo-black leather band about 2.5 percent of the image width, identical in width and tone on the top, bottom, left and right edges, mirrored horizontally and vertically, its own outer contour on the image edge. The rim is one step darker and slightly desaturated compared with the field. The boundary between the rim and the field is a clean hard edge: the rim colour stops abruptly at the parchment and the two surfaces do not blend — no gradient, no soft transition, no colour bleed, no glow, no shadow spreading from the rim into the parchment; the edge is never a drawn line and never a highlight. Inside the rim a broad sheet of warm parchment fills the rest of the image: one continuous painted page, no inset rectangle, no inner frame, no fold line, no second boundary. Palette: indigo #0a1018, medium warm parchment #cdb488 to #b89a6d, olive-sand, muted gold. The parchment is smooth and even, fresh rather than aged, medium tone, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin hairlines; no compass, no hills, no trees, no rocks, no relief, no objects. Rolled parchment ends only at the two bottom corners, each no wider than 8 percent of the width, lying entirely inside the frame with a strip of flat paper between each rolled end and the bottom rim; the bottom rim stays continuous and is never covered by the rolls. Decoration only just inside the rim, away from it: tiny constellations, faint ink specks. NO sky, no night sky, no star field, no horizontal band, no band other than the outer rim, no river, no water strip, no wall, no steps, no inner rectangle, no second frame, no corner ornament, no single-side shadow, no drop shadow, no bevel highlight, no glow, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

### 2.2 平板（1280×720）

与桌面同一张缩放，不再单独出图，也不再追加平板变体。

### 2.3 手机（960×540）

与桌面同一张，缩放到 960×540。

### 2.4 座位栏框合成

- 图层：`docs/current/technical/client/seat-frames/default.png`，88×700 RGBA，不进客户端包。
- 桌面/平板贴 `(16,12)`；手机先把图层纵向缩放到 88×530，再贴 `(6,6)`。
- 框两侧柱各 12px、中间内板 64px，占满 `PlayersPanel` 矩形；`PlayersPanel` 本身为透明面板，只保留 12px 内边距。
- 重出底图时先贴框再压缩，不重新生成框。
- 桌面卷轴足迹 `(108,544)–(1272,720)` 含底边外缘一段：卷轴从底图裁出后外缘随卷轴移动，展开动画（0.55s）期间可见；底图补面时底边外缘不补，保证卷轴移开处仍有外缘。

### 2.5 筛选

- 棋盘、英雄行与手牌三处内部无罗盘、丘陵、树木、卷轴与污渍；装饰只留在外缘内侧与底部两角，不压外缘。
- 整张一整块连续，除四边外缘外无深色带、无天空。
- 外缘四边视觉等宽（1280 下 30–36px），无单边暗边、无斜面高光；外缘与纸面硬边相接，无渐变、无渗色、无阴影；外缘是材质收口，不是描边线。
- 与 `make ui-wireframe PAGE=game` 的分区矩形对照，只看分区内的材质过渡，不画分区线。
- 古希腊包与宫阙包的已知残边见[资源包](../../../README.md) §3。

### 2.6 商店与棋盘区域提示（可选，未接入）

商店（`GameShopView`）与棋盘（`GameRecruitView`）各出 1 张宽幅透明覆盖层，压在 7 张随从卡的卡行上：卡区宽度等于 7 张牌（桌面 `7×112 + 6×8 = 832`），左右各 48px 角饰带，成品 928×158；高度为卡高 146 再加上下各 6px 露边（158）；上下两条 6px 带落在现有舞台间隙内，不改变商店/棋盘块高。中央 146px 高、832 宽的卡牌区完全不画，抠绿后透出底图；角饰带在卡区之外，不被卡牌遮挡。

| 项 | 商店区域 | 棋盘区域 |
| --- | --- | --- |
| 成品尺寸 | 928×158（7 张牌卡区 832 + 左右各 48px 角饰带） | 928×158（同左） |
| 取图路径（预留） | `client/assets/common/ui/hud/shop_region.png` | `client/assets/common/ui/hud/board_region.png` |
| 运行时 | 未接入；接入时按 928 宽居中、卡区 832 居中、上下各伸出 6px，覆盖层整体透明度建议 0.25–0.35 | 同左 |
| 出图 | 纯绿 `#00ff00` 底，抠绿后按 832×158 固定画布裁剪，**不按 alpha 收紧**；再左右各复制 48px 角饰带，成品 928×158 | 同左 |

- 只有顶部 6px 与底部 6px 两条带内保留颜料；y=6 到 y=152 的整幅卡牌区，以及图案之间的空隙，全部纯绿抠成透明。
- 左右各 48px 角饰带复制自出图层的两端，位于卡区之外；卡牌覆盖 x=48–880，角饰带不被卡牌遮挡。
- 任何装饰不得高于 6px：四角各一枚横向小饰，外缘线只走上下两条带；不画左右竖边、内框、色带或蒙层。
- 提示要像水印：低对比、低亮度，不与羊皮纸、卡牌、白字抢视线；上下外缘线在中点断开，不连成整框。
- 不画文字、数字、图标、主体、渐变、投影、发光；除上下两条带内的图案外没有其他元素。

商店 prompt：

```text
A wide, extremely subtle decorative overlay strip for the shop region of a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 3328:632 aspect ratio, flat orthographic front view, no perspective. Only the top 24 pixels and the bottom 24 pixels of the 632-pixel-tall canvas carry pigment; every pixel between y=24 and y=608, across the full 3328-pixel width, and all space between the ornament strokes, is flat pure green with no pigment, no gradient, no texture, so every non-decorative pixel keys to fully transparent. All ornament is no taller than 24 pixels and stays inside the top and bottom bands; there is no vertical side border, no side ornament, no inner frame, no tint band, no filled panel, no mask, no gradient and no texture outside the thin ornament strokes. Four corners: a tiny flattened muted-brass coin with a square hole and two very short brass rule ends, flattened to fit within the 24-pixel band, at the left and right ends of the top and bottom bands, mirrored left to right and top to bottom, barely visible, watermark-like. Along the top and bottom bands only: a faint brass double hairline that breaks into sparse dashes, no taller than 24 pixels, broken at the exact middle, stopping 30 percent from each corner, never forming a closed frame. Palette: muted brass #f0c66b and #b98a2f, deep indigo shadow, low-luminance. No fill, no vignette, no glow, no drop shadow, no bevel, no bright focal point, no text, no letters, no numbers, no UI, no icons, no watermark, no extra objects. Quiet enough to sit over warm parchment without competing with cards or white text. The generated canvas is exactly 3328 pixels wide and 632 pixels tall; keep the composition exactly 3328:632. The final asset will be cropped strictly to 832 pixels wide by 158 pixels tall afterward, without changing the composition. Crisp clean cut-out edges against the green background.
```

棋盘 prompt：

```text
A wide, extremely subtle decorative overlay strip for the player board region of a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 3328:632 aspect ratio, flat orthographic front view, no perspective. Only the top 24 pixels and the bottom 24 pixels of the 632-pixel-tall canvas carry pigment; every pixel between y=24 and y=608, across the full 3328-pixel width, and all space between the ornament strokes, is flat pure green with no pigment, no gradient, no texture, so every non-decorative pixel keys to fully transparent. All ornament is no taller than 24 pixels and stays inside the top and bottom bands; there is no vertical side border, no side ornament, no inner frame, no tint band, no filled panel, no mask, no gradient and no texture outside the thin ornament strokes. Four corners: a tiny flattened four-point compass star inside a very short muted-brass corner bracket, flattened to fit within the 24-pixel band, at the left and right ends of the top and bottom bands, mirrored left to right and top to bottom, barely visible, watermark-like. Along the top and bottom bands only: a faint brass double hairline that breaks into sparse dashes, no taller than 24 pixels, broken at the exact middle, stopping 30 percent from each corner, never forming a closed frame. Palette: muted brass #f0c66b and #b98a2f, deep indigo shadow, low-luminance. No fill, no vignette, no glow, no drop shadow, no bevel, no bright focal point, no text, no letters, no numbers, no UI, no icons, no watermark, no extra objects. Quiet enough to sit over warm parchment without competing with cards or white text. The generated canvas is exactly 3328 pixels wide and 632 pixels tall; keep the composition exactly 3328:632. The final asset will be cropped strictly to 832 pixels wide by 158 pixels tall afterward, without changing the composition. Crisp clean cut-out edges against the green background.
```

出图记录（2026-12-10，`doubao-seedream-5.5`，画布 `3328×632`，成品 `832×158`；quote `00d2bdbb-7d71-47c9-bfab-dfa92ab8d467`，client_request_id `cli-33f558d1-98ee-40e6-8fb0-8dbbf0b52582`）：

| 区域 | task |
| --- | --- |
| 商店 | `task-unified-1796855844-jtbdyc1j` |
| 棋盘 | `task-unified-1796855844-26qufveb` |

出图层仍为 832×158（卡区）；出图后左右各复制 48px 角饰带，成品 928×158，卡区 832 居中。本轮记录中的 task 对应 832 层。

## 3. 桌面手牌卷轴

卷轴不单独出图，从分区材质裁出；展开动画由 `GameHandScroll` 负责，运行时见[纹理登记册](../../../../../textures.md) §1.4。

### 3.1 裁切与补面

1. 取该包桌面 `bg_game_surface.png`。
2. 按足迹 `x 108–1272、y 544–720` 裁出 1164×176，保存为 `bg_hand_scroll.png`。
3. 材质在原足迹处补成干净纸面：补丁取足迹上方同尺寸纸面带，垂直镜像后贴回；补丁需覆盖整块足迹，避免接缝。底边外缘（约 32px）不补，保留分区材质自身的外缘，卷轴展开时外缘不随卷轴移动。
4. 成品存 `common/ui/bg/`，三档共用；手机与平板按基准画布等比缩放足迹，手牌都落在卷轴纸面上。

### 3.2 展开

- 开局 0.55 秒 cubic ease-out：纸面固定，左轴向左、右轴向右外移，结束回到与整张原图一致。
- 三段切分固定为左轴 `[0,64)`、纸面 `[64,W-64)`、右轴 `[W-64,W)`；换包只换贴图，不改切分与时长。

### 3.3 三段出图（可选）

运行时把卷轴切成左轴 `[0,64)`、纸面 `[64,1100)`、右轴 `[1100,1164)`。需要独立设计轴头时，按三段分别出图再横向拼成 1164×176；左右轴可以使用不同提示词。

| 段 | 成品尺寸 | 内容位置 | 提示词 |
| --- | --- | --- | --- |
| 左轴 | 64×176 | `[0,64)` | 下方左轴模板 |
| 纸面 | 1036×176 | `[64,1100)` | 下方纸面模板 |
| 右轴 | 64×176 | `[1100,1164)` | 与左轴同结构，可换 a small engraved brass star；对称时复用左轴结果水平镜像 |

左轴模板：

```text
A single vertical scroll end cap for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 64:176 aspect ratio, flat orthographic front view, no perspective. The cap is a dark aged wood rod with a muted brass ferrule, one crisp upper-left highlight and a dark lower-right edge, centered, filling the full height, quiet and low-luminance. No text, no letters, no numbers, no watermark, no shadow, no glow, no extra objects. Crisp clean cut-out edges against the green background.
```

纸面模板：

```text
A narrow vertical strip of warm parchment #cdb488 to #b89a6d, exact 1036:176 aspect ratio, flat orthographic, seamless and evenly lit, very faint fibre texture, quiet empty surface, low contrast, no border, no stains, no objects, no text, no letters, no numbers, no watermark, no shadow, no glow. Edges must butt cleanly against the axle strips with no highlight or seam.
```

右轴可直接复用左轴模板，把 `muted brass ferrule` 换成 a small engraved brass star，即可与左轴不同；不需要差异时水平镜像左轴。

拼接要求：三段等高、接缝无高光与阴影，合成后仍是 1164×176；左侧 `[0,64)` 与右侧 `[1100,1164)` 的宽度必须精确，运行时切分不变。重出后覆盖 `bg_hand_scroll.png`，执行 `make asset-compress` 与 `make client-import`。

## 4. 验收

- 氛围图三端各出一张 512×512，不通过缩放其他档位替代；画面无主体、无边框、无强对比，黄铜金与青色细线不压卡牌与白字。
- 分区材质与 `make ui-wireframe PAGE=game` 的线框叠加，分区边界偏差不超过约 2%；三端同源，不分别出图。
- 外缘四边视觉等宽、与纸面硬边相接；分区内无主体装饰，河道与分区线不由底图承担。
- 卷轴展开结束后的三段拼接与整张贴图逐像素一致；动画期间露出的是干净纸面，不是原卷轴的残影。
- 材质补丁与原纸面的色差肉眼不可见。
