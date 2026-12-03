# 页面背景出图记录

> 状态：已实现
> 范围：9 个页面的外层氛围图与内容区结构框架图的提示词、参数、后处理与已知偏差。素材规格与使用位置见[客户端图片素材索引](image-asset-index.md) §2.1.1，槽位与取用入口见[纹理登记册](textures.md) §1.1、§1.2。

## 1. 出图参数

| 项 | 取值 |
| --- | --- |
| 服务 | EvoLink CLI，模型 `doubao-seedream-5.5` |
| 外层氛围图 | `size=1:1`、`quality=2K`，出图后缩放到 512×512 |
| 结构框架图 | `size=16:9`、`quality=2K`，出图后缩放到 1280×720；大厅与对局的手机档位缩放到 960×540 |
| 出图日期 | 2026-11-27 |
| 单张成本 | 约 $0.028 |

AI 出图不可确定性复现，成品 PNG 即真源。重出时按下列提示词原文提交，再按 §4 筛选与对齐。

## 2. 外层氛围背景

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

## 3. 结构框架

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
| 对局（桌面） | 见 §3.1，提示词为独立全文，不套用模板抬头与尾句 |
| 对局（手机） | 见 §3.1，960×540 同构重排，独立出图 |

大厅手机档位（960×540）单独出图，`{layout}` 为：

```text
no outer margin, the frame runs to the edges; one large empty framed area occupying the left 70 percent of the width from the very top to 90 percent of the height; one vertical column on the right 30 percent of the width, divided by thin gold rules into four stacked rectangles; one thin horizontal band across the bottom 8 percent of the height spanning the full width.
```

### 3.1 对局页分区材质（桌面 / 平板 / 手机）

2026-12-03 起，对局页改为「背景图只提供各分区内部材质，分区线由控件绘制」：图内不得出现边框、矩形内框、纸边或直线分隔；分区线由 `client/pages/game/game_zone_rules.gd` 按相邻控件的实际矩形绘制。三个平台分别出图（平板不再复制桌面图），同一批提交。

生成参数：`doubao-seedream-5.5`，`16:9`，`2K`（输出 2816×1584），提示词三张均低于 2000 字符。桌面/平板缩放到 1280×720，手机缩放到 960×540，都用 `sips -z` 不裁切。

桌面（`client/assets/desktop/ui/bg/bg_game_surface.png`，1280×720）：

```text
Flat orthographic top-down background for a dark grand-strategy board game, exact 16:9, no perspective. The artwork bleeds off all four edges: a grand-strategy sand table carved over an aged parchment war map, an antique brass compass rose, an indigo star chart, and a rolled parchment apron at the bottom. Deep nocturnal palette, subdued and quiet: near-black indigo #0a1018, shadowed umber parchment #221a12 to #3b2e1f, muted olive-sand relief #3a3223, dim teal water #163038, muted antique gold and pale cyan accents, dry ink washes. ABSOLUTELY NO borders, no frame, no rectangle outline, no inset line, no paper edge, no sheet corner, no straight rule, no seam, no text, no letters, no numbers, no UI, no icons, no buildings, no tents, no camps, no roads, no bridges, no lamps, no creatures, no people, no bright glow, no heavy vignette. Horizontal bands blend with soft feathered edges. Bands by height percent: 0-2 dark night sky with sparse stars; 2-14 blank parchment supply ledger, ink-wash stains only, unmarked and empty; 14-34 shallow sand-table market terrace, empty low relief; 35-41 painted river crossing the full width, muddy banks, faint reflections; 42-62 the main sand table, contour ridges, low hills, sparse tiny forests, the brass compass rose; 63-75 indigo star-chart band, constellations and chart arcs in hairline strokes; 76-99 rolled parchment scroll apron, soft curl shadows. Everything low-luminance and quiet, dark enough for bright cards and white text on top.
```

平板（`client/assets/pad/ui/bg/bg_game_surface.png`，1280×720；构图与桌面同构，材质更暖、纹样更疏）：

```text
Flat orthographic top-down background for a dark grand-strategy board game, exact 16:9, no perspective. The artwork bleeds off all four edges: a grand-strategy sand table carved over an aged parchment war map, an antique brass compass rose, an indigo star chart, and a rolled parchment apron at the bottom. Tablet variant: warmer parchment, broader calmer motifs, fewer fine hairlines for arm's-length reading. Deep nocturnal palette, subdued and quiet: near-black indigo #0a1018, shadowed umber parchment #241b12 to #3d2f20, muted olive-sand relief #3b3324, dim teal water #17353b, muted antique gold and pale cyan accents, dry ink washes. ABSOLUTELY NO borders, no frame, no rectangle outline, no inset line, no paper edge, no sheet corner, no straight rule, no seam, no text, no letters, no numbers, no UI, no icons, no buildings, no tents, no camps, no roads, no bridges, no lamps, no creatures, no people, no bright glow, no heavy vignette. Horizontal bands blend with soft feathered edges. Bands by height percent: 0-2 dark night sky with sparse stars; 2-14 blank parchment supply ledger, faint ink-wash stains, unmarked and empty; 14-34 shallow sand-table market terrace, empty low relief; 35-41 painted river crossing the full width, muddy banks; 42-62 the main sand table, contour ridges, low hills, sparse tiny forests, the brass compass rose; 63-75 indigo star-chart band, constellations and chart arcs in hairline strokes; 76-99 rolled parchment scroll apron, soft curl shadows. Everything low-luminance and quiet, dark enough for bright cards and white text on top.
```

