class_name SkillIcon
extends Control
## 方形技能图标控件：有技能位图时整块绘制，缺图时回退 `Icons` 通用图标。
##
## 只负责画图；点击、置灰、角标与边框由宿主组件负责。`side` 为 0 时不设最小尺寸，
## 由容器决定大小。

const FALLBACK_STROKE := 1.6

var skill_id := "":
	set(value):
		skill_id = value
		queue_redraw()
var fallback_icon := "hero_power"


func _init(id := "", side := 0.0, fallback := "hero_power") -> void:
	skill_id = id
	fallback_icon = fallback
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	focus_mode = Control.FOCUS_NONE
	if side > 0.0:
		custom_minimum_size = Vector2(side, side)
		size = Vector2(side, side)


func _draw() -> void:
	if SkillIcons.draw(self, skill_id, Rect2(Vector2.ZERO, size)):
		return
	Icons.draw(
		self,
		fallback_icon,
		Rect2(Vector2.ZERO, size),
		UITheme.color("color-text"),
		FALLBACK_STROKE,
	)
