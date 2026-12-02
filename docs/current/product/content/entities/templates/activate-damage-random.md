---
id: activate-damage-random
kind: effect
trigger: OnActivate
op: DealDamage
selector: enemy:random
params: amount={amount}
text: 对一个随机敌方随从造成 {amount} 点伤害
arg.amount: int 1..20
---

# activate-damage-random
