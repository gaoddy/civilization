---
id: attack-self-plus-health
kind: effect
trigger: OnAttack
op: ModifyStats
selector: self
arg.health: int
params: health={health},duration=combat
text: 进击：获得 +0/+{health} 直到本回合结束
---

# attack-self-plus-health
