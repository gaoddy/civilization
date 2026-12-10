# china_ink HUD 任务

> 状态：已实现；金币 prompt 于 2026-12-10 调整（胶囊四边渐变、图标主题化），回合 prompt 与图于 2026-12-10 补齐并重出，操作图标与方形边框于 2026-12-10 按四包 4×4 图重出（整块不透明方底牌，记录见[资源包](../../README.md) §2.1.1）；四件底板已于 2026-12-10 按四包 4×4 图重出（水墨金币单独重出）；河道于 2026-12-10 取消长城强制，改为淡墨水面为主、长城可自由保留，新 prompt 已就绪、素材可选重出
> 范围：水墨包 HUD 的五次出图任务。槽位与组件回退见[纹理登记册](../../../../textures.md) §1.4。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | 全平台共用 |
| 成品尺寸 | 图标 256×256；底板 512×256；边框 256×256；箭头 256×128；目标框 384×384；河道 1408×96；数字 512×528 |
| 出图画布 | 拼图用方形画布（未登记）；河道 `16:9`、`quality=2K` |
| 内容位置 | 拼图按 2×2 / 1×2 / 4×3 等分；格内主体不贴边；底板中段留安静区 |
| 绿幕/拼图 | 纯绿底 `#00ff00`；抠绿后按格裁切 |
| 成品路径 | `client/assets/packs/china_ink/common/ui/hud/` |
| 后处理 | `crop_pack_hud_sheet.py`、`restyle_pack_digits.py --mode ink`、`make asset-compress`、`make client-import` |
| 状态 | 已生成（2026-12-10 重出回合底板） |

## 1. 图标拼图（2×2）

```text
A 2x2 grid sheet of four separate square game UI icons on one square canvas, isolated on a flat uniform pure green background (#00ff00). Four equal quadrants edge to edge, no border, no frame, no gap, no grid line. Each quadrant contains exactly one centered asset. Top-left stays a bare coin glyph with no plaque behind it: an ink-wash cash coin, round pale-gold disc with a small square hole, thick black ink outline, one dry-brush ink ring around the hole, one tiny cinnabar accent on the rim, flat two-step shading, occupying about 70 percent of the cell. The other three quadrants each contain one fully opaque square icon plaque occupying about 78 percent of the cell: a solid filled ink-black face (#12191d) with a thin muted-gold rim and a small even corner radius, and the icon drawn on the face at about 80 percent of the plaque width. Top-right plaque: a bold upward chevron arrow with a short base bar, muted gold with black ink outline, upgrade icon. Bottom-left plaque: a circular refresh arrow with two arrowheads chasing each other, muted gold with black ink outline. Bottom-right plaque: a sharp six-point snowflake, pale blue-grey with black ink outline. The three plaque faces must stay completely opaque, with no transparency inside their silhouettes. The coin stays a bare glyph with no plaque behind it. Shared style: Chinese ink-wash and woodcut game icon, soft black ink outlines, at most two flat tones per object, one cinnabar accent at most, no gradient, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no decorative frame. Crisp clean cut-out edges against the green background.
```

### 1.1 升级/刷新/冻结单独出图（可选）

`GameIconButton` 的三枚操作图标各 256×256；2×2 拼图里每枚只占一格，需要单独重出时按下方骨架逐枚出图，抠绿后严格裁到 256×256，分别覆盖 `icon_upgrade.png`、`icon_reroll.png`、`icon_freeze.png`。每枚是整块不透明的方形底牌：抠绿只去牌外一圈绿幕，牌面内 alpha 全为 255；图标画在牌面中央，占牌宽约 80%。prompt 已补，现有图未重出。四包可合成一张 4×4 图一次出图，见[资源包](../../README.md) §2.1.1。

