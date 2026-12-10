# greece_marble HUD 任务

> 状态：已实现；金币 prompt 于 2026-12-10 调整（胶囊四边渐变、图标主题化），回合 prompt 与图于 2026-12-10 补齐并重出，操作图标与方形边框于 2026-12-10 按四包 4×4 图重出（整块不透明方底牌，记录见[资源包](../README.md) §2.1.1）；四件底板已于 2026-12-10 按四包 4×4 图重出（水墨金币单独重出）；指向箭头与目标框 prompt 于 2026-12-10 改为醒目规格（粗实心箭头、四角粗 L 形角标），成品待重出
> 范围：古希腊包 HUD 的五次出图任务。槽位与组件回退见[纹理登记册](../../../../textures.md) §1.4。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | 全平台共用 |
| 成品尺寸 | 图标 256×256；底板 512×256；边框 256×256；箭头 256×128；目标框 384×384；河道 1408×96；数字 512×528 |
| 出图画布 | 拼图用方形画布（未登记）；河道 `16:9`、`quality=2K` |
| 内容位置 | 拼图按 2×2 / 1×2 / 4×3 等分；格内主体不贴边；底板中段留安静区 |
| 绿幕/拼图 | 纯绿底 `#00ff00`；抠绿后按格裁切 |
| 成品路径 | `client/assets/packs/greece_marble/common/ui/hud/` |
| 后处理 | `crop_pack_hud_sheet.py`、`restyle_pack_digits.py --mode shade`、`make asset-compress`、`make client-import` |
| 状态 | 已生成（2026-12-10 重出回合底板） |

## 1. 图标拼图（2×2）

```text
A 2x2 grid sheet of four separate square game UI icons on one square canvas, isolated on a flat uniform pure green background (#00ff00). Four equal quadrants edge to edge, no border, no frame, no gap, no grid line. Each quadrant contains exactly one centered asset. Top-left stays a bare coin glyph with no plaque behind it: a Greek tetradrachm coin, round pale marble disc with a small square hole, one simple flat owl silhouette beside the hole, a faint carved meander ring and a tiny laurel sprig on the rim, thick bronze outline, flat two-step shading, occupying about 70 percent of the cell. The other three quadrants each contain one fully opaque square icon plaque occupying about 78 percent of the cell: a solid filled deep bronze face (#4a3b28) with a thin bronze rim and a small even corner radius, and the icon drawn on the face at about 80 percent of the plaque width. Top-right plaque: a bold upward chevron arrow with a short base bar, bronze with a dark outline, upgrade icon. Bottom-left plaque: a circular refresh arrow with two arrowheads chasing each other, bronze with a dark outline. Bottom-right plaque: a sharp six-point snowflake, pale marble with bronze accents. The three plaque faces must stay completely opaque, with no transparency inside their silhouettes. The coin stays a bare glyph with no plaque behind it. Shared style: ancient Greek marble and bronze game icon, bronze outlines, at most two flat tones per object, one crisp highlight, no gradient, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no decorative frame. Crisp clean cut-out edges against the green background.
```

### 1.1 升级/刷新/冻结单独出图（可选）

`GameIconButton` 的三枚操作图标各 256×256；2×2 拼图里每枚只占一格，需要单独重出时按下方骨架逐枚出图，抠绿后严格裁到 256×256，分别覆盖 `icon_upgrade.png`、`icon_reroll.png`、`icon_freeze.png`。每枚是整块不透明的方形底牌：抠绿只去牌外一圈绿幕，牌面内 alpha 全为 255；图标画在牌面中央，占牌宽约 80%。prompt 已补，现有图未重出。四包可合成一张 4×4 图一次出图，见[资源包](../../README.md) §2.1.1。

