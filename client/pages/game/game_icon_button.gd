class_name GameIconButton
extends Button
## 图标按钮：边长取 `shop-icon-size`（桌面 56、手机 48）；有 `skill_id` 位图时铺满按钮，
## 否则由 `Icons` 绘制通用图标。费用角标是圆心落在按钮顶部中央边线上的金色圆牌，
## 剩余次数角标落在图标区左上角。
##
## 只发出继承的 `pressed` 信号，不构造意图；无障碍名由调用方设置 `accessibility_name`。

## 图标区按 40 基准下的 10 / 20 等比缩放；角标取按钮边长的约 3/8（面积约 1/7），
## 在 iPad 等大画布上也不会占掉近四分之一按钮，同时保住费用数字的可读性。
const ICON_INSET_RATIO := 0.25
const ICON_EXTENT_RATIO := 0.5
const BADGE_SIZE_RATIO := 0.375
## 角标落点：费用角标压在顶部中央边线上，次数角标收在图标区左上角。
enum BadgeSlot { TOP_CENTER_EDGE, TOP_LEFT }
## 次数角标在图标区内的内收量。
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
## 资源包 HUD 图标文件名：没有技能位图时在图标区铺包内贴图。
var pack_icon := "":
	set(value):
		pack_icon = value
		_sync_icon()
## 是否用包内边框贴图替代 `FrameMaterial`；商店操作按钮打开，英雄技能按钮保持原框。
var pack_frame := false
var cost := -1
var uses := 1
var uses_visible := false:
	set(value):
		uses_visible = value
		_refresh_uses_badge()
var active := false

var _cost_badge: StatPlate = null
var _uses_badge: Label = null
var _icon_clip: Panel = null
var _icon_art: TextureRect = null
var _pack_art: TextureRect = null


func _init(
	icon_name := "",
	badge_prefix := "",
	show_cost := true,
	pack_icon_name := "",
	with_pack_frame := false,
) -> void:
	self.icon_name = icon_name
	self.pack_icon = pack_icon_name
	self.pack_frame = with_pack_frame
	var side := UITheme.stage_metric("shop-icon-size")
	custom_minimum_size = Vector2(side, side)
	size = Vector2(side, side)
	focus_mode = Control.FOCUS_ALL
	text = ""
	_apply_styles()
	_build_icon_layer()
	# 图标按钮自带框体材质：商店操作与英雄技能共用同一套边框，
	# 动态重建的技能按钮在创建时就有边框；对局页内图标按钮不参与引导流光。
	# 商店操作按钮改用资源包边框贴图时，贴图层替代框体材质。
	if not (pack_frame and GamePackArt.apply_frame(self)):
		FrameMaterial.apply(self, FrameMaterial.Style.BEVEL, {"guide": false})
	FrameMaterial.set_guide_preference(self, false)
	if show_cost:
		# 费用是按钮上最需要先读到的信息：金色圆牌、白色数字，圆心压在顶部边线上，
		# 像钉在框上的一枚代币。牌面由共享数值牌 `StatPlate.COST` 绘制。
		_cost_badge = StatPlate.create(
			StatPlate.COST,
			"",
			UITheme.font_size("font-micro"),
			badge_prefix + "CostValue",
		)
		_cost_badge.name = badge_prefix + "CostBadge"
		# 框体材质会把自己提到子节点末尾；费用牌压在顶部边线上，必须比框体更高一层，
		# 否则探出按钮边角的部分会被描边与内阴影切出暗边。
		_cost_badge.z_index = 1
		add_child(_cost_badge)
		_layout_badge(_cost_badge, BadgeSlot.TOP_CENTER_EDGE)
	_uses_badge = _make_badge(
		badge_prefix + "UsesBadge",
		UITheme.color("color-surface-sunken"),
		UITheme.color("color-text"),
		BadgeSlot.TOP_LEFT,
	)
	resized.connect(_layout_badges)
	resized.connect(_layout_pack_art)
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

	# 包内图标画在图标区里侧，不铺满按钮，避免压住按钮自身的边框。
	_pack_art = TextureRect.new()
	_pack_art.name = "PackIcon"
	_pack_art.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_pack_art.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	_pack_art.stretch_mode = TextureRect.STRETCH_SCALE
	_pack_art.visible = false
	add_child(_pack_art)


func _sync_icon() -> void:
	if _icon_art == null:
		return
	var skill_texture := SkillIcons.texture(skill_id)
	_icon_art.texture = skill_texture
	if _icon_clip != null:
		_icon_clip.visible = skill_texture != null
	var pack_texture: Texture2D = null
	if skill_texture == null and pack_icon != "":
		pack_texture = GamePackArt.texture(pack_icon)
	if _pack_art != null:
		_pack_art.texture = pack_texture
		_pack_art.visible = pack_texture != null
		_layout_pack_art()
	queue_redraw()


