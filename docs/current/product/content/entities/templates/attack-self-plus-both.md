---
id: attack-self-plus-both
kind: effect
trigger: OnAttack
op: ModifyStats
selector: self
arg.attack: int
arg.health: int
params: attack={attack},health={health},duration=combat
text: 进击：获得 +{attack}/+{health} 直到本回合结束
---

# attack-self-plus-both
