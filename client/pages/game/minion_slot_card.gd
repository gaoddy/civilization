class_name MinionSlotCard
extends PanelContainer
## 随从卡行中的可拖拽卡容器：商店卡与棋盘卡共用的起手、预览与鼠标过滤。
##
## 页面把「现在能不能拖」汇总成 [`MinionSlotCard.drag_allowed`]；本控件只负责
## 在被允许时交出拖拽数据。拖拽数据由调用方写入 `payload`，落点按其中的视图
## 版本 `epoch` 判断是否已过期。
##
## `guide` 打开时，可拖拽状态同步切换卡面引导流光；商店卡使用，棋盘卡保持关闭。

## 已带拖拽数据但当前不可拖拽时发出：调用方据此给出拒绝反馈（提示文案、音效）。
signal drag_denied

## 拖拽数据由调用方按场景写入：商店 {epoch, shopSlot, ...}，棋盘 {epoch, minionId, ...}。
var payload: Dictionary = {}

var drag_allowed := false:
	set(value):
		drag_allowed = value
		_sync_guide()
		_sync_rim()

## 是否启用引导流光；商店卡开启，棋盘卡保持关闭。
var guide := false:
	set(value):
		guide = value
		_sync_guide()

## 可选外圈；挂载时把面板内容向内收出空隙，外圈层铺满整个卡片容器。
var rim: SelectableRim = null


## 挂可选外圈并把面板内容向内收出空隙；同一实例只执行一次。
func install_rim(opts: Dictionary = {}) -> SelectableRim:
	if rim != null:
		return rim
	# 卡容器不画背景与描边：背景与边框只属于卡面本身，外层空隙全部留给可选外圈。
	add_theme_stylebox_override("panel", UITheme.panel_style("bare"))
	rim = GameSelectableRim.attach_panel(self, opts)
	_sync_rim()
	return rim


func _ready() -> void:
	# PASS：保留本卡的拖拽起手与悬停详情，同时让落点继续冒泡到父级判定。
	mouse_filter = Control.MOUSE_FILTER_PASS
	if not has_theme_stylebox_override("panel"):
		# 未挂外圈的实例同样保持透明；拖拽预览副本沿用复制来的内缩样式。
		add_theme_stylebox_override("panel", UITheme.panel_style("bare"))
	_sync_guide()


func _notification(what: int) -> void:
	if what == NOTIFICATION_DRAG_END:
		# 拖拽结束恢复可选外圈；拖拽中源卡隐藏，外圈不保留可选态。
		_sync_rim()


func _get_drag_data(at_position: Vector2) -> Variant:
	if not drag_allowed or payload.is_empty():
		if not payload.is_empty():
			drag_denied.emit()
		return null
	var preview := duplicate() as Control
	preview.modulate = UITheme.alpha("color-white", UITheme.opacity("preview-dim"))
	preview.custom_minimum_size = custom_minimum_size
	var rendered := UIDrag.preview(preview, at_position, self)
	# 副本不含脚本变量（drag_allowed 回到默认值），补齐后引导流光与源卡一致。
	preview.drag_allowed = drag_allowed
	set_drag_preview(rendered)
	# 起手后卡片已进入拖拽态，不再显示可选外圈呼吸。
	if rim != null:
		rim.set_available(false)
	return payload.duplicate()


func _sync_guide() -> void:
	if guide:
		FrameMaterial.set_guide(self, drag_allowed)


## 可选态跟随「现在能不能拖」，与拖拽起手同一判定。
func _sync_rim() -> void:
	if rim != null:
		rim.set_available(drag_allowed)
