---
id: activate-stats-all-playstyle-both
kind: effect
trigger: OnActivate
op: ModifyStats
selector: friendly:all:playstyle={playstyle}
arg.playstyle: playstyle
arg.attack: int 0..10
arg.health: int 0..10
params: attack={attack},health={health},duration=permanent
text: 使你的{playstyle}随从获得 +{attack}/+{health}
---
