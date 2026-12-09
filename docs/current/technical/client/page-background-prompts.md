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

2026-12-09 起，对局页底图改为「整张干净羊皮纸 + 顶部窄夜空 + 水平直河道」：棋盘、英雄行与手牌统一为干净的中性羊皮纸，不做旧、无污渍、无撕裂边；星图收到顶部天空带；河道为水平直带。其余页面仍按 §3 生成。

左侧座位栏的围框不再交给整图生成，改为独立窄条素材按面板足迹合成：框占满 `PlayersPanel` 面板矩形——桌面/平板 `x 16–104, y 12–712`（88×700），手机 `x 6–94, y 6–536`（88×530）；两侧石柱各 12px、中间深色内板 64px。12px 恰好是面板 `transparent` 样式保留的内容内边距（`space-lg`），石柱因此落在内边距里、不被座位行覆盖；64px 内板与桌面/平板的座位行同宽，手机座位行 56px 居中于内板。框由上一版成品底图反推重排：裁出左石柱 / 内板 / 右石柱三段，各按目标宽度重画，整高垂直缩放（桌面/平板 677→700、手机 507→530）。框素材源图 `640×5760` 是临时产物、不入库，成品 PNG 即真源。

生成参数：`doubao-seedream-5.5`，`16:9`，`2K`（输出 2848×1600），提示词均低于 2000 字符；桌面/平板缩放到 1280×720，手机缩放到 960×540，都用 `sips -z` 不裁切。单张成本约 $0.028。

手牌区的完整羊皮卷轴同样单独出图后合成：`doubao-seedream-5.5`，`3072×512`，`2K`，估 $0.016。素材画在纯绿背景上，合成时按绿通道主导度抠 alpha（`d = g - max(r, b)`，过渡带 30–60，边缘去绿溢），再缩放到桌面 `x 108–1272, y 544–720`（1164×176）。卷轴中央纸面承托手牌卡（卡片 `566–712`），两端卷轴头约 22px；不新增控件、不改卡片尺寸与位置。平板与手机不合成卷轴；桌面成品已把卷轴拆成独立 `bg_hand_scroll.png`，底图对应区域补成干净纸面，开局由 `GameHandScroll` 从中心向两侧展开。

```text
One complete horizontal parchment scroll, fully unrolled, front view, flat orthographic, no perspective. Two thick rolled parchment cylinders at the left and right ends, clearly rolled with visible spiral curls and small wooden axle ends; between them a continuous blank warm parchment sheet, empty and clean, smooth even tone. A thin rolled lip runs along the top and bottom edges of the sheet, slightly curled outward. The scroll is isolated on a flat uniform pure green background (#00ff00) that fills all margins; crisp clean cut-out edges, no shadow, no glow, no ground, no reflection. Palette: warm parchment #cdb488 to #b89a6d, muted olive-sand, faint dark ink shading only at the rolls and edges. No text, no letters, no numbers, no symbols, no writing, no seals, no figures, no creatures, no scenery, no columns, no architecture, no icons, no UI, no frame inside the sheet. Quiet, low-luminance, dark enough for bright cards and white text.
```

桌面底图（`client/assets/desktop/ui/bg/bg_game_surface.png`，1280×720）：

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. A broad sheet of warm parchment fills almost the whole image: one continuous painted page, no page frame, no inset rectangle, no fold line, band boundaries blend seamlessly. Only a narrow strip of dark indigo night sky with constellations and fine chart arcs runs along the very top edge, 8 percent of the height, like a thin border of sky; parchment begins at 8 percent and covers everything below. Palette: indigo #0a1018, medium warm parchment #cdb488 to #b89a6d, olive-sand, teal water #163038, muted gold. Bands by height percent: 8-34 medium warm parchment with very faint ink motifs, no tents, no pavilions, no stalls; 35-41 a straight horizontal river band, even dark teal water, straight parallel banks, no bends, no curves, no walls, no stairs, no bridges, no buildings, no reflections, no glints; 42-99 one continuous clean warm parchment surface, smooth and even, fresh rather than aged, medium tone, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin hairlines, no compass, no hills, no trees, no rocks, no relief, no objects. Rolled parchment ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width, curled at the very edge. Decoration only in outer margins: tiny constellations, faint ink specks. NO page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

