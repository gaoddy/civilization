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

手牌区的完整羊皮卷轴同样单独出图后合成：`doubao-seedream-5.5`，`3072×512`，`2K`，估 $0.016。素材画在纯绿背景上，合成时按绿通道主导度抠 alpha（`d = g - max(r, b)`，过渡带 30–60，边缘去绿溢），再缩放到桌面 `x 108–1272, y 544–720`（1164×176）。卷轴中央纸面承托手牌卡（卡片 `566–712`），两端卷轴头约 22px；不新增控件、不改卡片尺寸与位置。平板与手机暂未合成。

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

### 3.2 对局页资源包（中国风）

资源包与默认包共用分区比例，只替换材质方言；目录、切换与付费边界见[决策 0005](../../../decisions/0005-board-resource-packs.md)。已落两个免费包：`china_ink`「宣纸水墨」与 `china_palace`「朱砂宫阙」。出图参数沿用 §3.1：`doubao-seedream-5.5`、`16:9`、`2K`（2816×1584），桌面/平板缩放到 1280×720、手机缩放到 960×540，用 `sips -z` 不裁切；单张约 $0.028。

中国风包的分区带是**长城带**，不是河道：在默认包河道所在的同一水平区间内，以纯平面正交俯视画长城，只看见石板墙顶走道与上下两侧等距垛口，左右各一座平置的方形敌楼，不带城墙立面、侧墙、透视、等距投影与阴影纵深。顶部星空带改画**二十八宿**星图：二十八组星官以极细金线相连，按四象方位分组，金色与朱砂星点、极淡云纹；不画西式黄道十二宫、现代星座、随机星点与银河。水墨版的星图带允许带二十八宿名称小字作为星图标注，属「无文字」约束的刻意例外。两包的差异只在纸面 palette 与外缘装饰。

- `china_ink`「宣纸水墨」：冷灰宣纸 + 淡墨远山 + 极小朱砂印，`#d6d0c2` 纸面、灰石长城、`#a63a2a` 朱砂。
- `china_palace`「朱砂宫阙」：暖米纸 + 远景宫阙剪影 + 金色回纹，`#d9c9a8` 纸面、灰石长城带淡金边、`#9e3b2e` 朱砂、`#c9a227` 金。

