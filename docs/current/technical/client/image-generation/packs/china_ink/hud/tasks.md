# china_ink HUD 任务

> 状态：已实现；金币 prompt 于 2026-12-10 调整（胶囊四边渐变、图标主题化），回合 prompt 与图于 2026-12-10 补齐并重出，操作图标与方形边框于 2026-12-10 按四包 4×4 图重出（整块不透明方底牌，记录见[资源包](../../README.md) §2.1.1）；四件底板已于 2026-12-10 按四包 4×4 图重出（水墨金币单独重出）；河道于 2026-12-10 取消长城强制，改为淡墨水面为主、长城可自由保留；对局页组件已按参考图重做（底板/图标/指向合并 4×3，区域提示合并双条，河道重出），记录见 §7；指向箭头与目标框 prompt 于 2026-12-10 改为醒目规格并已重出（粗实心箭头、四角粗 L 形角标）；引导线段已于 2026-12-10 单独出图（128×40）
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

指向贴图必须醒目：箭头粗实心，目标框只由四个粗 L 形角标组成，两者都要能在花哨卡面上直接辨认。2026-12-10 已按下方 prompt 重出：task `task-unified-1796894141-54a0gnwf`，quote `a1ef821d-46ff-43b7-99f1-305f6b16f237`，client_request_id `cli-7bed11e1-c1dc-4587-8200-195770f3adf0`，1.904 credits；抠绿裁切为 256×128 与 384×384，覆盖 `aim_arrow.png` 与 `aim_target_frame.png`。

```text
A 1x2 grid sheet of two separate game aiming UI assets on one wide canvas, isolated on a flat uniform pure green background (#00ff00). Two equal halves edge to edge, no border, no gap, no grid line. Left half: one single large solid arrowhead pointing exactly right, broad and chunky, about 80 percent of the half width and 55 percent of the half height, flat cinnabar red #b5432f with a short solid tail and a thick deep-ink #12191d outline about 9 percent of the arrow height on every edge, centered; it must read as a bold solid silhouette at 32 pixels. Right half: one square targeting mark made of exactly four separate bold L-shaped corner brackets, one at each corner, each with two straight arms of equal length about 32 percent of the half width and a thick even stroke about 16 percent of the half width, flat cinnabar red #b5432f with a thick deep-ink #12191d outline on both sides; the center and the middle of all four edges stay completely transparent, with clear green gaps between the four brackets; no continuous outline, no connecting rail, no ornament. Shared style: bold high-contrast Chinese ink-wash woodcut, solid flat color areas, thick black ink outlines, no low-contrast hairlines, no wash gradient inside the marks, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects. Both assets must stay clearly legible over busy xuan-paper card art. The right half is cropped to exactly 384 by 384 pixels and the left half to exactly 256 by 128 pixels; crop strictly to these exact sizes without scaling or distortion. Crisp clean cut-out edges against the green background.
```

### 3.1 引导线段（单独出图）

`GameAimLayer` 沿弧线重复贴图的单个虚线段，成品 128×40，运行时按切线旋转并缩放到 `aim-dash` 长度。要求粗实心、带深色描边，与箭头同一醒目规格。

```text
A single horizontal brush-stroke dash segment for a game UI aiming guide line, isolated on a flat uniform pure green background (#00ff00) that fills everything around the stroke. One bold horizontal brush stroke fills about 90 percent of the canvas width and 42 percent of the canvas height, centered, with tapered brush ends, flat cinnabar red #b5432f with a thick deep-ink #12191d outline on every edge, a solid even core, no arrowhead, no head, no circle, no knot, no ornamental curl, no dry-brush holes, no gradient; the stroke must read as a bold solid dash at 26 pixels long and 8 pixels thick. Shared style: bold high-contrast Chinese ink-wash woodcut, solid flat color areas, thick black ink outlines, no low-contrast hairlines, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects. The final asset is exactly 128 pixels wide and 40 pixels tall; crop strictly to this exact pixel size without scaling or distortion. Crisp clean cut-out edges against the green background.
```

