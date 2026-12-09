class_name BoardCard
extends MinionSlotCard
## 棋盘随从卡：拖拽是换位与出售的唯一入口，卡片本身不放操作按钮。
##
## 拖拽起手、预览与鼠标过滤由 `MinionSlotCard` 提供；`payload` 由招募视图写入
## {epoch, minionId, fromIndex, sellable, golden}，落点方按 `epoch` 判断是否已过期。
