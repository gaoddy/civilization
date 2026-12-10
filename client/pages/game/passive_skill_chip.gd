class_name PassiveSkillChip
extends Control
## 被动技能标记：与主动技能按钮同尺寸、同框体的静态图标格，只提供悬停详情。
## 不发信号、不置灰、不显示费用与次数角标；图标绘制复用 `IconTile`。

## 技能 id：有专属位图时铺满整格，缺图回退被动技能矢量图标。
var skill_id := "":
	set(value):
		skill_id = value
		_sync_icon()

var _tile: IconTile = null
var _box: StyleBoxFlat = null


func _init() -> void:
	var side := float(UITheme.stage_metric("shop-icon-size"))
	custom_minimum_size = Vector2(side, side)
	size = Vector2(side, side)
	# 只读格：保留悬停命中用于详情，不可聚焦、不发信号。
	mouse_filter = Control.MOUSE_FILTER_STOP
	focus_mode = Control.FOCUS_NONE
	_box = UITheme.button_style("slot", "normal")
	_tile = IconTile.new()
	_tile.name = "IconTile"
	_tile.icon_name = "passive_skill"
	_tile.icon_color = UITheme.color("color-text")
	add_child(_tile)
	FrameMaterial.apply(self, FrameMaterial.Style.BEVEL, {"guide": false})
	FrameMaterial.set_guide_preference(self, false)
	# 只读可触达：悬停时外圈提亮，不参与可选态呼吸。
	GameSelectableRim.attach(self, {"radius": UITheme.radius("radius-sm")})


func _sync_icon() -> void:
	if _tile == null:
		return
	_tile.art_texture = SkillIcons.texture(skill_id)


func _draw() -> void:
	# 有专属位图时由位图与图标格的圆角底色承担表面，不再叠一道按钮底色。
	if SkillIcons.has_icon(skill_id):
		return
	draw_style_box(_box, Rect2(Vector2.ZERO, size))
