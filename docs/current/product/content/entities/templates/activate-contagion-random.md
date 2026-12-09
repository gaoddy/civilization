---
id: activate-contagion-random
kind: effect
trigger: OnActivate
op: GrantKeyword
selector: enemy:random
arg.level: int
params: keyword=contagion,value={level},duration=permanent
text: 使一个随机敌方随从获得 {level} 层传染
---