两包的 prompt 都以 §3.1 桌面底图为骨架，保留「顶部天空带 8%、长城带 35–41%（手机 41–47%）、其余纸面」的分区比例与全部禁止项（无边框、无内框、无横贯线、无主体、低亮度；文字只允许星图带的二十八宿名称标注）；平板在 desktop prompt 中追加 `Tablet variant` 一句，手机把带区间改为 6 / 41–47 / 48–99。

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. Chinese ink-wash style. A broad sheet of cool pale rice paper fills almost the whole image: one continuous painted page, no page frame, no inset rectangle, no fold line, band boundaries blend seamlessly. Only a narrow strip of dark indigo night sky along the very top edge, 8 percent of the height, painted as a traditional Chinese star chart of the Twenty-Eight Mansions (ershiba xiu): twenty-eight small star-official clusters connected by extremely fine gold hairlines, grouped into four directional quadrants echoing the Azure Dragon, Black Tortoise, White Tiger and Vermilion Bird, sparse small gold and vermilion star dots of varying brightness, a few faint cloud-scroll curls, no western zodiac, no modern constellations, no random star grid, no Milky Way, no bright stars; rice paper begins at 8 percent and covers everything below. Palette: indigo #0a1018, cool rice paper #d6d0c2 to #c2bba9, pale ink grey, muted grey stone, tiny vermilion accent #a63a2a. Bands by height percent: 8-34 rice paper with extremely faint ink-wash mountain ridges and drifting cloud hairlines, no pagodas, no pavilions, no boats; 35-41 a straight horizontal Great Wall band in a pure flat orthographic top-down view like a flat map: only the stone-paved wall walkway is visible, perfectly horizontal across the full width, two rows of small rectangular crenellation blocks line the upper and lower edges of the walkway, two square watchtower platforms sit flat on the walkway near the left and right ends, each with a dark square roof hatch, faint regular paving seams, completely flat and depthless, no wall elevation, no vertical faces, no side walls, no perspective, no isometric, no 3D, no shadow depth, no hills, no mountains, no trees, no people, no flags, no gates, no stairs; 42-99 one continuous clean rice paper surface, smooth and even, no stains, no tears, only extremely faint ink fibre texture and a few thin hairlines, no rocks, no trees, no objects. Rolled paper ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width. Decoration only in outer margins: faint ink specks and one tiny vermilion seal square. NO page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls except the horizontal Great Wall band, no towers except the two watchtowers, no banners, no buildings, no creatures, no people, no bright glow, no western zodiac, no astrological symbols. Quiet and low-luminance.
```

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. Chinese imperial palace style. A broad sheet of warm rice paper fills almost the whole image: one continuous painted page, no page frame, no inset rectangle, no fold line, band boundaries blend seamlessly. Only a narrow strip of dark indigo night sky along the very top edge, 8 percent of the height, painted as a traditional Chinese star chart of the Twenty-Eight Mansions (ershiba xiu): twenty-eight small star-official clusters connected by extremely fine gold hairlines, grouped into four directional quadrants echoing the Azure Dragon, Black Tortoise, White Tiger and Vermilion Bird, sparse small gold and vermilion star dots of varying brightness, a few faint cloud-scroll curls, no western zodiac, no modern constellations, no random star grid, no Milky Way, no bright stars; rice paper begins at 8 percent and covers everything below. Palette: indigo #0a1018, warm rice paper #d9c9a8 to #c4b190, vermilion #9e3b2e, imperial gold #c9a227, muted grey stone. Bands by height percent: 8-34 rice paper with extremely faint distant palace roofline silhouettes and thin golden fret-pattern hairlines, no palaces, no gates, no figures; 35-41 a straight horizontal Great Wall band in a pure flat orthographic top-down view like a flat map: only the stone-paved wall walkway is visible, perfectly horizontal across the full width, two rows of small rectangular crenellation blocks line the upper and lower edges of the walkway, two square watchtower platforms sit flat on the walkway near the left and right ends, each with a dark square roof hatch, faint regular paving seams with thin golden edge lines, completely flat and depthless, no wall elevation, no vertical faces, no side walls, no perspective, no isometric, no 3D, no shadow depth, no hills, no mountains, no trees, no people, no flags, no gates, no stairs; 42-99 one continuous clean rice paper surface, smooth and even, no stains, no tears, only extremely faint paper fibre and a few thin golden hairlines, no rocks, no trees, no objects. Rolled paper ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width. Decoration only in outer margins: tiny golden fret motifs and faint ink specks. NO page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls except the horizontal Great Wall band, no towers except the two watchtowers, no banners, no buildings, no creatures, no people, no bright glow, no western zodiac, no astrological symbols. Quiet and low-luminance.
```

两包各出 6 张（1:1 氛围图 + 桌面/平板/手机分区材质），成品已落在 `client/assets/packs/china_ink/` 与 `client/assets/packs/china_palace/`，氛围图缩到 512×512；二十八宿星图与纯平面俯视长城带按最新一版重出，按 §4 检查无边框、无内框、无横贯直线、四角亮度一致、分区过渡与控件矩形偏差不超过约 2%。

两包另各出 1 张座位栏框与 1 张手牌卷轴，按 §3.1 的同一足迹合成进底图（框：桌面/平板 `88×700` 于 `x 16, y 12`，手机 `88×530` 于 `x 6, y 6`；卷轴：仅桌面 `1164×176` 于 `x 108, y 544`，平板与手机与默认包一致不合成）。两张素材都用 `background: "transparent"` 直出透明 PNG，不再走绿幕抠图；框 `512×4096`、卷轴 `3072×464`（在 `3072×512` 基础上压到目标的 6.61:1），单张 $0.016；宫阙框带 1 张参考图，计 $0.0224。素材为临时产物、不入库，成品底图即真源；合成时按 alpha 边界裁切后 LANCZOS 缩放到足迹尺寸再 `alpha_composite`。宫阙框以用户提供的故宫实景照片为参考图（`image_urls` 临时上传、不入库）：朱漆圆柱、金箍、上下彩画枋带、近黑朱红内板；水墨框为风化石灰木柱、深墨内板、云纹雕刻。卷轴：水墨版冷调宣纸 + 深木轴头，宫阙版暖米绢帛 + 朱漆金箍轴头。

