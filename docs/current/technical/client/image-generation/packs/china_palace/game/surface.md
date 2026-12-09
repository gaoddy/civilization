# china_palace 对局分区材质

> 状态：已实现
> 范围：宫阙包对局页底图（桌面/平板/手机）的任务 prompt 与座位栏框合成。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop / pad / phone |
| 成品尺寸 | 桌面/平板 1280×720；手机 960×540 |
| 出图画布 | 每包 1 张 `16:9`、`quality=2K`（2816×1584）；三端由同一张缩放 |
| 内容位置 | 整张为一整块连续纸面，材质直通顶部与底部，无夜空、无深色带；棋盘、英雄行与手牌区干净 |
| 绿幕/拼图 | 不用绿幕，整张出图；座位栏框单独合成 |
| 成品路径 | `client/assets/packs/china_palace/{desktop,pad,phone}/ui/bg/bg_game_surface.png` |
| 后处理 | `sips -z` 不裁切；合成座位栏框；`make asset-compress`、`make client-import` |
| 状态 | 已生成（2026-12-10 第四轮：材质直通顶部，三端由同一张缩放） |

## 1. 桌面（1280×720）

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective, imperial Chinese palace dialect. A broad sheet of warm beige palace paper (#d9c9a8) fills almost the whole image: one continuous painted page with fine fibres and a faint vermilion wash, no page frame, no inset rectangle, no fold line, no horizontal band, no band boundaries anywhere. The paper fills the full image from the very top edge to the bottom edge in one uninterrupted surface: no sky, no night sky, no star field, no dark band or border along the top. Palette: deep brown-black #1d100d, warm beige paper #d9c9a8, deep vermilion red, muted gold. The paper is smooth and even, fresh rather than aged, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin gold hairlines; no palace, no walls, no gates, no hills, no trees, no rocks, no relief, no objects. Rolled paper ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width, curled around deep vermilion red lacquer rods. Decoration only in outer margins: distant palace roof silhouettes, gold key-fret filigree, tiny gold stars and faint ink specks. NO sky, no night sky, no star field, no dark band, no horizontal band, no river, no water strip, no wall, no crenellation, no watchtower, no steps, no page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

## 2. 平板（1280×720）

与桌面同一张缩放，不再单独出图，也不再追加平板变体。

## 3. 手机（960×540）

与桌面同一张，缩放到 960×540。

## 4. 座位栏框合成

- 图层：`docs/current/technical/client/seat-frames/china_palace.png`，88×700 RGBA。
- 桌面/平板贴 `(16,12)`；手机纵向缩放到 88×530 贴 `(6,6)`。
- 框两侧柱各 12px、中间内板 64px；`PlayersPanel` 为透明面板。
- 重出底图时先贴框再压缩，不重新生成框。

## 5. 筛选

- 棋盘、英雄行与手牌区无宫阙、回纹、树木、卷轴主体与污渍。
- 整张整块连续，顶部无天空、无深色装饰带，禁止横贯装饰带。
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
