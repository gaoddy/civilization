# 角标生成

> 状态：已生成
> 范围：费用、攻击、生命三类角标底盘与七个时代象形角标的位图生成、拼图格序与后处理。不描述组件如何绘制、取图与回退（见 `CornerBadge`、`StatPlate`、`EraGlyph` 与[纹理登记册](../../textures.md)）。

## 1. 口径

| 项 | 取值 |
| --- | --- |
| 成品 | 四包各 10 张：`cost.png`、`attack.png`、`health.png` 与 `eras/<era>.png` 七个时代，共 40 张 |
| 成品尺寸 | 每张 256×256 RGBA，透明背景 |
| 显示尺寸 | 卡面四角 `card-corner-side` 桌面 20、手机 18；图标按钮费用角标约按钮边长 3/8；棋盘技能角标随按钮 |
| 绿幕 | 全部纯绿 `#00ff00` 底出图，抠绿后按格裁切并收紧 alpha |
| 数字 | 数字由运行时 Label 合成，图片中心必须完全留空；图中不出现任何数字、字母或符号 |
| 方言 | 行=资源包，四包的金属与底色按包方言，语义色不换：费用金、攻击铜与暗井、生命红 |
| 落点 | 默认包 `client/assets/common/ui/corner-badges/`；风格包 `client/assets/packs/<id>/common/ui/corner-badges/` |

## 2. 视觉基线

角标是卡面与按钮上的小尺寸识别层，缩到 18 px 仍要能读出三类形状与七个时代象形。全部采用单线平涂：一条结构线、最多两级平涂、单一左上柔光；不使用渐变、辉光、投影、排线与 3D。

| 角标 | 形状 | 底盘 | 边缘 | 中心 |
| --- | --- | --- | --- | --- |
| 费用 | 正圆 | 不透明暖金 `#f0c66b` | 近黑环 `#070a0f`，约直径 5% | 完全空白，留给数字 |
| 攻击 | 正圆 | 暗井 `#14100a` | 铜环 `#6d4a18` 约直径 6%，左上金色亮弧 `#f0c66b` 约半径 18% 厚，井口一圈细金线 | 完全空白，留给数字 |
| 生命 | 血滴 | 正红 `#e2666b`，下宽上尖 | 深暗红 `#33080a` 外缘略大于血滴本体，左上一小块浅红高光 | 完全空白，留给数字 |
| 时代 | 正圆 + 象形 | 近黑底盘，不透明确认可读 | 时代色合金细环，顶部一道淡金受光弧 | 时代象形，不叠数字 |

时代色取 `color-era-*`：史前 `#b4552a`、原始 `#8f8b46`、古典 `#c2a878`、封建 `#c8a24a`、工业 `#8d97a6`、现代 `#b9c6d2`、未来 `#5fd3e8`。象形线色取同色提亮约 35%。

七个象形固定为：石斧、篝火、神庙、城堡、齿轮、原子、火箭；只画一条均匀线宽的结构线，主形内部最多一层很淡的同色平涂，不排线、不描内部明暗。

## 3. 四包方言

方言只改金属基色与暗部色，不改形状、语义色与构图。

| 包 | 费用 | 攻击 | 生命 | 时代底盘 |
| --- | --- | --- | --- | --- |
| `default` 经典 | 暖金 + 靛黑环 | 做旧黄铜环 + 深靛暗井 | 深红血滴 + 近黑红缘 | 靛黑底盘 + 时代色铜边 |
| `china_ink` 水墨 | 哑金 + 墨黑环 | 墨黑做旧铜环 + 墨暗井 | 朱红血滴 + 墨黑红缘 | 墨黑底盘 + 时代色哑金边 |
| `china_palace` 宫阙 | 亮金 + 朱黑环 | 金铜环 + 朱漆暗井 | 朱砂红血滴 + 漆红缘 | 朱黑底盘 + 时代色金边 |
| `greece_marble` 古希腊 | 青铜金 + 暗铜环 | 暗铜环 + 暖黑暗井 | 深红血滴 + 暗铜红缘 | 暖黑底盘 + 时代色青铜边 |

