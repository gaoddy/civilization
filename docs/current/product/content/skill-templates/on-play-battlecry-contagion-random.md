---
id: on-play-battlecry-contagion-random
kind: effect
trigger: OnPlay
op: GrantKeyword
selector: enemy:random
params: keyword=contagion,value={level},duration=permanent
text: 战吼：使随机一个敌方随从获得 {level} 层传染
arg.level: int
---

# on-play-battlecry-contagion-random
