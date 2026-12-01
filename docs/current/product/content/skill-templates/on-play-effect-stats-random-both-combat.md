---
id: on-play-effect-stats-random-both-combat
kind: effect
trigger: OnPlayEffect
op: ModifyStats
selector: friendly:random
params: attack={attack},health={health},duration=combat
text: 使随机一个友方随从获得 +{attack}/+{health} 直到回合结束
arg.attack: int
arg.health: int
---

# on-play-effect-stats-random-both-combat