## 4. 合并出图

三张拼图覆盖 40 张成品。行序固定 `default`、`china_ink`、`china_palace`、`greece_marble`；出图画布 1:1 2K（2048×2048）。每格主体居中、占格内较短边约 78%，格线与格边不画进图里。

### 4.1 属性角标 4×3

| 行 | 包 | 列 1 | 列 2 | 列 3 |
| --- | --- | --- | --- | --- |
| 1 | `default` | `cost.png` | `attack.png` | `health.png` |
| 2 | `china_ink` | 同上 | 同上 | 同上 |
| 3 | `china_palace` | 同上 | 同上 | 同上 |
| 4 | `greece_marble` | 同上 | 同上 | 同上 |

```text
A 4x3 grid sheet of twelve separate circular game UI corner badges on one square canvas, isolated on a flat uniform pure green background (#00ff00) that fills the whole image. The canvas is divided into twelve equal cells, three columns by four rows, edge to edge, with no border, no gap and no grid line. Each row is one resource pack with its own metal dialect. Left to right, every row holds exactly three badges: a cost badge, an attack badge, and a health badge. Every badge is a flat orthographic front view, centered in its cell, about 78 percent of the shorter cell side, fully opaque inside its silhouette, with a crisp clean cut-out edge against the green background. Every badge center stays completely empty: no digit, no numeral, no letter, no glyph and no symbol anywhere inside the disc or the drop.

Cost badge: one perfect circle. An opaque warm gold face (#f0c66b) with a narrow dark near-black ring (#070a0f) around the whole circumference, ring thickness about 5 percent of the badge diameter; one soft highlight along the upper-left arc; flat two-step shading; quiet low luminance. The gold face is smooth and empty in the middle; nothing is drawn inside it.

Attack badge: one perfect circle built from flat concentric zones: a thin brass outer ring (#6d4a18) about 6 percent of the diameter, a deep near-black well (#14100a) filling the center, one thick muted-gold highlight arc (#f0c66b) on the upper-left outer ring only about 18 percent of the radius thick, and one thin muted-gold inner circle line around the well. Flat two-step shading; no bevel, no gloss, no shadow.

Health badge: one upright blood-drop shape, a narrow rounded point at the top and a wide round lower body, symmetrical, about 78 percent of the cell height and 64 percent of the cell width, centered. A deep dark-red rim (#33080a) forms the outer edge and extends slightly beyond the body; a flat crimson-red body (#e2666b) fills the inside; one small soft lighter-red highlight patch sits on the upper left of the body. The middle and lower body stay smooth and empty.

Row 1, classic pack: warm antique brass and gold with deep indigo-black rims. Row 2, ink-wash pack: muted antique gold, ink-black rims, a faint cool stone undertone. Row 3, palace pack: bright warm gold, deep vermilion-black rims, a faint vermilion undertone in the shadow. Row 4, Greek marble pack: bronze-gold, pale stone-grey undertone, dark bronze rims.

Shared rules: flat two-step shading, one soft light from the upper left, one crisp highlight, quiet low luminance, no gradient fill, no gloss, no glow, no bloom, no drop shadow, no 3D, no cross-hatching, no texture inside the empty centers, no ornament, no extra objects, no text, no letters, no numbers, no watermark. Each badge must stay readable at 18 pixels: the outer ring must remain a clean continuous band, the dark well must stay clearly darker than its ring, and the health drop silhouette must stay unmistakable. After cropping, every badge is intended to be exactly 256 by 256 pixels; crop strictly by cell to this exact pixel size without scaling or distortion.
```

```sh
python3 scripts/crop_pack_hud_sheet.py --sheet <属性角标拼图.png> --kind corner-badges --out client/assets
```

