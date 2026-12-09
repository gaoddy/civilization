# default 页面背景

> 状态：已实现
> 范围：默认包 9 个页面的外层氛围图与内容区结构框架图的任务 prompt、分区位置与筛选规则。对局页底图见 [game/surface.md](../game/surface.md)；运行时取图见[纹理登记册](../../../../textures.md) §1.1、§1.2。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop / pad / phone |
| 成品尺寸 | 氛围图 512×512；结构框架桌面/平板 1280×720，手机大厅与对局 960×540 |
| 出图画布 | 氛围图 `1:1`、`quality=2K`；结构框架 `16:9`、`quality=2K`（2816×1584） |
| 内容位置 | 见 §3 分区表；重出后按 `make ui-wireframe PAGE=<页面>` 的实测矩形核对 |
| 绿幕/拼图 | 不用绿幕，整张出图，不拼版 |
| 成品路径 | `client/assets/{desktop,pad,phone}/ui/bg/bg_<page>.png` 与 `bg_<page>_surface.png` |
| 后处理 | `sips -z <高> <宽>` 不裁切；`make asset-compress`、`make client-import` |
| 状态 | 已生成（2026-11-27） |

## 1. 外层氛围背景

模板（`{hint}` 按页面替换）：

```text
Seamless ambient texture, square, outermost background layer of a dark strategy game. Deep indigo navy vellum (#070d18 to #0e1c30) with very faint watercolor staining and fine aged-paper grain. Only tiny scattered dim star specks and extremely subtle constellation hairlines at very low contrast, evenly distributed across the ENTIRE surface. Theme hint, very faint: {hint}. Absolutely no compass rose, no border, no frame, no emblem, no large object, no horizon, no directional structure, no corner decorations, no bright spots, no focal point, no vignette. Uniform brightness and detail everywhere so any crop from any position looks the same. No text, no letters, no symbols.
```

| 页面 | `{hint}` |
| --- | --- |
| 登录 | `a single morning star low above the mist` |
| 大厅 | `the North Star` |
| 房间等待区 | `the Orion constellation` |
| 对局 | `the Sirius star with a small hunting dog constellation` |
| 结算 | `the Libra scales constellation` |
| 卡牌图鉴 | `the Lyra constellation` |
| 排行榜 | `the Orion belt` |
| 个人主页 | `the Cassiopeia constellation` |
| 账号 | `the Southern Cross` |

## 2. 结构框架

模板（`{layout}` 按页面替换）：

```text
Flat page background for a dark strategy game menu, exact 16:9 composition. Deep indigo navy nautical chart paper (#0a1524 to #122a42), faint engraved latitude and longitude grid across the whole surface, thin muted cyan and antique gold hairlines, subtle watercolor staining, aged paper texture. LAYOUT, strictly observed: {layout} A few tiny constellation dots and small engraved compass motifs tucked into empty corners. Very low contrast everywhere, muted, quiet. NO text, NO letters, NO numbers, NO characters, NO creatures, NO UI buttons, NO icons, NO bright highlights, NO glowing center, NO vignette. The artwork must read as a quiet structural frame behind dense UI.
```

