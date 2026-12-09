# greece_marble HUD 任务

> 状态：已实现；金币 prompt 于 2026-12-10 调整（胶囊四边渐变、图标主题化），回合 prompt 与图于 2026-12-10 补齐并重出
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
A 2x2 grid sheet of four separate square game UI icons on one square canvas, isolated on a flat uniform pure green background (#00ff00). Four equal quadrants edge to edge, no border, no frame, no gap, no grid line. Each quadrant contains exactly one centered icon at about 70 percent of the cell, readable at 24 pixels. Top-left: a Greek tetradrachm coin: round pale marble disc with a small square hole, one simple flat owl silhouette beside the hole, a faint carved meander ring and a tiny laurel sprig on the rim, thick bronze outline, flat two-step shading. Top-right: a bold upward chevron arrow with a short base bar, bronze with a dark outline, upgrade icon. Bottom-left: a circular refresh arrow with two arrowheads chasing each other, bronze with a dark outline. Bottom-right: a sharp six-point snowflake, pale marble with bronze accents. Shared style: ancient Greek marble and bronze game icon, bronze outlines, at most two flat tones per object, one crisp highlight, no gradient, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no decorative frame. Crisp clean cut-out edges against the green background.
```

## 2. 装饰拼图（2×2）

一次出图，格序：左上回合绶带、右上金币胶囊、左下倒计时牌匾、右下方形边框。

```text
A 2x2 grid sheet of four separate horizontal game UI decorations on one square canvas, isolated on a flat uniform pure green background (#00ff00). Four equal quadrants edge to edge, no border, no frame, no gap, no grid line. Top-left: a narrow horizontal ribbon plaque, roughly 8:1, pale marble with a shallow carved Greek-key meander along the top and bottom edges, quiet empty center. Top-right: a horizontal capsule plate, roughly 4:1, pale marble face with bronze rim and circular fluted column end caps; all four edges carry a soft inward gradient from bronze-gold and darker marble at the outer rim, fading smoothly into pale marble before the central readable area; the central 70 percent wide by 53 percent tall stays an even, bright marble surface, quiet empty center. Bottom-left: a rectangular hanging plaque, roughly 3:1, pale marble with a bronze frame and a small meander frieze, quiet empty center. Bottom-right: a single square picture frame, roughly 1:1, bronze border with carved meander corners, completely transparent hollow center, crisp continuous border. Shared style: ancient Greek marble UI, pale grey-beige #d9d3c6 to #c6bfae, bronze-gold, shallow carved relief, no gradient except the soft four-edge inward fade on the capsule plate, no glow, no drop shadow, no 3D, no text, no letters, no numbers, no watermark, no icons or objects inside the plaques. Crisp clean cut-out edges against the green background.
```

### 2.1 倒计时牌单独出图（可选）

`GameStatus` 的倒计时、结束招募翻转与战斗中三态共用同一张牌；运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸，画布 120×44（手机 96×30）。需要单独重出时按下方模板出图，抠绿后严格裁到 512×256 覆盖 `countdown_plate.png`；仍走拼图时把出图回填左下格再跑 `--kind chrome`。中段可读区按 `PLATE_CONTENT` 留白，本包约 80%×72%。prompt 已补，现有图未重出。

```text
A single rectangular countdown plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal plaque fills the frame: a pale grey-beige marble outer frame with a dark band carrying a shallow carved Greek-key meander, bronze acanthus scroll ornaments at the four corners, perfectly mirrored left to right; the middle is a warm pale marble slab (#d9d3c6 to #c6bfae) with faint veining. The central 80 percent wide by 72 percent tall is a smooth, even, empty marble surface for UI text, with no ornament, no dark band, no gradient, no dark corners. One crisp upper-left highlight, flat engraving language with shallow carved relief, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.2 金币胶囊单独出图（可选）

`RiverGoldPill` 的底板 `gold_plate.png`；运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸，画布 96×24（手机 80×20）。2×2 拼图里 4:1 的胶囊只占格内约 70% 宽，四边细渐变在裁切与缩放后容易糊掉，重出时优先按下方模板单独出图，抠绿后严格裁到 512×256 覆盖 `gold_plate.png`；仍走拼图时把出图回填右上格再跑 `--kind chrome`。可读区按 `PLATE_CONTENT` 留白，本包约 70%×53%。prompt 已更新，现有图未重出。

```text
A single horizontal gold-capsule plate for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal capsule fills the frame: a bronze-gold rim with circular fluted column end caps, and a pale marble face (#d9d3c6 to #c6bfae) with faint veining. All four edges carry a soft inward gradient: bronze-gold and darker marble at the outer rim, fading smoothly into pale marble. The gradient is fully contained in the outer 15 percent of the width and the outer 22 percent of the height, with extra clearance at the bottom, so it never reaches under the text. The central 70 percent wide by 53 percent tall is a smooth, even, bright marble surface for UI text, with no ornament, no dark band, no texture. One crisp upper-left highlight, flat engraving language with shallow carved relief, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

### 2.3 回合底板单独出图（可选）

`GameTurnBadge` 的底板 `turn_plate.png`；组件固定为 120×44（手机 96×30），运行时按 2:1 源图三段绘制，端饰区取源图宽度的 24%、按高度等比缩放，中段横向拉伸。2×2 拼图里 8:1 的绶带只占格内一条窄带，缩到 512×256 会横向压扁端饰，重出时优先按下方模板单独出图，抠绿后严格裁到 512×256 覆盖 `turn_plate.png`；仍走拼图时把出图回填左上格再跑 `--kind chrome`。可读区按 `PLATE_CONTENT` 留白，本包约 66%×56%。prompt 已补，图已于 2026-12-10 重出（见下方出图记录）。

```text
A single horizontal round-number ribbon plaque for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective, exact 2:1 aspect ratio. One wide horizontal ribbon fills the frame: a pale marble ribbon face with a shallow carved Greek-key meander band running along the top and bottom edges, bronze trim at both short ends, perfectly mirrored left to right; all ornament is confined to the outer 24 percent of the width at each end. The central 66 percent wide by 56 percent tall, positioned 16 percent from the top, is a smooth, even, empty marble surface for UI text, with no ornament, no meander, no gradient, no dark corners. One crisp upper-left highlight, flat engraving language with shallow carved relief, quiet low luminance. The final asset is exactly 512 pixels wide and 256 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no 3D, no extra objects, no bright focal point. Crisp clean cut-out edges against the green background.
```

出图记录：2026-12-10，`doubao-seedream-5.5`，画布 `3072×1536`（2:1 像素格式），抠绿收紧后缩到 512×256；task `task-unified-1796853050-0zi06m6u`，quote `6df74ce9-93a2-473b-8360-4e18da72e934`，client_request_id `cli-473862ad-6bbd-4ce8-9e66-e1f2c5d3faf6.03`。

## 3. 指向拼图（1×2）

```text
A 1x2 grid sheet of two separate game aiming UI assets on one wide canvas, isolated on a flat uniform pure green background (#00ff00). Two equal halves edge to edge, no border, no gap, no grid line. Left half: a single sharp arrowhead pointing exactly right, bronze-gold with a dark outline, centered, about half the cell height. Right half: a square targeting frame, bronze-gold thin outline with four small carved meander corner brackets, hollow transparent center. Shared style: ancient Greek marble UI, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects. Crisp clean cut-out edges against the green background.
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