```sh
uv run --with pillow --with numpy python scripts/crop_pack_hud_sheet.py --sheet <线段.png> --kind aim-line --out client/assets/packs/china_ink/common/ui/hud
```

2026-12-10 已按本 prompt 出图：task `task-unified-1796894497-kecliy1p`，quote `fc02dda6-2bd8-42e6-89c9-f0d22aef3c88`，client_request_id `cli-55bb95e9-8fdf-4bc2-bdaf-2dfa231e1886`，1.088 credits；抠绿后 128×40。

## 4. 河道（16:9 长条）

> 2026-12-10 方向变更：不再强制长城低斜俯视 3/4；默认淡墨水面 + 两端远山雾，长城可保留也可换成纯水面，由美术自由发挥。垛口、敌楼与建筑剪影不得进入中央可读区，也不得与回合、金币、倒计时文字抢注意力。原因与硬参数见[决策 0010](../../../../../../../decisions/0010-ink-game-page-style-reference.md)。现有 `river_band.png` 仍是旧版长城条，可保留；要换方向时按本 prompt 重出。

```text
A single straight horizontal ink-wash river band for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills the whole image above and below the band. Exact 16:9. The band runs perfectly horizontally across the full width and occupies about one eighth of the image height, centered vertically. The band is calm pale ink-wash water in soft grey tones on cold xuan paper tonality: a few long dry-brush ripple strokes, thin horizontal ink hairlines, soft mist gathering at both ends, and faint distant ink-wash mountain silhouettes dissolving into the paper at the far left and far right; the central half stays quiet, even and almost empty for UI text. A low-contrast distant Great Wall silhouette with soft crenellations may sit near one or both ends, but it is optional and must stay outside the central readable half, soft and low-contrast, never a focal point; no watchtower, pavilion, bridge or boat inside the central half, no figures, no flags, no weapons. Quiet empty middle, no bright focal point. No text, no letters, no numbers, no UI, no icons, no creatures. Seamlessly repeatable left to right, crisp clean cut-out edges against the green background, no shadow, no glow, no ground, no background texture. Style: cold pale grey xuan paper, soft black ink wash, tiny cinnabar red accents at the far ends only, quiet ink-painting.
```

出图：按上面 prompt 生成后，抠绿并按 alpha 收紧缩放到 1408×96，覆盖 `client/assets/packs/china_ink/common/ui/hud/river_band.png`；随后 `make asset-compress`、`make client-import`，并更新需求列表与纹理登记册。

2026-12-10 按本 prompt 重出（含允许的低对比长城剪影）：task `task-unified-1796881736-5k8ksn4a`，1.904 credits；抠绿收紧后 1408×96。成品左端与右端各有一段低对比城垛剪影，中段为安静水面。

### 4.1 与纸面衔接（2026-12-10 后处理）

河道是独立 1408×96 贴图，原图水面高光偏白、纸色偏冷，上下是硬切边；缩到运行时 1148×44 后像一条贴上去的纸带。不改生成图，直接在成品上做后处理：

1. **保留水面的差异化**：河道是独立区域，水面要比纸面略亮（约高 15–20 亮度），不能压成与纸面同色；只把接近白色的高光收下来。
2. **高光压向纸色**：亮度高于 180 的部分保留 45% 的亮度差；山影、波纹与朱砂不动。
3. **轻微暖化**：RGB 乘 `0.99 / 0.95 / 0.91`，把偏冷的纸色拉向底图暖灰纸。
4. **轻羽化**：上下各 12px、左右各 18px 做 smoothstep 到 alpha 0，整体 alpha ×0.98。
5. **上下干笔细线**：在 y≈16 与 y≈79 各加一条 1–2px 的断续细线，约 14% 断口，alpha 0.34–0.76，两端 45px 淡出；细线是画出来的边界，不是实线。
6. **朱红点线**：在细线内侧（y≈20 / y≈75）加 2×2px 的稀疏朱红点，约 7px 间隔、alpha 0.45–0.75，颜色 `(160,55,40)`；只做节奏点缀，不连成亮红线。
7. 成品仍为 1408×96，运行时拉伸与槽位不变；预览与处理脚本在 `output/scratch/river-blend/`。

