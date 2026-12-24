# 技能索引

本文索引 v0.1 的 623 个技能实体文档，一行一个；字段规范与校验规则见[技能规范](../../spec/skill.md)。文件名等于技能 `id`，是数据契约的一部分；技能 `id` 与卡牌 `id` 分属两个命名空间，允许同名。技能实例用 `template` 引用[技能模板](../../spec/template.md)并只写参数，卡面文本由模板渲染，特殊措辞才用 `text` 覆盖。技能按科学分类（`taxon`）、玩法（`playstyle`）与关联分类（`play` / `prey` / `host`）筛选，筛选口径见[技能规范](../../spec/skill.md) §2.2。英雄卡引用的技能不带英雄专属前缀；主动技能带 `cost` 与 `uses_per_turn`，触发式技能按文本前缀结算。表中「引用数」按卡牌（含随从与效果牌、不含英雄卡）统计，与 `validate_docs.py` 的技能引用统计一致；仅被英雄卡引用的技能显示 0。

| 技能 | 关键词 | 文本 | 引用数 |
| --- | --- | --- | --- |
| [absorb-adjacent-combat](absorb-adjacent-combat.md) | absorb | 吸收：相邻友方随从离场后，获得其攻击力与生命值（本场战斗） | 3 |
| [absorb-adjacent-permanent](absorb-adjacent-permanent.md) | absorb | 吸收：相邻友方随从离场后，获得其攻击力与生命值（永久） | 5 |
| [absorb-full-adjacent-permanent](absorb-full-adjacent-permanent.md) | absorb | 完全吸收：相邻友方随从离场后，获得其攻击力、生命值、关键词与亡语（永久） | 5 |
| [absorb-full-kill-permanent](absorb-full-kill-permanent.md) | absorb | 完全吸收：击杀敌方随从后，获得其攻击力、生命值、关键词与亡语（永久） | 2 |
| [absorb-kill-permanent](absorb-kill-permanent.md) | absorb | 吸收：击杀敌方随从后，获得其攻击力与生命值（永久） | 1 |
| [acid-base-neutralization](acid-base-neutralization.md) | 无 | 移除所有敌方随从的全部成长 | 1 |
| [activate-friendly-growth-twice](activate-friendly-growth-twice.md) | 无 | 使一个友方随从获得两次成长 | 1 |
| [activate-mass-contagion](activate-mass-contagion.md) | 无 | 使敌方所有随从获得 3 层传染 | 1 |
| [algorithm-optimization](algorithm-optimization.md) | 无 | 每回合首次刷新时，获得 1 金 | 0 |
| [alternating-current](alternating-current.md) | 无 | 使一个友方随从获得无视嘲讽直到回合结束 | 0 |
| [amber-multi](amber-multi.md) | 无 | 你的其他植物随从获得 +1 攻击力；亡语：使你的所有随从获得 +0/+3 | 1 |
| [ammonite-multi](ammonite-multi.md) | battlecry | 战吼：召唤一个 5/5 的菊石幼体；亡语：召唤一个 5/5 的菊石幼体 | 1 |
| [amoeba-mother-chain](amoeba-mother-chain.md) | deathrattle | 亡语：召唤一个 6/16 的变形虫幼子 | 1 |
| [ant-queen-multi](ant-queen-multi.md) | battlecry | 战吼：使你的所有昆虫纲随从获得一次成长；你的其他昆虫纲随从获得 +1 攻击力 | 1 |
| [antibiotic-aura](antibiotic-aura.md) | 无 | 你的细菌随从获得减伤 1 | 0 |
| [antibiotic-spread](antibiotic-spread.md) | 无 | 回合开始时，你的细菌随从获得 +1/+1 | 0 |
| [antique-merchant](antique-merchant.md) | 无 | 每当你出售随从，获得 15 金 | 1 |
| [archaea-matriarch](archaea-matriarch.md) | battlecry | 战吼：使你的所有细菌域随从获得一次成长；你的其他细菌域随从获得 +0/+2 | 1 |
| [archaeologist-refund](archaeologist-refund.md) | 无 | 每当你购买随从，获得 6 金 | 1 |
| [archaeopteryx-multi](archaeopteryx-multi.md) | battlecry | 战吼：获得两次成长；复苏：以 +2/+2 复活一次 | 1 |
| [archimedes-lever](archimedes-lever.md) | battlecry | 战吼：使一个友方机械随从获得 +2 攻击力 | 1 |
| [aristotle-classification](aristotle-classification.md) | 无 | 你的爬行纲随从获得 +0/+1 | 1 |
| [artedi-fin-aura](artedi-fin-aura.md) | 无 | 你的鱼纲随从获得 +0/+1 | 0 |
| [artedi-ichthyology](artedi-ichthyology.md) | 无 | 使一个友方鱼纲随从获得一次成长；使一个友方随从本回合获得无视嘲讽 | 0 |
| [attack-entangle](attack-entangle.md) | 无 | 攻击一个敌方随从后，与其建立纠缠：本随从存活时，该随从只能攻击本随从；本随从死亡时，该随从停止攻击一轮；本随从可自由选择攻击目标 | 1 |
| [attack-plague-chain-decay](attack-plague-chain-decay.md) | 无 | 进击：对目标造成 1 点伤害并使其获得 2 层传染；随后向右侧传播，每跳传染层数-1、伤害随机波动，直到无法感染或层数归零 | 1 |
| [attack-plague-chain-flat](attack-plague-chain-flat.md) | 无 | 进击：对目标造成 2 点伤害并使其获得 1 层传染；随后向右侧传播，每跳传染层数不变、伤害随机波动，直到无法感染或层数归零 | 1 |
| [attack-plague-chain-grow](attack-plague-chain-grow.md) | 无 | 进击：对目标造成 3 点伤害并使其获得 2 层传染；随后向右侧传播，每跳传染层数+1、伤害随机波动，直到无法感染或层数归零 | 1 |
| [attack-self-armor-2](attack-self-armor-2.md) | 无 | 进击：获得减伤 2 直到本回合结束 | 2 |
| [attack-self-growth-once](attack-self-growth-once.md) | 无 | 进击：获得一次成长 | 1 |
| [attack-self-plus-0-plus-3](attack-self-plus-0-plus-3.md) | 无 | 进击：获得 +0/+3 直到本回合结束 | 2 |
| [attack-self-plus-1-plus-1](attack-self-plus-1-plus-1.md) | 无 | 进击：获得 +1/+1 直到本回合结束 | 1 |
| [attack-self-plus-2-attack](attack-self-plus-2-attack.md) | 无 | 进击：获得 +2 攻击力直到本回合结束 | 5 |
| [attack-target-damage-2](attack-target-damage-2.md) | 无 | 进击：对目标造成 2 点伤害 | 3 |
| [attack-target-minus-2-attack](attack-target-minus-2-attack.md) | 无 | 进击：使目标获得 -2 攻击力直到本回合结束 | 2 |
| [auction-house](auction-house.md) | 无 | 每当你出售随从，获得 10 金 | 1 |
| [aura-adjacent-mammal](aura-adjacent-mammal.md) | 无 | 相邻的友方哺乳纲随从获得 +2/+2 | 1 |
| [aura-all-plus-0-plus-1](aura-all-plus-0-plus-1.md) | 无 | 你的随从获得 +0/+1 | 0 |
| [aura-all-plus-0-plus-2](aura-all-plus-0-plus-2.md) | 无 | 你的随从获得 +0/+2 | 1 |
| [aura-biology-plus-0-plus-1](aura-biology-plus-0-plus-1.md) | 无 | 你的动物随从获得 +0/+1 | 1 |
| [aura-biology-plus-1-plus-1](aura-biology-plus-1-plus-1.md) | 无 | 你的动物随从获得 +1/+1 | 1 |
| [aura-break](aura-break.md) | 无 | 对敌方所有随从造成 4 点伤害 | 1 |
| [aura-mech-optimal-attack](aura-mech-optimal-attack.md) | 无 | 你的机械随从获得无视嘲讽 | 1 |
| [aura-mech-plus-2-plus-2](aura-mech-plus-2-plus-2.md) | 无 | 你的机械随从获得 +2/+2 | 1 |
| [aura-other-biology-plus-1-attack](aura-other-biology-plus-1-attack.md) | 无 | 你的其他动物随从获得 +1 攻击力 | 1 |
| [aura-other-fish-plus-0-plus-1](aura-other-fish-plus-0-plus-1.md) | 无 | 你的其他鱼纲随从获得 +0/+1 | 1 |
| [aura-other-insect-plus-0-plus-1](aura-other-insect-plus-0-plus-1.md) | 无 | 你的其他昆虫纲随从获得 +0/+1 | 1 |
| [aura-other-mech-plus-1-plus-1](aura-other-mech-plus-1-plus-1.md) | 无 | 你的其他机械随从获得 +1/+1 | 1 |
| [aura-other-plants-plus-0-plus-1](aura-other-plants-plus-0-plus-1.md) | 无 | 你的其他植物随从获得 +0/+1 | 0 |
| [aura-other-plus-0-plus-1](aura-other-plus-0-plus-1.md) | 无 | 你的其他随从获得 +0/+1 | 1 |
| [aura-other-plus-0-plus-2](aura-other-plus-0-plus-2.md) | 无 | 你的其他随从获得 +0/+2 | 1 |
| [aura-other-plus-0-plus-3](aura-other-plus-0-plus-3.md) | 无 | 你的其他随从获得 +0/+3 | 1 |
| [aura-other-protozoa-plus-1-attack](aura-other-protozoa-plus-1-attack.md) | 无 | 你的其他原生生物界随从获得 +1 攻击力 | 5 |
| [aura-plant-plus-1-plus-1](aura-plant-plus-1-plus-1.md) | 无 | 你的植物随从获得 +1/+1 | 2 |
| [aura-plant-plus-2-plus-2](aura-plant-plus-2-plus-2.md) | 无 | 你的植物随从获得 +2/+2 | 1 |
| [aura-plant-taunt](aura-plant-taunt.md) | 无 | 你的植物随从获得嘲讽 | 1 |
| [aura-school-fish-1](aura-school-fish-1.md) | 无 | 群聚：你的其他鱼纲随从获得 +1/+0；每有一个其他鱼纲随从，再获得 +0/+1 | 4 |
| [aura-school-fish-2](aura-school-fish-2.md) | 无 | 群聚：你的其他鱼纲随从获得 +1/+1；每有一个其他鱼纲随从，再获得 +1 攻击力 | 3 |
| [aura-school-mammal](aura-school-mammal.md) | 无 | 群聚：你的其他哺乳纲随从获得 +1/+1；每有一个其他哺乳纲随从，再获得 +1 攻击力 | 3 |
| [aura-school-mammal-1](aura-school-mammal-1.md) | 无 | 群聚：你的其他哺乳纲随从获得 +1/+0；每有一个其他哺乳纲随从，再获得 +0/+1 | 1 |
| [aura-tentacle-attack](aura-tentacle-attack.md) | 无 | 你的其他头足纲随从获得 +2 攻击力 | 1 |
| [awakening](awakening.md) | 无 | 使你的所有随从获得 +1/+1 | 0 |
| [bacteria-aura-plus-5](bacteria-aura-plus-5.md) | 无 | 你的细菌域随从获得 +5/+5 | 1 |
| [bacteria-conditional-growth](bacteria-conditional-growth.md) | battlecry | 战吼：使一个友方随从获得一次成长；若其为细菌域，改为五次 | 1 |
| [banish-top-attack-enemy](banish-top-attack-enemy.md) | 无 | 放逐一个攻击力最高的敌方随从（不触发亡语、复生、播种、分解与吸收） | 1 |
| [banker-cap](banker-cap.md) | 无 | 回合开始时，你的回合金币上限永久 +1 | 1 |
| [battle-spoils](battle-spoils.md) | 无 | 战斗胜利后，获得 10 金 | 1 |
| [battlecry-all-biology-growth-once](battlecry-all-biology-growth-once.md) | battlecry | 战吼：使你的所有动物随从获得一次成长 | 0 |
| [battlecry-all-friendly-growth-once](battlecry-all-friendly-growth-once.md) | battlecry | 战吼：使你的所有随从获得一次成长 | 3 |
| [battlecry-all-friendly-growth-twice](battlecry-all-friendly-growth-twice.md) | battlecry | 战吼：使你的所有随从获得等同于其成长层数的成长 | 1 |
| [battlecry-all-friendly-plus-0-plus-1](battlecry-all-friendly-plus-0-plus-1.md) | battlecry | 战吼：使你的所有随从获得 +0/+1 | 0 |
| [battlecry-all-friendly-plus-0-plus-2](battlecry-all-friendly-plus-0-plus-2.md) | battlecry | 战吼：使你的所有随从获得 +0/+2 | 1 |
| [battlecry-all-mech-growth-once](battlecry-all-mech-growth-once.md) | battlecry | 战吼：使你的所有机械随从获得一次成长 | 2 |
| [battlecry-all-mech-growth-once-no-keyword](battlecry-all-mech-growth-once-no-keyword.md) | 无 | 战吼：使你的所有机械随从获得一次成长 | 1 |
| [battlecry-cleanse-friendly-single-immunity](battlecry-cleanse-friendly-single-immunity.md) | battlecry | 战吼：清除一个友方随从的传染；本场战斗内不再获得传染 | 1 |
| [battlecry-complementary-form](battlecry-complementary-form.md) | battlecry | 战吼：使一个友方随从同时获得嘲讽和减伤 1 | 1 |
| [battlecry-copy-hand-minion](battlecry-copy-hand-minion.md) | battlecry | 战吼：复制一张你手牌中的随从牌 | 1 |
| [battlecry-friendly-archers-plus-2-attack](battlecry-friendly-archers-plus-2-attack.md) | battlecry | 战吼：使你的弓箭手获得 +2 攻击力 | 1 |
| [battlecry-friendly-bacteria-plus-0-plus-1](battlecry-friendly-bacteria-plus-0-plus-1.md) | battlecry | 战吼：使一个友方细菌域随从获得 +0/+1 | 1 |
| [battlecry-friendly-bird-growth-once](battlecry-friendly-bird-growth-once.md) | battlecry | 战吼：使一个友方鸟纲随从获得一次成长 | 7 |
| [battlecry-friendly-fish-growth-once](battlecry-friendly-fish-growth-once.md) | battlecry | 战吼：使一个友方鱼纲随从获得一次成长 | 4 |
| [battlecry-friendly-fungus-growth-once](battlecry-friendly-fungus-growth-once.md) | battlecry | 战吼：使一个友方真菌界随从获得一次成长 | 2 |
| [battlecry-friendly-fungus-growth-thrice](battlecry-friendly-fungus-growth-thrice.md) | battlecry | 战吼：使一个友方真菌界随从获得三次成长 | 1 |
| [battlecry-friendly-fungus-reborn](battlecry-friendly-fungus-reborn.md) | battlecry | 战吼：使一个友方真菌界随从获得复生 | 1 |
| [battlecry-friendly-growth-once](battlecry-friendly-growth-once.md) | battlecry | 战吼：使一个友方随从获得一次成长 | 6 |
| [battlecry-friendly-growth-plant-twice](battlecry-friendly-growth-plant-twice.md) | battlecry | 战吼：使一个友方随从获得一次成长；若其为植物，改为两次 | 1 |
| [battlecry-friendly-growth-twice](battlecry-friendly-growth-twice.md) | battlecry | 战吼：使一个友方随从获得两次成长 | 5 |
| [battlecry-friendly-human-plus-0-plus-1](battlecry-friendly-human-plus-0-plus-1.md) | battlecry | 战吼：使一个友方人科随从获得 +0/+1 | 1 |
| [battlecry-friendly-mammal-growth-once](battlecry-friendly-mammal-growth-once.md) | battlecry | 战吼：使一个友方哺乳纲随从获得一次成长 | 1 |
| [battlecry-friendly-mech-growth-once](battlecry-friendly-mech-growth-once.md) | battlecry | 战吼：使一个友方机械随从获得一次成长 | 2 |
| [battlecry-friendly-plant-growth-once](battlecry-friendly-plant-growth-once.md) | battlecry | 战吼：使一个友方植物随从获得一次成长 | 0 |
| [battlecry-friendly-plant-kingdom-growth-once](battlecry-friendly-plant-kingdom-growth-once.md) | battlecry | 战吼：使一个友方植物界随从获得一次成长 | 1 |
| [battlecry-friendly-plus-0-plus-1](battlecry-friendly-plus-0-plus-1.md) | battlecry | 战吼：使一个友方随从获得 +0/+1 | 3 |
| [battlecry-friendly-plus-0-plus-2](battlecry-friendly-plus-0-plus-2.md) | battlecry | 战吼：使一个友方随从获得 +0/+2 | 2 |
| [battlecry-friendly-plus-1-attack](battlecry-friendly-plus-1-attack.md) | battlecry | 战吼：使一个友方随从获得 +1 攻击力 | 1 |
| [battlecry-friendly-plus-1-health](battlecry-friendly-plus-1-health.md) | battlecry | 战吼：使一个友方随从获得 +1 生命值 | 1 |
| [battlecry-friendly-protozoa-growth-once](battlecry-friendly-protozoa-growth-once.md) | battlecry | 战吼：使一个友方原生生物界随从获得一次成长 | 2 |
| [battlecry-friendly-taunt](battlecry-friendly-taunt.md) | battlecry | 战吼：使一个友方随从获得嘲讽 | 1 |
| [battlecry-friendly-virus-plus-1-attack](battlecry-friendly-virus-plus-1-attack.md) | battlecry | 战吼：使一个友方病毒随从获得 +1 攻击力 | 2 |
| [battlecry-fungus-growth-by-growth](battlecry-fungus-growth-by-growth.md) | battlecry | 战吼：使一个友方真菌随从获得等同于其成长层数的成长 | 1 |
| [battlecry-other-bird-plus-1-plus-1](battlecry-other-bird-plus-1-plus-1.md) | battlecry | 战吼：使你的其他鸟纲随从获得 +1/+1 | 1 |
| [battlecry-other-friendly-humans-plus-1-attack](battlecry-other-friendly-humans-plus-1-attack.md) | battlecry | 战吼：使你的其他人科随从获得 +1 攻击力 | 4 |
| [battlecry-other-insect-growth-once](battlecry-other-insect-growth-once.md) | battlecry | 战吼：使你的其他昆虫纲随从获得一次成长 | 3 |
| [battlecry-plant-growth-twice](battlecry-plant-growth-twice.md) | battlecry | 战吼：使一个友方植物随从获得两次成长 | 2 |
| [battlecry-random-enemy-damage-1](battlecry-random-enemy-damage-1.md) | 无 | 战斗开始时，随机对一个敌方随从造成 1 点伤害 | 4 |
| [battlecry-random-enemy-damage-2](battlecry-random-enemy-damage-2.md) | 无 | 战斗开始时，随机对一个敌方随从造成 2 点伤害 | 1 |
| [battlecry-self-growth-twice](battlecry-self-growth-twice.md) | battlecry | 战吼：获得两次成长 | 1 |
| [battlecry-self-plus-1-health](battlecry-self-plus-1-health.md) | battlecry | 战吼：获得 +1 生命值 | 1 |
| [battlecry-summon-2-worker-bees](battlecry-summon-2-worker-bees.md) | battlecry | 战吼：召唤两个 2/2 的工蜂 | 1 |
| [battlecry-summon-3-3-synthetic-cell](battlecry-summon-3-3-synthetic-cell.md) | battlecry | 战吼：召唤一个 3/3 的合成细胞（幼体） | 1 |
| [battlecry-summon-tentacle-token](battlecry-summon-tentacle-token.md) | battlecry | 战吼：召唤一个 1/1 的触手 | 1 |
| [battlecry-summon-three-tentacles](battlecry-summon-three-tentacles.md) | battlecry | 战吼：召唤三个 1/1 的触手 | 1 |
| [bell-verdict](bell-verdict.md) | 无 | 战斗开始时，若敌方有至少 2 个攻击力相同的随从且关键词不全相同，消灭其中攻击力最低的一个 | 1 |
| [berserk-all-attack](berserk-all-attack.md) | 无 | 使你的所有随从获得 +5 攻击力直到回合结束 | 1 |
| [binomial-nomenclature](binomial-nomenclature.md) | 无 | 使你的所有动物随从获得一次成长 | 0 |
| [biology-evolve](biology-evolve.md) | 无 | 使一个友方动物随从获得进化 | 1 |
| [bird-aura-plus-5](bird-aura-plus-5.md) | 无 | 你的鸟纲随从获得 +5/+5 | 1 |
| [bird-conditional-growth](bird-conditional-growth.md) | battlecry | 战吼：使一个友方随从获得一次成长；若其为鸟纲，改为五次 | 1 |
| [bisheng-type](bisheng-type.md) | battlecry | 战吼：使一个友方随从获得一次成长；若其为哺乳纲，改为两次 | 1 |
| [black-death-plague](black-death-plague.md) | 无 | 使敌方所有随从获得 10 层传染 | 1 |
| [black-death-seed](black-death-seed.md) | 无 | 战斗开始时使敌方最左侧随从获得 2 层传染 | 1 |
| [black-market](black-market.md) | 无 | 从商店获得一张当前星级的随从 | 1 |
| [blitz-ignore-taunt](blitz-ignore-taunt.md) | 无 | 使你的机械随从获得无视嘲讽直到回合结束 | 1 |
| [blood-for-gold](blood-for-gold.md) | 无 | 回合开始时，失去 2 点生命并获得 3 金 | 1 |
| [blood-sacrifice](blood-sacrifice.md) | 无 | 摧毁一个友方随从，获得 12 金 | 1 |
| [blum-aura](blum-aura.md) | 无 | 你的细菌域随从获得 +0/+1 | 1 |
| [blum-banish](blum-banish.md) | 无 | 战斗开始时，放逐一个攻击力最高的敌方随从（不触发亡语、复生、播种、分解与吸收） | 0 |
| [bond](bond.md) | 无 | 获得 15 金，分 两 回合偿还 18 金 | 1 |
| [cancer-proliferate](cancer-proliferate.md) | 无 | 每当本随从击杀随从，召唤一个 3/3 的癌增殖体 | 1 |
| [catalysis](catalysis.md) | 无 | 使你的机械随从获得连击直到回合结束 | 1 |
| [cell-split-chain](cell-split-chain.md) | deathrattle | 亡语：召唤一个 3/6 的细胞子体 | 1 |
| [cephalopod-aura-plus-5](cephalopod-aura-plus-5.md) | 无 | 你的头足纲随从获得 +5/+5 | 1 |
| [cephalopod-conditional-growth](cephalopod-conditional-growth.md) | battlecry | 战吼：使一个友方随从获得一次成长；若其为头足纲，改为五次 | 1 |
| [chromosome-map](chromosome-map.md) | 无 | 使一个友方随从获得减伤 2 | 0 |
| [chu-laser-cooling](chu-laser-cooling.md) | 无 | 战斗开始时，冻结敌方最左侧随从 | 1 |
| [chu-slow](chu-slow.md) | 无 | 战斗开始时，使随机一个敌方随从本场无法攻击 | 0 |
| [city-state-mobilize](city-state-mobilize.md) | 无 | 使你的所有随从获得 +1 攻击力直到回合结束 | 1 |
| [civilization-era-gold](civilization-era-gold.md) | 无 | 每当你升级时代，你的回合金币上限永久 +1 | 1 |
| [cnidarian-aura-plus-5](cnidarian-aura-plus-5.md) | 无 | 你的水螅纲随从获得 +5/+5 | 1 |
| [cnidarian-conditional-growth](cnidarian-conditional-growth.md) | battlecry | 战吼：使一个友方随从获得一次成长；若其为水螅纲，改为五次 | 1 |
| [cold-damage-treatise](cold-damage-treatise.md) | 无 | 使你的所有随从获得 +0/+1 | 0 |
| [combat-burst-attack](combat-burst-attack.md) | 无 | 使一个友方随从获得 +10 攻击力直到回合结束 | 1 |
| [combat-burst-attack-15](combat-burst-attack-15.md) | 无 | 使一个友方随从获得 +15 攻击力直到回合结束 | 1 |
| [combat-burst-attack-20](combat-burst-attack-20.md) | 无 | 使一个友方随从获得 +20 攻击力直到回合结束 | 1 |
| [combat-optimal-attack](combat-optimal-attack.md) | 无 | 使一个友方随从获得无视嘲讽直到回合结束 | 1 |
| [combat-random-enemy-damage-3](combat-random-enemy-damage-3.md) | 无 | 战斗开始时对随机一个敌方随从造成 3 点伤害 | 1 |
| [combatstart-all-enemies-contagion-1](combatstart-all-enemies-contagion-1.md) | 无 | 战斗开始时，使敌方所有随从获得 1 层传染 | 4 |
| [combatstart-all-enemies-contagion-2](combatstart-all-enemies-contagion-2.md) | 无 | 战斗开始时，使敌方所有随从获得 2 层传染 | 1 |
| [combatstart-all-enemies-damage-2](combatstart-all-enemies-damage-2.md) | 无 | 战斗开始时，对敌方所有随从造成 2 点伤害 | 1 |
| [combatstart-all-enemies-damage-3](combatstart-all-enemies-damage-3.md) | 无 | 战斗开始时，对敌方所有随从造成 3 点伤害 | 1 |
| [combatstart-all-enemies-damage-4](combatstart-all-enemies-damage-4.md) | 无 | 战斗开始时，对敌方所有随从造成 4 点伤害 | 1 |
| [combatstart-all-enemies-damage-5](combatstart-all-enemies-damage-5.md) | 无 | 战斗开始时，对敌方所有随从造成 5 点伤害 | 1 |
| [combatstart-all-enemies-minus-1-attack](combatstart-all-enemies-minus-1-attack.md) | 无 | 战斗开始时，使敌方所有随从获得 -1 攻击力 | 1 |
| [combatstart-cleanse-all-enemy](combatstart-cleanse-all-enemy.md) | 无 | 战斗开始时，清除敌方所有随从的传染 | 1 |
| [combatstart-if-2-biology-self-plus-2-attack](combatstart-if-2-biology-self-plus-2-attack.md) | 无 | 战斗开始时，若你控制至少 2 个动物，获得 +2 攻击力 | 1 |
| [combatstart-leftmost-and-adjacent-damage-2](combatstart-leftmost-and-adjacent-damage-2.md) | 无 | 战斗开始时，对敌方最左侧随从及其相邻随从造成 2 点伤害 | 1 |
| [combatstart-leftmost-damage-3](combatstart-leftmost-damage-3.md) | 无 | 战斗开始时，对敌方最左侧随从造成 3 点伤害 | 2 |
| [combatstart-leftmost-damage-4](combatstart-leftmost-damage-4.md) | 无 | 战斗开始时，对敌方最左侧随从造成 4 点伤害 | 2 |
| [combatstart-leftmost-damage-6](combatstart-leftmost-damage-6.md) | 无 | 战斗开始时，对敌方最左侧随从造成 6 点伤害 | 1 |
| [combatstart-leftmost-enemy-contagion-2](combatstart-leftmost-enemy-contagion-2.md) | 无 | 战斗开始时使敌方最左侧随从获得 2 层传染 | 1 |
| [combatstart-lowest-attack-enemy-damage-3](combatstart-lowest-attack-enemy-damage-3.md) | 无 | 战斗开始时，对攻击力最低的敌方随从造成 3 点伤害 | 1 |
| [combatstart-observe-attack-form](combatstart-observe-attack-form.md) | 无 | 战斗开始时，使你的攻击力最高的随从获得连击直到回合结束 | 1 |
| [combatstart-observe-defense-form](combatstart-observe-defense-form.md) | 无 | 战斗开始时，使你的生命值最高的随从获得嘲讽 | 1 |
| [combatstart-random-enemy-contagion-1](combatstart-random-enemy-contagion-1.md) | 无 | 战斗开始时，使一个随机敌方随从获得 1 层传染 | 6 |
| [combatstart-random-enemy-contagion-2](combatstart-random-enemy-contagion-2.md) | 无 | 战斗开始时，使一个随机敌方随从获得 2 层传染 | 5 |
| [combatstart-random-enemy-damage-2](combatstart-random-enemy-damage-2.md) | 无 | 战斗开始时，随机对一个敌方随从造成 2 点伤害 | 1 |
| [combatstart-random-enemy-minus-2-attack](combatstart-random-enemy-minus-2-attack.md) | 无 | 战斗开始时，使一个随机敌方随从获得 -2 攻击力直到回合结束 | 1 |
| [combatstart-remove-all-human-growth](combatstart-remove-all-human-growth.md) | 无 | 战斗开始时，移除所有人科随从的全部成长 | 1 |
| [combatstart-remove-top-attack-enemy-growth](combatstart-remove-top-attack-enemy-growth.md) | 无 | 战斗开始时，移除敌方攻击力最高随从的减伤直到回合结束；战斗开始时，移除敌方攻击力最高随从的全部成长 | 1 |
| [combatstart-top-attack-enemy-cant-attack](combatstart-top-attack-enemy-cant-attack.md) | 无 | 战斗开始时，使敌方攻击力最高的随从本回合无法攻击 | 1 |
| [combatstart-top-attack-enemy-minus-0-minus-2](combatstart-top-attack-enemy-minus-0-minus-2.md) | 无 | 战斗开始时，使敌方攻击力最高的随从获得 -0/-2 | 1 |
| [combustion](combustion.md) | 无 | 对敌方所有随从造成 2 点伤害 | 1 |
| [commercial-empire-refund](commercial-empire-refund.md) | 无 | 每当你购买随从，获得 3 金 | 1 |
| [contagion-chain](contagion-chain.md) | 无 | 对所有敌方随从造成 3 点伤害；使敌方所有随从获得 3 层传染 | 1 |
| [contagion-outbreak](contagion-outbreak.md) | 无 | 对所有敌方随从造成 3 点伤害；使敌方所有随从获得 1 层传染 | 1 |
| [convert-3](convert-3.md) | 无 | 转化：战斗开始时，若一个敌方随从有 3 层传染，消灭它并召唤一个 2/2 的细菌 | 1 |
| [convert-4](convert-4.md) | 无 | 转化：战斗开始时，若一个敌方随从有 4 层传染，消灭它并召唤一个 4/4 的细菌 | 1 |
| [copy-script](copy-script.md) | 无 | 复制一张你手牌中的随从牌 | 0 |
| [coral-god](coral-god.md) | 无 | 你的水螅纲随从获得 +1/+1；亡语：使你的所有随从获得 +0/+4 | 1 |
| [coral-reef](coral-reef.md) | battlecry | 战吼：召唤两个 1/1 的珊瑚虫；你的水螅纲随从获得 +1/+1 | 1 |
| [croc-king](croc-king.md) | battlecry | 战吼：获得 +4 生命值；你的其他爬行纲随从获得 +1 攻击力 | 1 |
| [curse-enemy-all](curse-enemy-all.md) | 无 | 使敌方所有随从 −3/−3 | 1 |
| [curse-source](curse-source.md) | deathrattle | 亡语：对敌方所有随从造成 3 点伤害 | 1 |
| [dai-fungus-archive](dai-fungus-archive.md) | 无 | 发现一张真菌界随从 | 0 |
| [dai-fungus-taxonomy](dai-fungus-taxonomy.md) | 无 | 你的真菌界随从获得 +1/+0 | 0 |
| [deathrattle-all-enemies-contagion-1](deathrattle-all-enemies-contagion-1.md) | deathrattle | 亡语：使敌方所有随从获得 1 层传染 | 3 |
| [deathrattle-all-enemies-damage-2](deathrattle-all-enemies-damage-2.md) | deathrattle | 亡语：对敌方所有随从造成 2 点伤害 | 2 |
| [deathrattle-all-enemies-humans-minus-2-health](deathrattle-all-enemies-humans-minus-2-health.md) | deathrattle | 亡语：使敌方所有人科随从获得 -2 生命 | 1 |
| [deathrattle-all-enemies-minus-1-health](deathrattle-all-enemies-minus-1-health.md) | deathrattle | 亡语：使敌方所有随从获得 -1 生命 | 4 |
| [deathrattle-all-friendly-plus-0-plus-1](deathrattle-all-friendly-plus-0-plus-1.md) | deathrattle | 亡语：使你的所有随从获得 +0/+1 | 1 |
| [deathrattle-amoeba-offspring](deathrattle-amoeba-offspring.md) | deathrattle | 亡语：召唤一个 4/10 的变形虫孢子 | 1 |
| [deathrattle-friendly-bacteria-growth-once](deathrattle-friendly-bacteria-growth-once.md) | deathrattle | 亡语：使一个友方细菌域随从获得等同于本随从成长层数的成长 | 1 |
| [deathrattle-friendly-cnidarian-growth-once](deathrattle-friendly-cnidarian-growth-once.md) | deathrattle | 亡语：使一个友方水螅纲随从获得一次成长 | 2 |
| [deathrattle-friendly-insect-growth-twice](deathrattle-friendly-insect-growth-twice.md) | deathrattle | 亡语：使一个友方昆虫纲随从获得两次成长 | 1 |
| [deathrattle-friendly-protozoa-growth-once](deathrattle-friendly-protozoa-growth-once.md) | deathrattle | 亡语：使一个友方原生生物界随从获得一次成长 | 2 |
| [deathrattle-friendly-protozoa-growth-twice](deathrattle-friendly-protozoa-growth-twice.md) | deathrattle | 亡语：使一个友方原生生物界随从获得两次成长 | 1 |
| [deathrattle-friendly-taunt-until-turn-end](deathrattle-friendly-taunt-until-turn-end.md) | deathrattle | 亡语：使一个友方随从获得嘲讽直到回合结束 | 1 |
| [deathrattle-nanomachine](deathrattle-nanomachine.md) | deathrattle | 亡语：召唤一个 2/5 的微纳机 | 1 |
| [deathrattle-nesting-doll-fragment](deathrattle-nesting-doll-fragment.md) | deathrattle | 亡语：召唤一个 8/17 的套娃碎片 | 1 |
| [deathrattle-random-enemy-damage-2](deathrattle-random-enemy-damage-2.md) | deathrattle | 亡语：对随机一个敌方随从造成 2 点伤害 | 0 |
| [deathrattle-random-enemy-hp-minus-1](deathrattle-random-enemy-hp-minus-1.md) | deathrattle | 亡语：使随机一个敌方随从获得 -1 生命值 | 1 |
| [deathrattle-random-enemy-minus-1-attack](deathrattle-random-enemy-minus-1-attack.md) | deathrattle | 亡语：使随机一个敌方随从获得 -1 攻击力 | 2 |
| [deathrattle-random-enemy-minus-1-health](deathrattle-random-enemy-minus-1-health.md) | deathrattle | 亡语：使随机一个敌方随从获得 -1 生命 | 1 |
| [deathrattle-spore-chain-spore](deathrattle-spore-chain-spore.md) | deathrattle | 亡语：召唤一个 2/5 的微孢子 | 1 |
| [deathrattle-summon-1-worker-bee](deathrattle-summon-1-worker-bee.md) | deathrattle | 分裂：死亡时召唤一个 1/1 的工蜂 | 3 |
| [deathrattle-summon-2-2-hela-cell-clone](deathrattle-summon-2-2-hela-cell-clone.md) | deathrattle | 亡语：召唤一个 2/2 的海拉细胞（复制体） | 1 |
| [deathrattle-summon-2-ammonites](deathrattle-summon-2-ammonites.md) | deathrattle | 分裂：死亡时召唤两个 5/5 的菊石幼体 | 1 |
| [deathrattle-summon-2-amoeba-larvae-2-2](deathrattle-summon-2-amoeba-larvae-2-2.md) | deathrattle | 分裂：死亡时召唤两个 2/2 的变形虫幼体 | 1 |
| [deathrattle-summon-2-coral-polyps](deathrattle-summon-2-coral-polyps.md) | deathrattle | 分裂：死亡时召唤两个 1/1 的珊瑚虫 | 1 |
| [deathrattle-summon-2-seabirds](deathrattle-summon-2-seabirds.md) | deathrattle | 分裂：死亡时召唤两个 3/3 的海鸟 | 1 |
| [deathrattle-summon-2-spores-2-2](deathrattle-summon-2-spores-2-2.md) | deathrattle | 分裂：死亡时召唤两个 2/2 的孢子 | 2 |
| [deathrattle-summon-3-spores-3-3](deathrattle-summon-3-spores-3-3.md) | deathrattle | 分裂：死亡时召唤三个 3/3 的孢子 | 1 |
| [deathrattle-summon-3-termites](deathrattle-summon-3-termites.md) | deathrattle | 分裂：死亡时召唤三个 2/2 的白蚁 | 1 |
| [deathrattle-summon-4-volvox-cells](deathrattle-summon-4-volvox-cells.md) | deathrattle | 分裂：死亡时召唤四个 1/1 的团藻细胞 | 1 |
| [deathrattle-summon-amoeba-larva-1](deathrattle-summon-amoeba-larva-1.md) | deathrattle | 分裂：死亡时召唤一个 1/1 的变形虫幼体 | 1 |
| [deathrattle-summon-coral-polyp](deathrattle-summon-coral-polyp.md) | deathrattle | 分裂：死亡时召唤一个 1/1 的珊瑚虫 | 2 |
| [deathrattle-summon-cordyceps](deathrattle-summon-cordyceps.md) | deathrattle | 分裂：死亡时召唤一个 3/3 的虫草 | 1 |
| [deathrattle-summon-fish-fry-2](deathrattle-summon-fish-fry-2.md) | deathrattle | 分裂：死亡时召唤两个 1/1 的鱼苗 | 3 |
| [deathrattle-summon-fish-fry-3](deathrattle-summon-fish-fry-3.md) | deathrattle | 分裂：死亡时召唤三个 1/1 的鱼苗 | 1 |
| [deathrattle-summon-octopus-larva-1](deathrattle-summon-octopus-larva-1.md) | deathrattle | 分裂：死亡时召唤一个 1/1 的章鱼幼体 | 1 |
| [deathrattle-summon-schizont](deathrattle-summon-schizont.md) | deathrattle | 分裂：死亡时召唤一个 3/3 的裂殖体 | 1 |
| [deathrattle-summon-spore-token-1](deathrattle-summon-spore-token-1.md) | deathrattle | 分裂：死亡时召唤一个 1/1 的孢子 | 1 |
| [deathrattle-summon-spore-token-2](deathrattle-summon-spore-token-2.md) | deathrattle | 分裂：死亡时召唤一个 2/2 的孢子 | 1 |
| [deathrattle-summon-termite](deathrattle-summon-termite.md) | deathrattle | 亡语：召唤一个 1/2 的白蚁 | 1 |
| [deathrattle-tentacle-damage](deathrattle-tentacle-damage.md) | deathrattle | 亡语：对随机一个敌方随从造成 2 点伤害 | 1 |
| [deathrattle-termite-worker](deathrattle-termite-worker.md) | deathrattle | 亡语：召唤一个 3/5 的白蚁兵蚁 | 1 |
| [decompose-ally-kill-pre-kill](decompose-ally-kill-pre-kill.md) | decompose | 分解：友方随从击杀敌方随从后，获得其被击杀前的生命值 | 1 |
| [decompose-friendly-death-original](decompose-friendly-death-original.md) | decompose | 分解：友方随从死亡后，获得其原始生命值 | 4 |
| [decompose-kill-original](decompose-kill-original.md) | decompose | 分解：本随从击杀随从后，获得其原始生命值 | 12 |
| [destiny-symphony](destiny-symphony.md) | 无 | 使你的哺乳纲随从获得 +5/+5 | 0 |
| [detonate-2](detonate-2.md) | 无 | 引爆：战斗开始时，移除一个敌方随从的全部传染层，每层造成 2 点伤害 | 4 |
| [devour-1](devour-1.md) | 无 | 吞噬：战斗开始时，消灭一个攻击力不高于 1 的敌方随从，在本场战斗内永久获得其攻击力与生命值 | 1 |
| [devour-2](devour-2.md) | 无 | 吞噬：战斗开始时，消灭一个攻击力不高于 2 的敌方随从，在本场战斗内永久获得其攻击力与生命值 | 1 |
| [devour-3](devour-3.md) | 无 | 吞噬：战斗开始时，消灭一个攻击力不高于 3 的敌方随从，在本场战斗内永久获得其攻击力与生命值 | 1 |
| [devour-4](devour-4.md) | 无 | 吞噬：战斗开始时，消灭一个攻击力不高于 4 的敌方随从，在本场战斗内永久获得其攻击力与生命值 | 2 |
| [dichotomy-halve](dichotomy-halve.md) | 无 | 使随机一个敌方随从 −2 攻击力 | 1 |
| [dive-1](dive-1.md) | 无 | 俯冲：战斗开始时，对攻击力最低的敌方随从造成等同于自身攻击力的伤害 | 4 |
| [division-of-labor](division-of-labor.md) | 无 | 使一个友方人科随从获得一次成长；若你控制至少 3 个人科随从，改为两次 | 1 |
| [dominant-trait](dominant-trait.md) | 无 | 每回合首次刷新时，你最左侧的随从获得两次成长 | 0 |
| [dream-pool-essays](dream-pool-essays.md) | 无 | 每当你升级时代，获得 3 金 | 0 |
| [dunkleosteus-multi](dunkleosteus-multi.md) | battlecry | 战吼：使一个友方随从获得 +6 攻击力；亡语：对敌方所有随从造成 3 点伤害 | 1 |
| [earle-deep-sea](earle-deep-sea.md) | 无 | 使一个友方鱼纲随从获得 +2/+2；使一个友方随从本回合获得无视嘲讽 | 0 |
| [earle-ocean-aura](earle-ocean-aura.md) | 无 | 你的鱼纲随从获得 +1/+0 | 0 |
| [ecological-niche](ecological-niche.md) | 无 | 使你的原生生物界随从获得 +1/+1 | 1 |
| [economic-blockade](economic-blockade.md) | 无 | 从上一场对手处窃取 3 金 | 1 |
| [economic-crisis](economic-crisis.md) | 无 | 对每个其他座位掷 -1..5 金：正数窃取，负数支付 | 1 |
| [economist-era-gold](economist-era-gold.md) | 无 | 每当你升级时代，你的回合金币上限永久 +1 | 1 |
| [efficient-algorithm](efficient-algorithm.md) | 无 | 刷新商店并获得一张当前星级的随从 | 1 |
| [electromagnetic-induction](electromagnetic-induction.md) | 无 | 使你的所有随从获得减伤 1 | 0 |
| [emp-remove-keywords](emp-remove-keywords.md) | 无 | 使敌方所有随从本回合无法攻击 | 1 |
| [enemy-random-cannot-attack](enemy-random-cannot-attack.md) | 无 | 使随机一个敌方随从本回合无法攻击 | 1 |
| [energy-absorption-gold](energy-absorption-gold.md) | 无 | 下回合开始时额外获得 3 金 | 1 |
| [energy-drain](energy-drain.md) | 无 | 从即将面对的对手处窃取 3 金 | 1 |
| [entropy](entropy.md) | 无 | 使敌方所有随从 −1/−1 | 1 |
| [era-arbitrage](era-arbitrage.md) | 无 | 每当你升级时代，获得 15 金 | 1 |
| [era-leap-gold](era-leap-gold.md) | 无 | 每当你升级时代，你的回合金币上限永久 +2 | 1 |
| [euclid-elements](euclid-elements.md) | battlecry | 战吼：使一个友方随从获得 +1 攻击力 | 1 |
| [evolution-discovery](evolution-discovery.md) | 无 | 发现一张本局启用的玩法随从 | 1 |
| [exponential-contagion](exponential-contagion.md) | contagion | 传染 N（N 为目标当前传染层数 ×2 +1） | 1 |
| [exponential-contagion-half](exponential-contagion-half.md) | contagion | 传染 N（N 为目标当前传染层数 ×1.5 +1） | 1 |
| [extra-turn-warp](extra-turn-warp.md) | 无 | 下回合开始时额外获得 10 金 | 1 |
| [faraday-cage](faraday-cage.md) | 无 | 使一个友方随从获得护盾 | 1 |
| [fermi-chain-reaction](fermi-chain-reaction.md) | 无 | 战斗开始时，对敌方所有随从造成 6 点伤害 | 1 |
| [first-flight](first-flight.md) | 无 | 使一个友方随从获得连击直到回合结束 | 0 |
| [fish-aura-plus-5](fish-aura-plus-5.md) | 无 | 你的鱼纲随从获得 +5/+5 | 1 |
| [fish-conditional-growth](fish-conditional-growth.md) | battlecry | 战吼：使一个友方随从获得一次成长；若其为鱼纲，改为五次 | 1 |
| [fish-leader](fish-leader.md) | battlecry | 战吼：召唤两个 1/1 的鱼苗；你的其他鱼纲随从获得 +1 攻击力 | 1 |
| [flock-storm-peck](flock-storm-peck.md) | 无 | 战斗开始时，对攻击力最低的敌方随从造成 4 点伤害 | 1 |
| [free-refresh](free-refresh.md) | 无 | 免费刷新一次商店 | 1 |
| [freeze-enemy-leftmost](freeze-enemy-leftmost.md) | 无 | 战斗开始时，冻结敌方最左侧随从 | 2 |
| [freeze-enemy-single](freeze-enemy-single.md) | 无 | 战斗开始时，随机冻结一个敌方随从 | 1 |
| [fungus-aura-plus-5](fungus-aura-plus-5.md) | 无 | 你的真菌界随从获得 +5/+5 | 1 |
| [fungus-conditional-growth](fungus-conditional-growth.md) | battlecry | 战吼：使一个友方随从获得一次成长；若其为真菌界，改为五次 | 1 |
| [fungus-spore-chain](fungus-spore-chain.md) | deathrattle | 亡语：召唤一个 4/10 的孢子链孢子 | 1 |
| [future-investment](future-investment.md) | battlecry | 战吼：下回合开始时额外获得 20 金 | 1 |
| [gain-next-level-minion](gain-next-level-minion.md) | 无 | 获得一张获得此牌时你当前时代 +1 星的随从 | 1 |
| [galileo-inertia](galileo-inertia.md) | battlecry | 战吼：使一个友方随从获得连击直到回合结束 | 2 |
| [gene-mutation-evolve](gene-mutation-evolve.md) | 无 | 使一个友方随从获得进化 | 1 |
| [general-relativity-gravity](general-relativity-gravity.md) | 无 | 战斗开始时，使敌方所有随从获得 -1 攻击力 | 1 |
| [global-disaster](global-disaster.md) | 无 | 使所有敌方随从获得 -5/-5 | 1 |
| [gold-magic](gold-magic.md) | 无 | 获得 50 金，分 五 回合偿还 100 金 | 1 |
| [gold-mine-cap](gold-mine-cap.md) | 无 | 回合开始时，你的回合金币上限永久 +1 | 1 |
| [gold-mine-interest](gold-mine-interest.md) | 无 | 回合开始时，获得等同于当前金币的成长 | 1 |
| [growth-bloom](growth-bloom.md) | 无 | 使你的所有随从获得 +0/+1 | 1 |
| [gutenberg-press](gutenberg-press.md) | battlecry | 战吼：复制一张你手牌中的随从牌 | 1 |
| [gutenberg-press-finish](gutenberg-press-finish.md) | battlecry | 战吼：使一个友方机械随从获得 +0/+1 | 1 |
| [herbal-remedy](herbal-remedy.md) | 无 | 使一个友方随从获得 +0/+4 | 0 |
| [heredity](heredity.md) | 无 | 使一个友方植物随从获得一次成长 | 1 |
| [herodotus-histories](herodotus-histories.md) | battlecry | 战吼：使一个友方随从获得 +3 生命值 | 1 |
| [historical-record](historical-record.md) | 无 | 战斗胜利后，获得 5 金 | 0 |
| [homeric-epic](homeric-epic.md) | battlecry | 战吼：使你的所有哺乳纲随从获得一次成长 | 1 |
| [hooke-cell-aura](hooke-cell-aura.md) | 无 | 你的真菌界随从获得 +0/+1 | 0 |
| [hooke-micrographia](hooke-micrographia.md) | 无 | 使一个友方真菌界随从获得一次成长；使一个友方随从本回合获得嘲讽 | 0 |
| [human-growth-twice](human-growth-twice.md) | 无 | 使一个友方人科随从获得两次成长 | 2 |
| [humus-bloom](humus-bloom.md) | 无 | 使你的真菌界随从获得 +1/+1 | 1 |
| [hyman-invertebrate](hyman-invertebrate.md) | 无 | 使一个友方水螅纲随从获得 +2/+2 | 0 |
| [hyman-taxonomy-aura](hyman-taxonomy-aura.md) | 无 | 你的水螅纲随从获得 +1/+0 | 0 |
| [ice-seal](ice-seal.md) | 无 | 使随机一个敌方随从本回合无法攻击 | 1 |
| [immortal-revive](immortal-revive.md) | 无 | 复苏：以 +2/+2 复活一次 | 1 |
| [immune-cleansing](immune-cleansing.md) | 无 | 清除你的所有随从的传染；本场战斗内不再获得传染 | 1 |
| [immune-response](immune-response.md) | 无 | 使一个友方随从获得复生 | 1 |
| [immunity-aura](immunity-aura.md) | 无 | 你的细菌域随从获得护盾 | 1 |
| [inertia](inertia.md) | 无 | 使敌方所有随从本回合无法攻击 | 1 |
| [infinite-vault-cap](infinite-vault-cap.md) | 无 | 你的回合金币上限永久 +15 | 1 |
| [influenza-transfection](influenza-transfection.md) | 无 | 进击：获得等同于目标传染层数的成长 | 1 |
| [insect-aura-plus-5](insect-aura-plus-5.md) | 无 | 你的昆虫纲随从获得 +5/+5 | 1 |
| [insect-conditional-growth](insect-conditional-growth.md) | battlecry | 战吼：使一个友方随从获得一次成长；若其为昆虫纲，改为五次 | 1 |
| [invention-factory](invention-factory.md) | 无 | 使你的其他机械随从各获得一次成长 | 2 |
| [invention-spark](invention-spark.md) | 无 | 每当你出售随从，获得 3 金 | 0 |
| [ivanovsky-tmv](ivanovsky-tmv.md) | 无 | 使一个随机敌方随从获得 2 层传染 | 0 |
| [jenner-herd-immunity](jenner-herd-immunity.md) | 无 | 战斗开始时，清除你的所有随从的传染；本场战斗内不再获得传染 | 0 |
| [jenner-vaccination](jenner-vaccination.md) | 无 | 清除一个友方随从的传染；本场战斗内不再获得传染 | 0 |
| [kanzi-symbol](kanzi-symbol.md) | battlecry | 战吼：使你的其他哺乳纲随从获得 +0/+1 | 1 |
| [keyword-armor-1](keyword-armor-1.md) | armor 1 | 减伤 1：受到伤害时，减免 1 点伤害 | 11 |
| [keyword-armor-10](keyword-armor-10.md) | armor 10 | 减伤 10：受到伤害时，减免 10 点伤害 | 0 |
| [keyword-armor-2](keyword-armor-2.md) | armor 2 | 减伤 2：受到伤害时，减免 2 点伤害 | 3 |
| [keyword-armor-5](keyword-armor-5.md) | armor 5 | 减伤 5：受到伤害时，减免 5 点伤害 | 0 |
| [keyword-armor-8](keyword-armor-8.md) | armor 8 | 减伤 8：受到伤害时，减免 8 点伤害 | 0 |
| [keyword-assemble-1](keyword-assemble-1.md) | assemble 1 | 装配 1：进入战场时，使你的其他机械随从各获得 1 次成长 | 11 |
| [keyword-assemble-2](keyword-assemble-2.md) | assemble 2 | 装配 2：进入战场时，使你的其他机械随从各获得 2 次成长 | 8 |
| [keyword-assemble-3](keyword-assemble-3.md) | assemble 3 | 装配 3：进入战场时，使你的其他机械随从各获得 3 次成长 | 2 |
| [keyword-assemble-4](keyword-assemble-4.md) | assemble 4 | 装配 4：进入战场时，使你的其他机械随从各获得 4 次成长 | 2 |
| [keyword-assemble-5](keyword-assemble-5.md) | assemble 5 | 装配 5：进入战场时，使你的其他机械随从各获得 5 次成长 | 1 |
| [keyword-breed-1](keyword-breed-1.md) | breed 1 | 繁衍 1：回合开始时获得 +1 生命 | 13 |
| [keyword-breed-10](keyword-breed-10.md) | breed 10 | 繁衍 10：回合开始时获得 +10 生命 | 1 |
| [keyword-breed-2](keyword-breed-2.md) | breed 2 | 繁衍 2：回合开始时获得 +2 生命 | 4 |
| [keyword-breed-3](keyword-breed-3.md) | breed 3 | 繁衍 3：回合开始时获得 +3 生命 | 4 |
| [keyword-breed-6](keyword-breed-6.md) | breed 6 | 繁衍 6：回合开始时获得 +6 生命 | 1 |
| [keyword-breed-7](keyword-breed-7.md) | breed 7 | 繁衍 7：回合开始时获得 +7 生命 | 1 |
| [keyword-breed-8](keyword-breed-8.md) | breed 8 | 繁衍 8：回合开始时获得 +8 生命 | 1 |
| [keyword-breed-9](keyword-breed-9.md) | breed 9 | 繁衍 9：回合开始时获得 +9 生命 | 1 |
| [keyword-contagion](keyword-contagion.md) | contagion | 传染：造成伤害后，目标每回合 -1 生命 | 18 |
| [keyword-divine-shield](keyword-divine-shield.md) | divine_shield | 护盾：抵消一次伤害 | 7 |
| [keyword-evolve](keyword-evolve.md) | evolve | 进化：从 +2/+2、护盾、复生中选择一个 | 6 |
| [keyword-ignore-taunt](keyword-ignore-taunt.md) | ignore_taunt | 无视嘲讽：攻击时无视敌方嘲讽 | 13 |
| [keyword-poison](keyword-poison.md) | poison | 剧毒：造成伤害后，若目标仍存活则将其消灭 | 9 |
| [keyword-reborn](keyword-reborn.md) | reborn | 复生：以 1 点生命复活一次 | 18 |
| [keyword-sow](keyword-sow.md) | sow | 播种：死亡时召唤一个 1/1 的幼苗 | 17 |
| [keyword-stealth](keyword-stealth.md) | stealth | 潜行：无法被单体攻击与单体效果选中，造成伤害后打破 | 4 |
| [keyword-taunt](keyword-taunt.md) | taunt | 嘲讽 | 23 |
| [keyword-windfury](keyword-windfury.md) | windfury | 连击：每回合可攻击两次 | 13 |
| [kill-spawn-egg](kill-spawn-egg.md) | 无 | 每当本随从击杀随从，召唤一个 2/2 的寄生蜂卵囊 | 1 |
| [koch-pathogen](koch-pathogen.md) | 无 | 战斗开始时使敌方最左侧随从获得 1 层传染 | 0 |
| [koch-postulates](koch-postulates.md) | 无 | 使敌方攻击力最高的随从获得 2 层传染 | 0 |
| [koko-sign](koko-sign.md) | battlecry | 战吼：复制一个友方随从的当前攻击力与生命值直到本回合结束 | 1 |
| [lament](lament.md) | 无 | 对所有敌方随从造成 3 点伤害 | 0 |
| [last-stand](last-stand.md) | 无 | 战斗失败后，获得 10 金 | 1 |
| [last-strike-30](last-strike-30.md) | 无 | 使一个友方随从获得 +30 攻击力直到回合结束 | 1 |
| [latent-3](latent-3.md) | 无 | 潜伏：回合开始时，每有 1 层传染获得 +1 攻击力；达到 3 层时对敌方所有随从造成 3 点伤害 | 1 |
| [leeuwenhoek-animalcules](leeuwenhoek-animalcules.md) | 无 | 你的原生生物界随从获得 +1/+0 | 0 |
| [leeuwenhoek-microscope](leeuwenhoek-microscope.md) | 无 | 使一个友方原生生物界随从获得一次成长 | 0 |
| [lier-dao](lier-dao.md) | battlecry | 战吼：使一个友方随从获得三次成长 | 1 |
| [life-pawn](life-pawn.md) | 无 | 失去 5 点生命，获得 12 金 | 1 |
| [life-trade](life-trade.md) | 无 | 回合开始时，失去 4 点生命并获得 8 金 | 1 |
| [light-speed-strike](light-speed-strike.md) | 无 | 使一个友方随从本回合获得连击 | 1 |
| [limit](limit.md) | 无 | 你的回合金币上限永久 +3 | 1 |
| [linnaeus-taxonomy](linnaeus-taxonomy.md) | battlecry | 战吼：使你的所有动物随从获得两次成长 | 1 |
| [logarithm](logarithm.md) | 无 | 使随机一个敌方随从 −3 攻击力 | 1 |
| [luban-carpentry](luban-carpentry.md) | assemble 1 | 装配 1：进入战场时，使你的其他机械随从各获得 1 次成长 | 1 |
| [luban-mechanism](luban-mechanism.md) | battlecry | 战吼：使一个友方机械随从获得 +1 攻击力 | 1 |
| [machine-copy-chain](machine-copy-chain.md) | deathrattle | 亡语：召唤一个 6/9 的机械复制机 | 1 |
| [machine-finance](machine-finance.md) | 无 | 回合开始时，若你控制至少 3 个机械随从，获得 4 金 | 1 |
| [madmans-diary-frenzy](madmans-diary-frenzy.md) | 无 | 战斗开始时，使敌方攻击力最高的随从本回合无法攻击 | 1 |
| [mammoth-lord](mammoth-lord.md) | battlecry | 战吼：使你的所有随从获得 +0/+2；亡语：对敌方所有随从造成 3 点伤害 | 1 |
| [market-oversight](market-oversight.md) | 无 | 回合开始时，从上一场对手处窃取 2 金 | 1 |
| [mass-conservation](mass-conservation.md) | 无 | 每当你出售随从，获得 4 金 | 0 |
| [mass-energy-equivalence](mass-energy-equivalence.md) | 无 | 使你的所有随从获得一次成长 | 0 |
| [materia-medica](materia-medica.md) | 无 | 使一个友方植物随从获得两次成长 | 0 |
| [mather-camouflage-aura](mather-camouflage-aura.md) | 无 | 你的头足纲随从获得 +0/+1 | 0 |
| [mather-cognition](mather-cognition.md) | 无 | 使一个友方头足纲随从获得 +1/+1；使一个友方头足纲随从本回合获得潜行 | 0 |
| [matrix](matrix.md) | 无 | 复制一个友方随从 | 1 |
| [mayr-isolation-aura](mayr-isolation-aura.md) | 无 | 你的鸟纲随从获得 +0/+1 | 0 |
| [mayr-speciation](mayr-speciation.md) | 无 | 使一个友方鸟纲随从获得 +2/+2 | 0 |
| [mcclintock-genome-aura](mcclintock-genome-aura.md) | 无 | 你的植物随从获得 +1/+0 | 0 |
| [mcclintock-transposon](mcclintock-transposon.md) | 无 | 使一个友方植物随从获得 +2/+2；使一个友方随从获得繁衍 1 | 0 |
| [mechanical-trap](mechanical-trap.md) | 无 | 召唤一个 3/3 的机关陷阱 | 0 |
| [mechanism-art](mechanism-art.md) | 无 | 使一个友方机械随从获得一次成长 | 0 |
| [meganeura-multi](meganeura-multi.md) | battlecry | 战吼：获得 +5 生命值；亡语：对随机一个敌方随从造成 4 点伤害 | 1 |
| [mercantilism-refund](mercantilism-refund.md) | 无 | 每当你购买随从，获得 2 金 | 1 |
| [merian-illustration-aura](merian-illustration-aura.md) | 无 | 你的昆虫纲随从获得 +0/+1 | 0 |
| [merian-metamorphosis](merian-metamorphosis.md) | 无 | 使一个友方昆虫纲随从获得 +1/+1；使一个友方随从获得繁衍 1 | 0 |
| [michelangelo-chisel](michelangelo-chisel.md) | battlecry | 战吼：使一个友方随从获得 +1 攻击力 | 1 |
| [michelangelo-sculpture](michelangelo-sculpture.md) | battlecry | 战吼：使一个友方随从获得两次成长 | 1 |
| [micheli-inoculation](micheli-inoculation.md) | 无 | 使一个友方随从获得复生 | 0 |
| [micheli-mycelium-aura](micheli-mycelium-aura.md) | 无 | 你的真菌界随从获得嘲讽 | 0 |
| [microbiology](microbiology.md) | 无 | 战斗开始时使敌方最左侧随从获得 1 层传染 | 5 |
| [mimic-1](mimic-1.md) | 无 | 战吼：复制一个友方随从的当前攻击力与生命值直到本回合结束 | 5 |
| [mimic-2](mimic-2.md) | 无 | 拟态：战斗开始时，复制一个敌方随从的当前攻击力与生命值直到本回合结束 | 3 |
| [mimic-3](mimic-3.md) | 无 | 拟态：战斗开始时，复制一个敌方随从的当前攻击力、生命值与关键词直到本回合结束 | 2 |
| [mimicry-copy](mimicry-copy.md) | 无 | 复制一个友方随从 | 1 |
| [mitosis-split](mitosis-split.md) | 无 | 使一个友方随从获得复生 | 1 |
| [moses-covenant](moses-covenant.md) | battlecry | 战吼：使你的其他哺乳纲随从获得 +1/+1 | 1 |
| [muhammad-ali-jab](muhammad-ali-jab.md) | battlecry | 战吼：使一个友方随从获得 +2 攻击力 | 1 |
| [mushroom-king](mushroom-king.md) | 无 | 你的其他真菌界随从获得 +1 攻击力；亡语：召唤两个 2/2 的孢子 | 1 |
| [mutation-evolution](mutation-evolution.md) | 无 | 回合开始时，一个随机友方随从获得 两 次成长 | 1 |
| [mutualism](mutualism.md) | 无 | 使一个友方随从获得护盾直到回合结束 | 1 |
| [mycelium-network](mycelium-network.md) | battlecry | 战吼：使你的所有真菌界随从获得一次成长；你的其他真菌界随从获得 +0/+2 | 1 |
| [nanobot-chain](nanobot-chain.md) | deathrattle | 亡语：召唤一个 4/10 的纳米机 | 1 |
| [natural-selection](natural-selection.md) | 无 | 战斗胜利后，你的所有随从获得 +1/+1 | 0 |
| [navigation-master](navigation-master.md) | 无 | 回合开始时，获得 2 金 | 0 |
| [nerve-impulse](nerve-impulse.md) | 无 | 使随机一个敌方随从本回合无法攻击 | 1 |
| [newton-gravity](newton-gravity.md) | 无 | 你的其他哺乳纲随从获得 +1/+1 | 1 |
| [noelle-neumann-pacify](noelle-neumann-pacify.md) | 无 | 战斗开始时，使随机一个敌方随从本场无法攻击 | 0 |
| [noelle-neumann-silence](noelle-neumann-silence.md) | 无 | 战斗开始时，使敌方攻击力最高的随从失去全部技能与关键词，直到战斗结束 | 1 |
| [normal-distribution](normal-distribution.md) | 无 | 回合开始时，获得 2 金 | 0 |
| [nuclear-chain-reaction](nuclear-chain-reaction.md) | 无 | 战斗开始时，使你的所有随从获得等同于其成长层数的成长 | 1 |
| [nuclear-split](nuclear-split.md) | 无 | 对一个随机敌方随从造成 12 点伤害 | 0 |
| [observation](observation.md) | 无 | 每回合首次刷新时额外出现一张当前时代的随机随从 | 0 |
| [octopus-sage](octopus-sage.md) | battlecry | 战吼：使你的所有头足纲随从获得一次成长；你的其他头足纲随从获得 +1 攻击力 | 1 |
| [olympic-festival-boost](olympic-festival-boost.md) | 无 | 使你的所有随从获得 +1/+1 直到回合结束 | 1 |
| [on-death-plague-chain-flat](on-death-plague-chain-flat.md) | deathrattle | 亡语：使右侧友方随从获得 2 点攻击力与 1 层传染；随后向右侧传播，每跳传染层数不变、攻击力随机波动，直到无法感染或层数归零 | 1 |
| [overdraft-future](overdraft-future.md) | 无 | 回合开始时，失去 3 点生命并获得 5 金 | 1 |
| [parasite-breed-chain](parasite-breed-chain.md) | deathrattle | 亡语：召唤一个 4/7 的寄生幼体 | 1 |
| [parasite-emperor](parasite-emperor.md) | 无 | 战斗开始时，复制一个敌方随从的攻击力、生命值与关键词，直到本局结束 | 1 |
| [periodic-table](periodic-table.md) | 无 | 发现一张本局玩法的随从 | 1 |
| [phoenix-revive-self](phoenix-revive-self.md) | deathrattle | 亡语：获得 +5/+5 | 1 |
| [phoenix-triple-trigger](phoenix-triple-trigger.md) | battlecry | 战吼：召唤一个 2/2 的凤凰蛋；你的鸟纲随从获得 +1/+1；复苏：以 +3/+3 复活一次 | 1 |
| [pirate-steal](pirate-steal.md) | 无 | 战斗胜利后，从刚战斗的对手处窃取 5 金 | 1 |
| [plague-bomb-detonate](plague-bomb-detonate.md) | 无 | 对所有敌方随从造成 4 点伤害；使敌方所有随从获得 2 层传染 | 1 |
| [plague-doctor](plague-doctor.md) | 无 | 使敌方所有随从获得 5 层传染；对所有敌方随从造成 2 点伤害 | 1 |
| [plague-eruption](plague-eruption.md) | 无 | 战斗开始时，使一个随机敌方随从获得 2 层传染 | 1 |
| [plague-herald](plague-herald.md) | 无 | 使敌方所有随从获得 4 层传染 | 1 |
| [plague-immunity](plague-immunity.md) | 无 | 使敌方所有随从获得 3 层传染；使你的所有随从获得 +0/+3 | 1 |
| [plague-outbreak](plague-outbreak.md) | 无 | 对敌方所有随从造成 5 点伤害；使敌方所有随从获得 1 层传染 | 1 |
| [plague-source](plague-source.md) | 无 | 使敌方所有随从获得 5 层传染 | 1 |
| [plague-spread](plague-spread.md) | 无 | 使敌方所有随从获得 8 层传染 | 0 |
| [plant-photosynthesis](plant-photosynthesis.md) | 无 | 回合开始时，若你控制至少 3 个植物随从，获得 3 金 | 1 |
| [plato-forms](plato-forms.md) | 无 | 你的其他爬行纲随从获得 +1/+1 | 1 |
| [plunderer-loot](plunderer-loot.md) | 无 | 战斗胜利后，获得 15 金 | 1 |
| [polonium](polonium.md) | 无 | 回合开始时，你的所有随从获得 +0/+1 | 0 |
| [probability-theory](probability-theory.md) | 无 | 使随机一个友方随从获得 +2/+2 直到回合结束 | 1 |
| [prospecting-gold](prospecting-gold.md) | 无 | 下回合开始时额外获得 2 金 | 1 |
| [protozoa-aura-plus-5](protozoa-aura-plus-5.md) | 无 | 你的原生生物界随从获得 +5/+5 | 1 |
| [protozoa-conditional-growth](protozoa-conditional-growth.md) | battlecry | 战吼：使一个友方随从获得一次成长；若其为原生生物界，改为五次 | 1 |
| [provoke-bait](provoke-bait.md) | 无 | 使一个友方随从获得 +1/+1 直到回合结束 | 1 |
| [pythagoras-harmony](pythagoras-harmony.md) | battlecry | 战吼：使一个友方爬行纲随从获得 +2 攻击力 | 1 |
| [quantum-chain-link](quantum-chain-link.md) | 无 | 使两个友方随从建立量子链：攻击力较低的一方共享较高一方的攻击力，生命值较低的一方共享较高一方的生命值上限；关键词、成长与光环不共享 | 1 |
| [quantum-split](quantum-split.md) | 无 | 每当本随从击杀随从，召唤一个 4/7 的分裂副本 | 1 |
| [quantum-superposition](quantum-superposition.md) | 无 | 你的机械随从获得护盾 | 1 |
| [quantum-superposition-chain](quantum-superposition-chain.md) | deathrattle | 亡语：召唤两个 4/12 的量子副本 | 1 |
| [quantum-uncertain-revive](quantum-uncertain-revive.md) | 无 | 复苏：以 +4/+4 复活一次 | 1 |
| [quyuan-lisao](quyuan-lisao.md) | 无 | 使你的所有随从获得一次成长 | 1 |
| [radiation](radiation.md) | 无 | 战斗开始时对随机一个敌方随从造成 2 点伤害 | 1 |
| [radiation-adaptation](radiation-adaptation.md) | 无 | 每当一个友方随从死亡，你的所有随从获得 +2 攻击力 | 1 |
| [radium](radium.md) | 无 | 使一个友方随从获得两次成长 | 0 |
| [random-mutation-both](random-mutation-both.md) | 无 | 使随机一个友方随从获得 +10/+10 直到回合结束 | 1 |
| [rebirth-warrior-death](rebirth-warrior-death.md) | deathrattle | 亡语：召唤两个 3/3 的重生残影 | 1 |
| [recall-1](recall-1.md) | 无 | 回手：死亡时返回手牌并保留成长 | 1 |
| [recursive-deathrattle](recursive-deathrattle.md) | deathrattle | 亡语：召唤一个 9/18 的套娃残片 | 1 |
| [refraction](refraction.md) | 无 | 使一个友方随从获得嘲讽直到回合结束 | 1 |
| [reincarnation-death](reincarnation-death.md) | deathrattle | 亡语：召唤一个 5/5 的转世体 | 1 |
| [reptile-aura-plus-5](reptile-aura-plus-5.md) | 无 | 你的爬行纲随从获得 +5/+5 | 1 |
| [reptile-conditional-growth](reptile-conditional-growth.md) | battlecry | 战吼：使一个友方随从获得一次成长；若其为爬行纲，改为五次 | 1 |
| [resonance](resonance.md) | 无 | 使你的机械随从获得 +1/+1 | 1 |
| [reverse-magic](reverse-magic.md) | 无 | 移除所有敌方随从的全部成长 | 1 |
| [revive-1](revive-1.md) | 无 | 复苏：以 +1/+1 复活一次 | 2 |
| [revive-2](revive-2.md) | 无 | 复苏：以 +2/+2 复活一次 | 1 |
| [revive-3](revive-3.md) | 无 | 复苏：以 +3/+3 复活一次 | 1 |
| [revive-boost-all](revive-boost-all.md) | deathrattle | 亡语：使你的所有随从获得 +2/+2 | 1 |
| [revive-priest-death](revive-priest-death.md) | deathrattle | 亡语：召唤一个 3/3 的祭祀继承者 | 1 |
| [rule-breaker-free-skill](rule-breaker-free-skill.md) | 无 | 回合开始时，获得 5 金 | 1 |
| [rush-attack-windfury](rush-attack-windfury.md) | 无 | 使一个友方随从获得 +8 攻击力直到回合结束；使一个友方随从获得连击直到回合结束 | 1 |
| [sacrifice-ritual](sacrifice-ritual.md) | 无 | 摧毁一个友方随从，获得 15 金 | 1 |
| [salvage-machine](salvage-machine.md) | 无 | 零件回收：死亡时获得一张随机机械随从牌 | 1 |
| [secondhand-market](secondhand-market.md) | 无 | 每当你出售随从，获得 8 金 | 1 |
| [self-replicate](self-replicate.md) | 无 | 每当本随从击杀随从，召唤一个 5/8 的复制子体 | 1 |
| [seven-voyages](seven-voyages.md) | 无 | 随机确定航程 n（1 至 7）。此后每个航行回合结束时按当回合战绩结算：胜利或平局取棋盘占位数与空位数中的较大者，失败取较小者，累计至航程结束；航程结束后的招募阶段开始时，累计金币一次性到账 | 0 |
| [shadow-assassin](shadow-assassin.md) | 无 | 摧毁攻击力最低的敌方随从 | 1 |
| [shakespeare-drama](shakespeare-drama.md) | battlecry | 战吼：使一个友方随从获得嘲讽 | 1 |
| [shakespeare-stage](shakespeare-stage.md) | battlecry | 战吼：使你的所有随从获得一次成长 | 1 |
| [shenkuo-insight](shenkuo-insight.md) | 无 | 战斗开始时，使敌方攻击力最高的随从获得 -0/-2 | 1 |
| [shout](shout.md) | 无 | 使一个友方随从获得一次成长 | 19 |
| [silence-enemy-single](silence-enemy-single.md) | 无 | 战斗开始时，使随机一个敌方随从失去全部技能与关键词，直到战斗结束 | 2 |
| [silence-random-2](silence-random-2.md) | 无 | 使随机两个敌方随从本回合无法攻击 | 1 |
| [simaqian-records](simaqian-records.md) | deathrattle | 亡语：使你的所有随从获得 +1/+1 | 1 |
| [socratic-questioning](socratic-questioning.md) | battlecry | 战吼：使一个友方随从获得嘲讽；战吼：使一个友方哺乳纲随从获得 +0/+2 | 1 |
| [sonnet](sonnet.md) | 无 | 使你的所有随从获得一次成长 | 0 |
| [soul-thief](soul-thief.md) | 无 | 战斗开始时，复制一个敌方随从的攻击力与生命值，直到本局结束 | 1 |
| [stanley-crystallization](stanley-crystallization.md) | 无 | 使一个友方病毒随从获得 +2/+2；使一个友方随从获得传染 1 | 0 |
| [stanley-protein-aura](stanley-protein-aura.md) | 无 | 你的病毒随从获得 +0/+1 | 0 |
| [steam-engine](steam-engine.md) | 无 | 回合开始时，获得 3 金 | 0 |
| [steam-power-boost](steam-power-boost.md) | 无 | 使你的机械随从获得 +1 攻击力 | 1 |
| [steam-revolution-boost](steam-revolution-boost.md) | 无 | 使你的机械随从获得 +1/+1 | 1 |
| [swarm-lord-expand](swarm-lord-expand.md) | 无 | 你的昆虫纲随从获得 +3/+3 | 1 |
| [swarm-mind](swarm-mind.md) | battlecry | 战吼：召唤两个 2/2 的工蜂；你的其他昆虫纲随从获得 +1 攻击力 | 1 |
| [swift-charge](swift-charge.md) | 无 | 使一个友方随从获得 +2 攻击力直到回合结束 | 1 |
| [taxonomy-order](taxonomy-order.md) | 无 | 你的所有随从获得 +0/+1 | 0 |
| [telescope-observation](telescope-observation.md) | 无 | 发现一张本局启用的玩法随从 | 0 |
| [termite-queen-chain](termite-queen-chain.md) | deathrattle | 亡语：召唤一个 4/8 的白蚁工蚁 | 1 |
| [terror-wave](terror-wave.md) | 无 | 使随机三个敌方随从获得 5 层传染 | 1 |
| [tesla-arc](tesla-arc.md) | 无 | 战斗开始时，随机对一个敌方随从造成 3 点伤害 | 1 |
| [thaw-health-15](thaw-health-15.md) | 无 | 使一个友方随从获得 +0/+15 直到回合结束 | 1 |
| [theophrastus-botany](theophrastus-botany.md) | 无 | 使一个友方随从获得播种；使一个友方植物随从获得 +0/+2 | 0 |
| [theophrastus-plant-aura](theophrastus-plant-aura.md) | 无 | 你的植物随从获得 +0/+1 | 0 |
| [time-corridor](time-corridor.md) | 无 | 发现一张本局玩法的随从 | 1 |
| [time-dilation](time-dilation.md) | 无 | 下回合开始时额外获得 10 金 | 0 |
| [time-reversal](time-reversal.md) | 无 | 使敌方所有随从 −5 攻击力 | 1 |
| [time-rewind](time-rewind.md) | 无 | 返还本回合已花费的全部金币 | 1 |
| [time-rewind-revive](time-rewind-revive.md) | 无 | 复苏：以原始身材复活一次 | 1 |
| [tinbergen-behavior-aura](tinbergen-behavior-aura.md) | 无 | 你的鸟纲随从获得 +1/+0 | 0 |
| [tinbergen-instinct](tinbergen-instinct.md) | 无 | 使一个友方鸟纲随从本回合获得连击 | 0 |
| [trade-prosperity-refund](trade-prosperity-refund.md) | 无 | 每当你购买随从，获得 1 金 | 1 |
| [treatise-fever](treatise-fever.md) | 无 | 使一个友方随从获得 +0/+5 | 0 |
| [trembley-hydra-aura](trembley-hydra-aura.md) | 无 | 你的水螅纲随从获得 +0/+1 | 0 |
| [trembley-regeneration](trembley-regeneration.md) | 无 | 使一个友方随从获得复生；使一个友方水螅纲随从获得 +0/+1 | 0 |
| [trigger-2-humans-self-plus-1-attack](trigger-2-humans-self-plus-1-attack.md) | 无 | 若你控制至少 2 个人科随从，获得 +1 攻击力 | 1 |
| [trigger-2-humans-self-plus-1-plus-1](trigger-2-humans-self-plus-1-plus-1.md) | 无 | 若你控制至少 2 个人科随从，获得 +1/+1 | 1 |
| [trigger-3-humans-self-plus-1-plus-1](trigger-3-humans-self-plus-1-plus-1.md) | 无 | 若你控制至少 3 个人科随从，获得 +1/+1 | 0 |
| [trigger-3-humans-self-plus-2-attack](trigger-3-humans-self-plus-2-attack.md) | 无 | 若你控制至少 3 个人科随从，获得 +2 攻击力 | 1 |
| [trigger-all-friendly-armor-10-this-turn](trigger-all-friendly-armor-10-this-turn.md) | 无 | 使你的所有随从获得减伤 10 直到回合结束 | 1 |
| [trigger-all-friendly-growth-once](trigger-all-friendly-growth-once.md) | 无 | 使你的随从各获得一次成长 | 1 |
| [trigger-all-friendly-growth-twice](trigger-all-friendly-growth-twice.md) | 无 | 使你的随从获得两次成长 | 1 |
| [trigger-all-friendly-plus-0-plus-1](trigger-all-friendly-plus-0-plus-1.md) | 无 | 使你的随从获得 +0/+1 | 1 |
| [trigger-all-friendly-plus-1-plus-1](trigger-all-friendly-plus-1-plus-1.md) | 无 | 使你的所有随从获得 +1/+1 | 1 |
| [trigger-all-mech-growth-once](trigger-all-mech-growth-once.md) | 无 | 使你的机械随从各获得一次成长 | 1 |
| [trigger-bacteria-single-armor-2-this-turn](trigger-bacteria-single-armor-2-this-turn.md) | 无 | 使一个友方随从获得减伤 2 直到回合结束 | 1 |
| [trigger-bird-single-windfury-this-turn](trigger-bird-single-windfury-this-turn.md) | 无 | 使一个友方鸟纲随从获得连击直到回合结束 | 1 |
| [trigger-cephalopod-single-poison](trigger-cephalopod-single-poison.md) | 无 | 使一个友方头足纲随从获得剧毒 | 1 |
| [trigger-cnidarian-all-plus-0-plus-4](trigger-cnidarian-all-plus-0-plus-4.md) | 无 | 使你的水螅纲随从获得 +0/+4 | 1 |
| [trigger-cnidarian-permanent-taunt](trigger-cnidarian-permanent-taunt.md) | battlecry | 战吼：使一个友方水螅纲随从获得嘲讽 | 1 |
| [trigger-cnidarian-single-poison-this-turn](trigger-cnidarian-single-poison-this-turn.md) | 无 | 使一个友方水螅纲随从获得剧毒直到回合结束 | 1 |
| [trigger-cnidarian-single-reborn](trigger-cnidarian-single-reborn.md) | 无 | 使一个友方水螅纲随从获得复生 | 1 |
| [trigger-copy-friendly-minion](trigger-copy-friendly-minion.md) | 无 | 复制一个友方随从 | 1 |
| [trigger-copy-hand-minion](trigger-copy-hand-minion.md) | 无 | 复制你手牌中的一张随从牌 | 1 |
| [trigger-discover-tribe-minion](trigger-discover-tribe-minion.md) | 无 | 发现一张本局玩法的随从 | 1 |
| [trigger-enemy-death-self-plus-1-plus-1](trigger-enemy-death-self-plus-1-plus-1.md) | 无 | 每当一个敌方随从死亡，获得 +1/+1 | 1 |
| [trigger-fish-all-growth-once](trigger-fish-all-growth-once.md) | 无 | 使你的鱼纲随从获得一次成长 | 1 |
| [trigger-fish-all-reborn](trigger-fish-all-reborn.md) | 无 | 使你的鱼纲随从获得复生 | 1 |
| [trigger-fish-single-plus-0-plus-2](trigger-fish-single-plus-0-plus-2.md) | 无 | 使一个友方鱼纲随从获得 +0/+2 | 1 |
| [trigger-friendly-biology-play-plus-1-attack](trigger-friendly-biology-play-plus-1-attack.md) | 无 | 每当一个友方动物随从进入战场，获得 +1 攻击力 | 1 |
| [trigger-friendly-death-self-plus-1-attack](trigger-friendly-death-self-plus-1-attack.md) | 无 | 每当一个友方随从死亡，获得 +1 攻击力 | 1 |
| [trigger-friendly-evolve-self-plus-1-plus-1](trigger-friendly-evolve-self-plus-1-plus-1.md) | 无 | 每当一个友方随从进化，获得 +1/+1 | 1 |
| [trigger-friendly-growth-extra-plus-0-plus-1](trigger-friendly-growth-extra-plus-0-plus-1.md) | 无 | 每当一个友方随从获得成长，它额外获得 +0/+1 | 1 |
| [trigger-friendly-growth-self-plus-1-attack](trigger-friendly-growth-self-plus-1-attack.md) | 无 | 每当一个友方随从获得成长，获得 +1 攻击力 | 1 |
| [trigger-friendly-growth-thrice](trigger-friendly-growth-thrice.md) | 无 | 使一个友方随从获得三次成长 | 1 |
| [trigger-friendly-growth-twice](trigger-friendly-growth-twice.md) | 无 | 使一个友方随从获得两次成长 | 1 |
| [trigger-friendly-human-death-plus-1-plus-1](trigger-friendly-human-death-plus-1-plus-1.md) | 无 | 每当一个友方人科随从死亡，获得 +1/+1 | 1 |
| [trigger-friendly-human-play-plus-1-attack](trigger-friendly-human-play-plus-1-attack.md) | 无 | 每当一个友方人科随从进入战场，获得 +1 攻击力 | 1 |
| [trigger-friendly-human-taunt-until-turn-end](trigger-friendly-human-taunt-until-turn-end.md) | 无 | 使一个友方人科随从获得嘲讽直到回合结束 | 1 |
| [trigger-friendly-permanent-armor-5](trigger-friendly-permanent-armor-5.md) | 无 | 使一个友方随从获得减伤 5 | 1 |
| [trigger-friendly-permanent-armor-8](trigger-friendly-permanent-armor-8.md) | 无 | 使一个友方随从获得减伤 8 | 1 |
| [trigger-friendly-permanent-taunt](trigger-friendly-permanent-taunt.md) | battlecry | 战吼：使一个友方随从获得嘲讽 | 1 |
| [trigger-friendly-permanent-taunt-effect](trigger-friendly-permanent-taunt-effect.md) | 无 | 使一个友方随从获得嘲讽 | 1 |
| [trigger-friendly-plant-breed-2](trigger-friendly-plant-breed-2.md) | 无 | 使一个友方植物随从获得繁衍 2 | 1 |
| [trigger-friendly-plant-sow](trigger-friendly-plant-sow.md) | 无 | 使一个友方植物随从获得播种 | 1 |
| [trigger-friendly-plus-0-plus-4-this-turn](trigger-friendly-plus-0-plus-4-this-turn.md) | 无 | 使一个友方随从获得 +0/+4 直到回合结束 | 1 |
| [trigger-friendly-plus-1-plus-1](trigger-friendly-plus-1-plus-1.md) | 无 | 使一个友方随从获得 +1/+1 | 1 |
| [trigger-friendly-plus-2-attack](trigger-friendly-plus-2-attack.md) | 无 | 使一个友方随从获得 +2 攻击力 | 1 |
| [trigger-friendly-plus-2-attack-this-turn](trigger-friendly-plus-2-attack-this-turn.md) | 无 | 使一个友方随从获得 +2 攻击力直到回合结束 | 1 |
| [trigger-friendly-single-armor-2-this-turn](trigger-friendly-single-armor-2-this-turn.md) | 无 | 使一个友方随从获得减伤 2 直到回合结束 | 1 |
| [trigger-friendly-single-divine-shield](trigger-friendly-single-divine-shield.md) | 无 | 使一个友方随从获得护盾 | 1 |
| [trigger-friendly-single-growth-once](trigger-friendly-single-growth-once.md) | 无 | 使一个友方随从获得一次成长 | 1 |
| [trigger-friendly-single-plus-0-plus-1-this-turn](trigger-friendly-single-plus-0-plus-1-this-turn.md) | 无 | 使一个友方随从获得 +0/+1 直到回合结束 | 1 |
| [trigger-friendly-single-plus-0-plus-2](trigger-friendly-single-plus-0-plus-2.md) | 无 | 使一个友方随从获得 +0/+2 | 1 |
| [trigger-friendly-single-plus-1-plus-1-this-turn](trigger-friendly-single-plus-1-plus-1-this-turn.md) | 无 | 使一个友方随从获得 +1/+1 直到回合结束 | 1 |
| [trigger-friendly-single-plus-2-plus-2](trigger-friendly-single-plus-2-plus-2.md) | 无 | 使一个友方随从获得 +2/+2 | 1 |
| [trigger-friendly-single-poison-this-turn](trigger-friendly-single-poison-this-turn.md) | 无 | 使一个友方随从获得剧毒直到回合结束 | 1 |
| [trigger-friendly-single-reborn](trigger-friendly-single-reborn.md) | 无 | 使一个友方随从获得复生 | 1 |
| [trigger-friendly-single-stealth-this-turn](trigger-friendly-single-stealth-this-turn.md) | 无 | 使一个友方随从获得潜行直到回合结束 | 1 |
| [trigger-friendly-taunt-removal](trigger-friendly-taunt-removal.md) | 无 | 使一个友方随从失去嘲讽 | 1 |
| [trigger-friendly-taunt-until-turn-end](trigger-friendly-taunt-until-turn-end.md) | 无 | 使一个友方随从获得嘲讽直到回合结束 | 1 |
| [trigger-fungus-single-plus-0-plus-3](trigger-fungus-single-plus-0-plus-3.md) | 无 | 使一个友方真菌随从获得 +0/+3 | 1 |
| [trigger-insect-all-plus-1-plus-1](trigger-insect-all-plus-1-plus-1.md) | 无 | 使你的昆虫纲随从获得 +1/+1 | 1 |
| [trigger-insect-single-reborn](trigger-insect-single-reborn.md) | 无 | 使一个友方昆虫纲随从获得复生 | 1 |
| [trigger-machine-all-growth-once](trigger-machine-all-growth-once.md) | 无 | 使你的机械随从获得一次成长 | 1 |
| [trigger-machine-all-plus-1-plus-1](trigger-machine-all-plus-1-plus-1.md) | 无 | 使你的机械随从获得 +1/+1 | 1 |
| [trigger-machine-single-reborn](trigger-machine-single-reborn.md) | 无 | 使一个友方机械随从获得复生 | 1 |
| [trigger-mammal-all-growth-once](trigger-mammal-all-growth-once.md) | 无 | 使你的哺乳纲随从获得一次成长 | 1 |
| [trigger-mammal-all-plus-1-plus-1](trigger-mammal-all-plus-1-plus-1.md) | 无 | 使你的哺乳纲随从获得 +1/+1 | 1 |
| [trigger-mammal-all-plus-2-attack](trigger-mammal-all-plus-2-attack.md) | 无 | 使你的哺乳纲随从获得 +2 攻击力 | 1 |
| [trigger-mech-optimal-attack-this-turn](trigger-mech-optimal-attack-this-turn.md) | 无 | 你的机械随从获得无视嘲讽直到回合结束 | 1 |
| [trigger-minion-windfury-this-turn](trigger-minion-windfury-this-turn.md) | 无 | 使一个随从本回合获得连击 | 1 |
| [trigger-other-friendly-humans-plus-1-attack](trigger-other-friendly-humans-plus-1-attack.md) | 无 | 使你的其他人科随从各获得 +1 攻击力 | 1 |
| [trigger-plant-all-breed-2](trigger-plant-all-breed-2.md) | 无 | 使你的植物随从获得繁衍 2 | 1 |
| [trigger-plant-all-growth-twice](trigger-plant-all-growth-twice.md) | 无 | 使你的植物随从获得两次成长 | 1 |
| [trigger-play-effect-friendly-plus-0-plus-1](trigger-play-effect-friendly-plus-0-plus-1.md) | 无 | 每当你使用一张效果牌，随机使一个友方随从获得 +0/+1 | 1 |
| [trigger-protozoa-single-growth-twice](trigger-protozoa-single-growth-twice.md) | 无 | 使一个友方原生生物界随从获得两次成长 | 1 |
| [trigger-protozoa-single-taunt-this-turn](trigger-protozoa-single-taunt-this-turn.md) | 无 | 使一个友方原生生物界随从获得嘲讽直到回合结束 | 1 |
| [trigger-refresh-shop-free](trigger-refresh-shop-free.md) | 无 | 刷新商店 | 1 |
| [trigger-reptile-all-plus-0-plus-3](trigger-reptile-all-plus-0-plus-3.md) | 无 | 使你的爬行纲随从获得 +0/+3 | 1 |
| [trigger-reptile-permanent-taunt](trigger-reptile-permanent-taunt.md) | battlecry | 战吼：使一个友方爬行纲随从获得嘲讽 | 1 |
| [trigger-reptile-single-armor-2-this-turn](trigger-reptile-single-armor-2-this-turn.md) | 无 | 使一个友方爬行纲随从获得减伤 2 直到回合结束 | 1 |
| [trigger-reptile-single-poison-this-turn](trigger-reptile-single-poison-this-turn.md) | 无 | 使一个友方爬行纲随从获得剧毒直到回合结束 | 1 |
| [trigger-summon-1-neutral-token-2-2](trigger-summon-1-neutral-token-2-2.md) | 无 | 召唤一个 2/2 的随从 | 1 |
| [trigger-summon-2-amoeba-larva-3-3](trigger-summon-2-amoeba-larva-3-3.md) | 无 | 召唤两个 3/3 的变形虫幼体 | 1 |
| [trigger-summon-2-neutral-token-2-2](trigger-summon-2-neutral-token-2-2.md) | 无 | 召唤两个 2/2 的随从 | 1 |
| [trigger-summon-2-spores-2-2](trigger-summon-2-spores-2-2.md) | 无 | 召唤两个 2/2 的孢子 | 1 |
| [trigger-summon-2-worker-bees](trigger-summon-2-worker-bees.md) | 无 | 召唤两个 2/2 的工蜂 | 1 |
| [trigger-tentacle-growth](trigger-tentacle-growth.md) | 无 | 每当一个友方头足纲随从进入战场，获得 +1 攻击力 | 1 |
| [trigger-turn-start-self-plus-0-plus-1](trigger-turn-start-self-plus-0-plus-1.md) | 无 | 回合开始时获得 +0/+1 | 1 |
| [trigger-virus-single-plus-1-plus-2](trigger-virus-single-plus-1-plus-2.md) | 无 | 使一个友方病毒随从获得 +1/+2 | 1 |
| [undying-fungus-death](undying-fungus-death.md) | deathrattle | 亡语：使你的所有随从获得 +1/+1 | 1 |
| [universal-genius](universal-genius.md) | 无 | 发现一张本局启用的玩法随从 | 0 |
| [universal-love](universal-love.md) | 无 | 战斗开始时，你的所有随从获得 +0/+2（本场） | 0 |
| [universal-manuscript](universal-manuscript.md) | 无 | 复制一张你手牌中的随从牌 | 1 |
| [unstoppable](unstoppable.md) | 无 | 战斗胜利后，获得 15 金 | 1 |
| [use-and-disuse](use-and-disuse.md) | 无 | 回合开始时，你的爬行纲随从获得 +1 攻击力 | 0 |
| [usury](usury.md) | 无 | 获得 20 金，分 五 回合偿还 25 金 | 1 |
| [vaccine-immunity](vaccine-immunity.md) | 无 | 你的细菌域随从获得 +2/+2 | 1 |
| [virus-aura-plus-5](virus-aura-plus-5.md) | 无 | 你的病毒随从获得 +5/+5 | 1 |
| [virus-bomb](virus-bomb.md) | 无 | 你的其他病毒随从获得 +1 攻击力；亡语：使敌方所有随从获得 5 层传染 | 1 |
| [virus-conditional-growth](virus-conditional-growth.md) | battlecry | 战吼：使一个友方随从获得一次成长；若其为病毒，改为五次 | 1 |
| [virus-copy-chain](virus-copy-chain.md) | deathrattle | 亡语：召唤一个 5/9 的病毒复制体 | 1 |
| [virus-economy](virus-economy.md) | 无 | 回合开始时，若你控制至少 3 个病毒随从，获得 2 金 | 1 |
| [virus-growth-once](virus-growth-once.md) | 无 | 使一个友方病毒随从获得一次成长 | 1 |
| [virus-matriarch](virus-matriarch.md) | 无 | 战斗开始时，使一个随机敌方随从获得 3 层传染；你的其他病毒随从获得 +1 攻击力 | 1 |
| [virus-replicator](virus-replicator.md) | 无 | 每当本随从击杀随从，召唤一个 2/2 的病毒副本 | 1 |
| [virus-spread](virus-spread.md) | 无 | 使敌方所有随从获得 5 层传染 | 1 |
| [von-neumann-architecture](von-neumann-architecture.md) | battlecry | 战吼：使一个友方机械随从获得等同于其成长层数的成长 | 1 |
| [war-horn-all-attack](war-horn-all-attack.md) | 无 | 使你的所有随从获得 +5 攻击力直到回合结束 | 1 |
| [war-wealth](war-wealth.md) | 无 | 战斗胜利后，获得 20 金 | 1 |
| [wardenclyffe](wardenclyffe.md) | 无 | 使你的所有随从获得连击直到回合结束 | 0 |
| [watt-steam](watt-steam.md) | 无 | 你的其他机械随从获得 +1/+2 | 1 |
| [wave-particle-duality](wave-particle-duality.md) | 无 | 波粒二象性：置入手牌后，回合开始时随机选择一个被持有技能；置入战场时只保留当回合选中的技能 | 1 |
| [wealth-accumulation-cap](wealth-accumulation-cap.md) | 无 | 回合开始时，你的回合金币上限永久 +1 | 1 |
| [wealth-of-nations](wealth-of-nations.md) | 无 | 回合开始时，获得 5 金 | 0 |
| [whale-fall](whale-fall.md) | 无 | 你的其他哺乳纲随从获得 +0/+3；亡语：使你的所有随从获得 +0/+4 | 1 |
| [wilson-pheromone-aura](wilson-pheromone-aura.md) | 无 | 你的昆虫纲随从获得 +1/+0 | 0 |
| [wilson-superorganism](wilson-superorganism.md) | 无 | 使你的昆虫纲随从获得 +1/+1 | 0 |
| [young-ganglion-aura](young-ganglion-aura.md) | 无 | 你的头足纲随从获得 +1/+0 | 0 |
| [young-neuroanatomy](young-neuroanatomy.md) | 无 | 使一个友方头足纲随从本回合获得潜行；使一个友方头足纲随从本回合获得 +1/+0 | 0 |
| [zhangheng-seismograph](zhangheng-seismograph.md) | battlecry | 战吼：使一个友方机械随从获得 +0/+2 | 1 |
| [zombie-king-death](zombie-king-death.md) | deathrattle | 亡语：使你的所有随从获得 +3 攻击力 | 1 |
