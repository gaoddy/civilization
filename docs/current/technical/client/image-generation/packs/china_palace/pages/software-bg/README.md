# china_palace 软件背景

> 状态：待生成
> 范围：宫阙包软件背景。四包各一张；当前四包共用默认包图，客户端按包解析待接入。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | 全平台 |
| 成品尺寸 | 512×512 |
| 出图画布 | `1:1`、`quality=2K` |
| 内容位置 | 整屏铺底，任意裁切成立；无主体、无边框 |
| 绿幕/拼图 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪，不拼版 |
| 成品路径 | `client/assets/packs/china_palace/common/ui/bg/bg_main.png` |
| 后处理 | `sips -z 512 512`；`make asset-compress`、`make client-import` |
| 状态 | 待生成；客户端按包解析待接入 |

```text
Seamless ambient texture, square, outermost background layer of a dark strategy game, imperial Chinese palace dialect. Deep warm brown-black vellum (#140c0a to #1d100d) with very faint paper fibre and vermilion wash. Only tiny scattered dim gold star specks and extremely subtle lunar-mansion hairlines at very low contrast, evenly distributed across the ENTIRE surface. Theme hint, very faint: a faint field of stars with no focal point. Absolutely no compass rose, no border, no frame, no emblem, no large object, no horizon, no directional structure, no corner decorations, no bright spots, no focal point, no vignette. Uniform brightness and detail everywhere so any crop from any position looks the same. No text, no letters, no symbols.
```