平板底图（`client/assets/pad/ui/bg/bg_game_surface.png`，1280×720；构图与桌面同构，追加一句风格差异）：

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. A broad sheet of warm parchment fills almost the whole image: one continuous painted page, no page frame, no inset rectangle, no fold line, band boundaries blend seamlessly. Only a narrow strip of dark indigo night sky with constellations and fine chart arcs runs along the very top edge, 8 percent of the height; parchment begins at 8 percent and covers everything below. Tablet variant: warmer parchment, broader calmer motifs, fewer fine hairlines. Palette: indigo #0a1018, medium warm parchment #cdb488 to #b89a6d, olive-sand, teal water #163038, muted gold. Bands by height percent: 8-34 medium warm parchment with very faint ink motifs, no tents, no pavilions, no stalls; 35-41 a straight horizontal river band, even dark teal water, straight parallel banks, no bends, no curves, no walls, no stairs, no bridges, no buildings, no reflections, no glints; 42-99 one continuous clean warm parchment surface, smooth and even, fresh rather than aged, medium tone, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin hairlines, no compass, no hills, no trees, no rocks, no relief, no objects. Rolled parchment ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width, curled at the very edge. Decoration only in outer margins: tiny constellations, faint ink specks. NO page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

手机底图（`client/assets/phone/ui/bg/bg_game_surface.png`，960×540；天空带 6%、河道 41–47%）：

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. A broad sheet of warm parchment fills almost the whole image: one continuous painted page, no page frame, no inset rectangle, no fold line, band boundaries blend seamlessly. Only a narrow strip of dark indigo night sky with constellations and fine chart arcs runs along the very top edge, 6 percent of the height; parchment begins at 6 percent and covers everything below. Palette: indigo #0a1018, medium warm parchment #cdb488 to #b89a6d, olive-sand, teal water #163038, muted gold. Bands by height percent: 6-41 medium warm parchment with very faint ink motifs, no tents, no pavilions, no stalls; 41-47 a straight horizontal river band, even dark teal water, straight parallel banks, no bends, no curves, no walls, no stairs, no bridges, no buildings, no reflections, no glints; 48-99 one continuous clean warm parchment surface, smooth and even, fresh rather than aged, medium tone, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin hairlines, no compass, no hills, no trees, no rocks, no relief, no objects. Rolled parchment ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width, curled at the very edge. Decoration only in outer margins: tiny constellations, faint ink specks. NO page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

座位栏框素材（临时生成，不入库；缩放后合成到三张底图）：

```text
Narrow vertical frame asset for a dark strategy game, front view, flat orthographic, no perspective. The image is extremely tall and narrow, like a single column page. Two weathered pale limestone pilasters with faint fluting run the full height along the left and right edges, with simple capitals and bases, like the columns of the Temple of Zeus at Olympia; a thin stone lintel joins them at the top and a stone base at the bottom. Between the pilasters a flat dark ink-wash parchment panel, empty and quiet. Muted, low-luminance, warm grey stone. The frame fills the image from edge to edge and is symmetrical. No text, no letters, no symbols, no figures, no creatures, no scenery, no bright glow, no outer background.
```

### 3.2 对局页资源包（水墨 / 宫阙 / 古希腊）

资源包与默认包共用分区比例，只替换材质方言；目录、切换与付费边界见[决策 0005](../../../decisions/0005-board-resource-packs.md)。当前免费包为 `china_ink`「宣纸水墨」、`china_palace`「朱砂宫阙」与 `greece_marble`「古希腊大理石神殿」。出图参数沿用 §3.1：`doubao-seedream-5.5`、`16:9`、`2K`（2816×1584），桌面/平板缩放到 1280×720、手机缩放到 960×540；氛围图用 `1:1`、`2K` 后缩到 512×512；单张约 $0.028。