处理后水面仍是可区分的独立区域，山影、波纹与朱砂保留；上下边界由断续细线、朱红点线与轻羽化收口，不再出现矩形硬边。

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

## 7. 组件重做合并图（2026-12-10）

按参考图统一材质后，底板、图标、金币与指向合并为一张 4×3 图出图；商店与棋盘区域提示合并为一张双条图出图；河道按 §4 的新 prompt 重出。批量 quote `1837239a-d262-45e7-8c7b-2119ccc9e4bd`，本页三项合计 5.712 credits。§1–§3 的单类 prompt 保留，单件重出时仍可用。

### 7.1 底板 / 图标 / 金币 / 指向（4×3）

成品：`turn_plate.png`、`gold_plate.png`、`countdown_plate.png` 各 512×256；`frame.png` 256×256；`coin_icon.png`、`icon_upgrade.png`、`icon_reroll.png`、`icon_freeze.png` 各 256×256；`aim_arrow.png` 256×128；`aim_target_frame.png` 384×384。

```text
A 4x3 grid sheet of ten separate game UI assets on one canvas, 2048x1536, isolated on a flat uniform pure green background (#00ff00). Four equal columns and three equal rows of 512x512 cells, edge to edge, no border, no frame, no gap, no grid line. Row 1, left to right: a narrow horizontal ribbon plaque roughly 8:1 (xuan paper face, thin muted-gold rules along top and bottom, tiny cinnabar seal at one end, quiet center); a horizontal capsule plate roughly 4:1 (xuan paper face, dark aged wood rim, soft inward fade from ink-black and dark wood confined to the outer edges, central 56 percent wide by 80 percent tall quiet paper); a rectangular countdown plaque roughly 3:1 (stepped ink-black and dark aged wood frame, thin muted-gold hairlines, small cinnabar corner accents, xuan paper face with faint ink clouds, quiet center); a square picture frame roughly 1:1 (dark aged wood band, thin muted-gold hairlines, completely transparent hollow center). Row 2, left to right: a bare ink-wash cash coin glyph with no plaque (round pale-gold disc, small square hole, thick black ink outline, one dry-brush ring, one tiny cinnabar accent, flat two-step shading); a fully opaque square upgrade icon plaque (solid ink-black face #12191d, thin muted-gold rim, bold upward chevron with short base bar in muted gold with black ink outline); a fully opaque square reroll icon plaque (same plaque, circular refresh arrow with two arrowheads in muted gold); a fully opaque square freeze icon plaque (same plaque, sharp six-point snowflake in pale blue-grey). Row 3, left to right: a single sharp cinnabar arrowhead pointing exactly right with a soft black ink outline; a square cinnabar targeting frame with four small corner brackets and a hollow transparent center; the two rightmost cells stay completely empty flat green with no pigment. Shared style: Chinese ink-wash and woodcut UI, soft black ink outlines, cold grey #d6d0c2, ink-black #12191d, muted gold, tiny cinnabar; flat two-tone rendering, matte, no bevel, no highlight, no glossy sheen; no gradient except the soft four-edge inward fade on the capsule plate; no glow, no drop shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects. Every plaque face stays fully opaque and the frame center and target center stay fully transparent. Crisp clean cut-out edges against the green background. The final assets are cropped from this sheet to 512x256 plates, 256x256 frame and icons and coin, 256x128 arrow, 384x384 target frame; keep each object at its stated proportions inside its cell.
```

```sh
uv run --with pillow --with numpy python scripts/crop_pack_hud_sheet.py \
  --sheet <合并图.png> --kind hud-combo --out client/assets/packs/china_ink/common/ui/hud
```

| 项 | 取值 |
| --- | --- |
| task | `task-unified-1796881736-fnvvgydx` |
| client_request_id | `cli-62e87015-5435-4a83-a959-47b893aa774d.04` |
| 画布 / 费用 | `2048×1536`；1.904 credits |

