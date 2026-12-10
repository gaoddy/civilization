---
id: on-death-plague-chain
kind: effect
trigger: OnDeath
op: ChainSpread
selector: friendly:chain:!playstyle=machine
params: layers={layers},layerDelta={layerDelta},attack={attack}
arg.layers: int 1..4
arg.layerDelta: delta -2..2
arg.attack: int 1..4
text: 亡语：使右侧友方随从获得 {attack} 点攻击力与 {layers} 层传染；随后向右侧传播，每跳传染层数{layerDelta}、攻击力随机波动，直到无法感染或层数归零
---

# on-death-plague-chain
