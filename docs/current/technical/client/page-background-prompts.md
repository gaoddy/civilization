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

### 3.1 对局页底图（2026-12-09 第二次调整：河道独立）

2026-12-09 起，对局页底图只负责「顶部窄夜空 + 一整块连续纸面/石面」：河道、长城带与台基带全部从底图移除，河道视觉只由 `river_band.png` 承担。桌面/平板夜空 8%、手机 6%；棋盘、英雄行与手牌区域保持干净，无内框、无横贯装饰线、无河道带。

生成参数：`doubao-seedream-5.5`，`16:9`，`2K`（输出 2816×1584），提示词均低于 2000 字符；桌面/平板缩放到 1280×720，手机缩放到 960×540，都用 `sips -z` 不裁切。单张成本约 $0.028。

桌面底图（`client/assets/desktop/ui/bg/bg_game_surface.png`，1280×720）：

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. A broad sheet of warm parchment fills almost the whole image: one continuous painted page, no page frame, no inset rectangle, no fold line, no horizontal band, no band boundaries anywhere. Only a narrow strip of dark indigo night sky with constellations and fine chart arcs runs along the very top edge, 8 percent of the height, like a thin border of sky; parchment begins at 8 percent and covers everything below in one uninterrupted surface. Palette: indigo #0a1018, medium warm parchment #cdb488 to #b89a6d, olive-sand, muted gold. The parchment is smooth and even, fresh rather than aged, medium tone, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin hairlines; no compass, no hills, no trees, no rocks, no relief, no objects. Rolled parchment ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width, curled at the very edge. Decoration only in outer margins: tiny constellations, faint ink specks. NO horizontal band, no river, no water strip, no wall, no steps, no page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

平板底图（`client/assets/pad/ui/bg/bg_game_surface.png`，1280×720；追加 `Tablet variant` 一句）：

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. A broad sheet of warm parchment fills almost the whole image: one continuous painted page, no page frame, no inset rectangle, no fold line, no horizontal band, no band boundaries anywhere. Only a narrow strip of dark indigo night sky with constellations and fine chart arcs runs along the very top edge, 8 percent of the height, like a thin border of sky; parchment begins at 8 percent and covers everything below in one uninterrupted surface. Tablet variant: warmer parchment, broader calmer motifs, fewer fine hairlines. Palette: indigo #0a1018, warm parchment #d2b98c to #bda272, olive-sand, muted gold. The parchment is smooth and even, fresh rather than aged, medium tone, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin hairlines; no compass, no hills, no trees, no rocks, no relief, no objects. Rolled parchment ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width, curled at the very edge. Decoration only in outer margins: tiny constellations, faint ink specks. NO horizontal band, no river, no water strip, no wall, no steps, no page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

手机底图（`client/assets/phone/ui/bg/bg_game_surface.png`，960×540；夜空 6%）：

```text
Flat top-down background for a dark strategy board game, exact 16:9, no perspective. A broad sheet of warm parchment fills almost the whole image: one continuous painted page, no page frame, no inset rectangle, no fold line, no horizontal band, no band boundaries anywhere. Only a narrow strip of dark indigo night sky with constellations and fine chart arcs runs along the very top edge, 6 percent of the height, like a thin border of sky; parchment begins at 6 percent and covers everything below in one uninterrupted surface. Palette: indigo #0a1018, medium warm parchment #cdb488 to #b89a6d, olive-sand, muted gold. The parchment is smooth and even, fresh rather than aged, medium tone, no stains, no blotches, no tears, no dark wear, no torn edges, only extremely faint ink shading and a few thin hairlines; no compass, no hills, no trees, no rocks, no relief, no objects. Rolled parchment ends only at the extreme bottom-left and bottom-right corners, each no wider than 8 percent of the width, curled at the very edge. Decoration only in outer margins: tiny constellations, faint ink specks. NO horizontal band, no river, no water strip, no wall, no steps, no page border, no straight rule crossing the page, no vertical pole, no scroll rod, no text, no letters, no numbers, no UI, no icons, no cities, no walls, no towers, no shields, no banners, no buildings, no creatures, no people, no bright glow. Quiet and low-luminance, dark enough for bright cards and white text.
```

