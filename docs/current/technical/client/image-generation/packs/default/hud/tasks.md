# default HUD 任务

> 状态：已实现；金币 prompt 于 2026-12-10 调整（胶囊四边渐变、图标主题化），回合 prompt 与图于 2026-12-10 补齐并重出，操作图标与方形边框于 2026-12-10 按四包 4×4 图重出（整块不透明方底牌，记录见[资源包](../README.md) §2.1.1）；四件底板已于 2026-12-10 按四包 4×4 图重出（水墨金币单独重出）；指向箭头与目标框 prompt 于 2026-12-10 改为醒目规格（粗实心箭头、四角粗 L 形角标），成品待重出
> 范围：默认包对局 HUD 的五次出图任务：图标、装饰拼图、指向拼图、河道与数字图集。成品槽位与组件回退见[纹理登记册](../../../../textures.md) §1.4；河道在页面中的位置见 [game/README.md](../pages/game/README.md) §2。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | 全平台共用（`common/ui/hud/`） |
| 成品尺寸 | 图标 256×256；回合/金币/倒计时 512×256；边框 256×256；箭头 256×128；目标框 384×384；河道 1408×96；数字 512×528 |
| 出图画布 | 拼图用方形画布（未登记）；河道 `16:9`、`quality=2K` |
| 内容位置 | 拼图按 2×2 / 1×2 / 4×3 等分；格内主体不贴边；底板中段留安静区 |
| 绿幕/拼图 | 纯绿底 `#00ff00`；生成后抠绿、按格裁切、按 alpha 收紧 |
| 成品路径 | `client/assets/common/ui/hud/` |
| 后处理 | `scripts/crop_pack_hud_sheet.py`、`scripts/restyle_pack_digits.py`、`make asset-compress`、`make client-import` |
| 状态 | 已生成（2026-12-10 重出回合底板） |

## 1. 图标拼图（2×2）

一次出图，格序：左上金币、右上升级、左下刷新、右下冻结。四枚都裁到 256×256。

```text
A 2x2 grid sheet of four separate square game UI icons on one square canvas, isolated on a flat uniform pure green background (#00ff00) that fills the whole image. The canvas is divided into four equal quadrants edge to edge, with no border, no frame, no gap and no grid line. Each quadrant contains exactly one centered asset. Top-left stays a bare coin glyph with no plaque behind it: a brass star-chart coin, round muted-brass disc with a small square hole, one thin engraved ring of four compass points around the hole, a thick deep-indigo outline ring, flat two-step shading with the light from the upper left, occupying about 70 percent of the cell. The other three quadrants each contain one fully opaque square icon plaque occupying about 78 percent of the cell: a solid filled deep-indigo face (#1b2233) with a thin brass rim and a small even corner radius, and the icon drawn on the face at about 80 percent of the plaque width. Top-right plaque: a bold upward chevron arrow with a short base bar, engraved brass, used as an upgrade icon. Bottom-left plaque: a circular refresh arrow with two arrowheads chasing each other, engraved brass. Bottom-right plaque: a sharp six-point snowflake, engraved pale blue-steel. The three plaque faces must stay completely opaque, with no transparency inside their silhouettes. The coin stays a bare glyph with no plaque behind it. Shared style: flat vector game icon, single soft light from the upper left, at most two flat tones per object, one crisp highlight, no gradient, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects, no decorative frame. Crisp clean cut-out edges against the green background.
```

### 1.1 升级/刷新/冻结单独出图（可选）

`GameIconButton` 的三枚操作图标各 256×256；2×2 拼图里每枚只占一格，需要单独重出时按下方骨架逐枚出图，抠绿后严格裁到 256×256，分别覆盖 `icon_upgrade.png`、`icon_reroll.png`、`icon_freeze.png`。每枚是整块不透明的方形底牌：抠绿只去牌外一圈绿幕，牌面内 alpha 全为 255；图标画在牌面中央，占牌宽约 80%。prompt 已补，现有图未重出。四包可合成一张 4×4 图一次出图，见[资源包](../../README.md) §2.1.1。

