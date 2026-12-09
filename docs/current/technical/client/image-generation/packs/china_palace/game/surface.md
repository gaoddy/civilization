# china_palace 对局分区材质

> 状态：已实现
> 范围：宫阙包对局页底图（桌面/平板/手机）的任务 prompt 与座位栏框合成。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop / pad / phone |
| 成品尺寸 | 桌面/平板 1280×720；手机 960×540 |
| 出图画布 | `16:9`、`quality=2K`（2816×1584） |
| 内容位置 | 顶部夜空桌面/平板 8%、手机 6%；其余一整块连续纸面；棋盘、英雄行与手牌区干净 |
| 绿幕/拼图 | 不用绿幕，整张出图；座位栏框单独合成 |
| 成品路径 | `client/assets/packs/china_palace/{desktop,pad,phone}/ui/bg/bg_game_surface.png` |
| 后处理 | `sips -z` 不裁切；合成座位栏框；`make asset-compress`、`make client-import` |
| 状态 | 已生成（2026-12-10 第三轮重出） |

## 1. 桌面（1280×720）

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective, imperial Chinese palace dialect. A broad sheet of warm beige palace paper (#d9c9a8) fills almost the whole image: one continuous painted page with fine fibres and a faint vermilion wash, no page frame, no inset rectangle, no fold line, no horizontal band, no band boundaries anywhere. Only a narrow strip of deep warm brown-black night sky (#1d100d) with the twenty-eight Chinese lunar mansions, tiny muted gold stars and faint chart arcs runs along the very top edge, 8 percent of the height; paper begins at 8 percent and covers everything below in one uninterrupted surface. Palette: deep brown-black #1d100d, warm beige paper #d9c9a8, deep vermilion red, muted gold. The paper is smooth and even, fresh rather than aged, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin gold hairlines; no palace, no walls, no gates, no hills, no trees, no rocks, no relief, no objects. Rolled paper ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width, curled around deep vermilion red lacquer rods. Decoration only in outer margins: distant palace roof silhouettes, gold key-fret filigree, tiny gold stars and faint ink specks. NO horizontal band, no river, no water strip, no wall, no crenellation, no watchtower, no steps, no page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

## 2. 平板（1280×720）

同一 prompt 追加 `Tablet variant: broader calmer motifs, fewer fine hairlines.`；纸面略暖至 `#dccdaa`。

## 3. 手机（960×540）

同一 prompt 把夜空比例改为 6 percent，其余不变。

## 4. 座位栏框合成

- 图层：`docs/current/technical/client/seat-frames/china_palace.png`，88×700 RGBA。
- 桌面/平板贴 `(16,12)`；手机纵向缩放到 88×530 贴 `(6,6)`。
- 框两侧柱各 12px、中间内板 64px；`PlayersPanel` 为透明面板。
- 重出底图时先贴框再压缩，不重新生成框。

## 5. 筛选

- 棋盘、英雄行与手牌区无宫阙、回纹、树木、卷轴主体与污渍。
- 夜空以下整块连续，禁止横贯装饰带。
- 与 `make ui-wireframe PAGE=game` 的分区矩形对照，只看材质过渡。

## 6. 出图记录

2026-12-10 用 EvoLink `doubao-seedream-5.5` 重出三档，`size 16:9`、`quality 2K`（实测 2816×1584）、`output_format png`、`n 1`；每张结算 1.904 credits（≈$0.028）。

- quote：`54dee497-7743-4572-865f-cb4bf5a79f0d`
- desktop：`task-unified-1796841359-8x9bf6bk`（client request `cli-b54f0fd9-7211-440b-953a-00a7fcbfb768.00`）
- pad：`task-unified-1796841359-nwiqtce8`（`...768.01`）
- phone：`task-unified-1796841359-x9nhifxm`（`...768.02`）
- 后处理：`sips -z` 不裁切到 1280×720 / 960×540，复用现有座位栏框图层合成；手牌卷轴按足迹派生。
