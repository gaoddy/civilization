# 登录 页面背景（greece_marble）

> 状态：待生成
> 范围：登录 的外层氛围图与结构框架图任务。页面结构按本页布局单独生成；通用口径见[页面索引](../README.md)，运行时取图见[纹理登记册](../../../../../textures.md) §1.1、§1.2。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop / pad / phone |
| 成品尺寸 | 氛围图 512×512；结构框架桌面/平板 1280×720，手机大厅与对局 960×540 |
| 出图画布 | 氛围图 `1:1`、`quality=2K`；结构框架 `16:9`、`quality=2K`（2816×1584） |
| 内容位置 | 中央 34% 宽竖框 + 顶部 6% 横饰；其余留空星图。 |
| 绿幕/拼图 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪，不拼版 |
| 成品路径 | `client/assets/packs/greece_marble/{desktop,pad,phone}/ui/bg/bg_login.png` 与 `bg_login_surface.png` |
| 后处理 | `sips -z <高> <宽>` 不裁切；`make asset-compress`、`make client-import` |
| 状态 | 待生成；客户端页面背景接入待做 |

## 1. 外层氛围背景

```text
Seamless ambient texture, square, outermost background layer of a dark strategy game, ancient Greek marble dialect. Deep Aegean blue-green vellum (#081215 to #0c1a1e) with very faint marble dust and bronze hairlines. Only tiny scattered dim gold star specks and extremely subtle Greek-constellation hairlines at very low contrast, evenly distributed across the ENTIRE surface. Theme hint, very faint: a single morning star low above the mist. Absolutely no compass rose, no border, no frame, no emblem, no large object, no horizon, no directional structure, no corner decorations, no bright spots, no focal point, no vignette. Uniform brightness and detail everywhere so any crop from any position looks the same. No text, no letters, no symbols.
```

## 2. 结构框架

```text
Flat page background for a dark strategy game menu, exact 16:9 composition, ancient Greek marble dialect. Pale grey-beige marble (#d9d3c6 to #c6bfae) with faint veining, faint carved Greek meander grid, thin bronze-gold hairlines, shallow carved relief. LAYOUT, strictly observed: one vertical framed panel occupying the central 34 percent of the width and 50 percent of the height, perfectly centred; one thin ornamental horizontal rule across the top 6 percent of the height; the rest stays empty star chart. A few tiny Greek-constellation dots, faint temple silhouettes and circular fluted column plinths tucked into empty corners. Very low contrast everywhere, muted, quiet. NO text, NO letters, NO numbers, NO characters, NO creatures, NO UI buttons, NO icons, NO bright highlights, NO glowing center, NO vignette. The artwork must read as a quiet structural frame behind dense UI.
```

手机档位仅大厅单独出 960×540；其余页面手机回退 `pad/` 的 1280×720。

## 3. 分区位置

中央 34% 宽竖框 + 顶部 6% 横饰；其余留空星图。

重出后与 `output/wireframes/login.json` 的实测矩形对照，偏差超过约 2% 时重出或调整比例。

## 4. 验收

- 与 `make ui-wireframe PAGE=login` 的线框叠加，分区边界偏差不超过约 2%。
- 画面无主体、无边框、无强对比；大理石纹与青铜金细线不压卡牌与白字。
- 三端为独立出图，不通过缩放其他档位替代。
