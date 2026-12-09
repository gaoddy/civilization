# 对局（china_palace）

> 状态：已生成
> 范围：宫阙包对局页的外层氛围图、分区材质、座位栏框合成、商店与棋盘区域提示（可选）、桌面手牌卷轴与出图记录。通用口径见[页面索引](../README.md)，运行时取图见[纹理登记册](../../../../../textures.md) §1.1、§1.2 与 §1.4；河道见 [hud/tasks.md](../../hud/tasks.md)。

## 参数

| 项 | 外层氛围图 | 分区材质 | 桌面手牌卷轴 |
| --- | --- | --- | --- |
| 平台 | desktop / pad / phone | desktop / pad / phone | desktop |
| 成品尺寸 | 512×512 | 桌面/平板 1280×720；手机 960×540 | 1164×176 |
| 出图画布 | `1:1`、`quality=2K` | 每包 1 张 `16:9`、`quality=2K`（2816×1584）；三端由同一张缩放 | 左轴 `1280×3520`、纸面 `5180×880`、右轴 `1280×3520`（左右轴为 64:176 的 20 倍）；三段各自纯绿 `#00ff00` 底，分开生成 |
| 内容位置 | 整面均匀星图，无主体、无边框、无方向结构 | 整张为一整块连续纸面，四边等宽材质外缘（约 2.5% 画幅），无夜空、无深色带；棋盘、英雄行与手牌区干净 | 足迹 `(108,544)–(1272,720)`；左轴 `[0,64)`、纸面 `[64,1100)`、右轴 `[1100,1164)` |
| 绿幕/拼图 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪，不拼版 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪；座位栏框单独合成 | 三张各自抠绿收紧，严格按 64×176 / 1036×176 / 64×176 裁剪，不缩放变形 |
| 成品路径 | `client/assets/packs/china_palace/{desktop,pad,phone}/ui/bg/bg_game.png` | `client/assets/packs/china_palace/{desktop,pad,phone}/ui/bg/bg_game_surface.png` | `client/assets/packs/china_palace/desktop/ui/bg/bg_hand_scroll.png` |
| 后处理 | `sips -z <高> <宽>` 不裁切；`make asset-compress`、`make client-import` | `sips -z` 不裁切；合成座位栏框；`make asset-compress`、`make client-import` | 三张抠绿后严格按 64×176 / 1036×176 / 64×176 裁剪，横向拼接 1164×176；`make asset-compress`、`make client-import` |
| 状态 | 已生成 | 已生成（2026-12-10 第五轮：四边 2.5% 硬边外缘，三端同源；本轮出图早于纯绿底规范）；prompt 已加入左右两侧石狮浅影，现有图未重出 | 整条出图拆分（现有）；下次按三段重出 |

## 1. 外层氛围图

```text
Seamless ambient texture, square, outermost background layer of a dark strategy game, imperial Chinese palace dialect. Deep warm brown-black vellum (#140c0a to #1d100d) with very faint paper fibre and vermilion wash. Only tiny scattered dim gold star specks and extremely subtle lunar-mansion hairlines at very low contrast, evenly distributed across the ENTIRE surface. Theme hint, very faint: the Sirius star with a small hunting dog constellation. Absolutely no compass rose, no border, no frame, no emblem, no large object, no horizon, no directional structure, no corner decorations, no bright spots, no focal point, no vignette. Uniform brightness and detail everywhere so any crop from any position looks the same. No text, no letters, no symbols.
```

## 2. 分区材质

对局分区材质整张一整块连续纸面，四边等宽外缘，无夜空；分区线由控件绘制，河道由 [hud/tasks.md](../../hud/tasks.md) 单独生成。三端由同一张 16:9 缩放，重出后与 `output/wireframes/game.json` 的实测矩形对照，偏差超过约 2% 时重出或调整比例。

- 参考图（棋盘左右两侧的石狮浅影）：https://pic.huitu.com/pic/20251026/1387199_20251026172855328212_0.jpg

