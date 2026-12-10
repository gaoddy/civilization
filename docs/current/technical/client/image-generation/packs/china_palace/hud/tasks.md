# china_palace HUD 任务

> 状态：已实现；金币 prompt 于 2026-12-10 调整（胶囊四边渐变、图标主题化），回合 prompt 与图于 2026-12-10 补齐并重出，操作图标与方形边框于 2026-12-10 按四包 4×4 图重出（整块不透明方底牌，记录见[资源包](../README.md) §2.1.1）；四件底板已于 2026-12-10 按四包 4×4 图重出（水墨金币单独重出）；指向箭头与目标框 prompt 于 2026-12-10 改为醒目规格（粗实心箭头、四角粗 L 形角标），成品待重出
> 范围：宫阙包 HUD 的五次出图任务。槽位与组件回退见[纹理登记册](../../../../textures.md) §1.4。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | 全平台共用 |
| 成品尺寸 | 图标 256×256；底板 512×256；边框 256×256；箭头 256×128；目标框 384×384；河道 1408×96；数字 512×528 |
| 出图画布 | 图标/装饰/数字 `1:1`、`quality=2K`（2048×2048）；指向 `16:9`、`quality=2K`（2816×1584）；河道 `16:9`、`quality=2K`（2816×1584） |
| 内容位置 | 拼图按 2×2 / 1×2 / 4×3 等分；格内主体不贴边；底板中段留安静区 |
| 绿幕/拼图 | 纯绿底 `#00ff00`；抠绿后按格裁切 |
| 成品路径 | `client/assets/packs/china_palace/common/ui/hud/` |
| 后处理 | `crop_pack_hud_sheet.py`、`restyle_pack_digits.py --mode shade`、`make asset-compress`、`make client-import` |
| 状态 | 已生成（2026-12-10 重出） |

## 1. 图标拼图（2×2）

```text
A 2x2 grid sheet of four separate square game UI icons on one square canvas, isolated on a flat uniform pure green background (#00ff00). Four equal quadrants edge to edge, no border, no frame, no gap, no grid line. Each quadrant contains exactly one centered asset. Top-left stays a bare coin glyph with no plaque behind it: a palace cash coin, round gold disc with a small square hole, thick dark-red outline ring, one thin gold key-fret ring around the hole, flat two-step shading, occupying about 70 percent of the cell. The other three quadrants each contain one fully opaque square icon plaque occupying about 78 percent of the cell: a solid filled deep vermilion lacquer face (#8c2f24) with a thin gold rim and a small even corner radius, and the icon drawn on the face at about 80 percent of the plaque width. Top-right plaque: a bold upward chevron arrow with a short base bar, gold with a dark-red outline, upgrade icon. Bottom-left plaque: a circular refresh arrow with two arrowheads chasing each other, gold with a dark-red outline. Bottom-right plaque: a sharp six-point snowflake, pale gold with vermilion accents. The three plaque faces must stay completely opaque, with no transparency inside their silhouettes. The coin stays a bare glyph with no plaque behind it. Shared style: imperial Chinese palace game icon, warm gold, deep vermilion, dark brown outlines, at most two flat tones per object, one crisp highlight, no gradient, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no decorative frame. Crisp clean cut-out edges against the green background.
```

### 1.1 升级/刷新/冻结单独出图（可选）

`GameIconButton` 的三枚操作图标各 256×256；2×2 拼图里每枚只占一格，需要单独重出时按下方骨架逐枚出图，抠绿后严格裁到 256×256，分别覆盖 `icon_upgrade.png`、`icon_reroll.png`、`icon_freeze.png`。每枚是整块不透明的方形底牌：抠绿只去牌外一圈绿幕，牌面内 alpha 全为 255；图标画在牌面中央，占牌宽约 80%。prompt 已补，现有图未重出。四包可合成一张 4×4 图一次出图，见[资源包](../../README.md) §2.1.1。

```text
A single square game UI icon plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills everything outside the plaque. Flat orthographic front view, no perspective, exact 1:1 composition. One fully opaque square plaque fills about 88 percent of the frame, centered, with a small even corner radius of about 6 percent of its width, a thin continuous gold trim just inside its edge, and a solid filled deep vermilion lacquer face (#8c2f24) with no transparency anywhere inside the plaque. Centered on the face: <主体>, occupying about 80 percent of the plaque width, warm gold with a dark-red outline, readable at 24 pixels. Imperial Chinese palace language, at most two flat tones per object, one crisp highlight, one small gold key-fret corner mark on the plaque rim, quiet low luminance. No gradient, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects, no outer decorative frame beyond the thin trim. Crisp clean cut-out edges against the green background; after green-screen removal the plaque interior must stay fully opaque.
```

