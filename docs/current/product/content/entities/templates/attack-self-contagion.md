---
id: attack-self-contagion
kind: effect
trigger: OnAttack
op: GrantKeyword
selector: self
arg.level: int
params: keyword=contagion,value={level},duration=combat
text: 进击：获得 {level} 层传染直到本回合结束
---

# attack-self-contagion