```text
A single square game UI icon plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills everything outside the plaque. Flat orthographic front view, no perspective, exact 1:1 composition. One fully opaque square plaque fills about 88 percent of the frame, centered, with a small even corner radius of about 6 percent of its width, a thin continuous muted-gold rim just inside its edge, and a solid filled ink-black face (#12191d) with no transparency anywhere inside the plaque. Centered on the face: <主体>, occupying about 80 percent of the plaque width, muted gold with a soft black ink outline, readable at 24 pixels. Soft black ink outlines, Chinese ink-wash and woodcut language, at most two flat tones plus one tiny cinnabar accent, quiet low luminance, one crisp upper-left highlight. No gradient, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects, no outer decorative frame beyond the thin rim. Crisp clean cut-out edges against the green background; after green-screen removal the plaque interior must stay fully opaque.
```

| 成品 | `<主体>` |
| --- | --- |
| `icon_upgrade.png` | a bold upward chevron arrow with a short base bar |
| `icon_reroll.png` | a circular refresh arrow with two arrowheads chasing each other |
| `icon_freeze.png` | a sharp six-point snowflake in pale blue-grey |

## 2. 装饰拼图（2×2）

一次出图，格序：左上回合绶带、右上金币胶囊、左下倒计时牌匾、右下方形边框。四包的四件底板也可合成一张 4×4 图一次生成，见[资源包](../../README.md) §2.1.2。

```text
A 2x2 grid sheet of four separate horizontal game UI decorations on one square canvas, isolated on a flat uniform pure green background (#00ff00). Four equal quadrants edge to edge, no border, no frame, no gap, no grid line. Top-left: a narrow horizontal ribbon plaque, roughly 8:1, cold grey xuan paper with thin muted-gold rules and a tiny cinnabar seal at one end, quiet empty center. Top-right: a horizontal capsule plate, roughly 4:1, xuan paper face with dark aged wood rim; all four edges carry a soft inward gradient from ink-black #12191d and dark aged wood at the outer rim, fading smoothly into cold grey xuan paper before the central readable area; the central 56 percent wide by 80 percent tall stays an even, quiet xuan paper surface, quiet empty center. Bottom-left: a rectangular hanging plaque, roughly 3:1, ink-washed paper with a dark wood frame, quiet empty center. Bottom-right: a single square picture frame, roughly 1:1, dark aged wood and muted gold, completely transparent hollow center, crisp continuous border. Shared style: Chinese ink-wash UI, soft black ink outlines, cold grey #d6d0c2, ink-black #12191d, muted gold, tiny cinnabar, no gradient except the soft four-edge inward fade on the capsule plate, no glow, no drop shadow, no 3D, no text, no letters, no numbers, no watermark, no icons or objects inside the plaques. Crisp clean cut-out edges against the green background.
```

### 2.1 倒计时牌单独出图（可选）

