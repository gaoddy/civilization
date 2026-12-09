# greece_marble 对局分区材质

> 状态：已实现
> 范围：古希腊包对局页底图（桌面/平板/手机）的任务 prompt 与座位栏框合成。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop / pad / phone |
| 成品尺寸 | 桌面/平板 1280×720；手机 960×540 |
| 出图画布 | `16:9`、`quality=2K`（2816×1584） |
| 内容位置 | 整张为一整块连续石面，材质直通顶部与底部，无夜空、无深色带；棋盘、英雄行与手牌区干净 |
| 绿幕/拼图 | 不用绿幕，整张出图；座位栏框单独合成 |
| 成品路径 | `client/assets/packs/greece_marble/{desktop,pad,phone}/ui/bg/bg_game_surface.png` |
| 后处理 | `sips -z` 不裁切；合成座位栏框；`make asset-compress`、`make client-import` |
| 状态 | 现有图为旧版（2026-12-09，带顶部夜空）；prompt 已改为材质直通顶部，待重出 |

## 1. 桌面（1280×720）

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective, ancient Greek marble dialect. A broad sheet of pale grey-beige marble (#d9d3c6 to #c6bfae) fills almost the whole image: one continuous polished stone page with faint veining and shallow carved relief, no page frame, no inset rectangle, no fold line, no horizontal band, no band boundaries anywhere. The marble fills the full image from the very top edge to the bottom edge in one uninterrupted surface: no sky, no night sky, no star field, no dark band or border along the top. Palette: deep Aegean #0c1a1e, pale marble #d9d3c6 to #c6bfae, bronze-gold, muted ivory. The marble is smooth and even, fresh rather than weathered, no cracks, no stains, no blotches, no dark wear, no broken edges, only extremely faint veining and a few thin bronze hairlines; no temple, no columns, no steps, no hills, no trees, no rocks, no relief, no objects. Rolled papyrus ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width, curled around bronze rods. Decoration only in outer margins: faint temple silhouettes, Greek-key meander, tiny gold stars and faint ink specks. NO sky, no night sky, no star field, no dark band, no horizontal band, no river, no water strip, no wall, no steps, no page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

## 2. 平板（1280×720）

同一 prompt 追加 `Tablet variant: broader calmer motifs, fewer fine veins.`；石面可略暖至 `#dcd7cb`。

## 3. 手机（960×540）

材质直通顶部，三档 prompt 内容一致，仅画布尺寸不同；重出时把 `no page border` 写得更具体，避免残框。

## 4. 座位栏框合成

- 图层：`docs/current/technical/client/seat-frames/greece_marble.png`，88×700 RGBA。
- 桌面/平板贴 `(16,12)`；手机纵向缩放到 88×530 贴 `(6,6)`。
- 框两侧柱各 12px、中间内板 64px；`PlayersPanel` 为透明面板。
- 重出底图时先贴框再压缩，不重新生成框。

## 5. 筛选

- 棋盘、英雄行与手牌区无神殿、柱廊、回纹、卷轴主体与污渍。
- 整张整块连续，顶部无天空、无深色装饰带，禁止横贯装饰带。
- 与 `make ui-wireframe PAGE=game` 的分区矩形对照，只看材质过渡。
