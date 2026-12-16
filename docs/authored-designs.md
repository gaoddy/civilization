# 作者设计登记

本文登记项目所有者设计的英雄、技能、卡牌与机制，用作归属标记与实体索引；只记录设计落点与实体链接，不重复规则、数值与设计说明。实体文档位于 `docs/current/product/content/entities/`。

## 郑和

| 设计 | 类型 | id | 落库提交 | 实体 |
| --- | --- | --- | --- | --- |
| 郑和 | 英雄 | `zhenghe` | `d85b4667` | [英雄卡](current/product/content/entities/heroes/zhenghe.md) |
| 启航 | 技能 | `free-refresh` | `d85b4667` | [技能](current/product/content/entities/skills/free-refresh.md) |
| 七下西洋 | 技能 | `seven-voyages` | `3d0aa079` | [技能](current/product/content/entities/skills/seven-voyages.md) |
| 远洋贸易 | 技能 | `navigation-master` | `4d4ce839` | [技能](current/product/content/entities/skills/navigation-master.md) |

设计要点：以航程为核心的经济英雄。启航每回合一次免费刷新，把信息换成节奏；七下西洋把 3 金换成一段 1–7 回合的长线收益；远洋贸易提供每回合 2 金的被动收入。三者构成「信息—投资—兑现」的节奏链。详细口径见各实体文档的 `## 设计说明`。

## 波粒二象性

| 设计 | 类型 | id | 落库提交 | 实体 |
| --- | --- | --- | --- | --- |
| 波粒二象性 | 机制与容器技能 | `wave-particle-duality` | `23939391` | [波粒二象性](current/product/content/entities/skills/wave-particle-duality.md) |
| 观测者 | 卡牌（机制载体） | `observer` | `23939391` | [观测者](current/product/content/entities/cards/observer.md) |

设计要点：卡牌在手牌中持有多个技能，每个回合开始时随机选一个作为本回合的显性技能，置入战场时只保留选中项。观测者以[动量守恒](current/product/content/entities/skills/galileo-inertia.md)与[守势](current/product/content/entities/skills/battlecry-friendly-taunt.md)作为两个显性技能，对应观测方式决定呈现波动性或粒子性。配套技能不单列，随机制整体登记。

## 登记规则

- 新增作者设计时，在对应分节追加一行，写设计名、类型、`id`、落库提交与实体链接。
- 只登记已有实体文档的设计；未落库草案放[内容素材库](content-backlog/README.md)，不进入本表。
- 实体规则、数值与设计说明以实体文档为准，本表不复述。

## 相关文档

- [内容入口](current/product/content/README.md)
- [英雄卡索引](current/product/content/entities/heroes/README.md)
- [技能索引](current/product/content/entities/skills/README.md)
- [卡牌索引](current/product/content/entities/cards/README.md)