两个中国风包的分区带是**长城带**：在默认包河道所在的同一水平区间内，以纯平面正交俯视画长城，只看见石板墙顶走道与上下两侧等距垛口，左右各一座平置的方形敌楼，不带城墙立面、侧墙、透视、等距投影与阴影纵深。顶部星空带改画**二十八宿**：二十八组星官以极细金线相连，按四象方位分组，金色与朱砂星点、极淡云纹；不画西式黄道十二宫、现代星座、随机星点与银河。水墨版的星图带允许带二十八宿名称小字，属「无文字」约束的刻意例外。两包差异只在纸面 palette 与外缘装饰：

- `china_ink`「宣纸水墨」：冷灰宣纸 + 淡墨远山 + 极小朱砂印，`#d6d0c2` 纸面、灰石长城、`#a63a2a` 朱砂；座位栏框为风化石灰木柱 + 深墨内板 + 云纹雕刻，卷轴为冷调宣纸 + 深木轴头。
- `china_palace`「朱砂宫阙」：暖米纸 + 远景宫阙剪影 + 金色回纹，`#d9c9a8` 纸面、灰石长城带淡金边、`#9e3b2e` 朱砂、`#c9a227` 金；框以故宫实景为参考（朱漆圆柱、金箍、彩画枋带、近黑朱红内板），卷轴为暖米绢帛 + 朱漆金箍轴头。

中国风包各出 6 张（1:1 氛围图 + 桌面/平板/手机分区材质），成品在 `client/assets/packs/china_ink/` 与 `client/assets/packs/china_palace/`；长城带实测约 35–47%，顶部为二十八宿星图，无内框与横贯装饰线。

希腊包的分区带是**神殿台基带**（stylobate），不是河道：在默认包河道所在的同一水平区间内，以纯平面正交俯视画三段横向石阶与浅刻回纹，左右各一枚平置圆形柱础（俯视为圆环 + 方形中心孔），不带柱身立面、透视、等距投影与阴影纵深。顶部星空带改画希腊神话星座：猎户座、大熊座、天琴座、仙后座、天蝎座等，极细金线与金色星点，不画黄道轮、现代星图、银河与文字。纸面为浅灰米色大理石，外缘只有极淡的神殿剪影浮雕、铜金细线与回纹。禁止整页边框、矩形内框、横贯装饰直线、柱身立面、雕像、人物与文字。

- 纸面/石材：`#d9d3c6`→`#c6bfae` 浅灰米大理石，淡灰石纹。
- 强调：`#8a6a3a` 青铜金细线；框内暗板为近黑青铜绿。
- 三端各自出图，不互相缩放替代；平板在 desktop prompt 中追加 `Tablet variant`，手机把夜空改为 6%、台基带改为 41–47%。

模型对百分比高度不敏感：首轮三张的夜空实测 11.3–14.6%、台基带落在 37–52%（手机 48–57%），与 `RecruitRiver` 错位。成品没有重出，而是对每张图做一次**逐行重映射**：夜空压到 8%（手机 6%），台基带压到 35.3–41.4%（手机 41.7–47.2%），带上下的大理石面按比例补偿拉伸。重映射后分带边界与默认包河道一致；副作用是台基带被纵向压扁（柱础变椭圆）、带外石纹纵向拉伸约 12–23%，浮雕与台基细节轻微变形。第二次重出（把「六分之一高度」「不得低于 41%」写进 prompt）仍落在 37–49% / 48–57%，未采用。