```text
Narrow vertical frame asset for a dark strategy game UI, front view, flat orthographic, isolated on a fully transparent background, nothing outside the frame. Chinese imperial palace style based on the reference photograph: two slim vermilion-lacquered round pillars run down the left and right edges with thin carved gold rings and small gold capitals; the top and bottom ends carry shallow painted bracket bands in deep green, teal blue and imperial gold (Chinese polychrome beam painting), simplified into bold flat shapes; between the pillars a very dark lacquered panel, near-black maroon, clean and quiet so white seat rows stay readable. The frame fills the image edge to edge vertically and spans the full width; symmetrical; flat illustration with subtle painted texture, no photorealism, no perspective, no courtyard, no sky, no trees, no people, no text, no letters, no symbols, no shadow outside the frame.
```

```text
Narrow vertical frame asset for a dark strategy game UI, front view, flat orthographic, isolated on a fully transparent background, nothing outside the frame. A tall slim Chinese ink-wash style border: a dark ink-wash wooden panel fills the center, flanked by two slim weathered wood pilasters in muted grey-brown with faint ink grain and a small stylised cloud-scroll carving near the top and bottom; the frame runs edge to edge vertically, symmetrical, quiet and low-luminance, dark enough for white seat rows. No text, no letters, no symbols, no figures, no scenery, no bright glow, no shadow outside the frame.
```

```text
One complete horizontal Chinese hand-scroll, fully unrolled, front view, flat orthographic, no perspective, isolated on a fully transparent background, nothing outside the scroll. Cool pale rice-paper sheet with faint ink fibre, two dark wooden roller ends at the left and right, a thin silk border along the top and bottom edges, subtle ink-wash shading, empty clean center for cards, low-luminance. No text, no letters, no numbers, no symbols, no seals, no figures, no scenery, no shadow, no glow, no reflections.
```

```text
One complete horizontal Chinese hand-scroll, fully unrolled, front view, flat orthographic, no perspective, isolated on a fully transparent background, nothing outside the scroll. Warm rice-silk sheet with faint fibre, two vermilion lacquered roller ends with thin imperial-gold bands at the left and right, a thin gold-edged silk border along the top and bottom edges, subtle warm shading, empty clean center for cards, low-luminance. No text, no letters, no numbers, no symbols, no seals, no figures, no scenery, no shadow, no glow, no reflections.
```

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
- 中国风包长城带实测约在 35–47%（水墨桌面约 35–44%、宫阙桌面约 40–47%，手机随分档下移），与默认包河道带和 `RecruitRiver` 的位置接近；带为纯平面俯视的墙顶走道（可见上下两侧垛口与两端平置方形敌楼），无立面、侧墙与阴影纵深。顶部星图为二十八宿星官金线，水墨版带星宿名称小字；亮度低，不干扰右上工具组。两包均无内框与横贯装饰线。
- 座位栏框与 `PlayersPanel` 面板矩形重合（桌面/平板 `x 16–104, y 12–712`，手机 `x 6–94, y 6–536`）：石柱各 12px 落在面板内容内边距内，内板 64px 与座位行对齐，头像不再压住石柱。`PlayersPanel` 本身改为透明面板（只保留 12px 内边距），框完全由底图提供。旧记录里「罗盘允许出现在棋盘带」「卷轴与手牌区基本重合」「顶部仍有约 8% 纸张上沿」三条不再适用，已由本轮结果替换。
- 手牌卷轴只合成在桌面底图（`x 108–1272, y 544–720`），卷轴顶边距手牌卡上沿 22px、底边到页面底边；两端卷轴头各约 22px，手牌卡在卷轴中央纸面上。平板与手机尚未合成，沿用原底图。
- 中国风包的座位栏框与卷轴按同一足迹合成：框左右柱落在 12px 内边距内、内板与座位行对齐；卷轴只合桌面，平板与手机沿用无卷轴的底图。水墨框底部左角带一枚约 1px 的朱砂印章（缩到 88px 后不可辨），宫阙框无文字；水墨卷轴两端有小块墨晕，均落在手牌卡区之外。
- 平板与桌面构图同构，仅羊皮纸更暖、纹样更疏；三端都为独立出图，不互相复制。
