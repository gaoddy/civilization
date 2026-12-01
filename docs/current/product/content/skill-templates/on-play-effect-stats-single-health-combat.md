---
id: on-play-effect-stats-single-health-combat
kind: effect
trigger: OnPlayEffect
op: ModifyStats
selector: friendly:single
params: health={health},duration=combat
text: 使一个友方随从获得 +0/+{health} 直到回合结束
arg.health: int
---

# on-play-effect-stats-single-health-combat