### 4.2 时代角标 4×4（史前–封建）

| 行 | 包 | 列 1 | 列 2 | 列 3 | 列 4 |
| --- | --- | --- | --- | --- | --- |
| 1 | `default` | `eras/prehistoric.png` | `eras/primitive.png` | `eras/classical.png` | `eras/feudal.png` |
| 2 | `china_ink` | 同上 | 同上 | 同上 | 同上 |
| 3 | `china_palace` | 同上 | 同上 | 同上 | 同上 |
| 4 | `greece_marble` | 同上 | 同上 | 同上 | 同上 |

```text
A 4x4 grid sheet of sixteen separate circular era badges on one square canvas, isolated on a flat uniform pure green background (#00ff00) that fills the whole image. The canvas is divided into sixteen equal cells, four columns by four rows, edge to edge, with no border, no gap and no grid line. Each row is one resource pack with its own metal dialect. Each cell contains one circular era badge: a nearly opaque near-black disc with a thin colored metal rim and one pale-gold highlight arc on the upper-left rim, plus a single flat one-line pictogram centered inside, inset about 16 percent from the disc edge. Every badge is a flat orthographic front view, centered, about 78 percent of the cell side, fully opaque inside the disc, with a crisp clean cut-out edge against the green background.

Left to right, every row holds exactly four era pictograms: a stone axe, a campfire, a temple, and a castle.

Stone axe: a diagonal wooden haft from lower left to upper right, a flint axe head wedged at the top, and two short binding lashings crossing the haft under the head.
Campfire: an outer flame with a pointed tip and a wide rounded base, a smaller inner flame, and two crossed logs under the fire.
Temple: a triangular pediment, one horizontal entablature line under it, three vertical columns, and one base line under the columns.
Castle: a crenellated wall with three merlons, and one arched gate centered in the wall.

Row 1, classic pack: ink-black disc and antique brass character, pictogram line in a lightened rustic orange-red tint (#d97a4f). Row 2, ink-wash pack: ink-black disc with a muted-gold rim, pictogram line in a lightened muted olive-gold tint (#b3ae6c). Row 3, palace pack: deep vermilion-black disc with gold trim, pictogram line in a lightened warm clay tint (#dcc094). Row 4, Greek marble pack: warm near-black disc with bronze rim, pictogram line in a lightened brass-gold tint (#e0c27a).

Pictogram rules: exactly one uniform line weight, about 8 percent of the badge diameter; simple flat geometric strokes; the main silhouette may carry one very faint flat tint of the same line color, no more than one step; no fill gradient, no inner shading, no cross-hatching, no additional ornament, no texture, no extra objects. No text, no letters, no numbers, no watermark, no glow, no bloom, no drop shadow, no 3D. The rim must stay a clean continuous thin band and the pictogram must stay legible at 18 pixels. After cropping, every badge is intended to be exactly 256 by 256 pixels; crop strictly by cell to this exact pixel size without scaling or distortion.
```

```sh
python3 scripts/crop_pack_hud_sheet.py --sheet <时代角标拼图-1.png> --kind corner-eras-four --out client/assets
```

### 4.3 时代角标 4×3（工业–未来）

| 行 | 包 | 列 1 | 列 2 | 列 3 |
| --- | --- | --- | --- | --- |
| 1 | `default` | `eras/industrial.png` | `eras/modern.png` | `eras/future.png` |
| 2 | `china_ink` | 同上 | 同上 | 同上 |
| 3 | `china_palace` | 同上 | 同上 | 同上 |
| 4 | `greece_marble` | 同上 | 同上 | 同上 |