### 2.1 桌面（1280×720）

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective, imperial Chinese palace dialect. The image is one wide rectangular game board seen straight on, filling the frame to every edge. The board has a raised outer rim on all four sides: a deep vermilion-brown lacquered wood band about 2.5 percent of the image width, identical in width and tone on the top, bottom, left and right edges, mirrored horizontally and vertically, its own outer contour on the image edge. The rim is one step darker and slightly desaturated compared with the field. The boundary between the rim and the field is a clean hard edge: the rim colour stops abruptly at the paper and the two surfaces do not blend — no gradient, no soft transition, no colour bleed, no glow, no shadow spreading from the rim into the paper; the edge is never a drawn line and never a highlight. Inside the rim a broad sheet of warm beige palace paper (#d9c9a8) fills the rest of the image: one continuous painted page with fine fibres and a faint vermilion wash, no inset rectangle, no inner frame, no fold line, no second boundary. Palette: deep brown-black #1d100d, warm beige paper #d9c9a8, deep vermilion red, muted gold. The paper is smooth and even, fresh rather than aged, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin gold hairlines; no palace, no walls, no gates, no hills, no trees, no rocks, no relief, no objects. Rolled paper ends only at the two bottom corners, each no wider than 8 percent of the width, lying entirely inside the frame with a strip of flat paper between each rolled end and the bottom rim, curled around deep vermilion red lacquer rods; the bottom rim stays continuous and is never covered by the rolls. Decoration only just inside the rim, away from it: distant palace roof silhouettes, gold key-fret filigree, tiny gold stars and faint ink specks, plus one pair of very faint grey shadow silhouettes of seated guardian stone lions on low pedestals, one at the middle of the left edge and one mirrored at the middle of the right edge, just inside the rim, low contrast, flat shadow only, never carved relief, never a lit or bright sculpture, never crossing into the playable field. NO sky, no night sky, no star field, no horizontal band, no band other than the outer rim, no river, no water strip, no wall, no crenellation, no watchtower, no steps, no inner rectangle, no second frame, no corner ornament, no single-side shadow, no drop shadow, no bevel highlight, no glow, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no towers, no shields, no banners, no buildings, no living creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

### 2.2 平板（1280×720）

与桌面同一张缩放，不再单独出图，也不再追加平板变体。

### 2.3 手机（960×540）

与桌面同一张，缩放到 960×540。

### 2.4 座位栏框合成

- 参考图：https://zdimg.lifeweek.com.cn/bg/20220428/1651155672701bvdel.png
- 图层：`docs/current/technical/client/seat-frames/china_palace.png`，88×700 RGBA。
- 桌面/平板贴 `(16,12)`；手机纵向缩放到 88×530 贴 `(6,6)`。
- 框两侧柱各 12px、中间内板 64px；`PlayersPanel` 为透明面板。
- 重出底图时先贴框再压缩，不重新生成框。
- 桌面手牌卷轴为独立图层，不从底图裁出；底边外缘在卷轴下方保持连续，展开动画（0.55s）不影响外缘。

### 2.5 筛选

- 棋盘、英雄行与手牌区无宫阙、回纹、树木、卷轴主体与污渍；宫殿剪影与回纹只贴内缘，不进入卡牌区。
- 石狮只留左右内缘中段的一对浅灰剪影，与纸面同层、无浮雕与高光；不得进入棋盘、英雄行与手牌区，不得压住外缘。
- 整张整块连续，除四边外缘与顶部宫殿低带外无天空、无深色装饰带；低带不得离开内缘。
- 外缘四边视觉等宽（1280 下 30–36px），四角回纹只作角饰、不连成整页内框；外缘与纸面硬边相接，无渐变、无渗色、无阴影；外缘是材质收口，不是描边线。
- 与 `make ui-wireframe PAGE=game` 的分区矩形对照，只看材质过渡。

### 2.6 商店与棋盘区域提示（可选，未接入）

商店（`GameShopView`）与棋盘（`GameRecruitView`）各出 1 张宽幅透明覆盖层，压在 7 张随从卡的卡行上：卡区宽度等于 7 张牌（桌面 `7×112 + 6×8 = 832`），左右各 48px 角饰带，成品 928×158；高度为卡高 146 再加上下各 6px 露边（158）；上下两条 6px 带落在现有舞台间隙内，不改变商店/棋盘块高。中央 146px 高、832 宽的卡牌区完全不画，抠绿后透出底图；角饰带在卡区之外，不被卡牌遮挡。

| 项 | 商店区域 | 棋盘区域 |
| --- | --- | --- |
| 成品尺寸 | 928×158（7 张牌卡区 832 + 左右各 48px 角饰带） | 928×158（同左） |
| 取图路径（预留） | `client/assets/packs/china_palace/common/ui/hud/shop_region.png` | `client/assets/packs/china_palace/common/ui/hud/board_region.png` |
| 运行时 | 未接入；接入时按 928 宽居中、卡区 832 居中、上下各伸出 6px，覆盖层整体透明度建议 0.25–0.35 | 同左 |
| 出图 | 纯绿 `#00ff00` 底，抠绿后按 832×158 固定画布裁剪，**不按 alpha 收紧**；再左右各复制 48px 角饰带，成品 928×158 | 同左 |

- 只有顶部 6px 与底部 6px 两条带内保留颜料；y=6 到 y=152 的整幅卡牌区，以及图案之间的空隙，全部纯绿抠成透明。
- 左右各 48px 角饰带复制自出图层的两端，位于卡区之外；卡牌覆盖 x=48–880，角饰带不被卡牌遮挡。
- 任何装饰不得高于 6px：四角各一枚横向小饰，外缘线只走上下两条带；不画左右竖边、内框、色带或蒙层。
- 提示要像水印：低对比、低亮度，不与暖米纸、卡牌、白字抢视线；上下外缘线在中点断开，不连成整框。
- 不画文字、数字、图标、主体、渐变、投影、发光；除上下两条带内的图案外没有其他元素。

商店 prompt：

```text
A wide, extremely subtle decorative overlay strip for the shop region of a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 3328:632 aspect ratio, flat orthographic front view, no perspective. Only the top 24 pixels and the bottom 24 pixels of the 632-pixel-tall canvas carry pigment; every pixel between y=24 and y=608, across the full 3328-pixel width, and all space between the ornament strokes, is flat pure green with no pigment, no gradient, no texture, so every non-decorative pixel keys to fully transparent. All ornament is no taller than 24 pixels and stays inside the top and bottom bands; there is no vertical side border, no side ornament, no inner frame, no tint band, no filled panel, no mask, no gradient and no texture outside the thin ornament strokes. Four corners: a tiny flattened gold key-fret bracket with a small round coin dot, flattened to fit within the 24-pixel band, at the left and right ends of the top and bottom bands, mirrored left to right and top to bottom, barely visible, watermark-like. Along the top and bottom bands only: a faint gold key-fret hairline that breaks into sparse dashes, no taller than 24 pixels, broken at the exact middle, stopping 30 percent from each corner, never forming a closed frame. Palette: deep vermilion red, warm beige palace paper #d9c9a8, muted gold, deep brown-black shadow. No fill, no vignette, no glow, no drop shadow, no bevel, no bright focal point, no text, no letters, no numbers, no UI, no icons, no watermark, no extra objects. Quiet enough to sit over warm beige palace paper without competing with cards or white text. The generated canvas is exactly 3328 pixels wide and 632 pixels tall; keep the composition exactly 3328:632. The final asset will be cropped strictly to 832 pixels wide by 158 pixels tall afterward, without changing the composition. Crisp clean cut-out edges against the green background.
```

棋盘 prompt：

```text
A wide, extremely subtle decorative overlay strip for the player board region of a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 3328:632 aspect ratio, flat orthographic front view, no perspective. Only the top 24 pixels and the bottom 24 pixels of the 632-pixel-tall canvas carry pigment; every pixel between y=24 and y=608, across the full 3328-pixel width, and all space between the ornament strokes, is flat pure green with no pigment, no gradient, no texture, so every non-decorative pixel keys to fully transparent. All ornament is no taller than 24 pixels and stays inside the top and bottom bands; there is no vertical side border, no side ornament, no inner frame, no tint band, no filled panel, no mask, no gradient and no texture outside the thin ornament strokes. Four corners: a tiny flattened gold four-point star inside a very short key-fret bracket, flattened to fit within the 24-pixel band, at the left and right ends of the top and bottom bands, mirrored left to right and top to bottom, barely visible, watermark-like. Along the top and bottom bands only: a faint gold key-fret hairline that breaks into sparse dashes, no taller than 24 pixels, broken at the exact middle, stopping 30 percent from each corner, never forming a closed frame. Palette: deep vermilion red, warm beige palace paper #d9c9a8, muted gold, deep brown-black shadow. No fill, no vignette, no glow, no drop shadow, no bevel, no bright focal point, no text, no letters, no numbers, no UI, no icons, no watermark, no extra objects. Quiet enough to sit over warm beige palace paper without competing with cards or white text. The generated canvas is exactly 3328 pixels wide and 632 pixels tall; keep the composition exactly 3328:632. The final asset will be cropped strictly to 832 pixels wide by 158 pixels tall afterward, without changing the composition. Crisp clean cut-out edges against the green background.
```

出图记录（2026-12-10，`doubao-seedream-5.5`，画布 `3328×632`，成品 `832×158`；quote `00d2bdbb-7d71-47c9-bfab-dfa92ab8d467`，client_request_id `cli-33f558d1-98ee-40e6-8fb0-8dbbf0b52582`）：

| 区域 | task |
| --- | --- |
| 商店 | `task-unified-1796855844-gss5pvpm` |
| 棋盘 | `task-unified-1796855844-90bkju7n` |

出图层仍为 832×158（卡区）；出图后左右各复制 48px 角饰带，成品 928×158，卡区 832 居中。本轮记录中的 task 对应 832 层。

## 3. 桌面手牌卷轴

### 3.1 生成要求

- 卷轴分三部分分别生成：左轴、纸面、右轴，不生成整条再拆分；三段各自纯绿 `#00ff00` 底。
- 每条 prompt 必须写明目标成品尺寸与比例（左/右轴 `64×176`，纸面 `1036×176`），并强调 `crop strictly to this exact pixel size`。
- 模型不支持目标比例时，用目标尺寸的整数倍画布出图；出图后严格按目标尺寸裁剪，禁止缩放变形或横向拉伸。
- 卷轴纸必须有可见纹理：细纤维、横向帘纹与极淡朱砂晕，不得是平滑色块或纯色填充。
- 卷轴与纸面三段必须协调：色调、亮度与边缘一致；纸面颜色统一校正到 `#d9c9a8`，接缝无高光、阴影与暗边。
- 纸面是空白纸，禁止生成文字、书法、墨迹、印章或文书边框；轴为朱红漆，绿幕出图后抠像。

### 3.2 三段出图

按左轴、纸面、右轴三张分别生成，各自按目标尺寸裁剪后横向拼成 1164×176。

| 段 | 成品尺寸 | 内容位置 | 出图画布 |
| --- | --- | --- | --- |
| 左轴 | 64×176 | `[0,64)` | 1280×3520，纯绿底 |
| 纸面 | 1036×176 | `[64,1100)` | 5180×880，纯绿底 |
| 右轴 | 64×176 | `[1100,1164)` | 1280×3520，纯绿底 |

左轴 prompt：

```text
A single vertical scroll end cap for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective. The cap is a deep vermilion red lacquer rod with a gold key-fret ferrule, one crisp upper-left highlight and a dark lower-right edge, centered, filling the full height, quiet and low-luminance. The final asset is exactly 64 pixels wide and 176 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no extra objects. Crisp clean cut-out edges against the green background.
```

纸面 prompt：

```text
A wide horizontal sheet of warm beige palace paper #d9c9a8 filling the entire frame edge to edge, flat orthographic top-down view, isolated on a flat uniform pure green background (#00ff00). Visible fine paper fibres, subtle horizontal laid lines and a very faint vermilion wash, quiet even lighting, low contrast, completely blank. The final asset is exactly 1036 pixels wide and 176 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No writing, no calligraphy, no ink, no brush strokes, no seals, no stamps, no red marks, no border, no dark bars, no black edges, no objects, no text, no letters, no numbers, no watermark, no shadow, no glow.
```

右轴 prompt：同左轴，可把 `gold key-fret ferrule` 换成 a gold key-fret medallion；不需要差异时水平镜像左轴。

拼接要求：三张等高、接缝无高光与阴影；抠绿后严格按 64×176 / 1036×176 / 64×176 裁剪，不缩放变形，合成后仍是 1164×176；左侧 `[0,64)` 与右侧 `[1100,1164)` 的宽度必须精确。重出后覆盖 `bg_hand_scroll.png`，执行 `make asset-compress` 与 `make client-import`。

### 3.3 从底图裁切与补面（备选）

1. 取 `bg_game_surface.png`，按足迹裁出 1164×176。
2. 原足迹补暖米纸 `#d9c9a8`，补丁取足迹上方同尺寸纸面带垂直镜像；底边外缘（约 32px）不补，保留分区材质自身的外缘。
3. 卷轴轴为朱红漆色，与分区材质两角的卷轴头一致。

## 4. 验收

- 氛围图三端各出一张 512×512，不通过缩放其他档位替代；画面无主体、无边框、无强对比，朱红与金色细线不压卡牌与白字。
- 分区材质与 `make ui-wireframe PAGE=game` 的线框叠加，分区边界偏差不超过约 2%；三端同源，不分别出图。
- 外缘四边视觉等宽、与纸面硬边相接；分区内无主体装饰，河道与分区线不由底图承担。
- 卷轴展开结束后的三段拼接与整张贴图逐像素一致；纸面纹理可见，与左右轴色调一致，接缝无暗边。
- 补面无色差、无接缝，动画期间不露出原卷轴残影。

## 5. 出图记录

### 5.1 分区材质

2026-12-10 用 EvoLink `doubao-seedream-5.5` 重出三档，`size 16:9`、`quality 2K`（实测 2816×1584）、`output_format png`、`n 1`；每张结算 1.904 credits（≈$0.028）。

- quote：`54dee497-7743-4572-865f-cb4bf5a79f0d`
- desktop：`task-unified-1796841359-8x9bf6bk`（client request `cli-b54f0fd9-7211-440b-953a-00a7fcbfb768.00`）
- pad：`task-unified-1796841359-nwiqtce8`（`...768.01`）
- phone：`task-unified-1796841359-x9nhifxm`（`...768.02`）
- 后处理：`sips -z` 不裁切到 1280×720 / 960×540，复用现有座位栏框图层合成；手牌卷轴按足迹派生。

2026-12-10 第四轮：按「三端同一张、仅尺寸不同」重出，三张均完成，采用 desktop 一张。

- quote：`6c51d049-3bcf-4ab2-a60c-176ac2b04321`（batch；报价 $0.048 / 3.264 credits，实际结算 3×1.904 = 5.712 credits ≈ $0.084）
- desktop：`task-unified-1796845592-urypchxf`（`cli-6f6286f1-605d-41fe-835d-37a06af5ac57.00`）
- pad：`task-unified-1796845592-dmpztozv`（`...857.01`）
- phone：`task-unified-1796845593-f7gv3eql`（`...857.02`）
- 采用 desktop：纸面直通顶部、无天空与深色带；pad 出图带内框、phone 出图顶部有深色带，均弃用。
- 后处理：同一张 `sips -z` 到 1280×720（桌面/平板）与 960×540（手机）；桌面/平板贴座位栏框 `(16,12)`，手机框缩到 88×530 贴 `(6,6)`；桌面按足迹 `(108,544)–(1272,720)` 裁出手牌卷轴，原处用上方同尺寸条带垂直镜像补洞。

2026-12-10 第五轮：按「四边外缘 + 外缘与纸面硬边 + 卷纸在框内」重出，三张对照后采用第三张。

- 未采用：`task-unified-1796847479-7lblcjox`（卷纸压住底边，底边外缘断在两角）、`task-unified-1796847915-xuvmhhp3`（卷纸在框内，但外缘与纸面仍是渐隐过渡）。
- 采用：`task-unified-1796848271-hwttz45s`，`size 16:9`、`quality 2K`（2816×1584）、`output_format png`，结算 1.904 credits（≈$0.028）。
- 验收：外缘与纸面过渡 8px（前两版 18–21px），四边实测约 33px；顶部宫殿剪影贴内缘成低带、四角回纹作角饰，均已接受。
- 后处理：同一张 `sips -z` 到 1280×720（桌面/平板）与 960×540（手机）；桌面/平板贴座位栏框 `(16,12)`，手机框缩到 88×530 贴 `(6,6)`；手牌卷轴按新底图纸面采样校正（增益 1.008），足迹不变。

### 5.2 手牌卷轴

2026-12-10 改为整条出图拆分并覆盖 `bg_hand_scroll.png`。

- 主路径：`gemini-nano-banana-3`，`aspect_ratio 6:1`（实际 16:9、2720×1530）、`resolution 2K`，task `task-unified-1796847107-d0tsl47z`，参考价 $0.0454（按实际 token 结算），quote `6f7218e7-a35d-48fa-840b-249f66e4d2a5`。
- 作废尝试：`doubao-seedream-5.5` 的两张空白纸都生成书法长卷；`gpt-image-2.6-flare` 纸纹偏橙、纹理发脏；均未采用。
- 后处理：整条抠绿收紧，按列平均亮度检测轴边界，左右轴缩放到 64×176，纸面中段缩放到 1036×176，拼接 1164×176。
- 说明：当前成品仍是整条出图拆分；三段分别出图是更新后的规范，下次重出按 §3.2 三段模板执行。