**已知偏差**：回合绶带实出带两端卷轴头，像一条小卷轴而不是纯绶带；金币胶囊的墨晕比参考图更强，但中央 56%×80% 仍亮；方形边框有轻微木材斜面与纹理。均在 120×44 / 56×56 的实际尺寸下不明显。

### 7.2 商店 / 棋盘区域提示（双条）

成品：`shop_region.png`、`board_region.png` 各 928×158；中央 832 透明，左右各 48px 角饰带。

```text
A sheet of two wide, extremely subtle decorative overlay strips for a dark strategy board game UI, stacked vertically on one canvas, exact 3328:1296, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective. Each strip is exactly 3328 pixels wide and 632 pixels tall; the top strip occupies y=0..632, the bottom strip occupies y=664..1296, and the 32-pixel band between them is flat pure green with no pigment. Within each strip only the top 24 pixels and the bottom 24 pixels carry pigment; every pixel between y=24 and y=608 of that strip, across the full width, and all space between ornament strokes, is flat pure green with no pigment, no gradient, no texture, so every non-decorative pixel keys to fully transparent. All ornament is no taller than 24 pixels and stays inside each strip's top and bottom bands; no vertical side border, no side ornament, no inner frame, no tint band, no filled panel, no mask. Top strip, shop region: tiny flattened cinnabar seal squares at the left and right ends of the top and bottom bands, mirrored, with one very short dry-brush ink stroke; along the top and bottom bands only, a faint ink hairline with dry-brush breaks that thins into sparse dashes, broken at the exact middle, stopping 30 percent from each corner, never forming a closed frame. Bottom strip, player board region: tiny flattened ink-drawn four-point stars with one short cinnabar stroke at the same four positions; the same broken ink hairline along the top and bottom bands. Palette: ink-blue black #12191d, cold grey xuan paper tone #d6d0c2, soft black ink, tiny cinnabar red, muted gold. No fill, no vignette, no glow, no drop shadow, no bevel, no bright focal point, no text, no letters, no numbers, no UI, no icons, no watermark, no extra objects. Quiet enough to sit over cold grey xuan paper without competing with cards or white text. The final assets are cropped from the top and bottom strips to 832x158 each, then extended left and right by 48 pixels with copied corner bands; keep the composition exactly 3328:1296. Crisp clean cut-out edges against the green background.
```

| 项 | 取值 |
| --- | --- |
| task | `task-unified-1796881736-f65yynwl` |
| client_request_id | `cli-62e87015-5435-4a83-a959-47b893aa774d.05` |
| 画布 / 费用 | `3328×1296`；1.904 credits |

后处理：抠绿；上条取 `y 0–632`、下条取 `y 664–1296`，各缩到 832×158；左右各复制 48px 角饰带到 928×158。**已知偏差**：实出颜料带在 632 高源图中约 68px（提示词要求 24px），缩到 158 后约 17px；转角印章仍只落在两端，中央仍是透明卡区，实际覆盖层透明度 0.25–0.35 下不明显。

### 7.3 底板 / 图标按视觉重心修正（2026-12-10）

首批底板与图标的金线偏亮、墨云与红块偏重，小组件抢过了卡牌。按「卡牌与棋盘是主角，小组件退后」重出：金线细而暗、朱砂极小、图标牌面低对比、边框无斜面、回合底板改回无轴头的绶带。