`GameStatus` 的倒计时、结束招募翻转与战斗中三态共用同一张牌；运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸，画布 120×44（手机 96×30）。需要单独重出时按下方模板出图，抠绿后严格裁到 512×256 覆盖 `countdown_plate.png`；仍走拼图时把出图回填左下格再跑 `--kind chrome`。中段可读区按 `PLATE_CONTENT` 留白，本包约 80%×72%。翻转成结束招募时按钮在牌面叠半透明主题金，中段需保持均匀浅色。2026-12-10 已按四包 4×4 图重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single rectangular countdown plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal plaque fills the frame: a stepped ink-black and dark aged wood frame with thin muted-gold hairlines and small cinnabar accents at the corners, perfectly mirrored left to right, its corners notched in two flat steps like a woodblock bracket; the middle is cold pale grey xuan paper (#d6d0c2) with very faint soft ink-wash clouds, one tiny leaf sprig at the lower left and a faint wave line at the lower right, all low contrast. The central 80 percent wide by 72 percent tall is a quiet, even, empty xuan paper surface for UI text, with no ornament, no dark band, no gradient, no dark corners. Soft black ink outlines, flat woodcut-and-ink language, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.2 金币胶囊单独出图（可选）

`RiverGoldPill` 的底板 `gold_plate.png`；运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸，画布 96×24（手机 80×20）。2×2 拼图里 4:1 的胶囊只占格内约 70% 宽，四边细渐变在裁切与缩放后容易糊掉，重出时优先按下方模板单独出图，抠绿后严格裁到 512×256 覆盖 `gold_plate.png`；仍走拼图时把出图回填右上格再跑 `--kind chrome`。可读区按 `PLATE_CONTENT` 留白，本包约 56%×80%。2026-12-10 已重出：默认、宫阙、古希腊取自四包 4×4 图，水墨单独重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single horizontal gold-capsule plate for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal capsule fills the frame: a dark aged wood rim with small mirrored end caps, and a cold grey xuan paper face (#d6d0c2) with very faint ink wash. All four edges carry a soft inward gradient: ink-black #12191d and dark aged wood at the outer rim, fading smoothly into cold grey xuan paper. The gradient is fully contained in the outer 22 percent of the width and the outer 10 percent of the height, so it never reaches under the text. The central 56 percent wide by 80 percent tall is a quiet, even xuan paper surface for UI text, with no ornament, no dark band, no dry-brush texture. One crisp upper-left highlight, soft black ink outlines, flat woodcut-and-ink language, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.3 回合底板单独出图（可选）

`GameTurnBadge` 的底板 `turn_plate.png`；组件固定为 120×44（手机 96×30），运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸。2×2 拼图里 8:1 的绶带只占格内一条窄带，缩到 512×256 会横向压扁端饰，重出时优先按下方模板单独出图，抠绿后严格裁到 512×256 覆盖 `turn_plate.png`；仍走拼图时把出图回填左上格再跑 `--kind chrome`。可读区按 `PLATE_CONTENT` 留白，本包约 66%×48%。2026-12-10 已按四包 4×4 图重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single horizontal round-number ribbon plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal ribbon fills the frame: a cold grey xuan paper ribbon face with thin muted-gold rules running along the top and bottom edges, a tiny cinnabar seal at each short end, soft black ink edges, perfectly mirrored left to right; all ornament is confined to the outer 24 percent of the width at each end. The central 66 percent wide by 48 percent tall, positioned 10 percent from the top, is a quiet, even, empty xuan paper surface for UI text, with no ornament, no rule, no ink-wash band, no gradient, no dark corners. One crisp upper-left highlight, Chinese ink-wash and woodcut language, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.4 方形边框单独出图（可选）

`GamePackArt.apply_frame()` 的 `frame.png`，256×256，叠在升级/刷新/冻结按钮上；中心必须完全透空，只保留边框本身。2×2 拼图里边框只占右下格，需要单独重出时按下方模板出图，抠绿后严格裁到 256×256 覆盖 `frame.png`。2026-12-10 已按四包 4×4 图重出，记录见[资源包](../../README.md) §2.1.2。

```text
A single square button frame for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills both the hollow center and everything outside the frame. Flat orthographic front view, no perspective, exact 1:1 composition. One square frame fills about 92 percent of the image: a continuous border of even thickness, about 10 percent of the frame width, dark aged wood with a muted-gold hairline on the outer and inner edges, soft black ink outlines, small even corner radius about 6 percent of the width, one tiny cinnabar seal mark in the lower-right corner of the border only. The center opening, about 72 percent of the width, is completely empty and fully transparent — no fill, no tint, no shadow, no ornament, no icon, no text. One crisp upper-left highlight, Chinese ink-wash and woodcut language, quiet low luminance. No gradient, no glow, no drop shadow, no 3D, no letters, no numbers, no watermark, no extra objects. Crisp clean cut-out edges against the green background; after green-screen removal only the border band stays opaque and the center opening stays fully transparent.
```

## 3. 指向拼图（1×2）

```text
A 1x2 grid sheet of two separate game aiming UI assets on one wide canvas, isolated on a flat uniform pure green background (#00ff00). Two equal halves edge to edge, no border, no gap, no grid line. Left half: a single sharp arrowhead pointing exactly right, cinnabar red with a black ink outline, centered, about half the cell height. Right half: a square targeting frame, cinnabar red thin outline with four small corner brackets, hollow transparent center. Shared style: Chinese ink-wash UI, soft black ink edges, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects. Crisp clean cut-out edges against the green background.
```

## 4. 河道（16:9 长条）

> 2026-12-10 方向变更：不再强制长城低斜俯视 3/4；默认淡墨水面 + 两端远山雾，长城可保留也可换成纯水面，由美术自由发挥。垛口、敌楼与建筑剪影不得进入中央可读区，也不得与回合、金币、倒计时文字抢注意力。原因与硬参数见[决策 0010](../../../../../../../decisions/0010-ink-game-page-style-reference.md)。现有 `river_band.png` 仍是旧版长城条，可保留；要换方向时按本 prompt 重出。

```text
A single straight horizontal ink-wash river band for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills the whole image above and below the band. Exact 16:9. The band runs perfectly horizontally across the full width and occupies about one eighth of the image height, centered vertically. The band is calm pale ink-wash water in soft grey tones on cold xuan paper tonality: a few long dry-brush ripple strokes, thin horizontal ink hairlines, soft mist gathering at both ends, and faint distant ink-wash mountain silhouettes dissolving into the paper at the far left and far right; the central half stays quiet, even and almost empty for UI text. A low-contrast distant Great Wall silhouette with soft crenellations may sit near one or both ends, but it is optional and must stay outside the central readable half, soft and low-contrast, never a focal point; no watchtower, pavilion, bridge or boat inside the central half, no figures, no flags, no weapons. Quiet empty middle, no bright focal point. No text, no letters, no numbers, no UI, no icons, no creatures. Seamlessly repeatable left to right, crisp clean cut-out edges against the green background, no shadow, no glow, no ground, no background texture. Style: cold pale grey xuan paper, soft black ink wash, tiny cinnabar red accents at the far ends only, quiet ink-painting.
```

出图：按上面 prompt 生成后，抠绿并按 alpha 收紧缩放到 1408×96，覆盖 `client/assets/packs/china_ink/common/ui/hud/river_band.png`；随后 `make asset-compress`、`make client-import`，并更新需求列表与纹理登记册。

旧版记录（2026-12-10，长城方向，已被上方自由方向取代；`doubao-seedream-5.5`，`16:9`、`quality=2K`（2816×1584），`background=opaque`，`output_format=png`）：`task-unified-1796877183-lpew6y3i`，1.904 credits；抠绿后按 alpha 收紧缩放到 1408×96。

## 5. 数字图集（4×3）

```text
A 4x3 grid atlas of twelve game UI glyphs on one square canvas, isolated on a flat uniform pure green background (#00ff00). Four columns by three rows of equal cells, edge to edge, no border, no gap, no grid line. Reading left to right, top to bottom: 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, a period, and a lowercase k. Each glyph is a bold Chinese brush numeral, centered, consistent height, baseline and stroke weight, about 70 percent of cell height, black ink with a dry-brush edge and one small cinnabar accent. No other symbols, no text, no letters beyond k, no watermark, no decorative frame, no shadow, no glow, no 3D. Crisp clean cut-out edges against the green background.
```

## 6. 后处理

```sh
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind icons --out client/assets/packs/china_ink/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind chrome --out client/assets/packs/china_ink/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind aim --out client/assets/packs/china_ink/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind river --out client/assets/packs/china_ink/common/ui/hud
python3 scripts/crop_pack_hud_sheet.py --sheet <sheet.png> --kind digits --out client/assets/packs/china_ink/common/ui/hud
python3 scripts/restyle_pack_digits.py --atlas client/assets/packs/china_ink/common/ui/hud/digits.png --mode ink
```
