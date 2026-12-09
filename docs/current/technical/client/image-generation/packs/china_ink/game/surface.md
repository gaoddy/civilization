# china_ink 对局分区材质

> 状态：已实现
> 范围：水墨包对局页底图（桌面/平板/手机）的任务 prompt 与座位栏框合成。河道见 [hud/tasks.md](../hud/tasks.md)；卷轴见 [hand-scroll.md](hand-scroll.md)。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop / pad / phone |
| 成品尺寸 | 桌面/平板 1280×720；手机 960×540 |
| 出图画布 | `16:9`、`quality=2K`（2816×1584） |
| 内容位置 | 顶部夜空桌面/平板 8%、手机 6%；其余一整块连续宣纸；棋盘、英雄行与手牌区干净 |
| 绿幕/拼图 | 不用绿幕，整张出图；座位栏框单独合成 |
| 成品路径 | `client/assets/packs/china_ink/{desktop,pad,phone}/ui/bg/bg_game_surface.png` |
| 后处理 | `sips -z` 不裁切；合成座位栏框；`make asset-compress`、`make client-import` |
| 状态 | 已生成（2026-12-09） |

## 1. 桌面（1280×720）

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective, Chinese ink-wash dialect. A broad sheet of cold pale grey xuan paper (#d6d0c2) fills almost the whole image: one continuous painted page with soft black ink wash and visible paper fibres, no page frame, no inset rectangle, no fold line, no horizontal band, no band boundaries anywhere. Only a narrow strip of deep ink-blue black night sky (#12191d) with the twenty-eight Chinese lunar mansions, tiny muted gold stars and faint chart arcs runs along the very top edge, 8 percent of the height; xuan paper begins at 8 percent and covers everything below in one uninterrupted surface. Palette: ink-blue black #12191d, cold grey xuan paper #d6d0c2, soft black ink, muted gold, tiny cinnabar red. The paper is smooth and even, fresh rather than aged, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin brush hairlines; no compass, no hills, no trees, no rocks, no relief, no objects. Rolled paper ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width, curled around dark aged wood rods. Decoration only in outer margins: faint distant ink-wash mountains, tiny gold stars, ink specks and one small cinnabar seal. NO horizontal band, no river, no water strip, no wall, no crenellation, no watchtower, no steps, no page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

## 2. 平板（1280×720）

同一 prompt 追加 `Tablet variant: broader ink wash, calmer motifs, fewer fine hairlines.`；纸面可略暖至 `#d9d3c5`。

## 3. 手机（960×540）

同一 prompt 把夜空比例改为 6 percent，其余不变。

## 4. 座位栏框合成

- 图层：`docs/current/technical/client/seat-frames/china_ink.png`，88×700 RGBA。
- 桌面/平板贴 `(16,12)`；手机纵向缩放到 88×530 贴 `(6,6)`。
- 框两侧柱各 12px、中间内板 64px；`PlayersPanel` 为透明面板。
- 重出底图时先贴框再压缩，不重新生成框。

## 5. 筛选

- 棋盘、英雄行与手牌区无远山、印章、树木、卷轴主体与污渍。
- 夜空以下整块连续，禁止横贯装饰带。
- 与 `make ui-wireframe PAGE=game` 的分区矩形对照，只看材质过渡。