| 成品 | `<主体>` |
| --- | --- |
| `icon_upgrade.png` | a bold upward chevron arrow with a short base bar |
| `icon_reroll.png` | a circular refresh arrow with two arrowheads chasing each other |
| `icon_freeze.png` | a sharp six-point snowflake in pale gold with vermilion accents |

## 2. 装饰拼图（2×2）

一次出图，格序：左上回合绶带、右上金币胶囊、左下倒计时牌匾、右下方形边框。四包的四件底板也可合成一张 4×4 图一次生成，见[资源包](../../README.md) §2.1.2。

```text
A 2x2 grid sheet of four separate horizontal game UI decorations on one square canvas, isolated on a flat uniform pure green background (#00ff00). Four equal quadrants edge to edge, no border, no frame, no gap, no grid line. Top-left: a narrow horizontal ribbon plaque, roughly 8:1, warm beige palace paper with thin gold key-fret rules and a small vermilion seal, quiet empty center. Top-right: a horizontal capsule plate, roughly 4:1, warm beige paper face with deep vermilion lacquer rim and gold end caps; all four edges carry a soft inward gradient from deep vermilion lacquer and gold trim at the outer rim, fading smoothly into warm beige palace paper before the central readable area; the central 76 percent wide by 64 percent tall stays an even, bright paper surface, quiet empty center. Bottom-left: a rectangular hanging plaque, roughly 3:1, warm beige paper with a vermilion lacquer frame, quiet empty center. Bottom-right: a single square picture frame, roughly 1:1, gold key-fret border with vermilion lacquer corners, completely transparent hollow center, crisp continuous border. Shared style: imperial Chinese palace UI, warm beige #d9c9a8, deep vermilion red, muted gold, no gradient except the soft four-edge inward fade on the capsule plate, no glow, no drop shadow, no 3D, no text, no letters, no numbers, no watermark, no icons or objects inside the plaques. Crisp clean cut-out edges against the green background.
```

### 2.1 倒计时牌单独出图（可选）

