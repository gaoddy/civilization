# greece_marble 手牌卷轴

> 状态：派生生成
> 范围：古希腊包桌面手牌卷轴的裁切与补面。卷轴不单独出图。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop |
| 成品尺寸 | 1164×176 |
| 出图画布 | 现有成品从本包分区材质裁出；三段重出时按整数倍画布分别出图 |
| 内容位置 | 足迹 `(108,544)–(1272,720)`；左轴 `[0,64)`、纸面 `[64,1100)`、右轴 `[1100,1164)` |
| 绿幕/拼图 | 三段分别纯绿 `#00ff00` 底出图，抠绿后严格按 64×176 / 1036×176 / 64×176 裁剪拼接 |
| 成品路径 | `client/assets/packs/greece_marble/desktop/ui/bg/bg_hand_scroll.png` |
| 后处理 | 材质原足迹补纸草纸面；`make asset-compress`、`make client-import` |
| 状态 | 派生生成（现有）；三段出图为可选重出路径 |

## 1. 裁切与补面

1. 取 `bg_game_surface.png`，按足迹裁出 1164×176。
2. 原足迹补纸草纸面，补丁取足迹上方同尺寸纸面带垂直镜像，色值与石面过渡一致；底边外缘（约 16px）不补，保留分区材质自身的外缘。
3. 卷轴轴为青铜色，与分区材质两角的卷轴头一致。

## 2. 三段出图（可选）

运行时把卷轴切成左轴 `[0,64)`、纸面 `[64,1100)`、右轴 `[1100,1164)`。需要独立设计轴头时，按三段分别出图再横向拼成 1164×176；左右轴可以使用不同提示词。

| 段 | 成品尺寸 | 内容位置 | 提示词 |
| --- | --- | --- | --- |
| 左轴 | 64×176 | `[0,64)` | 下方左轴模板 |
| 纸面 | 1036×176 | `[64,1100)` | 下方纸面模板 |
| 右轴 | 64×176 | `[1100,1164)` | 与左轴同结构，可换 a carved Greek-key meander medallion；对称时复用左轴结果水平镜像 |

左轴模板：

```text
A single vertical scroll end cap for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), exact 64:176 aspect ratio, flat orthographic front view, no perspective. The cap is a bronze rod with a bronze-gold ferrule, one crisp upper-left highlight and a dark lower-right edge, centered, filling the full height, quiet and low-luminance. No text, no letters, no numbers, no watermark, no shadow, no glow, no extra objects. Crisp clean cut-out edges against the green background.
```

纸面模板：

```text
A narrow vertical strip of pale grey-beige marble #d9d3c6 to #c6bfae, exact 1036:176 aspect ratio, flat orthographic, seamless and evenly lit, very faint fibre texture, quiet empty surface, low contrast, no border, no stains, no objects, no text, no letters, no numbers, no watermark, no shadow, no glow. Edges must butt cleanly against the axle strips with no highlight or seam.
```

右轴可直接复用左轴模板，把 `bronze-gold ferrule` 换成 a carved Greek-key meander medallion，即可与左轴不同；不需要差异时水平镜像左轴。

拼接要求：三段等高、接缝无高光与阴影，合成后仍是 1164×176；左侧 `[0,64)` 与右侧 `[1100,1164)` 的宽度必须精确，运行时切分不变。重出后覆盖 `bg_hand_scroll.png`，执行 `make asset-compress` 与 `make client-import`。

## 3. 验收

- 展开结束后三段拼接与整张贴图逐像素一致。
- 补面无色差、无接缝，动画期间不露出原卷轴残影。