```text
A 4x3 grid sheet of twelve separate circular era badges on one square canvas, isolated on a flat uniform pure green background (#00ff00) that fills the whole image. The canvas is divided into twelve equal cells, three columns by four rows, edge to edge, with no border, no gap and no grid line. Each row is one resource pack with its own metal dialect. Each cell contains one circular era badge: a nearly opaque near-black disc with a thin colored metal rim and one pale-gold highlight arc on the upper-left rim, plus a single flat one-line pictogram centered inside, inset about 16 percent from the disc edge. Every badge is a flat orthographic front view, centered, about 78 percent of the shorter cell side, fully opaque inside the disc, with a crisp clean cut-out edge against the green background.

Left to right, every row holds exactly three era pictograms: a gear, an atom, and a rocket.

Gear: one circular gear body with six blunt teeth around it and one small center axle.
Atom: one small solid nucleus and two crossed elliptical orbits around it, tilted in opposite directions.
Rocket: one upright rocket body with a pointed nose, one round porthole, two swept side fins and one small flame at the base.

Row 1, classic pack: ink-black disc and antique brass character, pictogram line in a lightened cool steel tint (#a8b0bd). Row 2, ink-wash pack: ink-black disc with a muted-gold rim, pictogram line in a lightened pale chrome tint (#ced8e1). Row 3, palace pack: deep vermilion-black disc with gold trim, pictogram line in a lightened instrument-blue tint (#b9c6d2). Row 4, Greek marble pack: warm near-black disc with bronze rim, pictogram line in a lightened holographic cyan tint (#8fe4f1).

Pictogram rules: exactly one uniform line weight, about 8 percent of the badge diameter; simple flat geometric strokes; the main silhouette may carry one very faint flat tint of the same line color, no more than one step; no fill gradient, no inner shading, no cross-hatching, no additional ornament, no texture, no extra objects. No text, no letters, no numbers, no watermark, no glow, no bloom, no drop shadow, no 3D. The rim must stay a clean continuous thin band and the pictogram must stay legible at 18 pixels. After cropping, every badge is intended to be exactly 256 by 256 pixels; crop strictly by cell to this exact pixel size without scaling or distortion.
```

```sh
python3 scripts/crop_pack_hud_sheet.py --sheet <时代角标拼图-2.png> --kind corner-eras --out client/assets
```

## 5. 单包重出

只补一个包时，按 §4 的 prompt 把四行改为一行、只保留目标包那一行，画布仍为 1:1 2K。裁切命令不变，输出会落在 `default` 行的 `common/ui/corner-badges/` 下；把该目录里的文件移到目标包目录 `packs/<id>/common/ui/corner-badges/` 即可。脚本的行序固定，不新增单包参数；正式整包重出优先整表重跑。

## 6. 后处理

1. 抠绿、按格裁切、alpha 收紧，缩到 256×256；血滴与象形保持原比例，不拉伸。
2. 覆盖同名文件到 §1 的落点。
3. `make asset-compress`、`make client-import`、`make data-check-images`。
4. 接入运行时前不改 `CornerBadge` / `StatPlate` / `EraGlyph` 的绘制；接入时另立任务，补纹理登记与取图回退。

## 7. 已知偏差

- 2026-12-10 首轮时代拼图（§4.2、§4.3）把象形颜色按行（包）统一，没有按列（时代）区分；时代环也整体偏金，未严格取时代色。形状、裁切与尺寸正确，首轮决定保留现状；下次重出时按 prompt 中「列=时代色、行只改底盘材质」的写法执行，验收逐列比对时代色。
- 属性拼图（§4.1）符合规范：三类语义色可分，中心留空，四包金属方言可辨。

## 相关文档

- [图片生成](../README.md)：出图流程与共同约定。
- [生成工具与后处理](../tools.md)：EvoLink 参数、裁切与校验。
- [需求列表](../requirements.md)：任务状态与尺寸登记。
- [图片素材索引](../assets.md)：页面位置与画面目的。
- [图标](../../../../product/ui/icons.md)：时代象形的矢量定义与使用规则。
- [纹理登记册](../../textures.md)：运行时槽位与取图入口。
