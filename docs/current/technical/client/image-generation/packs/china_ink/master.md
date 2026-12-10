# china_ink 套图总 prompt

> 状态：已实现（对局与 HUD）；页面背景待生成
> 范围：水墨包的共享风格、色板、材质词与任务索引。任务 prompt 见同目录 `pages/` 与 `hud/`。

## 1. 套图定位

冷灰宣纸与墨晕：墨蓝黑夜空、淡墨远山、朱砂小印、深木卷轴。构图与默认包一致，只换材质与星图；画面保持低对比，不压卡牌与文字。对局页各组件的材质语言以整页概念图为准，见[决策 0010](../../../../../../decisions/0010-ink-game-page-style-reference.md)与[对局页出图记录 §5](pages/game/README.md#5-整页风格参考图)。

## 2. 色板与材质词

| 角色 | 取值 | 英文材质词 |
| --- | --- | --- |
| 纸面 | 冷灰宣纸 `#d6d0c2` | cold pale grey xuan paper, soft black ink wash |
| 夜空 | 墨蓝黑 `#12191d` | deep ink-blue black night sky |
| 星点 | 金 + 朱砂 | muted gold stars, tiny cinnabar accents |
| 外缘装饰 | 淡墨远山、朱砂小印 | faint distant ink-wash mountains, a small cinnabar seal |
| 卷轴轴 | 深木 | dark aged wood rods |
| 河道 | 淡墨水面为主，长城可保留但不强制 | pale ink-wash water band with dry-brush ripple strokes, soft mist and faint distant ink mountains at both ends; a low-contrast Great Wall silhouette is allowed but not required; quiet empty centre |

## 3. 套图总 prompt

```text
A cohesive UI art suite for a dark strategy board game, Chinese ink-wash dialect. Style: cold pale grey xuan paper (#d6d0c2) with soft black ink wash, deep ink-blue black night sky (#12191d), faint distant ink-wash mountains, tiny cinnabar seal accents, muted gold hairlines, aged wood rods, flat woodcut-and-ink language with clean edges, quiet low luminance so bright cards and white text stay legible. Motifs: the twenty-eight Chinese lunar mansions, ink-wash landscape silhouettes, cinnabar seals, engraved gold rules. No gradient, no glow, no 3D, no text, no letters, no numbers, no UI controls, no icons, no bright focal point.
```

## 4. 尺寸

| 资产 | 成品 | 出图画布 | 缩放 |
| --- | --- | --- | --- |
| 页面氛围图 | 512×512 | 1:1 2K | 等比 |
| 页面结构框架 | 1280×720 / 960×540 | 2816×1584 | 2.2× / 2.93× |
| 对局底图 | 1280×720 / 960×540 | 2816×1584 | 2.2× / 2.93× |
| 手牌卷轴 | 1164×176 | 三段出图：轴 640×1760、纸面 3108×528 | 轴 10×、纸面 3× |
| 座位栏框 | 88×700 | 未登记 | 1× |
| HUD 图标 / 装饰 | 256×256 / 512×256 | 2×2 拼图 | 裁切后缩放 |
| 河道 | 1408×96 | 16:9 2K | 抠绿后收紧 |
| 数字图集 | 512×528 | 4×3 拼图 | 抠绿后按格裁切 |

## 5. 任务索引

| 任务 | 文档 | 状态 |
| --- | --- | --- |
| 9 页氛围图与结构框架 | [pages/README.md](pages/README.md) | 待生成（客户端未接入） |
| 对局分区材质 | [pages/game/README.md](pages/game/README.md) §2 | 已生成 |
| 桌面手牌卷轴 | [pages/game/README.md](pages/game/README.md) §3 | 已生成（三段独立出图） |
| HUD | [hud/tasks.md](hud/tasks.md) | 已生成 |

## 6. 禁止项

- 对局底图不画长城、河道、台基、分区线、内框或横贯装饰带。
- 河道不强制长城；可保留低对比长城、远山等水墨剪影，但垛口、敌楼与建筑剪影不得进入中央可读区，也不得与回合、金币、倒计时文字抢注意力。
- 页面背景不画主体、边框与罗盘；装饰只留外缘。
- HUD 不烘焙文字与控件；底板中段留安静区。
- 全部任务无文字、无字母、无数字、无水印、无强发光、无 3D 写实。
