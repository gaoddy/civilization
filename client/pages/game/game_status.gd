class_name GameStatus
extends Control
## 对局状态块（挂在河道右端）：倒计时、结束招募与战斗中三种形态共用同一块区域。
##
## 宽度取 `river-status-width`（桌面 120、手机 96），高度取 `river-height`
## （桌面 44、手机 30）；形态切换不改变宽高，也不移动河道内的其它内容。
## 招募河道悬停时翻成结束招募，战斗中形态只读。

signal end_recruit_pressed

enum State { COUNTDOWN, END_RECRUIT, COMBAT }

## 翻转态叠在底板上的强调色透明度：显示、按下与不可用。
const FLIP_TINT := 0.15
const FLIP_TINT_PRESSED := 0.30
const FLIP_TINT_DISABLED := 0.35

var _hovered := false
var _flippable := false
var _combat := false
var _pressed := false

var _label: Label = null
var _button: Button = null
## 可选外圈：结束招募可用时显示，战斗与不可用时收起。
var _rim: SelectableRim = null
## 有底板时翻转按钮改为半透明强调色，底板始终可见；缺图时保持主题主按钮。
var _has_plate := false
## 底板可读内容区尺寸：三种形态的文字都按它收紧字号。
var _content_size := Vector2.ZERO


## `node_name`、`label_name` 与 `button_name` 由调用方传入：招募与战斗两条河道
## 同时存在于页面，节点名不能重复，`find_child` 才能命中当前可见的那条。
func _init(
	node_name: String, label_name: String, button_name: String, variant: String
) -> void:
	name = node_name
	var box := Vector2(
		UITheme.stage_metric("river-status-width"), UITheme.stage_metric("river-height")
	)
	custom_minimum_size = box
	var plate_rect := Rect2(Vector2.ZERO, box)
	_content_size = box
	set_anchors_preset(Control.PRESET_RIGHT_WIDE)
	offset_left = -box.x
	offset_right = 0
	offset_top = 0
	offset_bottom = 0
	mouse_filter = Control.MOUSE_FILTER_STOP
	mouse_entered.connect(_on_mouse_entered)
	mouse_exited.connect(_on_mouse_exited)
	gui_input.connect(_on_gui_input)

	var plate := GamePackArt.texture(GamePackArt.COUNTDOWN_PLATE)
	_has_plate = plate != null
	if plate != null:
		var art := PackPlate.new()
		art.name = "PackPlate"
		art.texture = plate
		art.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		add_child(art)
		_content_size = GamePackArt.plate_content_rect(
			GamePackArt.COUNTDOWN_PLATE, plate_rect
		).size
	_label = UIControls.pill_label("", variant, "font-caption", plate == null)
	if plate != null:
		_label.add_theme_stylebox_override("normal", StyleBoxEmpty.new())
		_label.add_theme_color_override("font_color", GamePackArt.plate_text_color())
	var digits := GamePackArt.digits_font()
	if digits != null:
		_label.add_theme_font_override("font", digits)
	_label.name = label_name
	_label.set_anchors_preset(Control.PRESET_FULL_RECT)
	_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_label)

	# 结束招募是整块状态区的翻转态：尺寸取状态区，去掉纵向内边距，
	# 避免文字最小高度与触控命中高度把按钮撑出河道。
	_button = UIControls.styled_button("", "primary", int(box.y))
	_button.name = button_name
	_button.custom_minimum_size = box
	_button.set_anchors_preset(Control.PRESET_FULL_RECT)
	_flatten_button_vertical(_button)
	if ScreenProfile.device_kind() == ScreenProfile.DEVICE_PHONE:
		_button.add_theme_font_size_override("font_size", UITheme.font_size("font-caption"))
	_button.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_button.visible = false
	add_child(_button)
	_refresh_flip_style()
	_rim = GameSelectableRim.attach(self, {"radius": UITheme.radius("radius-sm")})
	_sync_rim()


## 当前形态：由战斗中标记与悬停翻转共同决定。
func current_state() -> State:
	if _combat:
		return State.COMBAT
	if _display_flipped():
		return State.END_RECRUIT
	return State.COUNTDOWN


## 倒计时形态的文本：剩余秒数、等待结算或已结束招募。
func set_countdown_text(text: String) -> void:
	_label.text = text
	_fit_text()


## 状态块字号：桌面取正文字号，手机取紧凑正文；三种形态共用同一上限。
func _status_font_size() -> int:
	if ScreenProfile.device_kind() == ScreenProfile.DEVICE_PHONE:
		return UITheme.font_size("font-body-sm")
	return UITheme.font_size("font-body")


