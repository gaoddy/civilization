---
id: activate-stats-single-playstyle-this-turn
kind: effect
trigger: OnActivate
op: ModifyStats
selector: friendly:single:playstyle={playstyle}
arg.playstyle: playstyle
arg.attack: int 0..10
arg.health: int 0..10
params: attack={attack},health={health},duration=combat
text: 使一个友方{playstyle}随从本回合获得 +{attack}/+{health}
---
