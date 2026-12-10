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
| 绿幕/拼图 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪，不拼版 | 整幅出图，不抠绿；座位栏框单独合成 | 轴与纸面分别纯绿 `#00ff00` 底出图，抠绿后按目标尺寸裁剪并拼接 |
| 成品路径 | `client/assets/packs/china_ink/{desktop,pad,phone}/ui/bg/bg_game.png` | `client/assets/packs/china_ink/{desktop,pad,phone}/ui/bg/bg_game_surface.png` | `client/assets/packs/china_ink/common/ui/bg/bg_hand_scroll.png` |
| 后处理 | `sips -z <高> <宽>` 不裁切；`make asset-compress`、`make client-import` | `sips -z` 不裁切；合成座位栏框；`make asset-compress`、`make client-import` | 三段裁切后横向拼接；`make asset-compress`、`make client-import` |
| 状态 | 已生成 | 已生成（2026-12-10 重出为四边等宽外缘、无夜空） | 已生成（2026-12-10 三段独立出图） |

## 1. 外层氛围图

```text
Seamless ambient texture, square, outermost background layer of a dark strategy game, Chinese ink-wash dialect. Deep ink-blue black vellum (#0b1116 to #12191d) with very faint ink wash blooms and fine xuan-paper grain. Only tiny scattered dim gold star specks and extremely subtle lunar-mansion hairlines at very low contrast, evenly distributed across the ENTIRE surface. Theme hint, very faint: the Sirius star with a small hunting dog constellation. Absolutely no compass rose, no border, no frame, no emblem, no large object, no horizon, no directional structure, no corner decorations, no bright spots, no focal point, no vignette. Uniform brightness and detail everywhere so any crop from any position looks the same. No text, no letters, no symbols.
```

## 2. 分区材质

对局分区材质整张一整块连续宣纸，四边等宽外缘，无夜空；分区线由控件绘制，河道由 [hud/tasks.md](../../hud/tasks.md) 单独生成。三端由同一张 16:9 缩放，重出后与 `output/wireframes/game.json` 的实测矩形对照，偏差超过约 2% 时重出或调整比例。

