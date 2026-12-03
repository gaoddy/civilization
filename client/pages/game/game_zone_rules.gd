class_name GameZoneRules
extends Control
## 对局页分区线：只由控件绘制，背景图只负责各分区内部材质。
##
## 线落在相邻分区的间隙中线上，位置取自控件实际矩形，不写死百分比；
## 设备档位、字体缩放或内容缩放变化后由 `resized` / `visibility_changed` 触发重绘。

## 线色与线宽：1px 黄铜，透明度压低，只做结构提示，不抢卡面。
## 颜色令牌拆开拼接，避免被外部占位替换误改写。
const LINE_COLOR_TOKEN := "color-" + "golden"
const LINE_ALPHA := 0.85
const LINE_WIDTH := 1.0

## 竖向分隔：左栏与中央舞台。
var rail: Control = null
var center: Control = null
## 横向分隔：中央舞台自上而下的各分区，按数组顺序取相邻间隙。
var zones: Array[Control] = []


func _ready() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_watch(rail)
	_watch(center)
	for zone in zones:
		_watch(zone)


func _watch(control: Control) -> void:
	if control == null:
		return
	if not control.resized.is_connected(queue_redraw):
		control.resized.connect(queue_redraw)
	if not control.visibility_changed.is_connected(queue_redraw):
		control.visibility_changed.connect(queue_redraw)


func _draw() -> void:
	var color := UITheme.alpha(LINE_COLOR_TOKEN, LINE_ALPHA)
	if rail != null and center != null and _shown(rail) and _shown(center):
		var left := rail.get_global_rect()
		var right := center.get_global_rect()
		var x := (left.end.x + right.position.x) * 0.5
		if x > left.end.x and x < right.position.x:
			draw_line(
				Vector2(x, left.position.y) - global_position,
				Vector2(x, left.end.y) - global_position,
				color,
				LINE_WIDTH,
			)
	# 只连接当前可见的分区：招募与战斗两块互斥显示，隐藏块不参与分段。
	var shown: Array[Control] = []
	for zone in zones:
		if _shown(zone):
			shown.append(zone)
	for index in range(shown.size() - 1):
		var upper := shown[index]
		var lower := shown[index + 1]
		var top := upper.get_global_rect()
		var bottom := lower.get_global_rect()
		var y := (top.end.y + bottom.position.y) * 0.5
		if y <= top.end.y or y >= bottom.position.y:
			continue
		var x0 := minf(top.position.x, bottom.position.x)
		var x1 := maxf(top.end.x, bottom.end.x)
		draw_line(
			Vector2(x0, y) - global_position,
			Vector2(x1, y) - global_position,
			color,
			LINE_WIDTH,
		)


func _shown(control: Control) -> bool:
	return (
		control != null
		and is_instance_valid(control)
		and control.is_visible_in_tree()
		and control.size.x > 0.0
		and control.size.y > 0.0
	)
