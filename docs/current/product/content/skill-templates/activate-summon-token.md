---
id: activate-summon-token
kind: effect
trigger: OnActivate
op: Summon
selector: self
params: token={token},count={count}
text: 召唤{count.cn}个 {token.stats} 的{token.name}
arg.token: token
arg.count: count 1..4
---

# activate-summon-token
