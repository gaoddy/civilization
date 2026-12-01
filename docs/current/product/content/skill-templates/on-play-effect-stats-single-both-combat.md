---
id: on-play-effect-stats-single-both-combat
kind: effect
trigger: OnPlayEffect
op: ModifyStats
selector: friendly:single
params: attack={attack},health={health},duration=combat
text: 使一个友方随从获得 +{attack}/+{health} 直到回合结束
arg.attack: int
arg.health: int
---

# on-play-effect-stats-single-both-combat