桌面（`1280×720`）：

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. Ancient Greek marble temple style. A broad sheet of pale warm marble fills almost the whole image: one continuous polished stone surface, faint grey veining, no page frame, no inset rectangle, no fold line, band boundaries blend seamlessly. Only a narrow strip of dark indigo night sky along the very top edge, 8 percent of the height, painted as a classical Greek star chart: a few mythological constellations drawn with extremely fine gold hairlines and small gold star dots (Orion, Ursa Major, Lyra, Cassiopeia, Scorpius), sparse and faint, no zodiac wheel, no modern star grid, no Milky Way, no text, no labels; marble begins at 8 percent and covers everything below. Palette: indigo #0a1018, pale marble #d9d3c6 to #c6bfae, warm limestone, muted bronze #8a6a3a, faint Aegean teal. Bands by height percent: 8-34 pale marble with extremely faint distant temple colonnade and pediment silhouettes, thin bronze hairlines, sparse meander motifs; 35-41 a straight horizontal temple stylobate band in pure flat orthographic top-down view like a flat map: three shallow continuous marble steps run perfectly horizontally across the full width, a faint carved Greek-key meander frieze along the middle step, and near the left and right ends one flat circular fluted column plinth seen from directly above, each a pale marble ring with a dark square center hole, completely flat and depthless, no columns in elevation, no capitals in perspective, no vertical faces, no isometric, no 3D, no shadow depth, no statues, no figures, no trees; 42-99 one continuous clean pale marble surface, smooth and even, no stains, no cracks, no objects, only extremely faint veining and a few thin bronze hairlines. Decoration only in outer margins: faint meander motifs and tiny star specks. NO page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls except the horizontal stylobate band, no columns except the two flat plinths, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

平板（`1280×720`，构图同桌面，追加 `Tablet variant` 一句）：

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. Ancient Greek marble temple style. A broad sheet of warm pale marble fills almost the whole image: one continuous polished stone surface, faint grey veining, no page frame, no inset rectangle, no fold line, band boundaries blend seamlessly. Only a narrow strip of dark indigo night sky along the very top edge, 8 percent of the height, painted as a classical Greek star chart: a few mythological constellations drawn with extremely fine gold hairlines and small gold star dots (Orion, Ursa Major, Lyra, Cassiopeia, Scorpius), sparse and faint, no zodiac wheel, no modern star grid, no Milky Way, no text, no labels; marble begins at 8 percent and covers everything below. Tablet variant: warmer marble, broader calmer motifs, fewer fine hairlines. Palette: indigo #0a1018, warm pale marble #ddd6c6 to #cabfae, muted bronze #8a6a3a, faint Aegean teal. Bands by height percent: 8-34 warm marble with extremely faint distant temple colonnade and pediment silhouettes, thin bronze hairlines, sparse meander motifs; 35-41 a straight horizontal temple stylobate band in pure flat orthographic top-down view like a flat map: three shallow continuous marble steps run perfectly horizontally across the full width, a faint carved Greek-key meander frieze along the middle step, and near the left and right ends one flat circular fluted column plinth seen from directly above, each a pale marble ring with a dark square center hole, completely flat and depthless, no columns in elevation, no capitals in perspective, no vertical faces, no isometric, no 3D, no shadow depth, no statues, no figures, no trees; 42-99 one continuous clean warm marble surface, smooth and even, no stains, no cracks, no objects, only extremely faint veining and a few thin bronze hairlines. Decoration only in outer margins: faint meander motifs and tiny star specks. NO page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls except the horizontal stylobate band, no columns except the two flat plinths, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

