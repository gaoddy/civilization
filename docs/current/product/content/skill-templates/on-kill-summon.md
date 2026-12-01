---
id: on-kill-summon
kind: effect
trigger: OnKill
op: Summon
selector: self
params: token={token},count={count}
text: 每当本随从击杀随从，召唤{count.cn}个 {token.stats} 的{token.name}
arg.token: token
arg.count: count 1..4 default=1
---

# on-kill-summon