| 页面 | `{layout}` |
| --- | --- |
| 登录 | `one vertical framed panel occupying the central 34 percent of the width and 50 percent of the height, perfectly centred; one thin ornamental horizontal rule across the top 6 percent of the height; the rest stays empty star chart.` |
| 大厅 | `one large empty framed area occupying the left 66 percent of the width and the full height, with a thin double gold rule around it; one narrow vertical column on the right 30 percent of the width, divided by thin gold rules into four stacked rectangles of unequal height; one thin horizontal band across the bottom 7 percent of the height, separated by a single gold rule.` |
| 房间等待区 | `a full-frame double gold border inset 1.5 percent from the edges; inside it one horizontal band across the top 8 percent of the height; a grid of eight equal rectangles, four columns by two rows, occupying the middle 60 percent of the height; one horizontal band across the bottom 11 percent of the height.` |
| 结算 | `one vertical framed panel occupying the central 60 percent of the width and 86 percent of the height, perfectly centred; three thin horizontal rules divide its interior into a short header, a large middle area and a short footer.` |
| 卡牌图鉴 | `one horizontal band across the top 6 percent of the height, separated by a single gold rule; the entire remaining area below is one large open framed region.` |
| 排行榜 | `one horizontal band across the top 6 percent of the height; below it a thin status strip of 3 percent of the height; then one large open framed region down to the bottom.` |
| 个人主页 | `one horizontal band across the top 6 percent of the height; below it a thin strip of 3 percent; then one large open framed region down to the bottom.` |
| 账号 | `one horizontal band across the top 6 percent of the height; below it a tall centred form column occupying the central 62 percent of the width, with faint horizontal guide rules every 12 percent of its height; empty margins on both sides.` |
| 对局 | 见 [game/surface.md](../game/surface.md)，独立全文，不套用本模板 |

大厅手机档位（960×540）单独出图，`{layout}` 为：

```text
no outer margin, the frame runs to the edges; one large empty framed area occupying the left 70 percent of the width from the very top to 90 percent of the height; one vertical column on the right 30 percent of the width, divided by thin gold rules into four stacked rectangles; one thin horizontal band across the bottom 8 percent of the height spanning the full width.
```

## 3. 分区位置

结构框架的分区边界取页面真实控件矩形；比例按下表，重出后与 `output/wireframes/<page>.json` 对照。

| 页面 | 外层母题 | 内层分区 |
| --- | --- | --- |
| 登录 | 晨星与薄雾 | 中央 34% 宽竖框 + 顶部横饰 |
| 大厅 | 北极星 | 左 66% 大框 + 右 30% 四段 + 底 7% 操作条 |
| 房间等待区 | 猎户座 | 顶部 8% 状态条 + 4×2 座位矩阵 + 底部 11% 操作条 |
| 对局 | 天狼星与猎犬座 | 见 [game/surface.md](../game/surface.md) |
| 结算 | 天秤座 | 中央 60% 宽竖框，内部分头/身/尾三段 |
| 卡牌图鉴 | 天琴座 | 顶部 6% 工具条 + 整块网格区 |
| 排行榜 | 猎户腰带 | 顶部 6% 头部 + 3% 状态条 + 列表区 |
| 个人主页 | 仙后座 | 顶部 6% 头部 + 3% 状态条 + 内容区 |
| 账号 | 南十字 | 顶部 6% 头部 + 中央 62% 表单列 |

## 4. 筛选

1. 外层图逐张检查：无主体、无边框、无罗盘、四角亮度一致；出现边缘主体时重出。
2. 内层图与 `make ui-wireframe PAGE=<页面>` 的实测矩形对照，偏差超过约 2% 时重出或调整比例。
3. 线框图 PNG 与设计画布 1:1（桌面/平板 1280×720，手机 960×540），可直接与内层图叠加；线框只画 `PageSurface` 占位层，不嵌入原图。
4. 出图后执行 `make asset-compress` 与 `make client-import`；三个平台目录是独立副本，替换一份不会自动同步。

## 5. 已知偏差

- 排行榜内层图多出一条约 15% 高度处的装饰横线，落在列表区上部；重出时应收紧「top 6 percent + 3 percent」的表述。
- 卡牌图鉴、账号的内层图在底角有小型装饰框，属可接受的点缀。
- 大厅桌面内层图（目测）：左侧大框比控件区整体内缩约 3pp，右列比控件窄约 1–2pp，底部没有单独横条；重出时收紧「left 66 percent」与「bottom 7 percent」。
- 大厅手机档位与对局页按设备档位单独取图；其余页面在 960×540 下由 1280×720 等比缩放，分区比例偏差约 1% 以内，未单独出图。
