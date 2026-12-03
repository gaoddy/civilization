---
id: attack-self-armor
kind: effect
trigger: OnAttack
op: GrantKeyword
selector: self
arg.amount: int
params: keyword=armor,value={amount},duration=combat
text: 进击：获得减伤 {amount} 直到本回合结束
---

# attack-self-armor
