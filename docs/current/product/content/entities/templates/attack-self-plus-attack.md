---
id: attack-self-plus-attack
kind: effect
trigger: OnAttack
op: ModifyStats
selector: self
arg.attack: int
params: attack={attack},duration=combat
text: 进击：获得 +{attack} 攻击力直到本回合结束
---

# attack-self-plus-attack
