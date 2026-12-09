---
id: activate-contagion-top-attack
kind: effect
trigger: OnActivate
op: GrantKeyword
selector: enemy:topAttack
arg.level: int
params: keyword=contagion,value={level},duration=permanent
text: 使敌方攻击力最高的随从获得 {level} 层传染
---
