class_name MinionSlotCard
extends PanelContainer
## 随从卡行中的可拖拽卡容器：商店卡与棋盘卡共用的起手、预览与鼠标过滤。
##
## 页面把「现在能不能拖」汇总成 [`MinionSlotCard.drag_allowed`]；本控件只负责
## 在被允许时交出拖拽数据。拖拽数据由调用方写入 `payload`，落点按其中的视图
## 版本 `epoch` 判断是否已过期。
##
## `guide` 打开时，可拖拽状态同步切换卡面引导流光；商店卡使用，棋盘卡保持关闭。

## 拖拽数据由调用方按场景写入：商店 {epoch, shopSlot, ...}，棋盘 {epoch, minionId, ...}。
var payload: Dictionary = {}

var drag_allowed := false:
	set(value):
		drag_allowed = value
		_sync_guide()

## 是否启用引导流光；商店卡开启，棋盘卡保持关闭。
var guide := false:
	set(value):
		guide = value
		_sync_guide()


func _ready() -> void:
	# PASS：保留本卡的拖拽起手与悬停详情，同时让落点继续冒泡到父级判定。
	mouse_filter = Control.MOUSE_FILTER_PASS
	_sync_guide()


func _get_drag_data(at_position: Vector2) -> Variant:
	if not drag_allowed or payload.is_empty():
		return null
	var preview := duplicate() as Control
	preview.modulate = UITheme.alpha("color-white", UITheme.opacity("preview-dim"))
	preview.custom_minimum_size = custom_minimum_size
	set_drag_preview(UIDrag.preview(preview, at_position, self))
	return payload.duplicate()


func _sync_guide() -> void:
	if guide:
		FrameMaterial.set_guide(self, drag_allowed)
