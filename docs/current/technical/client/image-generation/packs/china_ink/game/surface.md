# china_ink 对局分区材质

> 状态：已实现
> 范围：水墨包对局页底图（桌面/平板/手机）的任务 prompt 与座位栏框合成。河道见 [hud/tasks.md](../hud/tasks.md)；卷轴见 [hand-scroll.md](hand-scroll.md)。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop / pad / phone |
| 成品尺寸 | 桌面/平板 1280×720；手机 960×540 |
| 出图画布 | 每包 1 张 `16:9`、`quality=2K`（2816×1584）；三端由同一张缩放 |
| 内容位置 | 整张为一整块连续宣纸，四边等宽材质外缘（约 2.5% 画幅），无夜空、无深色带；棋盘、英雄行与手牌区干净 |
| 绿幕/拼图 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪；座位栏框单独合成 |
| 成品路径 | `client/assets/packs/china_ink/{desktop,pad,phone}/ui/bg/bg_game_surface.png` |
| 后处理 | `sips -z` 不裁切；合成座位栏框；`make asset-compress`、`make client-import` |
| 状态 | 现有图为旧版（2026-12-09，带顶部夜空、无外缘）；prompt 已改为四边等宽外缘，待重出 |

## 1. 桌面（1280×720）

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective, Chinese ink-wash dialect. The image is one wide rectangular game board seen straight on, filling the frame to every edge. The board has a raised outer rim on all four sides: a dark ink-blue silk mounting band about 2.5 percent of the image width, identical in width and tone on the top, bottom, left and right edges, mirrored horizontally and vertically, its own outer contour on the image edge. The rim is one step darker and slightly desaturated compared with the field. The boundary between the rim and the field is a clean hard edge: the rim colour stops abruptly at the xuan paper and the two surfaces do not blend — no gradient, no soft transition, no colour bleed, no glow, no shadow spreading from the rim into the paper; the edge is never a drawn line and never a highlight. Inside the rim a broad sheet of cold pale grey xuan paper (#d6d0c2) fills the rest of the image: one continuous painted page with soft black ink wash and visible paper fibres, no inset rectangle, no inner frame, no fold line, no second boundary. Palette: ink-blue black #12191d, cold grey xuan paper #d6d0c2, soft black ink, muted gold, tiny cinnabar red. The paper is smooth and even, fresh rather than aged, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin brush hairlines; no compass, no hills, no trees, no rocks, no relief, no objects. Rolled paper ends only at the two bottom corners, each no wider than 8 percent of the width, lying entirely inside the frame with a strip of flat paper between each rolled end and the bottom rim, curled around dark aged wood rods; the bottom rim stays continuous and is never covered by the rolls. Decoration only just inside the rim, away from it: faint distant ink-wash mountains, tiny gold stars, ink specks and one small cinnabar seal. NO sky, no night sky, no star field, no horizontal band, no band other than the outer rim, no river, no water strip, no wall, no crenellation, no watchtower, no steps, no inner rectangle, no second frame, no corner ornament, no single-side shadow, no drop shadow, no bevel highlight, no glow, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

## 2. 平板（1280×720）

与桌面同一张缩放，不再单独出图，也不再追加平板变体。

## 3. 手机（960×540）

与桌面同一张，缩放到 960×540。

## 4. 座位栏框合成

- 图层：`docs/current/technical/client/seat-frames/china_ink.png`，88×700 RGBA。
- 桌面/平板贴 `(16,12)`；手机纵向缩放到 88×530 贴 `(6,6)`。
- 框两侧柱各 12px、中间内板 64px；`PlayersPanel` 为透明面板。
- 重出底图时先贴框再压缩，不重新生成框。
- 桌面卷轴足迹 `(108,544)–(1272,720)` 含底边外缘一段：卷轴从底图裁出后外缘随卷轴移动，展开动画（0.55s）期间可见；底图补面时底边外缘不补，保证卷轴移开处仍有外缘。

## 5. 筛选

- 棋盘、英雄行与手牌区无远山、印章、树木、卷轴主体与污渍；装饰只留在外缘内侧，不压外缘。
- 整张整块连续，除四边外缘外无天空、无深色装饰带，禁止横贯装饰带。
- 外缘四边视觉等宽（1280 下 30–36px），无单边暗边、无斜面高光；外缘与纸面硬边相接，无渐变、无渗色、无阴影；外缘是材质收口，不是描边线。
- 与 `make ui-wireframe PAGE=game` 的分区矩形对照，只看材质过渡。
