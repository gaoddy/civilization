class_name GameIconButton
extends Button
## 图标按钮：边长取 `shop-icon-size`（桌面 56、手机 48）；有 `skill_id` 位图时铺满按钮，
## 否则由 `Icons` 绘制通用图标。费用角标与剩余次数角标都落在图标区内。
##
## 只发出继承的 `pressed` 信号，不构造意图；文案与小字由调用方设置 `tooltip_text`。

## 图标区按 40 基准下的 10 / 20 等比缩放；角标取按钮边长的约 3/8（面积约 1/7），
## 在 iPad 等大画布上也不会占掉近四分之一按钮，同时保住费用数字的可读性。
const ICON_INSET_RATIO := 0.25
const ICON_EXTENT_RATIO := 0.5
const BADGE_SIZE_RATIO := 0.375
## 角标内收量：费用与次数角标都留在图标区内，不越过按钮边角与框体。
const BADGE_INSET_RATIO := 0.04
const ICON_STROKE := 2.0
## 按下时位图压暗的比例：位图铺满后按钮自身的按下底色被盖住，由图标承担按下反馈。
const ICON_PRESS_DIM := 0.18

var icon_name := ""
## 技能 id：有对应位图时优先铺位图，缺图回退 `icon_name` 的矢量图标。
var skill_id := "":
	set(value):
		skill_id = value
		_sync_icon()
var cost := -1
var uses := 1
var uses_visible := false:
	set(value):
		uses_visible = value
		_refresh_uses_badge()
var active := false

var _cost_badge: Label = null
var _uses_badge: Label = null
var _icon_clip: Panel = null
var _icon_art: TextureRect = null


func _init(icon_name := "", badge_prefix := "", show_cost := true) -> void:
	self.icon_name = icon_name
	var side := UITheme.stage_metric("shop-icon-size")
	custom_minimum_size = Vector2(side, side)
	size = Vector2(side, side)
	focus_mode = Control.FOCUS_ALL
	text = ""
	_apply_styles()
	_build_icon_layer()
	# 图标按钮自带框体材质：商店操作与英雄技能共用同一套边框，
	# 动态重建的技能按钮在创建时就有边框；对局页内图标按钮不参与引导流光。
	FrameMaterial.apply(self, FrameMaterial.Style.BEVEL, {"guide": false})
	FrameMaterial.set_guide_preference(self, false)
	if show_cost:
		# 费用是按钮上最需要先读到的信息：实心金色底配深色数字，
		# 不再用金色文字压在透明金色底上。
		_cost_badge = _make_badge(
			badge_prefix + "CostBadge",
			UITheme.color("color-accent"),
			UITheme.color("color-bg"),
			true,
			true,
		)
	_uses_badge = _make_badge(
		badge_prefix + "UsesBadge",
		UITheme.color("color-surface-sunken"),
		UITheme.color("color-text"),
		false,
	)
	resized.connect(_layout_badges)
	button_down.connect(_set_icon_pressed.bind(true))
	button_up.connect(_set_icon_pressed.bind(false))
	_refresh_cost_badge()
	_refresh_uses_badge()
	_sync_icon()


## 位图层挂在带圆角裁切的 Panel 下：位图铺满整枚按钮，四角随按钮圆角裁掉；
## 矢量回退仍由按钮自身 `_draw` 绘制，位图层只在有专属图时显示。
func _build_icon_layer() -> void:
	_icon_clip = Panel.new()
	_icon_clip.name = "IconClip"
	_icon_clip.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_icon_clip.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	# 面板自身的圆角绘制就是子节点的裁切遮罩，位图不会露出方角。
	_icon_clip.clip_children = CanvasItem.CLIP_CHILDREN_AND_DRAW
	var clip_style := UITheme.button_style("slot", "normal")
	clip_style.set_content_margin_all(0)
	_icon_clip.add_theme_stylebox_override("panel", clip_style)
	_icon_art = TextureRect.new()
	_icon_art.name = "IconArt"
	_icon_art.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_icon_art.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_icon_art.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	_icon_art.stretch_mode = TextureRect.STRETCH_SCALE
	_icon_clip.add_child(_icon_art)
	_icon_clip.visible = false
	add_child(_icon_clip)


func _sync_icon() -> void:
	if _icon_art == null:
		return
	var texture := SkillIcons.texture(skill_id)
	_icon_art.texture = texture
	if _icon_clip != null:
		_icon_clip.visible = texture != null
	queue_redraw()


## 位图铺满后按钮按下的底色变化被盖住，用同一压暗比例直接作用在位图上。
func _set_icon_pressed(pressed: bool) -> void:
	if _icon_art == null:
		return
	_icon_art.modulate = (
		UITheme.color("color-white").darkened(ICON_PRESS_DIM)
		if pressed
		else UITheme.color("color-white")
	)


## 按钮实际边长：容器可能给出比最小尺寸更大的方形区域，图标与角标跟随实际边长。
func _side() -> float:
	return minf(size.x, size.y)


