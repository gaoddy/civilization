# china_ink HUD 任务

> 状态：已实现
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
| 状态 | 已生成（2026-12-09） |

## 1. 图标拼图（2×2）

```text
A 2x2 grid sheet of four separate square game UI icons on one square canvas, isolated on a flat uniform pure green background (#00ff00). Four equal quadrants edge to edge, no border, no frame, no gap, no grid line. Each quadrant contains exactly one centered icon at about 70 percent of the cell, readable at 24 pixels. Top-left: a Chinese ancient cash coin, round pale-gold disc with a small square hole, thick black ink outline, flat two-step shading. Top-right: a bold upward chevron arrow with a short base bar, muted gold with black ink outline, upgrade icon. Bottom-left: a circular refresh arrow with two arrowheads chasing each other, muted gold with black ink outline. Bottom-right: a sharp six-point snowflake, pale blue-grey with black ink outline. Shared style: Chinese ink-wash and woodcut game icon, soft black ink outlines, at most two flat tones per object, one cinnabar accent at most, no gradient, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no decorative frame. Crisp clean cut-out edges against the green background.
```

## 2. 装饰拼图（2×2）

```text
A 2x2 grid sheet of four separate horizontal game UI decorations on one square canvas, isolated on a flat uniform pure green background (#00ff00). Four equal quadrants edge to edge, no border, no frame, no gap, no grid line. Top-left: a narrow horizontal ribbon plaque, roughly 8:1, cold grey xuan paper with thin muted-gold rules and a tiny cinnabar seal at one end, quiet empty center. Top-right: a horizontal capsule plate, roughly 4:1, xuan paper face with dark aged wood rim, quiet empty center. Bottom-left: a rectangular hanging plaque, roughly 3:1, ink-washed paper with a dark wood frame, quiet empty center. Bottom-right: a single square picture frame, roughly 1:1, dark aged wood and muted gold, completely transparent hollow center, crisp continuous border. Shared style: Chinese ink-wash UI, soft black ink outlines, cold grey #d6d0c2, ink-black #12191d, muted gold, tiny cinnabar, no gradient, no glow, no drop shadow, no 3D, no text, no letters, no numbers, no watermark, no icons or objects inside the plaques. Crisp clean cut-out edges against the green background.
```

## 3. 指向拼图（1×2）

```text
A 1x2 grid sheet of two separate game aiming UI assets on one wide canvas, isolated on a flat uniform pure green background (#00ff00). Two equal halves edge to edge, no border, no gap, no grid line. Left half: a single sharp arrowhead pointing exactly right, cinnabar red with a black ink outline, centered, about half the cell height. Right half: a square targeting frame, cinnabar red thin outline with four small corner brackets, hollow transparent center. Shared style: Chinese ink-wash UI, soft black ink edges, no glow, no shadow, no 3D, no text, no letters, no numbers, no watermark, no extra objects. Crisp clean cut-out edges against the green background.
```

## 4. 河道（16:9 长条）

```text
A single straight horizontal Great Wall walkway band for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00) that fills the whole image above and below the band. Exact 16:9, flat orthographic top-down, no perspective, no elevation. The band runs perfectly horizontally across the full width and occupies about one eighth of the image height, centered vertically. Inside the band: the top view of the Great Wall of China, a grey stone slab walkway with evenly spaced crenellated parapets along both the top and bottom edges, one plain square watchtower near the left end and one near the right end seen from directly above, flat and depthless, no wall face, no side walls, no perspective, no shadow depth. Ink-wash style: cold pale grey xuan paper tonality, soft black ink shading, weathered limestone, tiny cinnabar accents. Quiet empty middle of the walkway for UI text, no objects, no people, no flags, no weapons, no text, no letters, no numbers, no UI, no icons, no figures, no creatures, no bright glow. Seamlessly repeatable left to right, crisp clean cut-out edges, no shadow, no glow, no ground, no background texture. Style: cold pale grey xuan paper, soft black ink wash, tiny cinnabar red accents, quiet ink-painting.
```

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
