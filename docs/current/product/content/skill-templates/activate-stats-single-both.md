---
id: activate-stats-single-both
kind: effect
trigger: OnActivate
op: ModifyStats
selector: friendly:single
params: attack={attack},health={health},duration=permanent
text: 使一个友方随从获得 +{attack}/+{health}
arg.attack: int 0..10
arg.health: int 0..10
---

# activate-stats-single-both