```text
A 4x3 grid sheet of ten separate game UI assets on one canvas, 2048x1536, isolated on a flat uniform pure green background (#00ff00). Four equal columns and three equal rows of 512x512 cells, edge to edge, no border, no frame, no gap, no grid line. These are small interface parts and must recede behind the playing cards: low contrast, low saturation, no bright gold, no bright red block, no strong focal point. Row 1, left to right: a narrow horizontal paper ribbon roughly 8:1 (pale xuan paper face, two thin dark muted-brass rules along top and bottom, one tiny low-contrast cinnabar seal, quiet center, no rods); a horizontal capsule plate roughly 4:1 (pale xuan paper face, thin dark aged wood rim, only a very soft inward fade at the outer 10 percent, central 60 percent wide by 80 percent tall quiet paper); a rectangular countdown plaque roughly 3:1 (flat dark aged wood frame with thin dark muted-brass hairlines, tiny cinnabar accents only at the corners, pale paper face, quiet center); a square picture frame roughly 1:1 (flat dark aged wood band, thin dark muted-brass hairline, completely transparent hollow center, no bevel). Row 2, left to right: a bare muted-gold cash coin glyph with no plaque (round pale muted-gold disc, small square hole, thin black ink outline, one tiny cinnabar accent, low contrast, no bright gold fill); a fully opaque square upgrade icon plaque (flat ink-black face #12191d, thin dark muted-brass rim, upward chevron in muted brass at low contrast, no bright gold, no bevel); a fully opaque square reroll icon plaque (same plaque, circular refresh arrow in muted brass); a fully opaque square freeze icon plaque (same plaque, six-point snowflake in pale blue-grey at low contrast). Row 3, left to right: a small cinnabar arrowhead pointing right, low saturation, thin soft black ink outline; a square cinnabar targeting frame with four small corner brackets, hollow transparent center, low saturation, thin outline; the two rightmost cells stay completely empty flat green. Shared style: soft Chinese ink-wash and woodcut UI, low contrast, low saturation, thin dark lines, paper texture, flat matte, no bevel, no highlight, no glossy sheen, no gradient except the soft capsule fade, no glow, no drop shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects. Every plaque face stays fully opaque and the frame center and target center stay fully transparent. The small parts must read as quiet furniture around the cards, never as the focal point. Crisp clean cut-out edges against the green background. The final assets are cropped from this sheet to 512x256 plates, 256x256 frame and icons and coin, 256x128 arrow, 384x384 target frame; keep each object at its stated proportions inside its cell.
```

- 画布 `2048×1536`（4×3），纯绿底；仍用 `--kind hud-combo` 裁切。
- 出图记录（2026-12-10，`doubao-seedream-5.5`，`2048×1536`，`background=opaque`）：

| 项 | 取值 |
| --- | --- |
| task | `task-unified-1796882462-8dhtwkvd` |
| client_request_id | `cli-26ba6317-488c-452d-bbee-b8d5af71f076.01` |
| 费用 | 1.904 credits |

- §7.1 的首批底板/图标由此版覆盖；回合绶带已去掉两端卷轴头，图标金线改为细暗 muted brass，朱砂与红块收小。

## 8. 按参考图用 Nano Banana 2 重出（2026-12-10）

模型 `gemini-3.1-flash-image-preview`（Nano Banana 2），参考图 `docs/assets/game-page-style/china_ink-reference.png`。HUD 合并图、数字与引导线重出；区域提示两次失败后保留旧图，详见[对局页 §6.5](../pages/game/README.md#65-按整页参考图用-nano-banana-2-重出2026-12-10)。

| 项 | 取值 |
| --- | --- |
| HUD 合并图 | `task-unified-1796914001-zz3v6y9a`，4:3 2K（2400×1792），`--kind hud-combo` |
| 数字图集（重出） | `task-unified-1796914406-nqdv7my7`，4:3 2K，`--kind digits` + `--mode ink` |
| 引导线段（重出） | `task-unified-1796914406-yrtusiql`，4:1 2K，`--kind aim-line` |
| 区域提示 | 保留现有 `shop_region.png` / `board_region.png` |

- **已知偏差**：合并图实出 2400×1792（不是 2048×1536），`--kind hud-combo` 按 4×3 均分仍成立；底板与图标的金线、朱砂仍需以 120×44 / 56×56 实际尺寸复核，若偏亮按 §7.3 的 prompt 单独重出单件。
- 数字与引导线首版画了纸底，重出时去掉参考图并写明「非字形/非笔画像素全部纯绿」。
