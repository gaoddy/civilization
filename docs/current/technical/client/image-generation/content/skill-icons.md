# 技能图标生成

> 状态：已实现
> 范围：本文记录英雄技能位图图标的风格基线、九宫格生成方式、prompt 模板与后处理约束；不描述 UI 如何取图与回退（见 [纹理登记册](../../textures.md) 与 [图标](../../../../product/ui/icons.md)）。逐技能的题材与背景配色见 `scripts/skill_icon_prompts.json`。

## 1. 风格基线

技能图标是「彩色木刻游戏技能徽记」：单个主体放大成徽记，背景只提供主题配色与氛围，不画完整场景。目标是在 24–56 像素下仍能靠剪影辨认，同时保留[卡面美术方向](../../../../../decisions/0002-card-art-direction.md)的单线平涂语言。

| 要素 | 取值 |
| --- | --- |
| 构图 | 方形满铺；主体约 72% 格宽，必要时被格边裁切 |
| 背景 | 2–3 个大色块 + 放射线、斜带或平涂光晕；低对比、不抢主体 |
| 主体 | 单线平涂，粗且均匀的深色墨线外轮廓，最多两档平涂色，焦点边缘一处米色高光 |
| 光源 | 统一左上柔光 |
| 禁止 | 可见圆环/徽章边框、渐变、排线、辉光泛光、3D、写实、文字、数字、水印、装饰边框 |

当前 66 个英雄技能各一张，文件名为技能 id，统一 128×128、不透明。

出图记录：2026-12-23 为内容首版收缩后新增启用的 14 个英雄技能补出 14 张（3×3 九格、2×2 四格与单张各 1 张），同时移除停用技能的 14 张旧图，文件数保持 66；模型 `gpt-image-2.5-flare`，`1024×1024`、`quality medium`、`background opaque`、`output_format png`，task `task-unified-1798038624-di765sut`（九格）、`task-unified-1798038624-v9mako2j`（四格）、`task-unified-1798038625-l24i156i`（单张），结算 2.8276 credits（≈$0.043）。

## 2. 九宫格生成

单张图的最小计费面积远高于 24 像素图标的实际需求，因此按 9 个技能拼一张 3×3 图集生成，再裁切成单图；最后 3 个技能用 2×2 图集（第 4 格为重复变体，取较优者）。首个样张的 9 个技能直接复用其裁切结果。

每张图集的 prompt 由固定头、九条逐格描述与固定参数组成。固定头（以 3×3 为例）：

```text
A 3x3 grid sheet of nine separate square video-game ability icons on one square canvas.
The canvas is divided into nine equal square cells, edge to edge, with no border, no frame,
no gap and no grid line. Each cell is one bold game skill icon, not a scene illustration:
the single main subject is large and iconic, filling about 72 percent of the cell and cropped
by the cell edges where natural, so it reads clearly at 24 pixels. The background is not a
detailed scene; it is a flat graphic backdrop of two or three large color fields in a palette
that fits the skill, with simple radial rays, diagonal bands or a soft flat halo behind the
subject, kept low contrast and uncluttered so the subject dominates. All cells share exactly
the same flat color woodcut game-icon style: thick uniform dark ink outlines around the subject
and every shape, flat matte color fills, at most two flat tones per object, one cream highlight
on the focal edge, high contrast around the subject, simple geometric forms, strong negative
space, single soft light from the upper left. No visible circle, no ring, no medallion and no
outline frame around the subject; the backdrop fills the whole square. No gradient, no shading,
no cross-hatching, no glow bloom, no 3D, no photorealism, no text, no letters, no numbers,
no watermark, no logo, no decorative border. Cell order, reading left to right, top to bottom:
```

逐格描述固定为 `<序号>. <技能 id 英文词序>: <主体>, on a <背景>;`，最后以句号收尾。主体与背景取值来自 `scripts/skill_icon_prompts.json` 的 `subject` 与 `backdrop` 字段。

生成参数固定为 `size: 1024x1024`、`quality: medium`、`background: opaque`、`output_format: png`、`n: 1`。

## 3. 后处理

1. 按图集行数均分裁切（3×3 取三等分，2×2 取四等分）。
2. 每格缩放到 128×128（Lanczos），保留不透明 RGB，不加水印或描边。
3. 按 `scripts/skill_icon_prompts.json` 的 `sheets[].ids` 顺序命名到 `client/assets/common/ui/skill-icons/<id>.png`。
4. 运行 `make asset-compress` 生成 BC7/ASTC 产物与 `.import`，再运行 `make client-import`。
5. 用 `make ui-preview PAGE=game` 检查英雄行按钮与技能列表的实机效果；技能列表图标边长取 `skill-icon-size`。

## 4. 新增技能

新增英雄技能时，在 `scripts/skill_icon_prompts.json` 补一条 `subject` / `backdrop`，按上述模板并进一张新图集生成，裁切后以技能 id 命名落盘；未补图时界面自动回退通用主动/被动图标，不影响可用性。

## 相关文档

- [图标](../../../../product/ui/icons.md)：图标清单与使用规则。
- [纹理登记册](../../textures.md)：技能图标槽位、组件登记与自动校验。
- [Godot 客户端](../../client.md)：素材压缩、导入与渲染后端。
- [卡面与立绘生成](card-covers.md)：卡面风格基线。
