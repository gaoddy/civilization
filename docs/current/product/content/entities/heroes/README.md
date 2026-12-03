# 英雄卡索引

本文索引 v0.1 的 32 张英雄卡，一行一张；字段规范与校验规则见[卡牌规范](../../spec/card.md) §2.1。英雄卡位于 `content/entities/heroes/`，只用于开局选英雄，不进商店、牌池、三连与发现。每张英雄卡与 `content/entities/cards/` 中同 id、同名的随从卡共享 `name` 与 `categories`，两卡分属英雄池与随从池；技能各自维护，英雄技能只能为主动或被动，不登记战吼、护盾等自身战场关键词。「玩法」为英雄的全部玩法归属，按固定玩法顺序用「、」分隔；「技能」为英雄引用的技能 id；每张英雄卡另有 40–80 字 `introduction`，正文 `## 简介` 与之一致。

本索引的 32 张英雄都来自具名卡清单 A 档，全部带「科学家」特性：每回合开始时获得一张自身玩法的效果牌，规则见[核心规则](../../../rules/core-rules.md) §4.5。

| 英雄 | 玩法 | 技能 |
| --- | --- | --- |
| [亚当·斯密](adam-smith.md) | 哺乳纲 | division-of-labor |
| [贝多芬](beethoven.md) | 哺乳纲 | human-growth-twice |
| [达尔文](darwin.md) | 哺乳纲、鸟纲、爬行纲、鱼纲、昆虫纲、头足纲、水螅纲 | aura-biology-plus-1-plus-1；evolution-discovery |
| [达·芬奇](davinci.md) | 哺乳纲、头足纲 | universal-manuscript |
| [爱迪生](edison.md) | 机械 | invention-factory |
| [爱因斯坦](einstein.md) | 哺乳纲、鸟纲 | mass-energy-equivalence；light-speed-strike |
| [法拉第](faraday.md) | 爬行纲、机械 | faraday-cage |
| [弗莱明](fleming.md) | 病毒 | virus-growth-once |
| [伽利略](galileo.md) | 哺乳纲 | observation |
| [高斯](gauss.md) | 哺乳纲 | activate-friendly-growth-twice |
| [高德纳](knuth.md) | 机械 | efficient-algorithm |
| [拉马克](lamarck.md) | 哺乳纲、鸟纲、爬行纲、鱼纲、昆虫纲、头足纲、水螅纲 | biology-evolve |
| [拉瓦锡](lavoisier.md) | 爬行纲 | aura-other-plus-0-plus-1 |
| [林奈](linnaeus.md) | 哺乳纲、鸟纲、爬行纲、鱼纲、昆虫纲、头足纲、水螅纲 | binomial-nomenclature |
| [李时珍](lisshi.md) | 植物界 | materia-medica |
| [鲁班](luban.md) | 机械 | mechanism-art |
| [鲁迅](luxun.md) | 哺乳纲 | shout |
| [玛丽·居里](marie-curie.md) | 哺乳纲、机械 | radium；radiation |
| [孟德尔](mendel.md) | 植物界 | heredity |
| [摩尔根](morgan.md) | 哺乳纲、鸟纲、爬行纲、鱼纲、昆虫纲、头足纲、水螅纲 | aura-biology-plus-0-plus-1 |
| [墨子](mozi.md) | 哺乳纲 | enemy-random-cannot-attack |
| [巴斯德](pasteur.md) | 病毒 | microbiology |
| [屈原](quyuan.md) | 哺乳纲 | shout |
| [卢瑟福](rutherford.md) | 哺乳纲、机械 | combat-random-enemy-damage-3 |
| [莎士比亚](shakespeare.md) | 哺乳纲 | sonnet |
| [沈括](shenkuo.md) | 哺乳纲 | observation |
| [司马迁](simaqian.md) | 哺乳纲 | aura-all-plus-0-plus-1 |
| [史蒂芬孙](stephenson.md) | 机械 | aura-other-mech-plus-1-plus-1 |
| [特斯拉](tesla.md) | 鸟纲、机械 | alternating-current |
| [莱特兄弟](wright-brothers.md) | 机械 | combat-optimal-attack |
| [张仲景](zhangzhongjing.md) | 哺乳纲 | cold-damage-treatise |
| [郑和](zhenghe.md) | 哺乳纲 | free-refresh；seven-voyages |
