---
id: trigger-tentacle-growth
template: ally-summon-taxon-self-attack(taxon=cephalopoda,attack=1)
---

# trigger-tentacle-growth

## 属性

| 属性 | 值 |
| --- | --- |
| id | trigger-tentacle-growth |
| 关键词 | 无 |
| 模板 | ally-summon-taxon-self-attack |

## 效果

每当一个友方头足纲随从进入战场，获得 +1 攻击力

## 实现说明

- 简化版本：仅自身获得+1攻击，不选择目标
- 触发条件：章鱼科随从(包括触手token)召唤时
- 后续可扩展为选择目标的完整版本
