---
id: attack-plague-chain
kind: effect
trigger: OnAttack
op: ChainSpread
selector: enemy:chain:!playstyle=machine
params: layers={layers},layerDelta={layerDelta},damage={damage}
arg.layers: int 1..4
arg.layerDelta: delta -2..2
arg.damage: int 1..6
text: 进击：对目标造成 {damage} 点伤害并使其获得 {layers} 层传染；随后向右侧传播，每跳传染层数{layerDelta}、伤害随机波动，直到无法感染或层数归零
---

# attack-plague-chain