手机（`960×540`，夜空 6%、台基带 41–47%）：

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. Ancient Greek marble temple style. A broad sheet of pale warm marble fills almost the whole image: one continuous polished stone surface, faint grey veining, no page frame, no inset rectangle, no fold line, band boundaries blend seamlessly. Only a narrow strip of dark indigo night sky along the very top edge, 6 percent of the height, painted as a classical Greek star chart: a few mythological constellations drawn with extremely fine gold hairlines and small gold star dots (Orion, Ursa Major, Lyra, Cassiopeia), sparse and faint, no zodiac wheel, no modern star grid, no Milky Way, no text, no labels; marble begins at 6 percent and covers everything below. Palette: indigo #0a1018, pale marble #d9d3c6 to #c6bfae, muted bronze #8a6a3a, faint Aegean teal. Bands by height percent: 6-41 pale marble with extremely faint distant temple colonnade and pediment silhouettes, thin bronze hairlines, sparse meander motifs; 41-47 a straight horizontal temple stylobate band in pure flat orthographic top-down view like a flat map: three shallow continuous marble steps run perfectly horizontally across the full width, a faint carved Greek-key meander frieze along the middle step, and near the left and right ends one flat circular fluted column plinth seen from directly above, each a pale marble ring with a dark square center hole, completely flat and depthless, no columns in elevation, no capitals in perspective, no vertical faces, no isometric, no 3D, no shadow depth, no statues, no figures, no trees; 48-99 one continuous clean pale marble surface, smooth and even, no stains, no cracks, no objects, only extremely faint veining and a few thin bronze hairlines. Decoration only in outer margins: faint meander motifs and tiny star specks. NO page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls except the horizontal stylobate band, no columns except the two flat plinths, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

座位栏框与手牌卷轴各出 1 张透明素材，按 §3.1 的同一足迹合成（框：桌面/平板 `88×700` 于 `x 16, y 12`，手机 `88×530` 于 `x 6, y 6`；卷轴：仅桌面 `1164×176` 于 `x 108, y 544`）。用 `background: "transparent"` 直出透明 PNG；框 `512×4096`、卷轴 `3072×464`，各 $0.016。素材为临时产物、不入库；合成时按 alpha 边界裁切，LANCZOS 缩放到足迹尺寸再 `alpha_composite`。框为大理石凹槽壁柱 + 近黑青铜绿内板 + 回纹压顶；卷轴为纸草纸面 + 青铜轴头。卷轴合成后从成品桌面材质裁出 1164×176 的 `bg_hand_scroll.png`，材质在原足迹处补成干净纸面（补丁取足迹上方同尺寸纸面带垂直镜像），开局由 `GameHandScroll` 展开；平板与手机不合成卷轴。

```text
Narrow vertical frame asset for a dark strategy game UI, front view, flat orthographic, isolated on a fully transparent background, nothing outside the frame. Ancient Greek marble temple style: two slim pale marble pilasters with shallow vertical fluting run down the left and right edges, each with a simple Doric capital at the top and a simple base at the bottom, thin bronze accents; between the pilasters a very dark patinated bronze-green panel, near-black, clean and quiet so white seat rows stay readable; a shallow carved meander band caps the top and bottom. The frame fills the image edge to edge vertically and spans the full width; symmetrical; flat illustration with subtle stone texture, no photorealism, no perspective, no columns beyond the two pilasters, no architecture scene, no statues, no text, no letters, no symbols, no shadow outside the frame.
```

```text
One complete horizontal papyrus scroll, fully unrolled, front view, flat orthographic, no perspective, isolated on a fully transparent background, nothing outside the scroll. Pale warm papyrus sheet with fine fibre, two dark bronze roller ends at the left and right with thin gold bands, a thin bronze-edged border along the top and bottom edges, subtle even shading, empty clean center for cards, low-luminance. No text, no letters, no numbers, no symbols, no seals, no figures, no scenery, no shadow, no glow, no reflections.
```

本轮共出 8 张：氛围图 1、分区材质 3、框 1、卷轴 1，加一次未采用的重出 3 张；采用部分约 $0.144。

### 3.3 对局页资源包 HUD 贴图与数字

**重出资源包时必须连同 HUD 一起重出**：每个包的 HUD 是 5 张拼图——`chrome`（回合绶带 / 金币胶囊 / 倒计时牌 / 方形边框）、`icons`（金币 / 升级 / 刷新 / 冻结）、`aim`（指向箭头 / 指向目标框）、`river`（河道长条）、`digits`（数字图集）。只换背景会得到材质风格不一致的半套包。默认包与 `china_ink`、`china_palace`、`greece_marble` 四包都要出齐，成品放 `<包>/common/ui/hud/`；默认包放 `client/assets/common/ui/hud/`。

