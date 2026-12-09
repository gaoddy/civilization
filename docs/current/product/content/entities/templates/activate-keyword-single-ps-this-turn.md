---
id: activate-keyword-single-ps-this-turn
kind: effect
trigger: OnActivate
op: GrantKeyword
selector: friendly:single:playstyle={playstyle}
arg.playstyle: playstyle
arg.keyword: keyword
params: keyword={keyword.name},value={keyword.level},duration=combat
text: 使一个友方{playstyle}随从本回合获得{keyword}
---
