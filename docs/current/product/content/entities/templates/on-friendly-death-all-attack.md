---
id: on-friendly-death-all-attack
kind: effect
trigger: OnFriendlyDeath
op: ModifyStats
selector: friendly:all
params: attack={attack},duration=permanent
text: 每当一个友方随从死亡，你的所有随从获得 +{attack} 攻击力
arg.attack: int 1..10
---

# on-friendly-death-all-attack