func _badge_side() -> float:
	return roundf(_side() * BADGE_SIZE_RATIO)


func _badge_inset() -> float:
	return roundf(_side() * BADGE_INSET_RATIO)


func set_cost(value: int) -> void:
	cost = value
	_refresh_cost_badge()


func set_uses(value: int) -> void:
	uses = value
	_refresh_uses_badge()


func set_active(value: bool) -> void:
	active = value
	_apply_styles()
	queue_redraw()


func _draw() -> void:
	_sync_disabled_visual()
	if SkillIcons.has_icon(skill_id):
		return
	var side := _side()
	var inset := side * ICON_INSET_RATIO
	var extent := side * ICON_EXTENT_RATIO
	Icons.draw(
		self,
		icon_name,
		Rect2(inset, inset, extent, extent),
		_icon_color(),
		ICON_STROKE,
	)


func _icon_color() -> Color:
	if disabled:
		return UITheme.color("color-text-muted")
	if active:
		return UITheme.color("color-info")
	return UITheme.color("color-text")


## 禁用时整枚按钮压暗；由 `_draw` 前同步，避免依赖原生属性变更信号。
func _sync_disabled_visual() -> void:
	var target := (
		UITheme.alpha("color-white", UITheme.opacity("opacity-dim"))
		if disabled
		else UITheme.color("color-white")
	)
	if modulate != target:
		modulate = target


func _apply_styles() -> void:
	for state: Variant in ["normal", "hover", "pressed", "focus", "disabled"]:
		var box := UITheme.button_style("slot", state)
		if active and (state == "normal" or state == "hover"):
			box.border_color = UITheme.color("color-info")
			box.bg_color = UITheme.alpha("color-info", 0.12)
		add_theme_stylebox_override(state, box)


func _refresh_cost_badge() -> void:
	if _cost_badge == null:
		return
	_cost_badge.text = str(cost) if cost >= 0 else ""
	_cost_badge.visible = cost >= 0


## 默认 1 次不显示；0 次与 2 次以上显示数字。
func _refresh_uses_badge() -> void:
	if _uses_badge == null:
		return
	_uses_badge.text = str(uses)
	_uses_badge.visible = uses_visible and uses != 1


## `solid` 为真时铺不透明底色与 1px 金边，费用角标走这一档；
## 次数角标保持半透明底，避免两枚角标抢同一层注意力。
func _make_badge(
	node_name: String,
	background: Color,
	text_color: Color,
	right_side: bool,
	solid := false,
) -> Label:
	# 角标跟按钮一起放大；放大后的角标换用更大字号，避免数字缩在角落里。
	var badge_side := _badge_side()
	var badge_font := UITheme.font_size("font-micro")
	if badge_side >= 24.0:
		badge_font = UITheme.font_size("font-body")
	elif badge_side >= 20.0:
		badge_font = UITheme.font_size("font-body-sm")
	elif badge_side >= 18.0:
		badge_font = UITheme.font_size("font-caption")
	var badge := UIControls.label("", badge_font, false)
	badge.name = node_name
	badge.mouse_filter = Control.MOUSE_FILTER_IGNORE
	badge.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	badge.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	badge.add_theme_color_override("font_color", text_color)
	var box := StyleBoxFlat.new()
	if solid:
		# 费用角标要压过图标本身：纯亮金底、深色数字与深色描边，不再叠会压暗底色的框体材质。
		box.bg_color = background
		box.border_color = UITheme.color("color-bg")
		box.set_border_width_all(2)
		box.set_corner_radius_all(UITheme.radius("radius-md"))
	else:
		# 徽标是数字表面：底色压到下层的数字底板之上，底色只保留变体色相。
		box.bg_color = UITheme.fade(background, 0.35)
		box.border_color = UITheme.color("color-transparent")
		box.set_corner_radius_all(UITheme.radius("radius-sm"))
	box.set_content_margin_all(0)
	badge.add_theme_stylebox_override("normal", box)
	if not solid:
		FrameMaterial.apply(badge, FrameMaterial.Style.BEVEL, {
			"tint": UITheme.color("color-accent"),
			"surface": true,
		})
	add_child(badge)
	_layout_badge(badge, right_side)
	return badge


func _layout_badges() -> void:
	if _cost_badge != null:
		_layout_badge(_cost_badge, true)
	if _uses_badge != null:
		_layout_badge(_uses_badge, false)


func _layout_badge(badge: Label, right_side: bool) -> void:
	var badge_side := _badge_side()
	var inset := _badge_inset()
	badge.custom_minimum_size = Vector2(badge_side, badge_side)
	badge.size = Vector2(badge_side, badge_side)
	if right_side:
		badge.set_anchors_preset(Control.PRESET_TOP_RIGHT)
		badge.offset_left = -inset - badge_side
		badge.offset_right = -inset
	else:
		badge.set_anchors_preset(Control.PRESET_TOP_LEFT)
		badge.offset_left = inset
		badge.offset_right = inset + badge_side
	badge.offset_top = inset
	badge.offset_bottom = inset + badge_side