参数：`chrome`、`icons`、`digits` 用 `1:1` + `2K`；`aim` 用 `3:2` + `2K`；`river` 用 `16:9` + `2K`；单张约 $0.016。全部是纯绿幕 `#00ff00`，模型常画成偏暗的 `#32c828` 一类绿色，裁剪按绿主导度容差处理，不要求像素等于纯绿。

**icons**：2×2 象限，四件都是裸字形，禁止任何底板、方牌、徽章、卡框、描边或投影——按钮已有 `frame.png`，图标再带板会形成双层框。中国风与希腊包的图标要能落在深色商店按钮（`ink-800`）上：`china_ink` 用浅银灰、骨白墨色 + 朱砂点，金币保持金属金，避免整块黑墨。

```text
Four separate square game UI icons arranged in a clean 2 by 2 grid on a flat uniform pure green background (#00ff00). Each icon is a bare glyph alone, centered in its own quadrant with wide empty green gaps between icons; no frames, no plaques, no badges, no tiles, no cards, no backing plates, no borders, no shadows; no grid lines, no captions, no text, no letters, no numbers, no watermark. Top-left: a single gold coin with a square hole in the center, facing the viewer. Top-right: an upward arrow made of a vertical stem and a chevron head, meaning upgrade to the next era. Bottom-left: a circular refresh arrow covering about three quarters of a circle with a clear arrowhead, meaning reroll the shop. Bottom-right: a symmetrical six-armed snowflake, meaning freeze the shop. Style: {pack style}. Flat vector-like game icon art, even lighting, crisp clean edges, no cast shadow, no glow, no reflection, no background texture. Each icon must read clearly when displayed at 28 pixels.
```

**chrome**：2×2 象限，四件都是空心的装饰底板，中心留干净区给文字，不带任何文字与图标。绑定顺序：左上回合绶带、右上金币胶囊、左下倒计时牌、右下方形边框（中心必须完全镂空）。

```text
Four separate game UI decoration plates arranged in a clean 2 by 2 grid on a flat uniform pure green background (#00ff00). Each plate is centered in its own quadrant with wide empty green gaps; no text, no letters, no numbers, no icons, no figures, no watermark. Top-left: a long horizontal narrow ribbon banner plate, empty quiet center, for a small turn label. Top-right: a small horizontal capsule plate with rounded ends and an empty center, for a gold amount. Bottom-left: a rectangular status plaque with slightly rounded corners and an empty center, for a countdown timer. Bottom-right: a square ornamental frame with a fully hollow open center that shows the green background through it, a closed continuous border, for a square icon button. Style: {pack style}. Flat orthographic front view, crisp closed edges, low-luminance, no cast shadow, no glow, no reflection, no background texture.
```

**aim**：左右两半，左箭头右目标框，中间留宽绿缝。

```text
Two separate game UI targeting pieces arranged side by side on a flat uniform pure green background (#00ff00), with a wide empty green gap between them; no text, no letters, no numbers, no watermark. Left: one horizontal arrowhead pointing to the right, symmetrical, with a short tail, used as a skill targeting cursor. Right: one square hollow targeting frame with a fully open center showing green through it, a closed continuous border with small corner accents, used to highlight a target card. Style: {pack style}. Flat orthographic front view, crisp clean edges, no cast shadow, no glow, no reflection, no background texture. Both pieces must stay clearly separated.
```

**river**：整条横幅，占画面高度约 1/8，中段保持安静，可无缝左右平铺；四包分别用青绿水带、宣纸波纹、漆心回纹、大理石回纹。完整句式见 §3.2 与本节出图记录，核心约束是「straight horizontal axis、quiet middle、repeatable pattern、no text/icons/figures」。

