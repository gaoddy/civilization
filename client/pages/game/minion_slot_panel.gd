class_name MinionSlotPanel
extends PanelContainer
## 随从卡面板：面板 + 居中卡行，商店与棋盘共用。
##
## 只搭布局，不判断落点与业务：商店由 `SellDrop` 继承本组件承载出售落点，
## 棋盘把 `BoardDrop` 作为卡行传入。节点名由构造参数给出，测试与引导按名查找。

## 面板样式变体；静息态默认 `bare`，悬停态由子类自行切换。
var style_variant := "bare"
## 居中卡行；卡片的增删由调用方通过它完成。
var row: MinionSlotRow
## 面板内容栈：卡行之外的覆盖内容（如出售提示）挂在这里。
var stack: Control

var _center: CenterContainer


func _init(
	row_value: MinionSlotRow = null,
	stack_name := "SlotStack",
	center_name := "SlotCenter",
	row_name := "SlotRow",
) -> void:
	UIControls.apply_panel_style(self, style_variant)
	custom_minimum_size = Vector2(0, UITheme.stage_metric("minion-card-height"))

	stack = Control.new()
	stack.name = stack_name
	stack.custom_minimum_size = Vector2(0, UITheme.stage_metric("minion-card-height"))
	stack.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(stack)

	_center = CenterContainer.new()
	_center.name = center_name
	_center.set_anchors_preset(Control.PRESET_FULL_RECT)
	_center.mouse_filter = Control.MOUSE_FILTER_IGNORE
	stack.add_child(_center)

	row = row_value if row_value != null else MinionSlotRow.new()
	row.name = row_name
	_center.add_child(row)