```text
A single square game UI icon plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills everything outside the plaque. Flat orthographic front view, no perspective, exact 1:1 composition. One fully opaque square plaque fills about 88 percent of the frame, centered, with a small even corner radius of about 6 percent of its width, a thin continuous bronze rim just inside its edge, and a solid filled deep bronze face (#4a3b28) with no transparency anywhere inside the plaque. Centered on the face: <主体>, occupying about 80 percent of the plaque width, pale marble with a bronze outline, readable at 24 pixels. Ancient Greek marble and bronze language, shallow carved relief, at most two flat tones per object, one crisp upper-left highlight, quiet low luminance. No gradient, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects, no outer decorative frame beyond the thin rim. Crisp clean cut-out edges against the green background; after green-screen removal the plaque interior must stay fully opaque.
```

| 成品 | `<主体>` |
| --- | --- |
| `icon_upgrade.png` | a bold upward chevron arrow with a short base bar |
| `icon_reroll.png` | a circular refresh arrow with two arrowheads chasing each other |
| `icon_freeze.png` | a sharp six-point snowflake in pale marble with bronze accents |

## 2. 装饰拼图（2×2）

一次出图，格序：左上回合绶带、右上金币胶囊、左下倒计时牌匾、右下方形边框。四包的四件底板也可合成一张 4×4 图一次生成，见[资源包](../../README.md) §2.1.2。

```text
A 2x2 grid sheet of four separate horizontal game UI decorations on one square canvas, isolated on a flat uniform pure green background (#00ff00). Four equal quadrants edge to edge, no border, no frame, no gap, no grid line. Top-left: a narrow horizontal ribbon plaque, roughly 8:1, pale marble with a shallow carved Greek-key meander along the top and bottom edges, quiet empty center. Top-right: a horizontal capsule plate, roughly 4:1, pale marble face with bronze rim and circular fluted column end caps; all four edges carry a soft inward gradient from bronze-gold and darker marble at the outer rim, fading smoothly into pale marble before the central readable area; the central 70 percent wide by 53 percent tall stays an even, bright marble surface, quiet empty center. Bottom-left: a rectangular hanging plaque, roughly 3:1, pale marble with a bronze frame and a small meander frieze, quiet empty center. Bottom-right: a single square picture frame, roughly 1:1, bronze border with carved meander corners, completely transparent hollow center, crisp continuous border. Shared style: ancient Greek marble UI, pale grey-beige #d9d3c6 to #c6bfae, bronze-gold, shallow carved relief, no gradient except the soft four-edge inward fade on the capsule plate, no glow, no drop shadow, no 3D, no text, no letters, no numbers, no watermark, no icons or objects inside the plaques. Crisp clean cut-out edges against the green background.
```

### 2.1 倒计时牌单独出图（可选）