**digits**：严格 4 列 × 3 行，行优先 `0 1 2 3 / 4 5 6 7 / 8 9 . k`；每格同一字号与基线，不做 trim，图集固定 512×528（每格 128×176），裁剪脚本同时写 `digits.fnt`（BMFont）。字形必须是本包自己的材质，不能统一成通用象牙色：

| 包 | 字形材质 |
| --- | --- |
| `default` | 暖骨色雕刻字 + 黄铜嵌边、金色细线 |
| `china_ink` | 浓墨笔触 + 淡朱砂，落在冷灰宣纸上 |
| `china_palace` | 朱红漆凸字 + 金色回纹边 |
| `greece_marble` | 浅灰米大理石浅刻 + 青铜金嵌线 |

```text
Twelve separate game UI glyphs arranged in a strict 4 column by 3 row grid on a flat uniform pure green background (#00ff00): the characters 0 1 2 3 in the top row, 4 5 6 7 in the middle row, 8 9 . and the lowercase letter k in the bottom row, in this exact left-to-right order. Every glyph is centered in its own equal cell with wide green gaps between cells; all glyphs share exactly the same cap height and sit on the same baseline within their cells; no grid lines, no cells, no frames, no plaques, no cards, no borders, no outlines, no captions, no other text, no watermark. Each glyph is made of this pack's own material, {material}, with crisp contrasting edges so the digits stay legible when small; evenly lit, flat orthographic front view, no cast shadow, no glow, no reflection, no background texture. Style: {pack style}.
```

包风格句（`{pack style}`）：

- `default`：`antique warm parchment and dark indigo, muted brass and engraved gold hairlines, quiet low-luminance`
- `china_ink`：`cold pale grey xuan paper, soft black ink wash, tiny cinnabar red accents, weathered limestone and dark wood, quiet ink-painting`
- `china_palace`：`warm beige palace paper, deep vermilion red lacquer, gold key-fret filigree, dark red-brown panels, imperial Chinese palace`
- `greece_marble`：`pale grey-beige marble, bronze-gold thin lines, shallow carved Greek meander pattern, near-black bronze-green recesses, ancient Greek temple`

**裁剪**：`scripts/crop_pack_hud_sheet.py --sheet <拼图> --kind icons|chrome|aim|river|digits --out <目录>`。绿幕判定为 `d = g - max(r, b)`，`d ≤ 10` 判实体、`d ≥ 48` 判背景，中间线性过渡；绿溢把绿通道压到红蓝较大值附近。输出尺寸：`river_band.png` 1408×96；`turn_plate.png` / `gold_plate.png` / `countdown_plate.png` 512×256（保留源图约 2:1，运行时用 `PackPlate` 三段绘制）；`frame.png` 256×256；四个图标各 256×256；`aim_arrow.png` 256×128；`aim_target_frame.png` 384×384；`digits.png` 512×528 + `digits.fnt`。裁剪后 `make client-import`，`.fnt` 由 `font_data_bmfont` 导入器生成字体资源。

本轮 HUD 共出 4 包 × 5 张 = 20 张，加一次 `china_ink` 图标重出，约 $0.336。

## 4. 后处理与筛选

1. 下载原图后用 `sips -z <高> <宽>` 缩放到目标尺寸，不裁切。
2. 外层图逐张检查：无主体、无边框、无罗盘、四角亮度一致；出现边缘主体时重出。对局页要求棋盘、英雄行与手牌三处内部无罗盘、丘陵、树木、卷轴与污渍，装饰只留在外缘与底部两角。
3. 内层图与 `make ui-wireframe PAGE=<页面>` 的实测矩形对照，偏差超过约 2% 时重出或在提示词中调整比例；用 `make ui-preview PAGE=<页面>` 看真实窗口。线框图 PNG 与设计画布 1:1（桌面/平板 1280×720，手机 960×540），可直接与内层图叠加；线框只画 `PageSurface` 占位层，不嵌入原图。对局页不画分区线，比对只看分区内的材质过渡。
4. 出图后执行 `make asset-compress` 与 `make client-import`，`.import`/`.md5` 由压缩工具生成，不手改。成品图按平台放到 `client/assets/{desktop,phone,pad}/ui/bg/`；三个目录是独立副本，替换一份不会自动同步。

