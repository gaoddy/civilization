class_name IconTile
extends Control
## 图标格：方形图标区的纯绘制部件，不含框体材质、角标、信号与可用性判断。
##
## 有专属位图时铺满整格并按圆角裁切；没有时按 `icon_name` 绘制矢量图标。
## 比例常量由图标按钮与被动技能格共用。取图留在调用方：
## 本组件只接收纹理，不认技能、资源包等业务概念。

## 矢量回退按 40 基准下的 10 / 20 等比内收；位图不留内收，整格铺满。
const ICON_INSET_RATIO := 0.25
const ICON_EXTENT_RATIO := 0.5
const ICON_STROKE := 2.0
## 按下时图标压暗的比例：位图铺满后按钮自身的按下底色被盖住，由图标承担按下反馈。
const PRESS_DIM := 0.18

## 矢量回退图标名。
var icon_name := "":
	set(value):
		if icon_name == value:
			return
		icon_name = value
		queue_redraw()
## 铺满整格的位图；四角随所在格子的圆角裁切。
var art_texture: Texture2D = null:
	set(value):
		art_texture = value
		_sync_art()
## 矢量回退的绘制颜色。
var icon_color := Color.WHITE:
	set(value):
		if icon_color == value:
			return
		icon_color = value
		queue_redraw()

var _clip: Panel = null
var _art: TextureRect = null


func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_build()


## 位图层挂在带圆角裁切的 Panel 下：位图铺满整格，四角随格子圆角裁掉。
## 矢量回退仍由本控件 `_draw` 绘制，位图层只在有位图时显示。
func _build() -> void:
	_clip = Panel.new()
	_clip.name = "IconClip"
	_clip.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_clip.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	# 面板自身的圆角绘制就是子节点的裁切遮罩，位图不会露出方角。
	_clip.clip_children = CanvasItem.CLIP_CHILDREN_AND_DRAW
	var clip_style := UITheme.button_style("slot", "normal")
	clip_style.set_content_margin_all(0)
	_clip.add_theme_stylebox_override("panel", clip_style)
	_art = TextureRect.new()
	_art.name = "IconArt"
	_art.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_art.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_art.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	_art.stretch_mode = TextureRect.STRETCH_SCALE
	_clip.add_child(_art)
	_clip.visible = false
	add_child(_clip)


func _sync_art() -> void:
	if _art == null:
		return
	_art.texture = art_texture
	_clip.visible = art_texture != null
	queue_redraw()


## 按下压暗走位图层：位图铺满后按钮自身的按下底色被盖住，由图标承担按下反馈。
func set_pressed(value: bool) -> void:
	var tint := (
		UITheme.color("color-white").darkened(PRESS_DIM)
		if value
		else UITheme.color("color-white")
	)
	if _art != null:
		_art.modulate = tint


## 格子实际边长：容器可能给出比最小尺寸更大的方形区域，图标跟随实际边长。
func _side() -> float:
	return minf(size.x, size.y)


func _draw() -> void:
	if art_texture != null:
		return
	var side := _side()
	var inset := side * ICON_INSET_RATIO
	var extent := side * ICON_EXTENT_RATIO
	Icons.draw(
		self,
		icon_name,
		Rect2(inset, inset, extent, extent),
		icon_color,
		ICON_STROKE,
	)
