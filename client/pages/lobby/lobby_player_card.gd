class_name LobbyPlayerCard
extends PanelContainer
## 右栏顶部玩家卡：头像缩写、显示名与编号；整块可点，进入本人个人主页。

## 左键在卡内按下并在阈值内松开时发出；触屏拖拽等超阈位移不算点击。
signal activated

## 点击判定阈值：按下与松开的画布坐标位移不超过该值才算点击。
const TAP_SLOP := 12.0

var _initial: Label
var _name: Label
var _code: Label
var _pressed_canvas := Vector2.ZERO
var _mouse_down := false


func _init() -> void:
    name = "LobbyPlayerCard"
    add_theme_stylebox_override("panel", UITheme.panel_style("raised-tight"))
    # 整块都是点击区：卡片自身接收输入，内部只做排版。
    mouse_filter = Control.MOUSE_FILTER_STOP
    mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
    gui_input.connect(_on_gui_input)
    mouse_exited.connect(_on_mouse_exited)

    var row := HBoxContainer.new()
    row.add_theme_constant_override("separation", UITheme.space("space-md"))
    add_child(row)

    var avatar := PanelContainer.new()
    avatar.name = "PlayerAvatar"
    avatar.custom_minimum_size = Vector2(
        UITheme.stage_metric("lobby-player-avatar"), UITheme.stage_metric("lobby-player-avatar")
    )
    avatar.size_flags_vertical = Control.SIZE_SHRINK_CENTER
    avatar.add_theme_stylebox_override("panel", UITheme.panel_style("accent"))
    row.add_child(avatar)

    var center := CenterContainer.new()
    avatar.add_child(center)
    _initial = UIControls.label("", UITheme.font_size("font-title-lg"), false)
    _initial.add_theme_color_override("font_color", UITheme.color("color-accent"))
    center.add_child(_initial)

    var info := VBoxContainer.new()
    info.alignment = BoxContainer.ALIGNMENT_CENTER
    info.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    info.add_theme_constant_override("separation", UITheme.space("space-2xs"))
    row.add_child(info)
    _name = UIControls.label("", UITheme.font_size("font-title"), false)
    _name.name = "PlayerName"
    info.add_child(_name)
    _code = UIControls.label("", UITheme.font_size("font-body-sm"), false)
    _code.name = "PlayerCode"
    _code.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
    info.add_child(_code)


func set_identity(display_name: String, player_code: String) -> void:
    _initial.text = display_name.substr(0, 1) if display_name != "" else "?"
    _name.text = display_name
    _code.text = player_code


func _on_gui_input(event: InputEvent) -> void:
    if not (event is InputEventMouseButton):
        return
    var mouse := event as InputEventMouseButton
    if mouse.button_index != MOUSE_BUTTON_LEFT:
        return
    if mouse.pressed:
        _mouse_down = true
        _pressed_canvas = _canvas_point(mouse.position)
        return
    if not _mouse_down:
        return
    _mouse_down = false
    # 比较画布坐标而不是局部坐标：滚动时控件会移动，局部坐标会把滚动量算进位移。
    if _canvas_point(mouse.position).distance_to(_pressed_canvas) <= TAP_SLOP:
        activated.emit()


## 拖拽把卡片滑走后不会在卡内松手；清掉按下态，避免后续松手误判为点击。
func _on_mouse_exited() -> void:
    _mouse_down = false


## 控件局部坐标 → 画布坐标，与视口分发事件时的换算互逆。
func _canvas_point(local: Vector2) -> Vector2:
    return get_global_transform_with_canvas() * local
