# china_palace 手牌卷轴

> 状态：派生生成
> 范围：宫阙包桌面手牌卷轴的裁切与补面。卷轴不单独出图。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop |
| 成品尺寸 | 1164×176 |
| 出图画布 | 左轴 `1280×3520`、纸面 `5180×880`、右轴 `1280×3520`（左右轴为 64:176 的 20 倍）；三段各自纯绿 `#00ff00` 底，分开生成 |
| 内容位置 | 足迹 `(108,544)–(1272,720)`；左轴 `[0,64)`、纸面 `[64,1100)`、右轴 `[1100,1164)` |
| 绿幕/拼图 | 三张各自抠绿收紧，严格按 64×176 / 1036×176 / 64×176 裁剪，不缩放变形 |
| 成品路径 | `client/assets/packs/china_palace/desktop/ui/bg/bg_hand_scroll.png` |
| 后处理 | 三张抠绿后严格按 64×176 / 1036×176 / 64×176 裁剪，横向拼接 1164×176；`make asset-compress`、`make client-import` |
| 状态 | 当前成品为整条出图拆分；下次按三段重出 |

## 1. 裁切与补面

1. 取 `bg_game_surface.png`，按足迹裁出 1164×176。
2. 原足迹补暖米纸 `#d9c9a8`，补丁取足迹上方同尺寸纸面带垂直镜像；底边外缘（约 32px）不补，保留分区材质自身的外缘。
3. 卷轴轴为朱红漆色，与分区材质两角的卷轴头一致。

## 2. 生成要求

- 卷轴分三部分分别生成：左轴、纸面、右轴，不生成整条再拆分；三段各自纯绿 `#00ff00` 底。
- 每条 prompt 必须写明目标成品尺寸与比例（左/右轴 `64×176`，纸面 `1036×176`），并强调 `crop strictly to this exact pixel size`。
- 模型不支持目标比例时，用目标尺寸的整数倍画布出图；出图后严格按目标尺寸裁剪，禁止缩放变形或横向拉伸。
- 卷轴纸必须有可见纹理：细纤维、横向帘纹与极淡朱砂晕，不得是平滑色块或纯色填充。
- 卷轴与纸面三段必须协调：色调、亮度与边缘一致；纸面颜色统一校正到 `#d9c9a8`，接缝无高光、阴影与暗边。
- 纸面是空白纸，禁止生成文字、书法、墨迹、印章或文书边框；轴为朱红漆，绿幕出图后抠像。

## 3. 三段出图

按左轴、纸面、右轴三张分别生成，各自按目标尺寸裁剪后横向拼成 1164×176。

| 段 | 成品尺寸 | 内容位置 | 出图画布 |
| --- | --- | --- | --- |
| 左轴 | 64×176 | `[0,64)` | 1280×3520，纯绿底 |
| 纸面 | 1036×176 | `[64,1100)` | 5180×880，纯绿底 |
| 右轴 | 64×176 | `[1100,1164)` | 1280×3520，纯绿底 |

左轴 prompt：

```text
A single vertical scroll end cap for a dark strategy board game UI, isolated on a flat uniform pure green background (#00ff00), flat orthographic front view, no perspective. The cap is a deep vermilion red lacquer rod with a gold key-fret ferrule, one crisp upper-left highlight and a dark lower-right edge, centered, filling the full height, quiet and low-luminance. The final asset is exactly 64 pixels wide and 176 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No text, no letters, no numbers, no watermark, no shadow, no glow, no extra objects. Crisp clean cut-out edges against the green background.
```

纸面 prompt：

```text
A wide horizontal sheet of warm beige palace paper #d9c9a8 filling the entire frame edge to edge, flat orthographic top-down view, isolated on a flat uniform pure green background (#00ff00). Visible fine paper fibres, subtle horizontal laid lines and a very faint vermilion wash, quiet even lighting, low contrast, completely blank. The final asset is exactly 1036 pixels wide and 176 pixels tall; crop strictly to this exact pixel size without scaling or distortion. No writing, no calligraphy, no ink, no brush strokes, no seals, no stamps, no red marks, no border, no dark bars, no black edges, no objects, no text, no letters, no numbers, no watermark, no shadow, no glow.
```

右轴 prompt：同左轴，可把 `gold key-fret ferrule` 换成 a gold key-fret medallion；不需要差异时水平镜像左轴。

拼接要求：三张等高、接缝无高光与阴影；抠绿后严格按 64×176 / 1036×176 / 64×176 裁剪，不缩放变形，合成后仍是 1164×176；左侧 `[0,64)` 与右侧 `[1100,1164)` 的宽度必须精确。重出后覆盖 `bg_hand_scroll.png`，执行 `make asset-compress` 与 `make client-import`。

## 4. 验收

- 展开结束后三段拼接与整张贴图逐像素一致。
- 补面无色差、无接缝，动画期间不露出原卷轴残影。
- 纸面纹理可见，与左右轴色调一致，接缝无暗边。

## 5. 出图记录

2026-12-10 改为整条出图拆分并覆盖 `bg_hand_scroll.png`。

- 主路径：`gemini-nano-banana-3`，`aspect_ratio 6:1`（实际 16:9、2720×1530）、`resolution 2K`，task `task-unified-1796847107-d0tsl47z`，参考价 $0.0454（按实际 token 结算），quote `6f7218e7-a35d-48fa-840b-249f66e4d2a5`。
- 作废尝试：`doubao-seedream-5.5` 的两张空白纸都生成书法长卷；`gpt-image-2.6-flare` 纸纹偏橙、纹理发脏；均未采用。
- 后处理：整条抠绿收紧，按列平均亮度检测轴边界，左右轴缩放到 64×176，纸面中段缩放到 1036×176，拼接 1164×176。
- 说明：当前成品仍是整条出图拆分；三段分别出图是更新后的规范，下次重出按 §3 三段模板执行。