`GameStatus` 的倒计时、结束招募翻转与战斗中三态共用同一张牌；运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸，画布 120×44（手机 96×30）。需要单独重出时按下方模板出图，抠绿后严格裁到 512×256 覆盖 `countdown_plate.png`；仍走拼图时把出图回填左下格再跑 `--kind chrome`。中段可读区按 `PLATE_CONTENT` 留白，本包约 80%×72%。翻转成结束招募时按钮在牌面叠半透明主题金，中段需保持均匀浅色。2026-12-10 已按四包 4×4 图重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single rectangular countdown plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal plaque fills the frame: a pale grey-beige marble outer frame with a dark band carrying a shallow carved Greek-key meander, bronze acanthus scroll ornaments at the four corners, perfectly mirrored left to right; the middle is a warm pale marble slab (#d9d3c6 to #c6bfae) with faint veining. The central 80 percent wide by 72 percent tall is a smooth, even, empty marble surface for UI text, with no ornament, no dark band, no gradient, no dark corners. One crisp upper-left highlight, flat engraving language with shallow carved relief, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.2 金币胶囊单独出图（可选）

`RiverGoldPill` 的底板 `gold_plate.png`；运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸，画布 96×24（手机 80×20）。2×2 拼图里 4:1 的胶囊只占格内约 70% 宽，四边细渐变在裁切与缩放后容易糊掉，重出时优先按下方模板单独出图，抠绿后严格裁到 512×256 覆盖 `gold_plate.png`；仍走拼图时把出图回填右上格再跑 `--kind chrome`。可读区按 `PLATE_CONTENT` 留白，本包约 70%×53%。2026-12-10 已重出：默认、宫阙、古希腊取自四包 4×4 图，水墨单独重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single horizontal gold-capsule plate for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal capsule fills the frame: a bronze-gold rim with circular fluted column end caps, and a pale marble face (#d9d3c6 to #c6bfae) with faint veining. All four edges carry a soft inward gradient: bronze-gold and darker marble at the outer rim, fading smoothly into pale marble. The gradient is fully contained in the outer 15 percent of the width and the outer 22 percent of the height, with extra clearance at the bottom, so it never reaches under the text. The central 70 percent wide by 53 percent tall is a smooth, even, bright marble surface for UI text, with no ornament, no dark band, no texture. One crisp upper-left highlight, flat engraving language with shallow carved relief, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.3 回合底板单独出图（可选）

`GameTurnBadge` 的底板 `turn_plate.png`；组件固定为 120×44（手机 96×30），运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸。2×2 拼图里 8:1 的绶带只占格内一条窄带，缩到 512×256 会横向压扁端饰，重出时优先按下方模板单独出图，抠绿后严格裁到 512×256 覆盖 `turn_plate.png`；仍走拼图时把出图回填左上格再跑 `--kind chrome`。可读区按 `PLATE_CONTENT` 留白，本包约 66%×56%。2026-12-10 已按四包 4×4 图重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single horizontal round-number ribbon plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal ribbon fills the frame: a pale marble ribbon face with a shallow carved Greek-key meander band running along the top and bottom edges, bronze trim at both short ends, perfectly mirrored left to right; all ornament is confined to the outer 24 percent of the width at each end. The central 66 percent wide by 56 percent tall, positioned 16 percent from the top, is a smooth, even, empty marble surface for UI text, with no ornament, no meander, no gradient, no dark corners. One crisp upper-left highlight, flat engraving language with shallow carved relief, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.4 方形边框单独出图（可选）

`GamePackArt.apply_frame()` 的 `frame.png`，256×256，叠在升级/刷新/冻结按钮上；中心必须完全透空，只保留边框本身。2×2 拼图里边框只占右下格，需要单独重出时按下方模板出图，抠绿后严格裁到 256×256 覆盖 `frame.png`。2026-12-10 已按四包 4×4 图重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single square button frame for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills both the hollow center and everything outside the frame. Flat orthographic front view, no perspective, exact 1:1 composition. One square frame fills about 92 percent of the image: a continuous border of even thickness, about 10 percent of the frame width, bronze with a shallow carved Greek-key meander band running along the middle of the border, a crisp outer edge and a thin inner hairline, small even corner radius about 6 percent of the width. The center opening, about 72 percent of the width, is completely empty and fully transparent — no fill, no tint, no shadow, no ornament, no icon, no text. One crisp upper-left highlight, ancient Greek marble and bronze language, quiet low luminance. No gradient, no glow, no drop shadow, no 3D, no letters, no numbers, no watermark, no extra objects. Crisp clean cut-out edges against the green background; after green-screen removal only the border band stays opaque and the center opening stays fully transparent.
```

## 3. 指向拼图（1×2）

指向贴图必须醒目：箭头粗实心，目标框只由四个粗 L 形角标组成，两者都要能在花哨卡面上直接辨认。现有成品为细箭头与整框，待按下方 prompt 重出。

```text
A 1x2 grid sheet of two separate game aiming UI assets on one wide canvas, isolated on a flat uniform pure green background (#00ff00). Two equal halves edge to edge, no border, no gap, no grid line. Left half: one single large solid arrowhead pointing exactly right, broad and chunky, about 80 percent of the half width and 55 percent of the half height, flat bronze-gold #c9a24e with a short solid tail and a thick dark bronze #3a2c1a outline about 9 percent of the arrow height on every edge, centered; it must read as a bold solid silhouette at 32 pixels. Right half: one square targeting mark made of exactly four separate bold L-shaped corner brackets, one at each corner, each with two straight arms of equal length about 32 percent of the half width and a thick even stroke about 16 percent of the half width, flat bronze-gold #c9a24e with a thick dark bronze #3a2c1a outline on both sides; the center and the middle of all four edges stay completely transparent, with clear green gaps between the four brackets; no continuous outline, no connecting rail, no meander pattern between the brackets. Shared style: bold high-contrast ancient Greek marble flat engraving, solid flat color areas, thick dark outlines, no low-contrast hairlines, no gradient, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects. Both assets must stay clearly legible over busy marble card art. The right half is cropped to exactly 384 by 384 pixels and the left half to exactly 256 by 128 pixels; crop strictly to these exact sizes without scaling or distortion. Crisp clean cut-out edges against the green background.
```

### 3.1 引导线段（单独出图）

`GameAimLayer` 沿弧线重复贴图的单个虚线段，成品 128×40，运行时按切线旋转并缩放到 `aim-dash` 长度。要求粗实心、带深色描边，与箭头同一醒目规格。

```text
A single horizontal brush-stroke dash segment for a game UI aiming guide line, isolated on a flat uniform pure green background (#00ff00) that fills everything around the stroke. One bold horizontal brush stroke fills about 90 percent of the canvas width and 42 percent of the canvas height, centered, with tapered brush ends, flat bronze-gold #c9a24e with a thick dark bronze #3a2c1a outline on every edge, a solid even core, no arrowhead, no head, no circle, no knot, no ornamental curl, no dry-brush holes, no gradient; the stroke must read as a bold solid dash at 26 pixels long and 8 pixels thick. Shared style: bold high-contrast ancient Greek marble flat engraving, solid flat color areas, thick dark outlines, no low-contrast hairlines, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects. The final asset is exactly 128 pixels wide and 40 pixels tall; crop strictly to this exact pixel size without scaling or distortion. Crisp clean cut-out edges against the green background.
```

```sh
uv run --with pillow --with numpy python scripts/crop_pack_hud_sheet.py --sheet <线段.png> --kind aim-line --out client/assets/packs/greece_marble/common/ui/hud
```

## 4. 河道（16:9 长条）

```text
A single straight horizontal temple stylobate band for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills the whole image above and below the band. Exact 16:9, flat orthographic top-down, no perspective, no elevation. The band runs perfectly horizontally across the full width and occupies about one eighth of the image height, centered vertically. Inside the band: three shallow continuous marble steps running perfectly horizontally, a faint carved Greek-key meander frieze along the middle step, and near the left and right ends one flat circular fluted column plinth seen from directly above, each a pale marble ring with a dark square center hole, completely flat and depthless, no columns in elevation, no capitals in perspective, no vertical faces, no isometric, no 3D, no shadow depth, no statues, no figures, no trees, no objects, no text, no letters, no numbers, no UI, no icons, no creatures, no bright glow. Quiet empty middle for UI text. Seamlessly repeatable left to right, crisp clean cut-out edges, no shadow, no glow, no ground, no background texture. Style: pale grey-beige marble, bronze-gold thin lines, shallow carved Greek meander pattern, ancient Greek temple.
```

## 5. 数字图集（4×3）

```text
A 4x3 grid atlas of twelve game UI glyphs on one square canvas, isolated on a flat uniform pure green background (#00ff00). Four columns by three rows of equal cells, edge to edge, no border, no gap, no grid line. Reading left to right, top to bottom: 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, a period, and a lowercase k. Each glyph is a bold carved marble numeral, centered, consistent height, baseline and stroke weight, about 70 percent of cell height, pale marble face with a bronze outline and one crisp upper-left highlight. No other symbols, no text, no letters beyond k, no watermark, no decorative frame, no shadow, no glow, no 3D. Crisp clean cut-out edges against the green background.
```

## 6. 后处理

```sh
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind icons --out client/assets/packs/greece_marble/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind chrome --out client/assets/packs/greece_marble/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind aim --out client/assets/packs/greece_marble/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind river --out client/assets/packs/greece_marble/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind digits --out client/assets/packs/greece_marble/common/ui/hud
python3 scripts/restyle_pack_digits.py --atlas client/assets/packs/greece_marble/common/ui/hud/digits.png --mode shade
```
