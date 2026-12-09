class_name MinionSlotRow
extends HFlowContainer
## 随从卡行：商店与招募棋盘共用的居中卡行。
##
## 只负责几何、清空与拖拽占位；落点判定与业务留给子类（如 `BoardDrop`）或页面。
## 行宽按槽位数显式给出：HFlowContainer 的最小宽度只按单卡计算，不显式给整行
## 宽度会在窄舞台按单卡换行。

var _preview_card: Control = null
var _preview_spacer: Control = null
## 占位前的整行宽度；占位占一格，结束后按它还原。
var _preview_capacity := -1.0


func _init() -> void:
	alignment = FlowContainer.ALIGNMENT_CENTER
	size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	add_theme_constant_override("h_separation", UITheme.space("space-md"))
	add_theme_constant_override("v_separation", UITheme.space("space-md"))


## 清空整行随从卡；仍在进行中的拖拽占位一并取消。
func clear_slots() -> void:
	end_drag_preview()
	UIControls.clear(self)


## 按槽位数给出整行最小宽度；`keep_height` 同时固定卡高，供棋盘保留整行落点区。
func set_capacity(slots: int, keep_height := false) -> void:
	custom_minimum_size.x = (
		slots * UITheme.stage_metric("minion-card-width")
		+ maxi(slots - 1, 0) * UITheme.space("space-md")
	)
	if keep_height:
		custom_minimum_size.y = UITheme.stage_metric("minion-card-height")


## 拖拽占位：隐藏原卡并在原位插入同尺寸透明占位，商店卡拖起后原位留白使用。
func begin_drag_preview(card: Control, spacer_name := "SlotDragSpacer") -> void:
	end_drag_preview()
	if card == null or card.get_parent() != self:
		return
	_preview_card = card
	_preview_capacity = custom_minimum_size.x
	_preview_spacer = Control.new()
	_preview_spacer.name = spacer_name
	_preview_spacer.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_preview_spacer.custom_minimum_size = card.custom_minimum_size
	add_child(_preview_spacer)
	move_child(_preview_spacer, card.get_index())
	# 占位占一格：整行宽度加一张卡，流式容器才不会把占位换到下一行。
	set_capacity(get_child_count())
	card.visible = false


## 结束拖拽占位：移除占位并恢复原卡。
func end_drag_preview() -> void:
	if is_instance_valid(_preview_spacer):
		# 先移出再释放，避免同一帧内占位仍参与流式布局把卡挤到下一行。
		if _preview_spacer.get_parent() == self:
			remove_child(_preview_spacer)
		_preview_spacer.queue_free()
	_preview_spacer = null
	if is_instance_valid(_preview_card):
		_preview_card.visible = true
	_preview_card = null
	if _preview_capacity >= 0.0:
		custom_minimum_size.x = _preview_capacity
		_preview_capacity = -1.0
