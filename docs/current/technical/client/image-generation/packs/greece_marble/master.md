# greece_marble 套图总 prompt

> 状态：已实现（对局与 HUD）；页面背景待生成
> 范围：古希腊包的共享风格、色板、材质词与任务索引。

## 1. 套图定位

大理石与青铜金：爱琴海墨绿夜空、浅灰米大理石、极淡神殿剪影、回纹与柱础。构图与默认包一致，只换材质与星图；大理石纹理控制在低对比，不压卡牌与文字。

## 2. 色板与材质词

| 角色 | 取值 | 英文材质词 |
| --- | --- | --- |
| 纸面/石面 | 浅灰米大理石 `#d9d3c6` → `#c6bfae` | pale grey-beige marble, faint veining |
| 夜空 | 爱琴海墨绿 `#0c1a1e` | deep Aegean blue-green night sky |
| 星点 | 金色 | muted gold stars |
| 外缘装饰 | 极淡神殿剪影、铜金细线、回纹 | faint temple silhouette, bronze-gold hairlines, Greek-key meander |
| 卷轴轴 | 纸草 + 青铜 | papyrus paper, bronze rods |
| 河道 | 神殿台基带 | three shallow marble steps, Greek-key meander, circular fluted column plinths |

## 3. 套图总 prompt

```text
A cohesive UI art suite for a dark strategy board game, ancient Greek marble dialect. Style: pale grey-beige marble (#d9d3c6 to #c6bfae) with faint veining, deep Aegean blue-green night sky (#0c1a1e), bronze-gold hairlines, Greek-key meander, faint temple silhouettes, papyrus paper, flat engraving language with clean edges, quiet low luminance so bright cards and white text stay legible. Motifs: Greek mythological constellations, temple pediments, fluted columns, meander borders, bronze rules. No gradient, no glow, no 3D, no text, no letters, no numbers, no UI controls, no icons, no bright focal point.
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

- 对局底图不画神殿、柱廊、台基、河道、分区线、内框或横贯装饰带。
- 页面背景不画主体、边框与罗盘；装饰只留外缘。
- HUD 不烘焙文字与控件；底板中段留安静区。
- 全部任务无文字、无字母、无数字、无水印、无强发光、无 3D 写实。
