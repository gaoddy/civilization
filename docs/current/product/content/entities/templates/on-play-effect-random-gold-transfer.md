---
id: on-play-effect-random-gold-transfer
kind: effect
trigger: OnPlayEffect
op: RandomGoldTransfer
selector: self
params: min={min},max={max}
text: 对每个其他座位掷 {min}..{max} 金：正数窃取，负数支付
arg.min: int -20..20
arg.max: int -20..20
---

# on-play-effect-random-gold-transfer
