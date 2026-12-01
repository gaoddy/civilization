---
id: on-turn-start-hp-for-gold
kind: effect
trigger: OnTurnStart
op: HpForGold
selector: self
params: hp={hp},amount={amount}
text: 回合开始时，失去 {hp} 点生命并获得 {amount} 金
arg.hp: int 1..10
arg.amount: int 1..20
---

# on-turn-start-hp-for-gold