## 包内图标落在图标区：与矢量图标同一条内收比例，不铺满按钮。
func _layout_pack_art() -> void:
	if _pack_art == null:
		return
	var side := _side()
	var inset := side * ICON_INSET_RATIO
	var extent := side * ICON_EXTENT_RATIO
	_pack_art.position = Vector2(inset, inset)
	_pack_art.size = Vector2(extent, extent)


## 位图铺满后按钮按下的底色变化被盖住，用同一压暗比例直接作用在位图上。
func _set_icon_pressed(pressed: bool) -> void:
	var tint := (
		UITheme.color("color-white").darkened(ICON_PRESS_DIM)
		if pressed
		else UITheme.color("color-white")
	)
	if _icon_art != null:
		_icon_art.modulate = tint
	if _pack_art != null:
		_pack_art.modulate = tint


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
	if _pack_art != null and _pack_art.visible:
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
	_cost_badge.visible = cost >= 0
	_cost_badge.set_text(str(cost) if cost >= 0 else "")


## 默认 1 次不显示；0 次与 2 次以上显示数字。
func _refresh_uses_badge() -> void:
	if _uses_badge == null:
		return
	_uses_badge.text = str(uses)
	_uses_badge.visible = uses_visible and uses != 1


## 次数角标：半透明底、圆角小牌，避免与费用金圆抢同一层注意力。
func _make_badge(
	node_name: String,
	background: Color,
	text_color: Color,
	slot: BadgeSlot,
) -> Label:
	# 角标跟按钮一起放大；放大后的角标换用更大字号，避免数字缩在角落里。
	var badge_side := _badge_side()
	var badge_font := _badge_font_size(badge_side)
	var badge := UIControls.label("", badge_font, false)
	badge.name = node_name
	# 与费用牌一致：角标整体压在框体材质之上，不被边框切边。
	badge.z_index = 1
	badge.mouse_filter = Control.MOUSE_FILTER_IGNORE
	badge.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	badge.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	badge.add_theme_color_override("font_color", text_color)
	var box := StyleBoxFlat.new()
	# 徽标是数字表面：底色压到下层的数字底板之上，底色只保留变体色相。
	box.bg_color = UITheme.fade(background, 0.35)
	box.border_color = UITheme.color("color-transparent")
	box.set_corner_radius_all(UITheme.radius("radius-sm"))
	box.set_content_margin_all(0)
	badge.add_theme_stylebox_override("normal", box)
	FrameMaterial.apply(badge, FrameMaterial.Style.BEVEL, {
		"tint": UITheme.color("color-accent"),
		"surface": true,
	})
	add_child(badge)
	_layout_badge(badge, slot)
	return badge


## 角标字号档位：边长越大字号越大，费用牌与次数角标共用。
static func _badge_font_size(badge_side: float) -> int:
	if badge_side >= 24.0:
		return UITheme.font_size("font-body")
	if badge_side >= 20.0:
		return UITheme.font_size("font-body-sm")
	if badge_side >= 18.0:
		return UITheme.font_size("font-caption")
	return UITheme.font_size("font-micro")


func _layout_badges() -> void:
	if _cost_badge != null:
		_layout_badge(_cost_badge, BadgeSlot.TOP_CENTER_EDGE)
	if _uses_badge != null:
		_layout_badge(_uses_badge, BadgeSlot.TOP_LEFT)


func _layout_badge(badge: Control, slot: BadgeSlot) -> void:
	var badge_side := _badge_side()
	var inset := _badge_inset()
	if badge is StatPlate:
		# 费用牌按按钮实际边长重设牌面与字号，圆仍由组件按边长取半径绘制。
		(badge as StatPlate).set_plate_side(badge_side)
		(badge as StatPlate).set_font_size(_badge_font_size(badge_side))
	else:
		badge.custom_minimum_size = Vector2(badge_side, badge_side)
		badge.size = Vector2(badge_side, badge_side)
	if slot == BadgeSlot.TOP_CENTER_EDGE:
		# 圆心落在按钮顶部中央边线上：水平居中，垂直半枚探出框外。
		badge.set_anchors_preset(Control.PRESET_CENTER_TOP)
		badge.offset_left = -badge_side * 0.5
		badge.offset_right = badge_side * 0.5
		badge.offset_top = -badge_side * 0.5
		badge.offset_bottom = badge_side * 0.5
	else:
		badge.set_anchors_preset(Control.PRESET_TOP_LEFT)
		badge.offset_left = inset
		badge.offset_right = inset + badge_side
		badge.offset_top = inset
		badge.offset_bottom = inset + badge_side