手机（`client/assets/phone/ui/bg/bg_game_surface.png`，960×540；顶栏夜空压到 4%，商店区从 9% 起）：

```text
Flat orthographic top-down background for a dark grand-strategy board game, exact 16:9, no perspective. The artwork bleeds off all four edges: a compact grand-strategy sand table carved over an aged parchment war map, an antique brass compass rose, an indigo star chart, and a rolled parchment apron at the bottom. Deep nocturnal palette, subdued and quiet: near-black indigo #0a1018, shadowed umber parchment #221a12 to #3b2e1f, muted olive-sand relief #3a3223, dim teal water #163038, muted antique gold and pale cyan accents, dry ink washes. ABSOLUTELY NO borders, no frame, no rectangle outline, no inset line, no paper edge, no sheet corner, no straight rule, no seam, no text, no letters, no numbers, no UI, no icons, no buildings, no tents, no camps, no roads, no bridges, no lamps, no creatures, no people, no bright glow, no heavy vignette. Horizontal bands blend with soft feathered edges. Bands by height percent: 0-4 dark night sky with sparse stars; 4-22 blank parchment supply ledger, ink-wash stains only, unmarked and empty; 22-41 shallow sand-table market terrace, empty low relief; 42-47 painted river crossing the full width, muddy banks; 48-67 the main sand table, contour ridges, low hills, sparse tiny forests, a small brass compass rose; 68-82 indigo star-chart band, constellations and chart arcs in hairline strokes; 82-99 rolled parchment scroll apron, soft curl shadows. Everything low-luminance and quiet, dark enough for bright cards and white text on top.
```

## 4. 后处理与筛选

1. 下载原图后用 `sips -z <高> <宽>` 缩放到目标尺寸，不裁切。
2. 外层图逐张检查：无主体、无边框、无罗盘、四角亮度一致；出现边缘主体时重出。对局页例外：罗盘是大战略沙盘的指定元素，允许出现，但仍不得有边框、纸边或建筑。
3. 内层图与 `make ui-wireframe PAGE=<页面>` 的实测矩形对照，偏差超过约 2% 时重出或在提示词中调整比例；用 `make ui-preview PAGE=<页面>` 看真实窗口。线框图 PNG 与设计画布 1:1（桌面/平板 1280×720，手机 960×540），可直接与内层图叠加；线框只画 `PageSurface` 占位层，不嵌入原图。对局页的分区线不参与比对：它由 `GameZoneRules` 从控件矩形实时绘制，图只负责分区内的材质过渡。
4. 出图后执行 `make asset-compress` 与 `make client-import`，`.import`/`.md5` 由压缩工具生成，不手改。成品图按平台放到 `client/assets/{desktop,phone,pad}/ui/bg/`；三个目录是独立副本，替换一份不会自动同步。

## 5. 已知偏差

- 排行榜内层图多出一条约 15% 高度处的装饰横线，落在列表区上部；不影响操作，但重出时应收紧「top 6 percent + 3 percent」的表述。
- 卡牌图鉴、账号的内层图在底角有小型装饰框，属可接受的点缀。
- 大厅桌面内层图（目测，未做像素测量）：左侧大框比控件区整体内缩约 3pp，右列比控件窄约 1–2pp，底部没有单独的横条；重出时应收紧「left 66 percent」与「bottom 7 percent」两处表述。
- 大厅手机档位与对局页按设备档位单独取图；其余页面在 960×540 下由 1280×720 等比缩放，分区比例偏差约 1% 以内，未单独出图。
- 对局页三张均已去掉外框与矩形内框；分区线由 `GameZoneRules` 绘制，以下只记录材质过渡的位置。桌面与平板顶部仍保留一条羊皮纸上沿的纸张边缘（约 8%），落在夜空与商店区顶部之间，不落在任何分区线上；重出时若要彻底去掉，需把「夜空」从提示词的带区列表中删掉。
- 对局桌面图（1280×720，目测）：夜空压在 0–8%，高出售区顶边 1.7%；羊皮纸下沿约 21%，落在商店区内部、商店卡背后；河道约 36–42%，与 RecruitRiver 35.3–41.4% 基本重合；棋盘带 42–66% 与 BoardPanel 42.2–62.5% 上沿对齐、下沿多出约 3.5pp；星图带 64–80%，与 HeroRow 63.6–75.3% 上沿对齐、下沿多出约 5pp；底部卷轴约 78–99%，与 HandStrip 76.4–98.9% 基本重合。右侧另有 2 枚、棋盘左侧 1 枚罗盘玫瑰，属允许元素。
- 对局平板图（1280×720，目测）：夜空 0–8%，羊皮纸 8–19%，台地 19–36%，河道 36–45%，沙盘 45–65%，星图 65–82%，卷轴 82–100%；与桌面档位分区相比，河道下沿高约 3.6pp、棋盘下沿高约 2.5pp、手牌区上沿的卷轴起点低约 5.6pp，其余边界在 2pp 内。
- 对局手机图（960×540，目测）：夜空 0–7%，羊皮纸 7–22%，台地 22–41%，河道 41–47%，沙盘 47–67%，星图 67–80%，卷轴 80–100%；台地、河道、沙盘与 ShopPanel/RecruitRiver/BoardPanel 的边界基本重合（偏差 ≤1pp），星图下沿比 HeroRow 下沿高约 1.7pp，卷轴起点比手牌区上沿低约 2.4pp；顶栏夜空与商店区顶边 9.4% 相差约 2.4pp。材质带边界较硬，与控制线重合处视为同一条线。
