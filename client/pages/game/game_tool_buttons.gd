class_name GameToolButtons
extends HBoxContainer
## 对局页右上角悬浮工具组：图鉴、提示与退出对局，各自一枚胶囊按钮。
##
## 只发按钮信号，不构造意图；提示与退出对局跟随连接状态，图鉴保持可用。

signal gallery_pressed
signal hint_pressed
signal leave_game_pressed

var _hint_button: PillButton
var _leave_button: PillButton
var _gallery_button: PillButton
## 三枚工具按钮的可选外圈：可用态跟随连接状态。
var _rims: Dictionary = {}


func _init() -> void:
	name = "GameTools"
	add_theme_constant_override("separation", UITheme.space("space-xs"))
	alignment = BoxContainer.ALIGNMENT_END

	_gallery_button = _action_button("GalleryButton", tr("ui.gallery.entry_match"))
	_gallery_button.pressed.connect(func() -> void: gallery_pressed.emit())
	add_child(_gallery_button)

	_hint_button = _action_button("HintButton", tr("ui.guide.hint"))
	_hint_button.pressed.connect(func() -> void: hint_pressed.emit())
	add_child(_hint_button)

	_leave_button = _action_button("LeaveGameButton", tr("ui.room.exit_game"))
	_leave_button.pressed.connect(func() -> void: leave_game_pressed.emit())
	add_child(_leave_button)


## 提示与退出对局跟随连接状态；图鉴保持可用。
func set_connected(connected: bool) -> void:
	_hint_button.disabled = not connected
	_leave_button.disabled = not connected
	_sync_rims()


func _sync_rims() -> void:
	for button: Variant in _rims:
		var node := button as Button
		var rim := _rims[button] as SelectableRim
		if node != null and rim != null:
			rim.set_available(not node.disabled)


func _action_button(node_name: String, text: String) -> PillButton:
	var button := PillButton.new(text)
	button.name = node_name
	# 工具组只提供入口，不做当前操作引导：保持静态边框，移除引导流光。
	FrameMaterial.set_guide_preference(button, false)
	var rim := GameSelectableRim.attach(button, {"radius": UITheme.radius("radius-pill")})
	_rims[button] = rim
	rim.set_available(not button.disabled)
	return button