左侧座位栏的围框是独立生成的窄条图层，按包存 `docs/current/technical/client/seat-frames/<包>.png`（88×700 RGBA）。底图出图后必须重新合成：桌面/平板贴 `(16,12)`，手机把图层纵向缩放到 88×530 贴 `(6,6)`；框两侧柱各 12px、中间内板 64px，占满 `PlayersPanel` 面板矩形（桌面/平板 `x 16–104, y 12–712`，手机 `x 6–94, y 6–536`）。2026-12-10 重出底图时直接复用了这四张图层，没有重新生成框；后续重出底图同样先贴框再压缩。手牌卷轴仍单独出图，成品 `bg_hand_scroll.png`（1164×176，桌面足迹 `108,544–1272,720`），平板与手机不合成卷轴。

### 3.2 对局页资源包（水墨 / 宫阙 / 古希腊）

资源包与默认包共用同一套构图：夜空 + 一整块连续纸面/石面，不再绘制长城带或台基带。四包各出 3 张底图（桌面/平板/手机）与 1 张 `river_band.png`；出图参数同 §3.1。

夜空底色按包改写，避免默认靛蓝与材质不协调：

| 包 | 纸面/石面 | 夜空底色 | 星点 | 外缘装饰 |
| --- | --- | --- | --- | --- |
| `default` | 暖羊皮纸 `#cdb488`→`#b89a6d` | 靛蓝 `#0a1018` | 金色 | 极淡墨线与星座 |
| `china_ink` | 冷灰宣纸 `#d6d0c2` | 墨蓝黑 `#12191d` | 金 + 朱砂 | 淡墨远山、朱砂小印 |
| `china_palace` | 暖米纸 `#d9c9a8` | 暖褐黑 `#1d100d` | 金色 | 远景宫阙剪影、金色回纹 |
| `greece_marble` | 浅灰米大理石 `#d9d3c6`→`#c6bfae` | 爱琴海墨绿 `#0c1a1e` | 金色 | 极淡神殿剪影、铜金细线与回纹 |

星图：中国风两包画二十八宿，希腊包画希腊神话星座；夜空以下整块连续，禁止横贯装饰带。平板在 desktop prompt 追加 `Tablet variant`，手机夜空 6%。

**河道条**（`<包>/common/ui/hud/river_band.png`，1408×96）：16:9、2K 出图，纯绿幕 `#00ff00`，河道带占画面高度约 1/8、水平居中；出图后用 `crop_pack_hud_sheet.py --kind river` 抠绿、按 alpha 收紧并缩放到 1408×96。河道条不烘焙文字、图标或 UI，中段留安静区。

默认包：

```text
A single straight horizontal river band for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills the whole image above and below the band. Exact 16:9, flat orthographic top-down, no perspective. The band runs perfectly horizontally across the full width and occupies about one eighth of the image height, centered vertically. Inside the band: even dark teal water #163038 with very subtle broad wave arcs, two thin muted-gold lines running along the top and bottom banks, straight parallel banks, quiet empty middle, no bends, no curves, no walls, no stairs, no bridges, no buildings, no reflections, no glints, no objects, no text, no letters, no numbers, no UI, no icons, no figures, no creatures, no bright glow. Seamlessly repeatable left to right, crisp clean cut-out edges, no shadow, no glow, no ground, no background texture. Style: antique warm parchment and dark indigo, muted brass and engraved gold hairlines, quiet low-luminance.
```

`china_ink` / `china_palace`（长城走道；两包只在材质词上不同）：

```text
A single straight horizontal Great Wall walkway band for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills the whole image above and below the band. Exact 16:9, flat orthographic top-down, no perspective, no elevation. The band runs perfectly horizontally across the full width and occupies about one eighth of the image height, centered vertically. Inside the band: the top view of the Great Wall of China, a grey stone slab walkway with evenly spaced crenellated parapets along both the top and bottom edges, one plain square watchtower near the left end and one near the right end seen from directly above, flat and depthless, no wall face, no side walls, no perspective, no shadow depth. Ink-wash style: cold pale grey xuan paper tonality, soft black ink shading, weathered limestone, tiny cinnabar accents. Quiet empty middle of the walkway for UI text, no objects, no people, no flags, no weapons, no text, no letters, no numbers, no UI, no icons, no figures, no creatures, no bright glow. Seamlessly repeatable left to right, crisp clean cut-out edges, no shadow, no glow, no ground, no background texture. Style: cold pale grey xuan paper, soft black ink wash, tiny cinnabar red accents, quiet ink-painting.
```

