---
id: on-play-effect-take-loan
kind: effect
trigger: OnPlayEffect
op: TakeLoan
selector: self
params: amount={amount},repay={repay},turns={turns}
text: 获得 {amount} 金，分 {turns.cn} 回合偿还 {repay} 金
arg.amount: int 1..60
arg.repay: int 1..120
arg.turns: int 1..10
---

# on-play-effect-take-loan