## 5. 已知偏差

- 排行榜内层图多出一条约 15% 高度处的装饰横线，落在列表区上部；不影响操作，但重出时应收紧「top 6 percent + 3 percent」的表述。
- 卡牌图鉴、账号的内层图在底角有小型装饰框，属可接受的点缀。
- 大厅桌面内层图（目测，未做像素测量）：左侧大框比控件区整体内缩约 3pp，右列比控件窄约 1–2pp，底部没有单独的横条；重出时应收紧「left 66 percent」与「bottom 7 percent」两处表述。
- 大厅手机档位与对局页按设备档位单独取图；其余页面在 960×540 下由 1280×720 等比缩放，分区比例偏差约 1% 以内，未单独出图。
- 对局底图三张：顶部夜空与羊皮纸交界约 7–10%（桌面 <8%、平板约 7%、手机约 10%）；河道桌面约 35.1–39.4%、平板约 37.2–41.0%、手机约 42–47%，与 RecruitRiver 35.3–41.4%（手机 41.7–47.2%）相比，桌面上沿基本重合、下沿早收约 2pp，平板整体低约 1.5pp；河道不进入棋盘卡区（棋盘卡从 42.2%/48.0% 起）。
- 棋盘、英雄行、手牌三处为连续干净羊皮纸，无罗盘、丘陵、卷轴与污渍；底部两角只保留卷边，宽度不超过 8%，手牌卡区 21.4–86.4%（手机 29.7–80.1%）内无物件。
- 古希腊包台基带经逐行重映射后与默认包河道对齐：桌面/平板 35.3–41.4%、手机 41.7–47.2%，夜空 8% / 6%；带为纯平面俯视的三段石阶、浅刻回纹与两端圆形柱础，无柱身立面与阴影纵深。重映射把带高压缩到原稿的约 0.45–0.67，柱础成椭圆、带外石纹纵向拉伸约 12–23%；第二次出图（写入「六分之一高度」「不得低于 41%」）仍落在 37–49% / 48–57%，未采用。
- 古希腊包的分区材质没有整页边框与内框，但桌面/平板在上半区带极淡的神殿剪影浮雕，属于材质装饰而非主体；亮度与石材接近，不干扰商店与棋盘内容。
- 座位栏框与 `PlayersPanel` 面板矩形重合（桌面/平板 `x 16–104, y 12–712`，手机 `x 6–94, y 6–536`）：石柱各 12px 落在面板内容内边距内，内板 64px 与座位行对齐，头像不再压住石柱。`PlayersPanel` 本身改为透明面板（只保留 12px 内边距），框完全由底图提供。旧记录里「罗盘允许出现在棋盘带」「卷轴与手牌区基本重合」「顶部仍有约 8% 纸张上沿」三条不再适用，已由本轮结果替换。
- 手牌卷轴只合成在桌面底图（`x 108–1272, y 544–720`），卷轴顶边距手牌卡上沿 22px、底边到页面底边；两端卷轴头各约 22px，手牌卡在卷轴中央纸面上。成品已把卷轴拆成独立 `bg_hand_scroll.png`，底图对应区域补成干净纸面；平板与手机不合成卷轴。
- 古希腊包的座位栏框与卷轴按同一足迹合成：框左右壁柱落在 12px 内边距内、内板与座位行对齐；卷轴只合桌面后拆成独立层，平板与手机沿用无卷轴的底图；两件素材都没有文字、印章与主体。
- 平板与桌面构图同构，仅羊皮纸更暖、纹样更疏；三端都为独立出图，不互相复制。