`GameStatus` 的倒计时、结束招募翻转与战斗中三态共用同一张牌；运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸，画布 120×44（手机 96×30）。需要单独重出时按下方模板出图，抠绿后严格裁到 512×256 覆盖 `countdown_plate.png`；仍走拼图时把出图回填左下格再跑 `--kind chrome`。中段可读区按 `PLATE_CONTENT` 留白，本包约 80%×68%。翻转成结束招募时按钮在牌面叠半透明主题金，中段需保持均匀浅色。2026-12-10 已按四包 4×4 图重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single rectangular countdown plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal plaque fills the frame: a deep vermilion red lacquer frame with thin gold trim, gold floral corner brackets in all four corners, one small gold knotted ornament centered on the top edge rising just above the frame, and two small gold pendant drops on the bottom edge, perfectly mirrored left to right; the middle is warm beige palace paper (#d9c9a8) with fine paper fibres and a very faint vermilion wash. The central 80 percent wide by 68 percent tall is a smooth, even, empty paper surface for UI text, with no ornament, no dark band, no gradient, no dark corners. One crisp upper-left highlight, flat printmaking language, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.2 金币胶囊单独出图（可选）

`RiverGoldPill` 的底板 `gold_plate.png`；运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸，画布 96×24（手机 80×20）。2×2 拼图里 4:1 的胶囊只占格内约 70% 宽，四边细渐变在裁切与缩放后容易糊掉，重出时优先按下方模板单独出图，抠绿后严格裁到 512×256 覆盖 `gold_plate.png`；仍走拼图时把出图回填右上格再跑 `--kind chrome`。可读区按 `PLATE_CONTENT` 留白，本包约 76%×64%。2026-12-10 已重出：默认、宫阙、古希腊取自四包 4×4 图，水墨单独重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single horizontal gold-capsule plate for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal capsule fills the frame: a deep vermilion lacquer rim with thin gold trim and small mirrored gold end caps, and a warm beige palace paper face (#d9c9a8). All four edges carry a soft inward gradient: deep vermilion red lacquer and gold trim at the outer rim, fading smoothly into warm beige palace paper. The gradient is fully contained in the outer 12 percent of the width and the outer 18 percent of the height, so it never reaches under the text. The central 76 percent wide by 64 percent tall is a smooth, even, bright paper surface for UI text, with no ornament, no dark band, no texture. One crisp upper-left highlight, flat printmaking language, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.3 回合底板单独出图（可选）

`GameTurnBadge` 的底板 `turn_plate.png`；组件固定为 120×44（手机 96×30），运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸。2×2 拼图里 8:1 的绶带只占格内一条窄带，缩到 512×256 会横向压扁端饰，重出时优先按下方模板单独出图，抠绿后严格裁到 512×256 覆盖 `turn_plate.png`；仍走拼图时把出图回填左上格再跑 `--kind chrome`。可读区按 `PLATE_CONTENT` 留白，本包约 66%×48%。2026-12-10 已按四包 4×4 图重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single horizontal round-number ribbon plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal ribbon fills the frame: a warm beige palace paper ribbon face with thin gold key-fret rules running along the top and bottom edges, a small vermilion seal at each short end, gold trim, perfectly mirrored left to right; all ornament is confined to the outer 24 percent of the width at each end. The central 66 percent wide by 48 percent tall, positioned 12 percent from the top, is a smooth, even, empty palace paper surface for UI text, with no ornament, no rule, no gradient, no dark corners. One crisp upper-left highlight, flat printmaking language, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.4 方形边框单独出图（可选）

`GamePackArt.apply_frame()` 的 `frame.png`，256×256，叠在升级/刷新/冻结按钮上；中心必须完全透空，只保留边框本身。2×2 拼图里边框只占右下格，需要单独重出时按下方模板出图，抠绿后严格裁到 256×256 覆盖 `frame.png`。2026-12-10 已按四包 4×4 图重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single square button frame for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills both the hollow center and everything outside the frame. Flat orthographic front view, no perspective, exact 1:1 composition. One square frame fills about 92 percent of the image: a continuous border of even thickness, about 10 percent of the frame width, gold key-fret pattern on the border band with deep vermilion lacquer corner blocks, a crisp outer edge and a thin inner hairline, small even corner radius about 6 percent of the width. The center opening, about 72 percent of the width, is completely empty and fully transparent — no fill, no tint, no shadow, no ornament, no icon, no text. One crisp upper-left highlight, imperial Chinese palace language, quiet low luminance. No gradient, no glow, no drop shadow, no 3D, no letters, no numbers, no watermark, no extra objects. Crisp clean cut-out edges against the green background; after green-screen removal only the border band stays opaque and the center opening stays fully transparent.
```

## 3. 指向拼图（1×2）

指向贴图必须醒目：箭头粗实心，目标框只由四个粗 L 形角标组成，两者都要能在花哨卡面上直接辨认。现有成品为细箭头与整框，待按下方 prompt 重出。

```text
A 1x2 grid sheet of two separate game aiming UI assets on one wide canvas, isolated on a flat uniform pure green background (#00ff00). Two equal halves edge to edge, no border, no gap, no grid line. Left half: one single large solid arrowhead pointing exactly right, broad and chunky, about 80 percent of the half width and 55 percent of the half height, flat warm gold #e8b53f with a short solid tail and a thick deep-vermilion #8c2f24 outline about 9 percent of the arrow height on every edge, centered; it must read as a bold solid silhouette at 32 pixels. Right half: one square targeting mark made of exactly four separate bold L-shaped corner brackets, one at each corner, each with two straight arms of equal length about 32 percent of the half width and a thick even stroke about 16 percent of the half width, flat warm gold #e8b53f with a thick deep-vermilion #8c2f24 outline on both sides; the center and the middle of all four edges stay completely transparent, with clear green gaps between the four brackets; no continuous outline, no connecting rail, no key-fret pattern between the brackets. Shared style: bold high-contrast imperial Chinese palace flat print, solid flat color areas, thick dark outlines, no low-contrast hairlines, no gradient, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects. Both assets must stay clearly legible over busy beige-paper card art. The right half is cropped to exactly 384 by 384 pixels and the left half to exactly 256 by 128 pixels; crop strictly to these exact sizes without scaling or distortion. Crisp clean cut-out edges against the green background.
```

### 3.1 引导线段（单独出图）

`GameAimLayer` 沿弧线重复贴图的单个虚线段，成品 128×40，运行时按切线旋转并缩放到 `aim-dash` 长度。要求粗实心、带深色描边，与箭头同一醒目规格。

```text
A single horizontal brush-stroke dash segment for a game UI aiming guide line, isolated on a flat uniform pure green background (#00ff00) that fills everything around the stroke. One bold horizontal brush stroke fills about 90 percent of the canvas width and 42 percent of the canvas height, centered, with tapered brush ends, flat warm gold #e8b53f with a thick deep-vermilion #8c2f24 outline on every edge, a solid even core, no arrowhead, no head, no circle, no knot, no ornamental curl, no dry-brush holes, no gradient; the stroke must read as a bold solid dash at 26 pixels long and 8 pixels thick. Shared style: bold high-contrast imperial Chinese palace flat print, solid flat color areas, thick dark outlines, no low-contrast hairlines, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects. The final asset is exactly 128 pixels wide and 40 pixels tall; crop strictly to this exact pixel size without scaling or distortion. Crisp clean cut-out edges against the green background.
```

```sh
uv run --with pillow --with numpy python scripts/crop_pack_hud_sheet.py --sheet <线段.png> --kind aim-line --out client/assets/packs/china_palace/common/ui/hud
```

## 4. 河道（16:9 长条）

```text
A single straight horizontal white marble balustrade walkway band for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills the whole image above and below the band. Exact 16:9, flat orthographic top-down, no perspective, no elevation. The band runs perfectly horizontally across the full width and occupies about one eighth of the image height, centered vertically. Inside the band: the top view of an imperial palace marble terrace walkway, a long quiet warm beige stone path down the middle, framed along both the top and bottom edges by white marble balustrades seen from directly above: evenly spaced square carved posts with simple flat caps, low plain marble panels between them, and a thin gold key-fret inlay along the stone; one deep vermilion red lacquer end block with gold key-fret filigree at each end of the band, low and flat, no side face, no height, no shadow depth. Style: warm beige palace paper, warm beige stone path, white marble, deep vermilion red lacquer, gold key-fret filigree, imperial Chinese palace. Quiet empty middle of the path for UI text, no objects, no people, no flags, no weapons, no water, no steps, no crenellation, no battlement, no watchtower, no wall, no text, no letters, no numbers, no UI, no icons, no figures, no creatures, no bright glow. Mirrored left to right, crisp clean cut-out edges, no shadow, no glow, no ground, no background texture.
```

## 5. 数字图集（4×3）

```text
A 4x3 grid atlas of twelve game UI glyphs on one square canvas, isolated on a flat uniform pure green background (#00ff00). Four columns by three rows of equal cells, edge to edge, no border, no gap, no grid line. Reading left to right, top to bottom: 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, a period, and a lowercase k. Each glyph is a bold engraved numeral, centered, consistent height, baseline and stroke weight, about 70 percent of cell height, warm gold face with a deep vermilion outline and one crisp upper-left highlight. No other symbols, no text, no letters beyond k, no watermark, no decorative frame, no shadow, no glow, no 3D. Crisp clean cut-out edges against the green background.
```

## 6. 后处理

```sh
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind icons --out client/assets/packs/china_palace/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind chrome --out client/assets/packs/china_palace/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind aim --out client/assets/packs/china_palace/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind river --out client/assets/packs/china_palace/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind digits --out client/assets/packs/china_palace/common/ui/hud
python3 scripts/restyle_pack_digits.py --atlas client/assets/packs/china_palace/common/ui/hud/digits.png --mode shade
```

## 7. 出图记录

2026-12-10 用 EvoLink `doubao-seedream-5.5` 重出五类素材，`quality 2K`、`output_format png`、`n 1`；每张结算 1.904 credits（≈$0.028）。

- 图标拼图：`task-unified-1796841360-eocx1z5s`，`1:1`（2048×2048）
- 装饰拼图：`task-unified-1796841360-h30z2j06`，`1:1`（2048×2048）
- 指向拼图：`task-unified-1796843741-cdjt9341`，`16:9`（2816×1584），独立 quote `0d9daae0-2699-4138-b5b7-294b4a91ac86`；最初的 4096×2048 像素画布被服务端以 `invalid_parameter` 拒绝，未落库
- 河道：`task-unified-1796841359-ltfwkagj`，`16:9`（2816×1584）
- 数字图集：`task-unified-1796841360-0vclch0m`，`1:1`（2048×2048）
- 公共 quote：`54dee497-7743-4572-865f-cb4bf5a79f0d`
- 后处理：`crop_pack_hud_sheet.py` 按 kind 裁切抠绿，数字图集再走 `restyle_pack_digits.py --mode shade`。

河道改为汉白玉栏杆御道后单独重出一次（2026-12-10，MCP `estimate_cost` 估价 1.904 credits ≈ $0.028）：

- 河道：`task-unified-1796849207-ylnftf67`，`16:9`（2816×1584），`background=opaque`、`output_format=png`；计价 `request_hash 37ac5c89…`、`request_id 20261210044722910745596jIwvdesE`；实测扣费 1.904 credits。
- 后处理：`crop_pack_hud_sheet.py --kind river` 抠绿按 alpha 收紧后缩放到 1408×96。
