---
id: on-play-effect-stats-all-both-combat
kind: effect
trigger: OnPlayEffect
op: ModifyStats
selector: friendly:all
params: attack={attack},health={health},duration=combat
text: 使你的所有随从获得 +{attack}/+{health} 直到回合结束
arg.attack: int
arg.health: int
---

# on-play-effect-stats-all-both-combat
