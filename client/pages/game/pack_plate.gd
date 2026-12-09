class_name PackPlate
extends Control
## 资源包底板贴图：两端等比缩放、中段横向拉伸，宽高比变化时不压扁两端装饰。
##
## 只负责视觉，鼠标穿透；调用方把文字或按钮叠在它之上。

var texture: Texture2D = null:
	set(value):
		texture = value
		queue_redraw()


func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	resized.connect(queue_redraw)


func _draw() -> void:
	GamePackArt.draw_plate(self, texture, Rect2(Vector2.ZERO, size))
