class_name ShopCard
extends MinionSlotCard
## 商店卡：拖到手牌区购买，点击不产生任何意图。
##
## 拖拽起手、预览与鼠标过滤由 `MinionSlotCard` 提供；本类只声明商店场景的
## 引导流光。`payload` 由商店视图写入 {epoch, shopSlot, cardId, buyable}，
## 手牌落点回传后按 `epoch` 判断这次拖拽是否已过期。

func _init() -> void:
	guide = true
