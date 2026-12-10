class_name GameHandScroll
extends Control
## 对局页手牌卷轴：独立贴图层，开局时从中心向两侧展开。
##
## 卷轴贴图挂在 `PageBody` 的 `PageSurface` 之上、安全区内容之下；左右两端是轴，中间是纸面。
## 展开时纸面按进度从中心向两侧露出，两端轴同步外移。
## 三档都挂，尺寸与轴宽按设计画布 1280 宽等比缩放到当前基准画布；
## 位置由页面按手牌组件中心设置，允许超出组件与内容框；贴图缺失时本层不创建。

## 资源包内文件名，经 `Appearance.game_asset()` 解析，缺图回退默认包。
const TEXTURE_FILE := "bg_hand_scroll.png"
## 设计画布 1280×720 中的卷轴足迹：尺寸决定缩放后的贴图大小，位置只是排版前的初值。
const SCROLL_RECT := Rect2(108, 544, 1164, 176)
## 足迹换算的基准画布宽度；手机 960×540 按 0.75 缩放。
const DESIGN_CANVAS_WIDTH := 1280.0
## 两端轴在贴图里的宽度（设计画布下）；只影响展开过程，静止时三段的拼接恒等于整张贴图。
const AXIS_WIDTH := 64.0
const OPEN_SECONDS := 0.55

## 当前档位下的轴宽，由 `AXIS_WIDTH` 按基准画布缩放得到。
var _axis_width := AXIS_WIDTH
var _texture: Texture2D
var _progress := 1.0
var _tween: Tween


func _init() -> void:
	var scale := float(ScreenProfile.base_canvas().x) / DESIGN_CANVAS_WIDTH
	name = "GameHandScroll"
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	position = SCROLL_RECT.position * scale
	size = SCROLL_RECT.size * scale
	_axis_width = AXIS_WIDTH * scale


func _ready() -> void:
	var path := Appearance.game_asset(TEXTURE_FILE)
	if path == "" or not ResourceLoader.exists(path):
		queue_free()
		return
	_texture = load(path) as Texture2D
	if _texture == null:
		queue_free()
		return
	queue_redraw()


## 从收拢状态展开到满幅；重复调用会从头重播。
func play_open() -> void:
	if _texture == null:
		return
	if _tween != null and _tween.is_valid():
		_tween.kill()
	_progress = 0.0
	queue_redraw()
	_tween = create_tween()
	_tween.tween_method(_set_progress, 0.0, 1.0, OPEN_SECONDS)
	_tween.set_trans(Tween.TRANS_CUBIC).set_ease(Tween.EASE_OUT)


func _set_progress(value: float) -> void:
	_progress = value
	queue_redraw()


## 把卷轴中心放到父坐标的给定位置；贴图超出组件区域的部分照常绘制。
func center_at(center: Vector2) -> void:
	position = center - size * 0.5


func _draw() -> void:
	if _texture == null:
		return
	var width := size.x
	var height := size.y
	var axis := _axis_width
	if _progress >= 0.999:
		draw_texture_rect(_texture, Rect2(0.0, 0.0, width, height), false)
		return
	var paper_width := width - axis * 2.0
	# 纸面固定在最终位置，只按进度露出中间一段；两端轴从中心向外滑到两端。
	var left_axis_x := lerpf(width * 0.5 - axis, 0.0, _progress)
	var right_axis_x := lerpf(width * 0.5, width - axis, _progress)
	var visible_x := left_axis_x + axis
	var visible_width := maxf(right_axis_x - visible_x, 0.0)
	if visible_width > 0.0:
		draw_texture_rect_region(
			_texture,
			Rect2(visible_x, 0.0, visible_width, height),
			Rect2(visible_x, 0.0, visible_width, height)
		)
	draw_texture_rect_region(
		_texture,
		Rect2(left_axis_x, 0.0, axis, height),
		Rect2(0.0, 0.0, axis, height)
	)
	draw_texture_rect_region(
		_texture,
		Rect2(right_axis_x, 0.0, axis, height),
		Rect2(paper_width + axis, 0.0, axis, height)
	)