宫阙包把材质词替换为：`warm beige palace paper, deep vermilion red lacquer, gold key-fret filigree, imperial Chinese palace`。

`greece_marble`：

```text
A single straight horizontal temple stylobate band for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills the whole image above and below the band. Exact 16:9, flat orthographic top-down, no perspective, no elevation. The band runs perfectly horizontally across the full width and occupies about one eighth of the image height, centered vertically. Inside the band: three shallow continuous marble steps running perfectly horizontally, a faint carved Greek-key meander frieze along the middle step, and near the left and right ends one flat circular fluted column plinth seen from directly above, each a pale marble ring with a dark square center hole, completely flat and depthless, no columns in elevation, no capitals in perspective, no vertical faces, no isometric, no 3D, no shadow depth, no statues, no figures, no trees, no objects, no text, no letters, no numbers, no UI, no icons, no creatures, no bright glow. Quiet empty middle for UI text. Seamlessly repeatable left to right, crisp clean cut-out edges, no shadow, no glow, no ground, no background texture. Style: pale grey-beige marble, bronze-gold thin lines, shallow carved Greek meander pattern, ancient Greek temple.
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
- 对局底图不再绘制河道带：四包三端都是「夜空 + 一整块连续纸面/石面」。顶部夜空与纸面交界实测约 7–10%（桌面 <8%、平板约 7%、手机约 10%），与页面夜空带基本一致。
- 中国风两包的河道条是生成的长城俯视走道：上下垛口、两端方形敌楼，中段走道留空给 HUD；敌楼在源图中的水平位置不固定，按 1408×96 缩放后位置会变化，不影响文字区。
- 希腊包手机底图仍带一圈很淡的回纹角框与底部残垣，模型没有完全遵守「无边框」约束；角框落在页边装饰区，不压控件，暂按可接受处理，重出时需把「no page border」写得更具体。
- 宫阙包手机底图底部两角有金色回纹角框，属于外缘装饰；手牌区中央干净。
- 河道条在源图里约占画面高度 22–24%（提示词要求 1/8），裁剪脚本按 alpha 收紧后仍会纵向压缩；河道在运行时只占 44px 高，纹理细节以整体水纹/石纹为主，不影响可读性。
- 数字图集已单色化：原有材质色（暖骨、墨、朱红/金、大理石）不再直接显示，RGB 置白，亮度转为 alpha 浮雕；颜色统一由 `plate_text_color()` 给出。需要材质色时应在重出数字图集前决定，不能靠运行时叠色恢复。
- 座位栏框与 `PlayersPanel` 面板矩形重合（桌面/平板 `x 16–104, y 12–712`，手机 `x 6–94, y 6–536`）：石柱各 12px 落在面板内容内边距内，内板 64px 与座位行对齐，头像不再压住石柱。`PlayersPanel` 本身改为透明面板（只保留 12px 内边距），框完全由底图提供。旧记录里「罗盘允许出现在棋盘带」「卷轴与手牌区基本重合」「顶部仍有约 8% 纸张上沿」三条不再适用，已由本轮结果替换。
- 手牌卷轴只合成在桌面底图（`x 108–1272, y 544–720`），卷轴顶边距手牌卡上沿 22px、底边到页面底边；两端卷轴头各约 22px，手牌卡在卷轴中央纸面上。成品已把卷轴拆成独立 `bg_hand_scroll.png`，底图对应区域补成干净纸面；平板与手机不合成卷轴。
- 古希腊包的座位栏框与卷轴按同一足迹合成：框左右壁柱落在 12px 内边距内、内板与座位行对齐；卷轴只合桌面后拆成独立层，平板与手机沿用无卷轴的底图；两件素材都没有文字、印章与主体。
- 平板与桌面构图同构，仅羊皮纸更暖、纹样更疏；三端都为独立出图，不互相复制。