## 固定尺寸内按底板内容区收紧字号；倒计时、等待结算与战斗中三种形态共用。
func _fit_text() -> void:
	_label.add_theme_font_size_override(
		"font_size",
		GamePackArt.fit_font_size(
			_label.get_theme_font("font"),
			_label.text,
			_content_size,
			_status_font_size(),
			UITheme.font_size("font-micro"),
		),
	)


## 结束招募翻转态的门控：`flippable` 决定悬停是否翻出按钮，`enabled` 决定按钮能否点击。
func set_end_recruit(flippable: bool, enabled: bool, text: String) -> void:
	_flippable = flippable
	_pressed = false
	_button.disabled = not enabled
	_button.text = text
	_button.add_theme_font_size_override(
		"font_size",
		GamePackArt.fit_font_size(
			_button.get_theme_font("font"),
			text,
			_content_size - Vector2(UITheme.space("space-sm") * 2.0, 0.0),
			_status_font_size(),
			UITheme.font_size("font-micro"),
		),
	)
	_apply()


## 战斗中形态：只读，不响应悬停。
func set_combat(text: String) -> void:
	_combat = true
	_hovered = false
	_flippable = false
	_pressed = false
	_label.text = text
	_fit_text()
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_apply()


func _display_flipped() -> bool:
	return not _combat and _hovered and _flippable


func _apply() -> void:
	var flipped := _display_flipped()
	_label.visible = not flipped
	_button.visible = flipped
	if not flipped:
		_pressed = false
	_refresh_flip_style()
	_sync_rim()


## 结束招募可用时外圈呼吸；战斗、已结束招募与断开时不显示。
func _sync_rim() -> void:
	if _rim != null:
		_rim.set_available(not _combat and _flippable and not _button.disabled)


func _on_mouse_entered() -> void:
	_hovered = true
	_apply()


func _on_mouse_exited() -> void:
	_hovered = false
	_apply()


func _on_gui_input(event: InputEvent) -> void:
	if not _display_flipped():
		return
	# 真机触控端一次触摸会同时产生触摸与模拟鼠标事件：触控平台只认触摸，桌面只认鼠标，
	# 否则同一次点击会发出两条 `EndRecruit`。
	var pressed := false
	var handled := false
	if ScreenProfile.is_touch():
		if event is InputEventScreenTouch:
			pressed = event.pressed
			handled = true
	elif event is InputEventMouseButton and event.button_index == MOUSE_BUTTON_LEFT:
		pressed = event.pressed
		handled = true
	if not handled:
		return
	# 按下与抬起都刷新翻转态色块：按下加深，抬起回到悬停强调。
	_pressed = pressed and not _button.disabled
	_refresh_flip_style()
	if pressed and not _button.disabled:
		end_recruit_pressed.emit()


## 固定高度胶囊内的翻转按钮：清掉纵向内边距，文字最小高度不再撑高按钮。
func _flatten_button_vertical(button: Button) -> void:
	for state: Variant in ["normal", "hover", "pressed", "focus", "disabled"]:
		var box := button.get_theme_stylebox(state) as StyleBoxFlat
		if box != null:
			box.content_margin_top = 0
			box.content_margin_bottom = 0


## 翻转态按钮叠在底板上：只改底色透明度，牌面始终可见；缺图时保持主题主按钮。
func _refresh_flip_style() -> void:
	if not _has_plate or _button == null:
		return
	var accent := UITheme.color("color-accent")
	accent.a = FLIP_TINT_PRESSED if _pressed else FLIP_TINT
	var normal := _flip_style(accent)
	for state: String in ["normal", "hover", "pressed", "focus"]:
		_button.add_theme_stylebox_override(state, normal)
	var dim := UITheme.color("color-black")
	dim.a = FLIP_TINT_DISABLED
	_button.add_theme_stylebox_override("disabled", _flip_style(dim))
	_button.add_theme_color_override(
		"font_color",
		UITheme.color("color-text-muted") if _button.disabled else GamePackArt.plate_text_color(),
	)
	_button.add_theme_color_override("font_disabled_color", UITheme.color("color-text-muted"))


## 半透明色块贴住牌面：无边框、无内容边距，文字位置沿用按钮自身。
func _flip_style(fill: Color) -> StyleBoxFlat:
	var style := StyleBoxFlat.new()
	style.bg_color = fill
	style.set_corner_radius_all(UITheme.radius("radius-md"))
	style.set_content_margin_all(0)
	return style
