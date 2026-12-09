---
id: combatstart-remove-top-attack-keyword
kind: effect
trigger: OnCombatStart
op: RemoveKeyword
selector: enemy:topAttack
arg.keyword: keyword
arg.duration: duration
params: keyword={keyword.name},duration={duration}
text: 战斗开始时，移除敌方攻击力最高随从的{keyword.name}{duration.suffix}
---