```text
A single square game UI icon plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills everything outside the plaque. Flat orthographic front view, no perspective, exact 1:1 composition. One fully opaque square plaque fills about 88 percent of the frame, centered, with a small even corner radius of about 6 percent of its width, a thin continuous brass rim just inside its edge, and a solid filled deep-indigo face (#1b2233) with no transparency anywhere inside the plaque. Centered on the face: <主体>, occupying about 80 percent of the plaque width, engraved muted brass #f0c66b with a dark outline, readable at 24 pixels. One crisp upper-left highlight, flat two-step shading, quiet low luminance. No gradient, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects, no outer decorative frame beyond the thin rim. Crisp clean cut-out edges against the green background; after green-screen removal the plaque interior must stay fully opaque.
```

| 成品 | `<主体>` |
| --- | --- |
| `icon_upgrade.png` | a bold upward chevron arrow with a short base bar |
| `icon_reroll.png` | a circular refresh arrow with two arrowheads chasing each other |
| `icon_freeze.png` | a sharp six-point snowflake in pale blue-steel |

## 2. 装饰拼图（2×2）

一次出图，格序：左上回合绶带、右上金币胶囊、左下倒计时牌匾、右下方形边框。四包的四件底板也可合成一张 4×4 图一次生成，见[资源包](../../README.md) §2.1.2。

```text
A 2x2 grid sheet of four separate horizontal game UI decorations on one square canvas, isolated on a flat uniform pure green background (#00ff00) that fills the whole image. The canvas is divided into four equal quadrants edge to edge, with no border, no frame, no gap and no grid line. Each quadrant contains exactly one wide decoration, centered, seen flat and orthographic. Top-left: a narrow horizontal ribbon plaque, roughly 8:1, antique parchment with a thin double brass rule along the top and bottom edges, quiet empty center. Top-right: a horizontal capsule plate, roughly 4:1, warm parchment face with brass rim and small end caps; all four edges carry a soft inward gradient from muted brass #f0c66b and indigo shadow at the outer rim, fading smoothly into warm parchment before the central readable area; the central 72 percent wide by 64 percent tall stays an even, bright parchment surface, quiet empty center. Bottom-left: a rectangular hanging plaque, roughly 3:1, dark aged parchment with a brass frame and a small ornamental bracket at each short end, quiet empty center. Bottom-right: a single square picture frame, roughly 1:1, antique brass bevel with a completely transparent hollow center and a crisp continuous border. Shared style: flat antique map and parchment UI, muted brass #f0c66b and #b98a2f, indigo shadows, low-luminance, no gradient except the soft four-edge inward fade on the capsule plate, no glow, no drop shadow, no 3D, no text, no letters, no numbers, no watermark, no icons, no objects inside the plaques. Crisp clean cut-out edges against the green background.
```

### 2.1 倒计时牌单独出图（可选）

