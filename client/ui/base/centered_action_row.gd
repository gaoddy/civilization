class_name CenteredActionRow
extends Control
## 居中操作行：中间槽位固定在容器横向正中，左右槽位按自身内容宽度向两侧排开。
##
## 中间槽位不受两侧内容宽度差影响；左右槽位隐藏时不占宽度。
## 只负责几何，不接业务信号、不判断可用性。


var _center: Control = null
var _left: Control = null
var _right: Control = null
var _gap := 0


func _init(gap_value := 0) -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_gap = gap_value
	resized.connect(relayout)


func set_center_slot(node: Control) -> void:
	_center = _bind(node)


func set_left_slot(node: Control) -> void:
	_left = _bind(node)


func set_right_slot(node: Control) -> void:
	_right = _bind(node)


## 中间槽位与两侧槽位的重新定位入口：内容重建、显隐变化后由调用方触发。
func relayout() -> void:
	if _center == null or not is_instance_valid(_center):
		return
	var center_size := _center.get_combined_minimum_size()
	_center.size = center_size
	_center.position = Vector2(
		roundf((size.x - center_size.x) * 0.5),
		roundf((size.y - center_size.y) * 0.5),
	)
	_place_side(_left, _center.position.x - _gap, true)
	_place_side(_right, _center.position.x + center_size.x + _gap, false)


func _bind(node: Control) -> Control:
	if node == null:
		return null
	if node.get_parent() != self:
		add_child(node)
	node.minimum_size_changed.connect(relayout)
	node.visibility_changed.connect(relayout)
	return node


## 左槽右边缘贴 `edge_x`，右槽左边缘贴 `edge_x`；两侧都按内容最小尺寸排版。
func _place_side(node: Control, edge_x: float, align_right: bool) -> void:
	if node == null or not is_instance_valid(node) or not node.visible:
		return
	var min_size := node.get_combined_minimum_size()
	node.size = min_size
	var x := edge_x - min_size.x if align_right else edge_x
	node.position = Vector2(roundf(x), roundf((size.y - min_size.y) * 0.5))
