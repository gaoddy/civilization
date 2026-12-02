---
id: activate-stats-all-both
kind: effect
trigger: OnActivate
op: ModifyStats
selector: friendly:all
params: attack={attack},health={health},duration=permanent
text: 使你的所有随从获得 +{attack}/+{health}
arg.attack: int 0..10
arg.health: int 0..10
---

# activate-stats-all-both
