# default 套图总 prompt

> 状态：已实现
> 范围：默认包（经典）的共享风格、色板、尺寸与任务索引。任务 prompt 见同目录 `pages/` 与 `hud/`；不描述客户端取图与回退（见[纹理登记册](../../../textures.md)）。

## 1. 套图定位

科学革命时期的星图与羊皮纸：深靛海图底、细经纬网格、黄铜金与青色细线、罗盘与星座点缀。整体低对比、低亮度，让亮色卡牌与白字保持可读；画面承担材质与氛围，不承担控件结构。

## 2. 色板

| 角色 | 色值 | 用途 |
| --- | --- | --- |
| 夜空 | `#0a1018` | 氛围图底、星点与角落暗部 |
| 羊皮纸 | `#cdb488` → `#b89a6d` | 对局纸面、卷轴纸面 |
| 橄榄沙 | `#8f8763` | 纸面阴影与过渡 |
| 黄铜金 | `#f0c66b`、`#b98a2f` | 细线、描边、底板 |
| 青灰 | `#7fa3a8` | 星图细线与网格 |
| 亮星 | `#ffe089` | 星点 |

## 3. 套图总 prompt

任务 prompt 第一段统一以下风格句；页面、对局与 HUD 任务共用，只改主体与布局描述。

```text
A cohesive UI art suite for a dark strategy board game set in a scientific-revolution star atlas. Style: deep indigo navy chart paper (#0a1018), faint engraved latitude and longitude grid, thin muted cyan and antique gold hairlines, subtle watercolor staining, aged paper grain, flat printmaking language with clean edges, quiet low luminance so bright cards and white text stay legible. Palette: indigo #0a1018, warm parchment #cdb488 to #b89a6d, olive-sand #8f8763, muted brass #f0c66b and #b98a2f, pale cyan #7fa3a8, star highlight #ffe089. Motifs: constellations, compass, engraved star charts, rolled parchment, brass rules. No text, no letters, no numbers, no UI controls, no icons, no bright focal point, no strong vignette.
```

## 4. 尺寸

| 资产 | 成品 | 出图画布 | 缩放 |
| --- | --- | --- | --- |
| 页面氛围图 | 512×512 | 1:1 2K | 等比 |
| 页面结构框架 | 1280×720 / 960×540 | 16:9 2K（2816×1584） | 2.2× / 2.93× |
| 对局底图 | 1280×720 / 960×540 | 2816×1584 | 2.2× / 2.93× |
| 手牌卷轴 | 1164×176 | 从分区材质裁出 | 1× |
| 座位栏框 | 88×700 | 未登记 | 1× |
| HUD 图标 / 装饰 | 256×256 / 512×256 | 2×2 拼图 | 裁切后缩放 |
| 河道 | 1408×96 | 16:9 2K | 抠绿后收紧 |
| 数字图集 | 512×528 | 4×3 拼图 | 抠绿后按格裁切 |

## 5. 任务索引

| 任务 | 文档 | 出图次数 |
| --- | --- | --- |
| 9 页氛围图与结构框架 | [pages/README.md](pages/README.md) | 每页每平台各 1 张氛围图；结构框架桌面/平板每页 1 张、手机仅大厅与对局 |
| 对局分区材质 | [pages/game/README.md](pages/game/README.md) §2 | 1 次（一张 16:9 图，缩放三端） |
| 桌面手牌卷轴 | [pages/game/README.md](pages/game/README.md) §3 | 0（从材质裁切） |
| HUD | [hud/tasks.md](hud/tasks.md) | 5 次（图标、装饰、指向、河流、数字） |

## 6. 禁止项

- 页面背景：不画分区线、内框、横贯装饰线、罗盘主体、丘陵、树木、卷轴；装饰只留在外缘与底部两角。
- 对局底图：不画河道、水带、长城、台基、城墙、台阶；棋盘、英雄行与手牌区域保持干净。
- HUD：不烘焙文字、数字、图标说明或 UI 控件；底板中段留安静区。
- 全部任务：无文字、无字母、无数字、无水印、无 logo、无强发光、无 3D 写实。
