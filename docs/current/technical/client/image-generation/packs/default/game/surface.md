# default 对局分区材质

> 状态：已实现
> 范围：默认包对局页底图（桌面/平板/手机）的任务 prompt、座位栏框合成与筛选。河道由 [hud/tasks.md](../hud/tasks.md) 单独生成；手牌卷轴见 [hand-scroll.md](hand-scroll.md)。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop / pad / phone |
| 成品尺寸 | 桌面/平板 1280×720；手机 960×540 |
| 出图画布 | `16:9`、`quality=2K`（2816×1584） |
| 内容位置 | 顶部夜空桌面/平板 8%、手机 6%；其余为一整块连续纸面；棋盘、英雄行与手牌区保持干净 |
| 绿幕/拼图 | 不用绿幕，整张出图；座位栏框单独合成 |
| 成品路径 | `client/assets/{desktop,pad,phone}/ui/bg/bg_game_surface.png` |
| 后处理 | `sips -z <高> <宽>` 不裁切；合成座位栏框；`make asset-compress`、`make client-import` |
| 状态 | 已生成（2026-12-09 第二轮，河道独立） |

## 1. 桌面（1280×720）

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. A broad sheet of warm parchment fills almost the whole image: one continuous painted page, no page frame, no inset rectangle, no fold line, no horizontal band, no band boundaries anywhere. Only a narrow strip of dark indigo night sky with constellations and fine chart arcs runs along the very top edge, 8 percent of the height, like a thin border of sky; parchment begins at 8 percent and covers everything below in one uninterrupted surface. Palette: indigo #0a1018, medium warm parchment #cdb488 to #b89a6d, olive-sand, muted gold. The parchment is smooth and even, fresh rather than aged, medium tone, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin hairlines; no compass, no hills, no trees, no rocks, no relief, no objects. Rolled parchment ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width, curled at the very edge. Decoration only in outer margins: tiny constellations, faint ink specks. NO horizontal band, no river, no water strip, no wall, no steps, no page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

## 2. 平板（1280×720）

在桌面 prompt 中保留全部约束，并追加一句 `Tablet variant: warmer parchment, broader calmer motifs, fewer fine hairlines.`；纸面改用 `#d2b98c` → `#bda272`。

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. A broad sheet of warm parchment fills almost the whole image: one continuous painted page, no page frame, no inset rectangle, no fold line, no horizontal band, no band boundaries anywhere. Only a narrow strip of dark indigo night sky with constellations and fine chart arcs runs along the very top edge, 8 percent of the height, like a thin border of sky; parchment begins at 8 percent and covers everything below in one uninterrupted surface. Tablet variant: warmer parchment, broader calmer motifs, fewer fine hairlines. Palette: indigo #0a1018, warm parchment #d2b98c to #bda272, olive-sand, muted gold. The parchment is smooth and even, fresh rather than aged, medium tone, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin hairlines; no compass, no hills, no trees, no rocks, no relief, no objects. Rolled parchment ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width, curled at the very edge. Decoration only in outer margins: tiny constellations, faint ink specks. NO horizontal band, no river, no water strip, no wall, no steps, no page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

## 3. 手机（960×540）

夜空收到 6%，其余与桌面同构。

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. A broad sheet of warm parchment fills almost the whole image: one continuous painted page, no page frame, no inset rectangle, no fold line, no horizontal band, no band boundaries anywhere. Only a narrow strip of dark indigo night sky with constellations and fine chart arcs runs along the very top edge, 6 percent of the height, like a thin border of sky; parchment begins at 6 percent and covers everything below in one uninterrupted surface. Palette: indigo #0a1018, medium warm parchment #cdb488 to #b89a6d, olive-sand, muted gold. The parchment is smooth and even, fresh rather than aged, medium tone, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin hairlines; no compass, no hills, no trees, no rocks, no relief, no objects. Rolled parchment ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width, curled at the very edge. Decoration only in outer margins: tiny constellations, faint ink specks. NO horizontal band, no river, no water strip, no wall, no steps, no page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

## 4. 座位栏框合成

- 图层：`docs/current/technical/client/seat-frames/default.png`，88×700 RGBA，不进客户端包。
- 桌面/平板贴 `(16,12)`；手机先把图层纵向缩放到 88×530，再贴 `(6,6)`。
- 框两侧柱各 12px、中间内板 64px，占满 `PlayersPanel` 矩形；`PlayersPanel` 本身为透明面板，只保留 12px 内边距。
- 重出底图时先贴框再压缩，不重新生成框。

## 5. 筛选

- 棋盘、英雄行与手牌三处内部无罗盘、丘陵、树木、卷轴与污渍；装饰只留在外缘与底部两角。
- 与 `make ui-wireframe PAGE=game` 的分区矩形对照，只看分区内的材质过渡，不画分区线。
- 古希腊包与宫阙包的已知残边见[资源包](../../README.md) §3。