`GameStatus` 的倒计时、结束招募翻转与战斗中三态共用同一张牌；运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸，画布 120×44（手机 96×30）。需要单独重出时按下方模板出图，抠绿后严格裁到 512×256 覆盖 `countdown_plate.png`；仍走拼图时把出图回填左下格再跑 `--kind chrome`。中段可读区按 `PLATE_CONTENT` 留白，本包约 80%×72%。翻转成结束招募时按钮在牌面叠半透明主题金，中段需保持均匀浅色。2026-12-10 已按四包 4×4 图重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single rectangular countdown plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal plaque fills the frame: an antique indigo-black chart-leather outer frame with engraved muted brass acanthus scrollwork and four corner rosettes, perfectly mirrored left to right, and a warm parchment face (#cdb488 to #b89a6d) with faint aged paper grain in the middle. The central 80 percent wide by 72 percent tall is a smooth, even, empty parchment surface for UI text, with no ornament, no gradient, no dark corners. One crisp upper-left highlight, flat two-step shading, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.2 金币胶囊单独出图（可选）

`RiverGoldPill` 的底板 `gold_plate.png`；运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸，画布 96×24（手机 80×20）。2×2 拼图里 4:1 的胶囊只占格内约 70% 宽，四边细渐变在裁切与缩放后容易糊掉，重出时优先按下方模板单独出图，抠绿后严格裁到 512×256 覆盖 `gold_plate.png`；仍走拼图时把出图回填右上格再跑 `--kind chrome`。可读区按 `PLATE_CONTENT` 留白，本包约 72%×64%。2026-12-10 已重出：默认、宫阙、古希腊取自四包 4×4 图，水墨单独重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single horizontal gold-capsule plate for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal capsule fills the frame: an antique brass rim with small mirrored end caps, and a warm parchment face (#cdb488 to #b89a6d). All four edges carry a soft inward gradient: muted brass #f0c66b and deep indigo shadow at the outer rim, fading smoothly into warm parchment. The gradient is fully contained in the outer 14 percent of the width and the outer 18 percent of the height, so it never reaches under the text. The central 72 percent wide by 64 percent tall is a smooth, even, bright parchment surface for UI text, with no ornament, no dark band, no texture. One crisp upper-left highlight, flat two-step shading, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.3 回合底板单独出图（可选）

`GameTurnBadge` 的底板 `turn_plate.png`；组件固定为 120×44（手机 96×30），运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸。2×2 拼图里 8:1 的绶带只占格内一条窄带，缩到 512×256 会横向压扁端饰，重出时优先按下方模板单独出图，抠绿后严格裁到 512×256 覆盖 `turn_plate.png`；仍走拼图时把出图回填左上格再跑 `--kind chrome`。可读区按 `PLATE_CONTENT` 留白，本包约 66%×56%。2026-12-10 已按四包 4×4 图重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single horizontal round-number ribbon plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal plaque fills the frame: an antique parchment ribbon face with a thin double brass rule running along the top and bottom edges, small flat brass end caps at both short ends, perfectly mirrored left to right; all ornament is confined to the outer 24 percent of the width at each end. The central 66 percent wide by 56 percent tall, positioned 16 percent from the top, is a smooth, even, empty parchment surface for UI text, with no ornament, no rule, no gradient, no dark corners. One crisp upper-left highlight, flat two-step shading, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.4 方形边框单独出图（可选）

`GamePackArt.apply_frame()` 的 `frame.png`，256×256，叠在升级/刷新/冻结按钮上；中心必须完全透空，只保留边框本身。2×2 拼图里边框只占右下格，需要单独重出时按下方模板出图，抠绿后严格裁到 256×256 覆盖 `frame.png`。2026-12-10 已按四包 4×4 图重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single square button frame for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills both the hollow center and everything outside the frame. Flat orthographic front view, no perspective, exact 1:1 composition. One square frame fills about 92 percent of the image: a continuous border of even thickness, about 10 percent of the frame width, antique brass bevel with a crisp outer edge and a thin inner hairline, small even corner radius about 6 percent of the width. The center opening, about 72 percent of the width, is completely empty and fully transparent — no fill, no tint, no shadow, no ornament, no icon, no text. One crisp upper-left highlight, flat two-step shading, quiet low luminance. No gradient, no glow, no drop shadow, no 3D, no letters, no numbers, no watermark, no extra objects. Crisp clean cut-out edges against the green background; after green-screen removal only the border band stays opaque and the center opening stays fully transparent.
```

## 3. 指向拼图（1×2）

一次出图，左箭头、右目标框。指向贴图必须醒目：箭头粗实心，目标框只由四个粗 L 形角标组成，两者都要能在花哨卡面上直接辨认。现有成品为细箭头与整框，待按下方 prompt 重出。

```text
A 1x2 grid sheet of two separate game aiming UI assets on one wide canvas, isolated on a flat uniform pure green background (#00ff00) that fills the whole image. The canvas is divided into two equal halves edge to edge, with no border, no frame, no gap and no grid line. Left half: one single large solid arrowhead pointing exactly to the right, broad and chunky, about 80 percent of the half width and 55 percent of the half height, flat bright brass #f0c66b with a short solid tail, a thick deep-indigo #1b2233 outline about 9 percent of the arrow height on every edge, symmetric and centered; it must read as a bold solid silhouette at 32 pixels. Right half: one square targeting mark made of exactly four separate bold L-shaped corner brackets, one at each corner, each with two straight arms of equal length about 32 percent of the half width and a thick even stroke about 16 percent of the half width, flat bright brass #f0c66b with a thick deep-indigo #1b2233 outline on both sides; the center and the middle of all four edges stay completely transparent, with clear green gaps between the four brackets; no continuous outline, no connecting rail, no ornament. Shared style: bold high-contrast flat woodcut print, solid flat color areas, thick dark outlines, no low-contrast hairlines, no gradient, no glow, no shadow, no 3D, no texture noise, no text, no letters, no numbers, no watermark, no extra objects. Both assets must stay clearly legible over busy parchment card art. The right half is cropped to exactly 384 by 384 pixels and the left half to exactly 256 by 128 pixels; crop strictly to these exact sizes without scaling or distortion. Crisp clean cut-out edges against the green background.
```

### 3.1 引导线段（单独出图）

`GameAimLayer` 沿弧线重复贴图的单个虚线段，成品 128×40，运行时按切线旋转并缩放到 `aim-dash` 长度。要求粗实心、带深色描边，与箭头同一醒目规格。

```text
A single horizontal brush-stroke dash segment for a game UI aiming guide line, isolated on a flat uniform pure green background (#00ff00) that fills everything around the stroke. One bold horizontal brush stroke fills about 90 percent of the canvas width and 42 percent of the canvas height, centered, with tapered brush ends, flat bright brass #f0c66b with a thick deep-indigo #1b2233 outline on every edge, a solid even core, no arrowhead, no head, no circle, no knot, no ornamental curl, no dry-brush holes, no gradient; the stroke must read as a bold solid dash at 26 pixels long and 8 pixels thick. Shared style: bold high-contrast flat woodcut print, solid flat color areas, thick dark outlines, no low-contrast hairlines, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects. The final asset is exactly 128 pixels wide and 40 pixels tall; crop strictly to this exact pixel size without scaling or distortion. Crisp clean cut-out edges against the green background.
```

```sh
uv run --with pillow --with numpy python scripts/crop_pack_hud_sheet.py --sheet <线段.png> --kind aim-line --out client/assets/common/ui/hud
```

## 4. 河道（16:9 长条）

成品 1408×96；纯绿底，河道带占画面高度约 1/8、水平居中。

```text
A single straight horizontal river band for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills the whole image above and below the band. Exact 16:9, flat orthographic top-down, no perspective. The band runs perfectly horizontally across the full width and occupies about one eighth of the image height, centered vertically. Inside the band: even dark teal water #163038 with very subtle broad wave arcs, two thin muted-gold lines running along the top and bottom banks, straight parallel banks, quiet empty middle, no bends, no curves, no walls, no stairs, no bridges, no buildings, no reflections, no glints, no objects, no text, no letters, no numbers, no UI, no icons, no figures, no creatures, no bright glow. Seamlessly repeatable left to right, crisp clean cut-out edges, no shadow, no glow, no ground, no background texture. Style: antique warm parchment and dark indigo, muted brass and engraved gold hairlines, quiet low-luminance.
```

## 5. 数字图集（4×3）

四列三行，行优先：`0 1 2 3 / 4 5 6 7 / 8 9 . k`；格位严格等分，不做单格收缩。

```text
A 4x3 grid atlas of sixteen game UI glyphs on one square canvas, isolated on a flat uniform pure green background (#00ff00) that fills the whole image. The canvas is divided into twelve equal cells, four columns by three rows, edge to edge, with no border, no frame, no gap and no grid line. Reading left to right, top to bottom, the cells contain exactly: 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, a period, and a lowercase k. Each glyph is a bold engraved numeral, centered in its cell, with consistent height, baseline and stroke weight, occupying about 70 percent of the cell height, warm parchment face with a thin dark outline and a single upper-left highlight. All glyphs share exactly the same size and optical weight. No other symbols, no text, no letters beyond k, no watermark, no decorative frame, no shadow, no glow, no 3D. Crisp clean cut-out edges against the green background.
```

## 6. 后处理

```sh
python3 scripts/crop_pack_hud_sheet.py --sheet <icons.png> --kind icons --out client/assets/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <chrome.png> --kind chrome --out client/assets/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <aim.png> --kind aim --out client/assets/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <river.png> --kind river --out client/assets/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <digits.png> --kind digits --out client/assets/common/ui/hud
python3 scripts/restyle_pack_digits.py --atlas client/assets/common/ui/hud/digits.png --mode shade
```

- 输出文件名与尺寸由 `crop_pack_hud_sheet.py` 的 `LAYOUTS` 固定，不手改名。
- 数字图集单色化后 RGB 置白、alpha 保留浮雕，颜色由运行时 `plate_text_color()` 给出。
- 完成后执行 `make asset-compress` 与 `make client-import`，并用 `make ui-preview PAGE=game FIXTURE=game` 检查四类材质。
