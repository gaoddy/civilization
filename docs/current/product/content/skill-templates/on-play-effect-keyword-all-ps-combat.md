---
id: on-play-effect-keyword-all-ps-combat
kind: effect
trigger: OnPlayEffect
op: GrantKeyword
selector: friendly:all:playstyle={playstyle}
params: keyword={keyword.name},value={keyword.level},duration=combat
text: 使你的{playstyle}随从获得{keyword}直到回合结束
arg.playstyle: playstyle
arg.keyword: keyword
---

# on-play-effect-keyword-all-ps-combat
