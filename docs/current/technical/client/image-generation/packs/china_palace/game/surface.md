# china_palace 对局分区材质

> 状态：已实现
> 范围：宫阙包对局页底图（桌面/平板/手机）的任务 prompt 与座位栏框合成。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop / pad / phone |
| 成品尺寸 | 桌面/平板 1280×720；手机 960×540 |
| 出图画布 | 每包 1 张 `16:9`、`quality=2K`（2816×1584）；三端由同一张缩放 |
| 内容位置 | 整张为一整块连续纸面，四边等宽材质外缘（约 2.5% 画幅），无夜空、无深色带；棋盘、英雄行与手牌区干净 |
| 绿幕/拼图 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪；座位栏框单独合成 |
| 成品路径 | `client/assets/packs/china_palace/{desktop,pad,phone}/ui/bg/bg_game_surface.png` |
| 后处理 | `sips -z` 不裁切；合成座位栏框；`make asset-compress`、`make client-import` |
| 状态 | 已生成（2026-12-10 第五轮：四边 2.5% 硬边外缘，三端同源；本轮出图早于纯绿底规范） |

## 1. 桌面（1280×720）

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective, imperial Chinese palace dialect. The image is one wide rectangular game board seen straight on, filling the frame to every edge. The board has a raised outer rim on all four sides: a deep vermilion-brown lacquered wood band about 2.5 percent of the image width, identical in width and tone on the top, bottom, left and right edges, mirrored horizontally and vertically, its own outer contour on the image edge. The rim is one step darker and slightly desaturated compared with the field. The boundary between the rim and the field is a clean hard edge: the rim colour stops abruptly at the paper and the two surfaces do not blend — no gradient, no soft transition, no colour bleed, no glow, no shadow spreading from the rim into the paper; the edge is never a drawn line and never a highlight. Inside the rim a broad sheet of warm beige palace paper (#d9c9a8) fills the rest of the image: one continuous painted page with fine fibres and a faint vermilion wash, no inset rectangle, no inner frame, no fold line, no second boundary. Palette: deep brown-black #1d100d, warm beige paper #d9c9a8, deep vermilion red, muted gold. The paper is smooth and even, fresh rather than aged, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin gold hairlines; no palace, no walls, no gates, no hills, no trees, no rocks, no relief, no objects. Rolled paper ends only at the two bottom corners, each no wider than 8 percent of the width, lying entirely inside the frame with a strip of flat paper between each rolled end and the bottom rim, curled around deep vermilion red lacquer rods; the bottom rim stays continuous and is never covered by the rolls. Decoration only just inside the rim, away from it: distant palace roof silhouettes, gold key-fret filigree, tiny gold stars and faint ink specks. NO sky, no night sky, no star field, no horizontal band, no band other than the outer rim, no river, no water strip, no wall, no crenellation, no watchtower, no steps, no inner rectangle, no second frame, no corner ornament, no single-side shadow, no drop shadow, no bevel highlight, no glow, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

## 2. 平板（1280×720）

与桌面同一张缩放，不再单独出图，也不再追加平板变体。

## 3. 手机（960×540）

与桌面同一张，缩放到 960×540。

## 4. 座位栏框合成

- 参考图：https://zdimg.lifeweek.com.cn/bg/20220428/1651155672701bvdel.png
- 图层：`docs/current/technical/client/seat-frames/china_palace.png`，88×700 RGBA。
- 桌面/平板贴 `(16,12)`；手机纵向缩放到 88×530 贴 `(6,6)`。
- 框两侧柱各 12px、中间内板 64px；`PlayersPanel` 为透明面板。
- 重出底图时先贴框再压缩，不重新生成框。
- 桌面手牌卷轴为独立图层，不从底图裁出；底边外缘在卷轴下方保持连续，展开动画（0.55s）不影响外缘。

## 5. 筛选

- 棋盘、英雄行与手牌区无宫阙、回纹、树木、卷轴主体与污渍；宫殿剪影与回纹只贴内缘，不进入卡牌区。
- 整张整块连续，除四边外缘与顶部宫殿低带外无天空、无深色装饰带；低带不得离开内缘。
- 外缘四边视觉等宽（1280 下 30–36px），四角回纹只作角饰、不连成整页内框；外缘与纸面硬边相接，无渐变、无渗色、无阴影；外缘是材质收口，不是描边线。
- 与 `make ui-wireframe PAGE=game` 的分区矩形对照，只看材质过渡。

## 6. 出图记录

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
