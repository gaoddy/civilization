# 房间等待区 页面背景（greece_marble）

> 状态：待生成
> 范围：房间等待区 的外层氛围图与结构框架图任务。页面结构按本页布局单独生成；通用口径见[页面索引](../README.md)，运行时取图见[纹理登记册](../../../../../textures.md) §1.1、§1.2。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop / pad / phone |
| 成品尺寸 | 氛围图 512×512；结构框架桌面/平板 1280×720，手机大厅与对局 960×540 |
| 出图画布 | 氛围图 `1:1`、`quality=2K`；结构框架 `16:9`、`quality=2K`（2816×1584） |
| 内容位置 | 外框内缩 1.5%；顶部 8% 状态条 + 4×2 座位矩阵（中间 60%）+ 底部 11% 操作条。 |
| 绿幕/拼图 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪，不拼版 |
| 成品路径 | `client/assets/packs/greece_marble/{desktop,pad,phone}/ui/bg/bg_room.png` 与 `bg_room_surface.png` |
| 后处理 | `sips -z <高> <宽>` 不裁切；`make asset-compress`、`make client-import` |
| 状态 | 待生成；客户端页面背景接入待做 |

## 1. 外层氛围背景

```text
Seamless ambient texture, square, outermost background layer of a dark strategy game, ancient Greek marble dialect. Deep Aegean blue-green vellum (#081215 to #0c1a1e) with very faint marble dust and bronze hairlines. Only tiny scattered dim gold star specks and extremely subtle Greek-constellation hairlines at very low contrast, evenly distributed across the ENTIRE surface. Theme hint, very faint: the Orion constellation. Absolutely no compass rose, no border, no frame, no emblem, no large object, no horizon, no directional structure, no corner decorations, no bright spots, no focal point, no vignette. Uniform brightness and detail everywhere so any crop from any position looks the same. No text, no letters, no symbols.
```

## 2. 结构框架

```text
Flat page background for a dark strategy game menu, exact 16:9 composition, ancient Greek marble dialect. Pale grey-beige marble (#d9d3c6 to #c6bfae) with faint veining, faint carved Greek meander grid, thin bronze-gold hairlines, shallow carved relief. LAYOUT, strictly observed: a full-frame double gold border inset 1.5 percent from the edges; inside it one horizontal band across the top 8 percent of the height; a grid of eight equal rectangles, four columns by two rows, occupying the middle 60 percent of the height; one horizontal band across the bottom 11 percent of the height. A few tiny Greek-constellation dots, faint temple silhouettes and circular fluted column plinths tucked into empty corners. Very low contrast everywhere, muted, quiet. NO text, NO letters, NO numbers, NO characters, NO creatures, NO UI buttons, NO icons, NO bright highlights, NO glowing center, NO vignette. The artwork must read as a quiet structural frame behind dense UI.
```

手机档位仅大厅单独出 960×540；其余页面手机回退 `pad/` 的 1280×720。

## 3. 分区位置

外框内缩 1.5%；顶部 8% 状态条 + 4×2 座位矩阵（中间 60%）+ 底部 11% 操作条。

重出后与 `output/wireframes/room.json` 的实测矩形对照，偏差超过约 2% 时重出或调整比例。

## 4. 验收

- 与 `make ui-wireframe PAGE=room` 的线框叠加，分区边界偏差不超过约 2%。
- 画面无主体、无边框、无强对比；大理石纹与青铜金细线不压卡牌与白字。
- 三端为独立出图，不通过缩放其他档位替代。
