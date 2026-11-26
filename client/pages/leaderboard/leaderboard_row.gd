class_name LeaderboardRow
extends Button
## 排行榜行：整行可点，触屏上按住拖动交给滚动区，不算点击。
##
## 外观仍由 Button 提供；点击在松手时按位移判定，与图鉴卡面一致：
## 位移超过阈值按滚动处理，不进入个人主页。

## 左键在行内按下并在阈值内松开时发出。
signal activated

## 点击判定阈值：按下与松手的画布坐标位移不超过该值才算点击。
const TAP_SLOP := 12.0

var _pressed_canvas := Vector2.ZERO
var _mouse_down := false
var _mouse_tapped := false
var _from_mouse := false


func _init() -> void:
    alignment = HORIZONTAL_ALIGNMENT_LEFT
    custom_minimum_size = Vector2(0, UIControls.button_height())
    # PASS：按下继续冒泡到滚动区，ScrollContainer 才能起手触屏拖拽。
    mouse_filter = Control.MOUSE_FILTER_PASS
    gui_input.connect(_on_gui_input)
    pressed.connect(_on_pressed)
    mouse_exited.connect(_on_mouse_exited)


## `gui_input` 信号先于原生按钮处理触发：在这里判定本次按下与松手是否算点击，
## 再交给随后发出的 `pressed` 决定是否上报。
func _on_gui_input(event: InputEvent) -> void:
    if not (event is InputEventMouseButton):
        return
    var mouse := event as InputEventMouseButton
    if mouse.button_index != MOUSE_BUTTON_LEFT:
        return
    var point := _canvas_point(mouse.position)
    if mouse.pressed:
        _pressed_canvas = point
        _mouse_down = true
        _mouse_tapped = false
        _from_mouse = false
        return
    if not _mouse_down:
        return
    _mouse_down = false
    _from_mouse = true
    _mouse_tapped = point.distance_to(_pressed_canvas) <= TAP_SLOP


func _on_pressed() -> void:
    # 鼠标与触屏按位移判定；键盘激活没有位移，直接算点击。
    if _from_mouse:
        _from_mouse = false
        if _mouse_tapped:
            activated.emit()
        return
    activated.emit()


func _on_mouse_exited() -> void:
    # 拖拽把行滑走后不会在行内松手；清掉按下态，避免把后续键盘激活当成鼠标。
    _mouse_down = false
    _from_mouse = false


## 控件局部坐标 → 画布坐标，与视口分发事件时的换算互逆。
func _canvas_point(local: Vector2) -> Vector2:
    return get_global_transform_with_canvas() * local
