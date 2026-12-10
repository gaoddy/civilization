class_name BoardAbilityBadge
extends Button
## 棋盘随从主动技能角标：金色费用牌与剩余次数牌并排，只发出继承的 `pressed` / `button_down`。
##
## 可用性、费用与次数一律由页面按服务端 `abilities` 注入；本控件不判断规则、
## 不构造意图。无障碍名取技能名称与文本，缺省时留空，不泄露内部技能 id。
## 费用牌复用共享圆形角标 `CornerBadge` 的费用变体，与英雄技能按钮的费用角标同款。

## 所属随从实例 id，与 `SellMinion` 的 `minionId` 一致。
var minion_id := ""
var skill_id := ""
var cost := 0
var uses_left := 0

## 服务端判定可用且当前阶段允许操作；false 时置灰且不响应点击。
var can_use := true:
	set(value):
		can_use = value
		_sync_enabled()

var _cost_plate: CornerBadge = null
var _uses_label: Label = null
## 可选外圈：主动技能可用时呼吸，不可用时收起。
var _rim: SelectableRim = null


func _init() -> void:
	name = "MinionAbility"
	focus_mode = Control.FOCUS_NONE
	mouse_filter = Control.MOUSE_FILTER_STOP
	custom_minimum_size = Vector2(0, UITheme.hit_small())
	_apply_styles()
	_build_plates()
	_rim = GameSelectableRim.attach(self, {"radius": UITheme.radius("radius-sm")})
	resized.connect(_layout_plates)
	_sync_enabled()


## 按注入字段刷新牌面、无障碍名与可用状态；尺寸由调用方按卡片空间设置。
func refresh() -> void:
	_cost_plate.set_cost(cost)
	# 次数文案表控制乘号字形；费用只以牌面数字表达。
	_uses_label.text = TranslationServer.translate("ui.game.minion_ability.uses") % uses_left
	accessibility_name = _skill_text()
	_sync_enabled()
	_layout_plates()


func _sync_enabled() -> void:
	disabled = not can_use
	if _rim != null:
		_rim.set_available(can_use)
	# 牌面是子节点，不随按钮的禁用样式变化；整枚压暗，与图标按钮的禁用表现一致。
	var tint := (
		UITheme.alpha("color-white", UITheme.opacity("opacity-dim"))
		if disabled
		else UITheme.color("color-white")
	)
	if _cost_plate != null:
		_cost_plate.modulate = tint
	if _uses_label != null:
		_uses_label.modulate = tint


func _skill_text() -> String:
	var info := CardDB.skill_info(skill_id)
	var parts: Array[String] = []
	var display_name := str(info.get("name", ""))
	var body := str(info.get("text", ""))
	if display_name != "":
		parts.append(display_name)
	if body != "":
		parts.append(body)
	return "\n".join(parts)


## 费用牌与次数牌：费用沿左侧、次数沿右侧，均垂直居中，按钮框保持可点击区。
func _build_plates() -> void:
	_cost_plate = CornerBadge.cost(
		"",
		UITheme.font_size("font-micro"),
		"AbilityCost",
		"AbilityCost",
	)
	add_child(_cost_plate)

	_uses_label = UIControls.label("", UITheme.font_size("font-micro"), false)
	_uses_label.name = "AbilityUses"
	_uses_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_uses_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_uses_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_uses_label.add_theme_color_override("font_color", UITheme.color("color-text"))
	var box := StyleBoxFlat.new()
	box.bg_color = UITheme.fade(UITheme.color("color-surface-sunken"), 0.35)
	box.border_color = UITheme.color("color-transparent")
	box.set_corner_radius_all(UITheme.radius("radius-sm"))
	box.set_content_margin_all(UITheme.space("space-2xs"))
	_uses_label.add_theme_stylebox_override("normal", box)
	add_child(_uses_label)


## 费用牌按按钮短边缩放，次数牌跟同一档字号；按钮被压矮时仍保持两枚牌完整。
func _layout_plates() -> void:
	if _cost_plate == null or _uses_label == null:
		return
	var padding := UITheme.space("space-2xs")
	var plate_side := clampf(size.y - UITheme.space("space-xs"), 12.0, 20.0)
	_cost_plate.fit_side(plate_side)
	_cost_plate.place(CornerBadge.Slot.LEFT_CENTER, padding)

	var uses_font := maxi(UITheme.font_size("font-micro"), CornerBadge.font_for_side(plate_side) - 2)
	_uses_label.add_theme_font_size_override("font_size", uses_font)
	_uses_label.reset_size()
	var minimum := _uses_label.get_combined_minimum_size()
	_uses_label.size = minimum
	_uses_label.position = Vector2(
		maxf(padding, size.x - padding - minimum.x),
		(size.y - minimum.y) * 0.5,
	)


## 角标沿用紧凑按钮样式，强调色描边表示可发动的主动技能。
func _apply_styles() -> void:
	for state: Variant in ["normal", "hover", "pressed", "focus", "disabled"]:
		var box := UITheme.button_style("slot", state)
		box.set_content_margin_all(UITheme.space("space-2xs"))
		box.content_margin_left = UITheme.space("space-xs")
		box.content_margin_right = UITheme.space("space-xs")
		box.set_corner_radius_all(UITheme.radius("radius-sm"))
		if state == "normal" or state == "hover":
			box.bg_color = UITheme.alpha("color-accent", 0.18)
			box.border_color = UITheme.color("color-accent-strong")
		elif state == "pressed":
			box.bg_color = UITheme.alpha("color-accent", 0.3)
			box.border_color = UITheme.color("color-accent")
		elif state == "focus":
			box.border_color = UITheme.color("color-accent")
		add_theme_stylebox_override(state, box)
