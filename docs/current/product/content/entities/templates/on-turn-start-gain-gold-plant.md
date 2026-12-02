---
id: on-turn-start-gain-gold-plant
kind: effect
trigger: OnTurnStart
op: GainGold
selector: self
params: amount={amount},condition=count:friendly:play=plant:>=3
text: 回合开始时，若你控制至少 3 个植物随从，获得 {amount} 金
arg.amount: int 1..20
---

# on-turn-start-gain-gold-plant
