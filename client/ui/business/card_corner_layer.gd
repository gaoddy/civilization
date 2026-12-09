class_name CardCornerLayer
extends Control
## 卡面四角容器：左上、右上、左下、右下四个槽位由同一组令牌决定边长与贴边距离。
##
## 时代、费用或奖励、攻击与生命都放进对应槽位，四角因此天然等大、等距；
## 槽位本身不认业务含义，只负责位置与尺寸，内容仍由调用方创建并铺满槽位。
##
## 拖拽预览与战斗克隆由 `Node.duplicate()` 复制卡面：槽位在副本里按名字复用，
## 不会重复生成第二套槽位，已经放进去的攻/血内容也不会丢失。

const NODE_NAME := "CardCorners"
const TOP_LEFT := "top_left"
const TOP_RIGHT := "top_right"
const BOTTOM_LEFT := "bottom_left"
const BOTTOM_RIGHT := "bottom_right"
const CORNERS := [TOP_LEFT, TOP_RIGHT, BOTTOM_LEFT, BOTTOM_RIGHT]
const SLOT_NAMES := {
	TOP_LEFT: "CornerTopLeft",
	TOP_RIGHT: "CornerTopRight",
	BOTTOM_LEFT: "CornerBottomLeft",
	BOTTOM_RIGHT: "CornerBottomRight",
}

var _slots: Dictionary = {}


static func create() -> CardCornerLayer:
	var layer := CardCornerLayer.new()
	layer.name = NODE_NAME
	layer.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layer.set_anchors_preset(Control.PRESET_FULL_RECT)
	return layer


## 四角内容的边长：桌面 20、手机 18，与攻/血底牌同一档。
static func side() -> float:
	return float(UITheme.stage_metric("card-corner-side"))


## 四角内容到卡片边缘的距离：四边共用，桌面 6、手机 4。
static func inset() -> float:
	return float(UITheme.stage_metric("card-corner-inset"))


func slot(corner: String) -> Control:
	_ensure_slots()
	return _slots.get(corner) as Control


## 把内容放进角槽并铺满槽位；同槽旧内容会被替换。
func put(corner: String, content: Control) -> void:
	var target := slot(corner)
	if target == null:
		content.queue_free()
		return
	for child in target.get_children():
		target.remove_child(child)
		child.queue_free()
	target.add_child(content)
	_fit(target, content)


func clear(corner: String) -> void:
	var target := slot(corner)
	if target == null:
		return
	for child in target.get_children():
		target.remove_child(child)
		child.queue_free()


func _ready() -> void:
	_ensure_slots()
	resized.connect(_layout)
	_layout()


## 槽位按名字复用：duplicate() 复制出的槽位带着原内容，这里不重新造一份。
func _ensure_slots() -> void:
	for corner: String in CORNERS:
		var existing := _slots.get(corner) as Control
		if existing != null and is_instance_valid(existing):
			continue
		var slot_name := str(SLOT_NAMES.get(corner, "Corner"))
		var target := get_node_or_null(slot_name) as Control
		if target == null:
			target = Control.new()
			target.name = slot_name
			target.mouse_filter = Control.MOUSE_FILTER_IGNORE
			add_child(target)
		_slots[corner] = target


func _layout() -> void:
	_ensure_slots()
	var s := side()
	var i := inset()
	var w := size.x
	var h := size.y
	_place(TOP_LEFT, Vector2(i, i), s)
	_place(TOP_RIGHT, Vector2(w - i - s, i), s)
	_place(BOTTOM_LEFT, Vector2(i, h - i - s), s)
	_place(BOTTOM_RIGHT, Vector2(w - i - s, h - i - s), s)


func _place(corner: String, position: Vector2, s: float) -> void:
	var target := _slots.get(corner) as Control
	if target == null:
		return
	target.position = position
	target.size = Vector2(s, s)
	for child in target.get_children():
		if child is Control:
			_fit(target, child as Control)


func _fit(target: Control, content: Control) -> void:
	content.position = Vector2.ZERO
	content.size = target.size
