# china_palace 套图总 prompt

> 状态：已实现（对局与 HUD）；页面背景待生成
> 范围：宫阙包的共享风格、色板、材质词与任务索引。

## 1. 套图定位

暖米纸与朱红漆：暖褐黑夜空、远景宫阙剪影、金色回纹、朱红漆轴。构图与默认包一致，只换材质与星图；金与朱红控制在中低对比，不压卡牌与文字。

## 2. 色板与材质词

| 角色 | 取值 | 英文材质词 |
| --- | --- | --- |
| 纸面 | 暖米纸 `#d9c9a8` | warm beige palace paper, imperial Chinese palace |
| 夜空 | 暖褐黑 `#1d100d` | deep warm brown-black night sky |
| 星点 | 金色 | muted gold stars |
| 外缘装饰 | 远景宫阙剪影、金色回纹 | distant palace silhouette, gold key-fret filigree |
| 卷轴轴 | 朱红漆 | deep vermilion red lacquer rods |
| 河道 | 汉白玉栏杆御道 + 宫阙材质 | white marble balustrade and carved stone posts, warm beige palace stone path, vermilion lacquer end blocks, gold key-fret |

## 3. 套图总 prompt

```text
A cohesive UI art suite for a dark strategy board game, imperial Chinese palace dialect. Style: warm beige palace paper (#d9c9a8), deep vermilion red lacquer, gold key-fret filigree, deep warm brown-black night sky (#1d100d), distant palace silhouettes, muted gold hairlines, flat printmaking language with clean edges, quiet low luminance so bright cards and white text stay legible. Motifs: the twenty-eight Chinese lunar mansions, palace roof silhouettes, key-fret borders, vermilion seals. No gradient, no glow, no 3D, no text, no letters, no numbers, no UI controls, no icons, no bright focal point.
```

## 4. 尺寸

| 资产 | 成品 | 出图画布 | 缩放 |
| --- | --- | --- | --- |
| 页面氛围图 | 512×512 | 1:1 2K | 等比 |
| 页面结构框架 | 1280×720 / 960×540 | 2816×1584 | 2.2× / 2.93× |
| 对局底图 | 1280×720 / 960×540 | 2816×1584 | 2.2× / 2.93× |
| 手牌卷轴 | 1164×176 | 从分区材质裁出 | 1× |
| 座位栏框 | 88×700 | 未登记 | 1× |
| HUD 图标 / 装饰 | 256×256 / 512×256 | 2×2 拼图 | 裁切后缩放 |
| 河道 | 1408×96 | 16:9 2K | 抠绿后收紧 |
| 数字图集 | 512×528 | 4×3 拼图 | 抠绿后按格裁切 |

## 5. 任务索引

| 任务 | 文档 | 状态 |
| --- | --- | --- |
| 9 页氛围图与结构框架 | [pages/README.md](pages/README.md) | 待生成（客户端未接入） |
| 对局分区材质 | [pages/game/README.md](pages/game/README.md) §2 | 已生成 |
| 桌面手牌卷轴 | [pages/game/README.md](pages/game/README.md) §3 | 派生生成 |
| HUD | [hud/tasks.md](hud/tasks.md) | 已生成 |

## 6. 禁止项

- 对局底图不画宫墙、城门、河道、台基、分区线、内框或横贯装饰带。
- 页面背景不画主体、边框与罗盘；装饰只留外缘。
- HUD 不烘焙文字与控件；底板中段留安静区。
- 全部任务无文字、无字母、无数字、无水印、无强发光、无 3D 写实。