### 2.1 桌面（1280×720）

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective, Chinese ink-wash dialect. The image is one wide rectangular game board seen straight on, filling the frame to every edge. The board has a raised outer rim on all four sides: a dark ink-blue silk mounting band about 2.6 percent of the image width, about 73 pixels wide on a 2816-pixel-wide canvas, identical in width and tone on the top, bottom, left and right edges, mirrored horizontally and vertically, its own outer contour on the image edge. The rim is one step darker and slightly desaturated compared with the field. The boundary between the rim and the field is a clean hard edge: the rim colour stops abruptly at the xuan paper and the two surfaces do not blend — no gradient, no soft transition, no colour bleed, no glow, no shadow spreading from the rim into the paper; the edge is never a drawn line and never a highlight. Inside the rim a broad sheet of cold pale grey xuan paper (#d6d0c2) fills the rest of the image: one continuous painted page with soft black ink wash and visible paper fibres, no inset rectangle, no inner frame, no fold line, no second boundary. Palette: ink-blue black #12191d, cold grey xuan paper #d6d0c2, soft black ink, muted gold, tiny cinnabar red. The paper is smooth and even, fresh rather than aged, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin brush hairlines; no compass, no hills, no trees, no rocks, no relief, no objects. Inside the rim the paper is one single uniform continuous sheet from the inner edge of the rim to the opposite inner edge, edge to edge in every direction: no inset rectangle, no second sheet, no lighter or darker panel, no folded corner, no curled corner, no rolled paper end, no visible paper edge anywhere inside the field, no shadow line. Decoration only just inside the rim, away from it: faint distant ink-wash mountains, tiny gold stars, ink specks and one small cinnabar seal. NO sky, no night sky, no star field, no horizontal band, no band other than the outer rim, no river, no water strip, no wall, no crenellation, no watchtower, no steps, no inner rectangle, no inset panel, no second frame, no corner ornament, no rolled paper end, no curled corner, no single-side shadow, no drop shadow, no bevel highlight, no glow, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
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
- 桌面卷轴足迹 `(108,544)–(1272,720)` 在底图上保持干净宣纸，不画卷轴、轴头或卷边；底图四边外缘完整保留。
- 卷轴独立出图后，合成时把底图底边外缘同一段复制到卷轴底部，展开动画（0.55s）期间轴与纸面移动时底部外缘仍连续。

### 2.5 筛选

- 棋盘、英雄行与手牌区无远山、印章、树木、卷轴主体与污渍；装饰只留在外缘内侧，不压外缘。
- 整张整块连续，除四边外缘外无天空、无深色装饰带，禁止横贯装饰带。
- 外缘四边视觉等宽（1280 下 30–36px），无单边暗边、无斜面高光；外缘与纸面硬边相接，无渐变、无渗色、无阴影；外缘是材质收口，不是描边线。
- 与 `make ui-wireframe PAGE=game` 的分区矩形对照，只看材质过渡。

### 2.6 商店与棋盘区域提示（可选，未接入）

商店（`GameShopView`）与棋盘（`GameRecruitView`）各出 1 张宽幅透明覆盖层，压在 7 张随从卡的卡行上：卡区宽度等于 7 张牌（桌面 `7×112 + 6×8 = 832`），左右各 48px 角饰带，成品 928×158；高度为卡高 146 再加上下各 6px 露边（158）；上下两条 6px 带落在现有舞台间隙内，不改变商店/棋盘块高。中央 146px 高、832 宽的卡牌区完全不画，抠绿后透出底图；角饰带在卡区之外，不被卡牌遮挡。

| 项 | 商店区域 | 棋盘区域 |
| --- | --- | --- |
| 成品尺寸 | 928×158（7 张牌卡区 832 + 左右各 48px 角饰带） | 928×158（同左） |
| 取图路径（预留） | `client/assets/packs/china_ink/common/ui/hud/shop_region.png` | `client/assets/packs/china_ink/common/ui/hud/board_region.png` |
| 运行时 | 未接入；接入时按 928 宽居中、卡区 832 居中、上下各伸出 6px，覆盖层整体透明度建议 0.25–0.35 | 同左 |
| 出图 | 纯绿 `#00ff00` 底，抠绿后按 832×158 固定画布裁剪，**不按 alpha 收紧**；再左右各复制 48px 角饰带，成品 928×158 | 同左 |

- 只有顶部 6px 与底部 6px 两条带内保留颜料；y=6 到 y=152 的整幅卡牌区，以及图案之间的空隙，全部纯绿抠成透明。
- 左右各 48px 角饰带复制自出图层的两端，位于卡区之外；卡牌覆盖 x=48–880，角饰带不被卡牌遮挡。
- 任何装饰不得高于 6px：四角各一枚横向小饰，外缘线只走上下两条带；不画左右竖边、内框、色带或蒙层。
- 提示要像水印：低对比、低亮度，不与宣纸、卡牌、白字抢视线；上下外缘线在中点断开，不连成整框。
- 不画文字、数字、图标、主体、渐变、投影、发光；除上下两条带内的图案外没有其他元素。

商店 prompt：

```text
A wide, extremely subtle decorative overlay strip for the shop region of a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 3328:632 aspect ratio, flat orthographic front view, no perspective. Only the top 24 pixels and the bottom 24 pixels of the 632-pixel-tall canvas carry pigment; every pixel between y=24 and y=608, across the full 3328-pixel width, and all space between the ornament strokes, is flat pure green with no pigment, no gradient, no texture, so every non-decorative pixel keys to fully transparent. All ornament is no taller than 24 pixels and stays inside the top and bottom bands; there is no vertical side border, no side ornament, no inner frame, no tint band, no filled panel, no mask, no gradient and no texture outside the thin ornament strokes. Four corners: a tiny flattened cinnabar seal square with one very short dry-brush ink stroke, flattened to fit within the 24-pixel band, at the left and right ends of the top and bottom bands, mirrored left to right and top to bottom, barely visible, watermark-like. Along the top and bottom bands only: a faint ink hairline with dry-brush breaks that thins into sparse dashes, no taller than 24 pixels, broken at the exact middle, stopping 30 percent from each corner, never forming a closed frame. Palette: ink-blue black #12191d, cold grey xuan paper tone #d6d0c2, soft black ink, tiny cinnabar red, muted gold. No fill, no vignette, no glow, no drop shadow, no bevel, no bright focal point, no text, no letters, no numbers, no UI, no icons, no watermark, no extra objects. Quiet enough to sit over cold grey xuan paper without competing with cards or white text. The generated canvas is exactly 3328 pixels wide and 632 pixels tall; keep the composition exactly 3328:632. The final asset will be cropped strictly to 832 pixels wide by 158 pixels tall afterward, without changing the composition. Crisp clean cut-out edges against the green background.
```

棋盘 prompt：

```text
A wide, extremely subtle decorative overlay strip for the player board region of a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 3328:632 aspect ratio, flat orthographic front view, no perspective. Only the top 24 pixels and the bottom 24 pixels of the 632-pixel-tall canvas carry pigment; every pixel between y=24 and y=608, across the full 3328-pixel width, and all space between the ornament strokes, is flat pure green with no pigment, no gradient, no texture, so every non-decorative pixel keys to fully transparent. All ornament is no taller than 24 pixels and stays inside the top and bottom bands; there is no vertical side border, no side ornament, no inner frame, no tint band, no filled panel, no mask, no gradient and no texture outside the thin ornament strokes. Four corners: a tiny flattened ink-drawn four-point star with one very short cinnabar seal stroke, flattened to fit within the 24-pixel band, at the left and right ends of the top and bottom bands, mirrored left to right and top to bottom, barely visible, watermark-like. Along the top and bottom bands only: a faint ink hairline with dry-brush breaks that thins into sparse dashes, no taller than 24 pixels, broken at the exact middle, stopping 30 percent from each corner, never forming a closed frame. Palette: ink-blue black #12191d, cold grey xuan paper tone #d6d0c2, soft black ink, tiny cinnabar red, muted gold. No fill, no vignette, no glow, no drop shadow, no bevel, no bright focal point, no text, no letters, no numbers, no UI, no icons, no watermark, no extra objects. Quiet enough to sit over cold grey xuan paper without competing with cards or white text. The generated canvas is exactly 3328 pixels wide and 632 pixels tall; keep the composition exactly 3328:632. The final asset will be cropped strictly to 832 pixels wide by 158 pixels tall afterward, without changing the composition. Crisp clean cut-out edges against the green background.
```

出图记录（2026-12-10，`doubao-seedream-5.5`，画布 `3328×632`，成品 `832×158`；quote `00d2bdbb-7d71-47c9-bfab-dfa92ab8d467`，client_request_id `cli-33f558d1-98ee-40e6-8fb0-8dbbf0b52582`）：

| 区域 | task |
| --- | --- |
| 商店 | `task-unified-1796855844-foi9hz3h` |
| 棋盘 | `task-unified-1796855844-qlwiw1j7` |

出图层仍为 832×158（卡区）；出图后左右各复制 48px 角饰带，成品 928×158，卡区 832 居中。本轮记录中的 task 对应 832 层。

### 2.7 分区材质出图记录

2026-12-10，`doubao-seedream-5.5`，`16:9`、`quality=2K`（2816×1584），`background=opaque`：

| 步骤 | task | 费用 |
| --- | --- | --- |
| 底图首版（无内框、无卷角） | `task-unified-1796877484-ngt2ct8v` | 1.904 credits |
| 底图图生图加厚外缘（参考首版） | `task-unified-1796877937-8g3k1t0z` | 2.3392 credits |

成品由第二张按 `(60,33,2751,1549)` 裁掉外缘外侧后缩放到 1280×720：外缘保留约 70px（2816 画布），1280 下实测 33–34px，四边等宽；桌面/平板同图，手机缩放到 960×540。座位栏框按 §2.4 合成。

图生图参考首版成品，提示词：

```text
Keep this exact composition, paper texture, ink mountains, gold stars, cinnabar seal, decorations and colours unchanged. Only one change: widen the dark ink-blue silk mounting band on all four sides to about 70 pixels on this 2816-pixel-wide canvas, about 2.5 percent of the width, identical and equal on the top, bottom, left and right edges, keeping the same clean hard edge between the band and the pale grey xuan paper. Do not add, move, resize or remove any other element. No text, no letters, no numbers, no UI, no extra objects, no inset frame.
```

## 3. 桌面手牌卷轴

卷轴独立出图，不再从分区材质裁切；展开动画由 `GameHandScroll` 负责，运行时见[纹理登记册](../../../../../textures.md) §1.4。

### 3.1 三段出图与拼接

运行时把卷轴切成左轴 `[0,64)`、纸面 `[64,1100)`、右轴 `[1100,1164)`。三段分别纯绿底出图，抠绿后按 64×176 / 1036×176 / 64×176 裁剪并横向拼成 1164×176；右轴默认水平镜像左轴。

1. 左轴、纸面、右轴三段对齐，等高、接缝无高光与阴影。
2. 拼接后从分区材质复制底边外缘同一段到卷轴底部，保证展开动画期间外缘连续。
3. 卷轴轴为深木色；纸面为冷灰宣纸，中段保持干净，供手牌使用。

| 段 | 成品尺寸 | 内容位置 | 提示词 |
| --- | --- | --- | --- |
| 左轴 | 64×176 | `[0,64)` | 下方左轴模板 |
| 纸面 | 1036×176 | `[64,1100)` | 下方纸面模板 |
| 右轴 | 64×176 | `[1100,1164)` | 与左轴同结构，可换 a small cinnabar seal；对称时复用左轴结果水平镜像 |

左轴模板：

```text
A single vertical scroll end cap for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 64:176 aspect ratio, flat orthographic front view, no perspective. A thick straight vertical rod fills the full height and about 78 percent of the canvas width, centered horizontally: desaturated dark aged wood in two flat tones, with a dull muted-gold ferrule band near the top and near the bottom, drawn in flat Chinese ink-wash and woodblock style with a soft black ink outline. Matte, no photorealistic wood grain, no glossy varnish, no metallic sheen, no 3D bevel, no drop shadow, no cast shadow, no glow, no extra objects, no text, no letters, no numbers, no watermark. Quiet and low-luminance. Crisp clean cut-out edges against the green background. The final asset is exactly 64 pixels wide and 176 pixels tall; keep the composition exactly 64:176 and crop strictly to this exact pixel size without distortion.
```

纸面模板：

```text
A narrow horizontal strip of cool pale grey xuan paper, flat neutral grey #d6d0c2, exact 1036:176 aspect ratio, flat orthographic front view, no perspective. The paper is one continuous sheet filling the full width of the canvas edge to edge and about 40 percent of the canvas height, centered vertically, isolated on a flat uniform pure green background (#00ff00) above and below. Seamless and evenly lit, very faint fibre texture. One soft, very low-contrast ink wash at the far left end and one at the far right end only; the central 70 percent stays smooth, even and empty for playing cards. Cool neutral grey, no yellow, no cream, no warm beige, no tan, no brown. Quiet low contrast, no border, no dark end blocks, no wooden rod, no axle, no cap, no stains, no objects, no text, no letters, no numbers, no watermark, no shadow, no glow. Both short edges must butt cleanly against the axle strips with no highlight and no seam. The final asset is exactly 1036 pixels wide and 176 pixels tall; keep the composition exactly 1036:176 and crop strictly to this exact pixel size without distortion.
```

右轴可直接复用左轴模板，把 `muted gold ferrule` 换成 a small cinnabar seal，即可与左轴不同；不需要差异时水平镜像左轴。

拼接要求：三段等高、接缝无高光与阴影，合成后仍是 1164×176；左侧 `[0,64)` 与右侧 `[1100,1164)` 的宽度必须精确，运行时切分不变。底图底边外缘按同一行复制到卷轴底部，展开时外缘连续。重出后覆盖 `bg_hand_scroll.png`，执行 `make asset-compress` 与 `make client-import`。

出图记录（2026-12-10，`doubao-seedream-5.5`，`background=opaque`，`output_format=png`）：

| 段 | 画布 | task | 费用 |
| --- | --- | --- | --- |
| 左轴 | `640×1760` | `task-unified-1796877484-tcuxv1yj` | 1.088 credits |
| 纸面 | `3108×528` | `task-unified-1796877484-oihw645x` | 1.088 credits |

后处理：左轴按非绿 bbox 抠 alpha 后缩放到 28×176，右轴水平镜像；纸面取绿幕内条带 `y 132–394`，横向缩放到 1036×176 并按 `[0.9424, 0.9305, 0.9270]` 匹配分区材质纸面亮度；纸面左右各镜像延伸 64px 到底图宽度，叠轴后把分区材质底边外缘 `(108,688)–(1272,720)` 复制到底部 32px。

## 4. 验收

- 氛围图三端各出一张 512×512，不通过缩放其他档位替代；画面无主体、无边框、无强对比，墨色、朱砂与金色细线不压卡牌与白字。
- 分区材质与 `make ui-wireframe PAGE=game` 的线框叠加，分区边界偏差不超过约 2%；三端同源，不分别出图。
- 外缘四边视觉等宽、与纸面硬边相接；分区内无主体装饰，河道与分区线不由底图承担。
- 卷轴展开结束后的三段拼接与整张贴图逐像素一致。
- 卷轴底部外缘与分区材质底边逐像素一致，展开期间轴与纸面移开处不露出残影或断开的边线。

## 5. 整页风格参考图

> 状态：已生成（2026-12-10，第一版）
> 用途：`china_ink` 材质组件的风格基准，不是运行时素材；不参与像素与几何验收。

整页概念图把座位栏、商店操作行与 6 槽、河道与三件底板、棋盘 7 槽、英雄行与技能图标、手牌卷轴放在同一屏，供后续组件重出时对齐材质语言。参考图以招募阶段为例；战斗阶段的对手英雄行与随从行复用同一套组件与材质，不另立风格。成品存 `docs/assets/game-page-style/china_ink-reference.png`（2048×1152），决策见[0010](../../../../../../../../decisions/0010-ink-game-page-style-reference.md)。

### 5.1 prompt

```text
A finished full-screen game board UI concept for a dark strategy card game, Chinese ink-wash dialect, exact 16:9, flat orthographic front view, no perspective, filling the frame edge to edge. The whole screen is one wide rectangular board of cold pale grey xuan paper (#d6d0c2) with soft black ink-wash shading and visible paper fibre, enclosed by a dark ink-blue silk mounting rim about 2.5 percent of the width on all four sides, equal on every edge, with a clean hard edge between rim and paper. Layout, left to right and top to bottom: a narrow vertical seat rail along the left edge, about seven percent of the width, holding eight evenly spaced square seat tiles, each with a plain dark ink-wood frame and a simple inked silhouette portrait, the rail reading as a quiet vertical ink-stone column. The wide central column: at the top, a shop operation row with one small square upgrade plaque on the left, one centered half-length merchant figure in an ink-wood portrait frame, two small square plaques on the right bearing a refresh arrow and a snowflake, and three small capsule buttons floating at the very top right; below it, a row of six tall rectangular cards with ink-black faces and thin muted-gold frames. Below the shop, one horizontal river band about six percent of the board height, running the full width: pale ink-wash water in soft grey tones, a few dry-brush ripple strokes, faint distant ink mountains and mist dissolving at both ends, an empty calm centre; absolutely no wall, no crenellation, no watchtower, no architecture. On the river band, three small interface plaques sit as objects: a narrow ribbon plate at the far left, a small horizontal capsule plate in the centre, and a rectangular plaque at the far right; all in cold xuan paper with thin muted-gold rules, dark aged wood edges and one tiny cinnabar seal each. Below the river, a row of seven tall rectangular cards with ink-black faces and thin muted-gold frames. Below that, a hero row: one square hero portrait card in the exact centre with a dark wood frame, flanked on the right by a row of four small square skill plaques with simple ink symbols. At the bottom, a strip of eight to ten overlapping tall cards resting on one continuous unfolded paper hand-scroll, with dark aged wood rods at both ends and a clean xuan paper centre. Style: Chinese ink-wash and woodcut, single-weight soft black ink outlines, two flat tones per object at most, one soft light from the upper left, generous quiet negative space, muted gold hairlines, tiny cinnabar seal accents, dark ink-blue #12191d, cold grey #d6d0c2, soft black ink, muted gold, little cinnabar. Everything matte and flat; no gradient, no glow, no bloom, no 3D, no bevel, no drop shadow, no bright focal point, no photorealism. Cards are simple dark rectangles with restrained frames, no readable illustration. No text, no letters, no numbers, no words, no logos, no watermark.
```

### 5.2 出图记录

| 项 | 取值 |
| --- | --- |
| 日期 | 2026-12-10 |
| 模型 | `doubao-seedream-5.5` |
| 画布 | `16:9`、`quality=2K`（2816×1584） |
| 背景 / 格式 | `opaque` / `png` |
| task | `task-unified-1796880608-5caoqvte` |
| quote | `7f2fee37-5a25-4416-8607-dca63e43ffd3` |
| client_request_id | `cli-a563829f-b986-41ec-ae29-b6a79dc0f649` |
| 费用 | 1.904 credits（≈$0.028） |
| 成品 | `docs/assets/game-page-style/china_ink-reference.png`，由 2816×1584 缩到 2048×1152 |

### 5.3 已知偏差

- 参考图河道左端保留了一小段低对比长城剪影（墙体、垛口、敌楼），属于本方向允许的样例，不是必须照搬的构图；河道组件可保留，也可换成纯水面与远山，按 [hud/tasks.md §4](../../hud/tasks.md) 的新 prompt 单独重出。
- 纸面带较柔的左上明暗过渡，手牌卷轴轴有轻微圆柱明暗；这两项都不进入目标，重出组件时按[决策 0010](../../../../../../../../decisions/0010-ink-game-page-style-reference.md)的硬参数执行（纸面均匀、轴为扁平平涂）。
- 四边外缘在参考图里不严格等宽，底边被卷轴压住；外缘几何以[决策 0008](../../../../../../../../decisions/0008-game-page-outer-rim.md)与底图实测为准。
- 卡面为空黑矩形加淡剪影，只用于表达占比；真实卡面按[决策 0002](../../../../../../../../decisions/0002-card-art-direction.md)的时代方言，不在本图统一范围。

## 6. 组件重做（2026-12-10）

按参考图统一材质语言后，对局页的分区材质、座位栏框与手牌卷轴重出如下；HUD 底板、图标、指向、河道与区域提示见 [hud/tasks.md §7](../../hud/tasks.md)。本批共 7 次出图，批量 quote `1837239a-d262-45e7-8c7b-2119ccc9e4bd`，合计 10.88 credits。

### 6.1 分区材质

成品：`client/assets/packs/china_ink/{desktop,pad,phone}/ui/bg/bg_game_surface.png`。桌面/平板 1280×720，手机 960×540；桌面与平板同一张，手机单独缩放。座位栏框在缩放后合成。

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective, Chinese ink-wash and woodcut dialect. One wide rectangular game board fills the frame edge to edge. The board has a raised outer rim on all four sides: a dark ink-blue silk mounting band about 2.6 percent of the image width, about 73 pixels wide on a 2816-pixel-wide canvas, identical in width and tone on the top, bottom, left and right edges, its own outer contour on the image edge. The rim is one step darker and slightly desaturated compared with the field. The boundary between rim and field is a clean hard edge: no gradient, no soft transition, no colour bleed, no glow, no shadow spreading from the rim into the paper. Inside the rim one continuous broad sheet of cold pale grey xuan paper (#d6d0c2) fills the rest: smooth, evenly lit, fresh, with very faint paper fibres, no large light-to-dark gradient, no stains, no blotches, no tears, no dark wear, no folded or curled corners, no inset rectangle, no inner frame, no second boundary, no paper edge inside the field. Decoration only in a narrow band just inside the rim, small and low-contrast: faint distant ink-wash mountain silhouettes, a few tiny muted-gold star specks, sparse ink specks, one small cinnabar seal; all decoration stays in the outer ten percent margin and away from the rim, and none of it grows into a large mountain mass. The central area and the lower quarter of the board stay completely plain: no mountains, no trees, no rocks, no objects, no stains, no ink clouds. Palette: ink-blue black #12191d, cold grey xuan paper #d6d0c2, soft black ink, muted gold, tiny cinnabar red. No sky, no night sky, no star field, no horizontal band other than the outer rim, no river, no water strip, no wall, no crenellation, no watchtower, no steps, no inner rectangle, no inset panel, no second frame, no corner ornament, no scroll, no rod, no straight rule crossing the page, no text, no letters, no numbers, no UI, no icons, no cities, no towers, no shields, no banners, no buildings, no creatures, no people, no gradient, no glow, no bloom, no 3D, no bevel, no drop shadow, no bright focal point, no photorealism. Quiet, even, low-luminance, dark enough for bright cards and white text.
```

| 项 | 取值 |
| --- | --- |
| task | `task-unified-1796881735-qxwnst85` |
| client_request_id | `cli-62e87015-5435-4a83-a959-47b893aa774d.00` |
| 画布 / 费用 | `16:9`、`quality=2K`（2816×1584）；1.904 credits |

后处理：2816×1584 缩到 1280×720（桌面/平板）与 960×540（手机），再按 §2.4 合成座位栏框；卷轴足迹保持页面宣纸与底边外缘，不补面——卷轴中间为纸面、两端轴头，底部 32px 透空，页面纸面/底边外缘原样透出。

### 6.2 座位栏框

成品：`docs/current/technical/client/seat-frames/china_ink.png`（88×700 RGBA）。框外透明；两侧柱约 12px、内板 64px；桌面/平板贴 `(16,12)`，手机纵向缩到 88×530 贴 `(6,6)`。

```text
A single tall vertical seat-rail frame for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills everything outside the frame, flat orthographic front view, no perspective, exact 1:8 aspect ratio, portrait orientation. One narrow vertical frame fills the full canvas height and about 88 percent of the canvas width, centered horizontally, perfectly straight and symmetrical left to right. Two straight side posts, each about 14 percent of the frame width, run the full height: flat matte dark aged ink-stone wood in two flat tones with a thin muted-gold hairline on the inner edge and a soft black ink outline. A simple flat top cap and bottom cap, each a shallow horizontal bar, no arch, no bracket, no curl, no ornate carving. Between the posts, one long inner panel about 72 percent of the frame width and the full height: a very dark ink-blue-grey wash (#12191d, one step lighter than black) with extremely faint ink clouds, matte and even, no gradient, no vignette, no highlight. One tiny cinnabar seal near the top of the inner panel only. The posts and inner panel stay fully opaque; only the space outside the frame silhouette keys to green. Chinese ink-wash and woodcut language, flat two-tone rendering, single-weight soft black ink outlines, quiet low luminance. No seats, no tiles, no figures, no faces, no text, no letters, no numbers, no watermark, no ornament beyond the thin gold hairlines and one seal, no glow, no bevel, no drop shadow, no 3D, no photorealistic wood grain, no glossy varnish. Crisp clean cut-out edges against the green background. The final asset will be cropped strictly to 88 pixels wide by 700 pixels tall afterward, without distortion; keep the composition exactly 88:700.
```

| 项 | 取值 |
| --- | --- |
| task | `task-unified-1796881735-kmnja7w0` |
| client_request_id | `cli-62e87015-5435-4a83-a959-47b893aa774d.01` |
| 画布 / 费用 | `352×2800`；1.088 credits |

后处理：抠绿、按 alpha 收紧后缩放到 88×700。**已知偏差**：实出双柱略窄于 12px（约 9–10px），内板因此略宽；座位 64px 仍居中可放，不挡头像。

### 6.3 手牌卷轴

成品：`client/assets/packs/china_ink/common/ui/bg/bg_hand_scroll.png`（1164×176）。左轴 `[0,64)`、纸面 `[64,1100)`、右轴 `[1100,1164)`；右轴镜像左轴；底部外缘取自分区材质。

左轴：

```text
A single vertical scroll end cap for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 64:176 aspect ratio, flat orthographic front view, no perspective. A thick straight vertical rod fills the full height and about 78 percent of the canvas width, centered horizontally: flat matte dark aged wood in two flat tones, with a dull muted-gold ferrule band near the top and near the bottom, drawn in flat Chinese ink-wash and woodcut style with a soft black ink outline. Matte, no wood grain, no glossy varnish, no metallic sheen, no cylindrical shading, no 3D bevel, no drop shadow, no cast shadow, no glow, no highlight, no extra objects, no text, no letters, no numbers, no watermark. Quiet and low-luminance. Crisp clean cut-out edges against the green background. The final asset is exactly 64 pixels wide and 176 pixels tall; keep the composition exactly 64:176 and crop strictly to this exact pixel size without distortion.
```

纸面：

```text
A narrow horizontal strip of cool pale grey xuan paper, flat neutral grey #d6d0c2, exact 1036:176 aspect ratio, flat orthographic front view, no perspective. The paper is one continuous sheet filling the full width of the canvas edge to edge and about 40 percent of the canvas height, centered vertically, isolated on a flat uniform pure green background (#00ff00) above and below. Seamless and evenly lit, very faint fibre texture, no large gradient. One soft, very low-contrast ink wash at the far left end and one at the far right end only; the central 70 percent stays smooth, even and empty for playing cards. Cool neutral grey, no yellow, no cream, no warm beige, no tan, no brown. Quiet low contrast, no border, no dark end blocks, no wooden rod, no axle, no cap, no stains, no objects, no text, no letters, no numbers, no watermark, no shadow, no glow, no highlight. Both short edges must butt cleanly against the axle strips with no highlight and no seam. The final asset is exactly 1036 pixels wide and 176 pixels tall; keep the composition exactly 1036:176 and crop strictly to this exact pixel size without distortion.
```

| 段 | task | client_request_id | 画布 / 费用 |
| --- | --- | --- | --- |
| 左轴 | `task-unified-1796881736-yihiad6w` | `cli-62e87015-5435-4a83-a959-47b893aa774d.02` | `640×1760`；1.088 credits |
| 纸面 | `task-unified-1796881736-he15l5nk` | `cli-62e87015-5435-4a83-a959-47b893aa774d.03` | `3108×528`；1.088 credits |

后处理：左轴抠绿收紧后缩放到 28×176，右轴水平镜像；纸面取绿幕内条带、横向缩放到 1036×176，按分区材质中央纸面亮度匹配（实测 ×1.04）；纸面左右各镜像延伸 64px，边缘复制 8px 并置 alpha 255 去掉源图亮边与接缝；底部 32px 复制分区材质 `(108,688)–(1272,720)`。**已知偏差**：左轴实出的金色箍带有菱形回纹，参考图是素面箍带；28px 宽下几乎不可辨，暂不重出。

### 6.4 卷轴按视觉重心修正（2026-12-10）

首批卷轴轴头只有 28px，纸面通到两端，整体像一条纸带而非参考图里的实体卷轴。按「中间纸面、两端实体木质轴头、纸上下带纹理、小组件不抢眼」重出为一张完整卷轴：

```text
A single complete horizontal hand-scroll for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 1164:176 aspect ratio, flat orthographic front view, no perspective. The scroll is one continuous horizontal object: a wide central paper panel in cool pale grey xuan paper (#d6d0c2), and at the far left and far right one solid dark aged wooden axle head each, each about 5 percent of the total width, round and clearly wooden, with a dull muted-gold ferrule band, a soft black ink outline, flat matte two-tone shading, no ornate carving, no chevrons. The paper panel spans between the two axle heads edge to edge, smooth and evenly lit with very faint fibres; the top and bottom edges of the paper carry a thin, soft paper-edge texture — a slightly darker fibrous lip and a very faint ink wash — so the scroll reads as a real sheet rather than a flat rectangle. The central 70 percent of the paper stays quiet, even and almost empty for playing cards; only a very faint ink wash near the two axle heads. Soft Chinese ink-wash and woodcut language, low contrast, quiet luminance; no bright gold, no glossy varnish, no cylindrical highlight, no 3D bevel, no drop shadow, no glow, no text, no letters, no numbers, no watermark, no extra objects. Crisp clean cut-out edges against the green background. The final asset is exactly 1164 pixels wide and 176 pixels tall; keep the composition exactly 1164:176 and crop strictly to this exact pixel size without distortion.
```

- 画布 `4656×704`（1164×176 的 4×），纯绿底；抠绿收紧后缩放到 1164×176。
- 轴头各约 5% 宽（约 58px），落在运行时 `[0,64)` 与 `[1100,1164)` 两端；纸面中段保持安静。
- 不再拆左轴/纸面两张；运行时仍按三段位置切分，整张成品直接覆盖 `bg_hand_scroll.png`。
- 出图记录（2026-12-10，`doubao-seedream-5.5`，`4656×704`，`background=opaque`）：

| 项 | 取值 |
| --- | --- |
| task | `task-unified-1796882462-qea9u84z` |
| client_request_id | `cli-26ba6317-488c-452d-bbee-b8d5af71f076.00` |
| 费用 | 1.904 credits |

- 后处理：抠绿收紧后缩放到 1164×176；保留中间纸面与两端木轴头，中央纸面底部 32px 置 alpha=0；底图足迹不补面，页面纸面/底边外缘原样透出；不把外缘画进卷轴。§6.3 的左轴/纸面两张方案、28px 细轴头与 §2.4/§3.1 的「复制底边外缘进卷轴」旧做法由本节取代。
- 成品保留整张卷轴（中间纸面 + 两端轴头），底部 32px 透空；底图足迹不补面、不烘焙外缘，透空处露出页面纸面/底边外缘。

## 6.5 按整页参考图用 Nano Banana 2 重出（2026-12-10）

按 `docs/assets/game-page-style/china_ink-reference.png` 重出对局页整套贴图，模型 `gemini-3.1-flash-image-preview`（Nano Banana 2），参考图作为 `image_urls` 输入；整页材质用 16:9 / 1:1，独立图层与拼图用纯绿底。批量 quote `26260000-541f-401b-b314-ae1a32eb739e`（8 个任务，51.3776 credits），client_request_id `cli-0d612e41-d179-4841-96a7-e47e490f12df`。

| 产物 | 任务 | 出图 / 后处理 |
| --- | --- | --- |
| 外层氛围（三档同图） | `task-unified-1796914001-as6joqa8` | 1:1 2K（2048×2048）→ 512×512 |
| 分区材质（桌面/平板同图，手机缩放） | `task-unified-1796914001-v8hs9tgd` | 16:9 2K（2752×1536）→ 1280×720 / 960×540；合成座位栏框 |
| 座位栏框 | `task-unified-1796914002-7ux4ducb` | 1:8 2K（704×5856）→ 抠绿收紧 → 88×700 |
| 手牌卷轴 + 河道（上下双条） | `task-unified-1796914001-pon5dtlb` | 4:1 2K（4128×1024），两条各 8:1；上条 → 1164×176（底部 32px 透空），下条 → 1408×96（12/18px 羽化） |
| HUD 合并图（底板/图标/金币/指向） | `task-unified-1796914001-zz3v6y9a` | 4:3 2K（2400×1792），`--kind hud-combo` 裁切 |
| 数字图集（重出） | `task-unified-1796914406-nqdv7my7` | 4:3 2K（2400×1792），`--kind digits` + `--mode ink` |
| 引导线段（重出） | `task-unified-1796914406-yrtusiql` | 4:1 2K（4128×1024），`--kind aim-line` → 128×40 |

- 数字与引导线首版（`task-unified-1796914001-4gu0vb5f`、`task-unified-1796914002-dkrsx27x`）把纸底画进了绿幕区，无法抠图；重出改「不带参考图 + 强制纯绿底」，quote `bf3e0010-2d2a-4f82-a24a-45dbb498a3f9`（4 个任务，25.5798 credits）。
- 商店与棋盘区域提示两次出图（`task-unified-1796914002-t97zgbuf`、`task-unified-1796914406-siuedb5m`、`task-unified-1796914406-p2cacxnu`）仍为整幅纸底或渐变面板，抠不出「只保留上下两条带」的透明覆盖层，保留现有 `shop_region.png` / `board_region.png`。
- 参考图只作材质语言基准；HUD 合并图仍按 4×3 格序裁切，底板中段与图标牌面按低对比执行。
