# 卡面名词

> 状态：已实现
> 用途：技能模板渲染卡面文案时的名词与关键词文案来源。模板里出现的每个筛选值都必须在这里有条目。

本文只收录卡面使用的写法，不重复分类树的层级名：卡面写「动物」，`taxonomy.md` 写「动物界」，两者分开维护。迁移与新增模板时按现有卡面文案填写，不改写任何文案。

## 1. 分类节点

| 键 | 卡面名词 |
| --- | --- |
| animalia | 动物 |
| cephalopoda | 头足纲 |
| hominidae | 人科 |
| octopodidae | 章鱼科 |

## 2. 玩法

| 键 | 卡面名词 |
| --- | --- |
| mammal | 哺乳纲 |
| bird | 鸟纲 |
| reptile | 爬行纲 |
| fish | 鱼纲 |
| insect | 昆虫纲 |
| cephalopod | 头足纲 |
| cnidarian | 水螅纲 |
| plant | 植物 |
| fungus | 真菌界 |
| bacteria | 细菌域 |
| protozoa | 原生生物界 |
| virus | 病毒 |
| machine | 机械 |

## 3. 特殊筛选值

| 键 | 卡面名词 |
| --- | --- |
| other=true | 其他 |
| type=minion | 随从 |
| id=archer | 弓箭手 |

## 4. 关键词文案

| 键 | 文案模板 |
| --- | --- |
| absorb | 吸收 |
| armor | 减伤 {N}：受到伤害时，减免 {N} 点伤害 |
| assemble | 装配 {N}：进入战场时，使你的其他机械随从各获得 {N} 次成长 |
| battlecry | 战吼 |
| breed | 繁衍 {N}：回合开始时获得 +{N} 生命 |
| contagion | 传染：造成伤害后，目标每回合 -1 生命 |
| deathrattle | 亡语 |
| decompose | 分解：本随从击杀随从后，获得其生命值 |
| divine_shield | 护盾：抵消一次伤害 |
| evolve | 进化：从 +2/+2、护盾、复生中选择一个 |
| ignore_taunt | 无视嘲讽：攻击时无视敌方嘲讽 |
| poison | 剧毒：造成伤害后，若目标仍存活则将其消灭 |
| reborn | 复生：以 1 点生命复活一次 |
| sow | 播种：死亡时召唤一个 1/1 的幼苗 |
| stealth | 潜行：无法被单体攻击与单体效果选中，造成伤害后打破 |
| taunt | 嘲讽 |
| windfury | 连击：每回合可攻击两次 |

## 相关

- [分类树与玩法](taxonomy.md)
- [卡牌规范](card.md)
