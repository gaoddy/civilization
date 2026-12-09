class_name GameHeroRow
extends Control
## 英雄行：高 84，英雄卡固定在横向正中，被动技能标记与全部主动技能在右侧同一排。
##
## 中间英雄卡不随技能数量偏移；只发技能按钮信号（带技能 id），是否可点由
## `refresh(state)` 按页面门控决定。被动技能只按英雄卡展示，不参与交互、不置灰，
## 也不发信号。`present_readonly()` 复用同一布局只读展示对手英雄与技能，
## 不显示其他身份信息。技能悬停详情由注入的 `detail` 层承担。

## 技能按钮被点按：参数为该技能的 id。
signal hero_power_pressed(skill_id: String)
## 技能按钮按下：页面据此判断是否需要进入瞄准；抬起仍由 `pressed` 或瞄准层处理。
signal hero_power_down(skill_id: String)

## 悬停详情层，由对局页注入；英雄卡、主动与被动技能悬停时登记。
var detail: DetailLayer = null:
	set(value):
		detail = value
		_track_skills()

var _body: CenteredActionRow
var _hero_card: GameHeroCard
var _meta: HBoxContainer
var _passives: HBoxContainer
var _passive_chips: Dictionary = {}
var _powers: HBoxContainer
var _power_buttons: Dictionary = {}
var _eliminated_label: Label


func _init() -> void:
	name = "HeroRow"
	custom_minimum_size = Vector2(0, UITheme.stage_metric("hero-row-height"))
	mouse_filter = Control.MOUSE_FILTER_IGNORE

	_body = CenteredActionRow.new(UITheme.space("space-md"))
	_body.name = "HeroRowBody"
	add_child(_body)
	_body.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)

	_hero_card = GameHeroCard.new()
	_hero_card.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_body.set_center_slot(_hero_card)

	_meta = HBoxContainer.new()
	_meta.name = "HeroMeta"
	_meta.custom_minimum_size = Vector2(0, UITheme.stage_metric("hero-meta-row-height"))
	_meta.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	_meta.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_meta.add_theme_constant_override("separation", UITheme.space("space-xs"))
	_body.set_right_slot(_meta)

	_passives = HBoxContainer.new()
	_passives.name = "HeroPassives"
	_passives.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_passives.add_theme_constant_override("separation", UITheme.space("space-2xs"))
	_meta.add_child(_passives)

	_powers = HBoxContainer.new()
	_powers.name = "HeroPowers"
	_powers.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	_powers.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_powers.add_theme_constant_override("separation", UITheme.space("space-xs"))
	_meta.add_child(_powers)

	_eliminated_label = UIControls.label(tr("ui.game.side_panel.eliminated"), UITheme.font_size("font-body-sm"), false)
	_eliminated_label.name = "EliminatedLabel"
	_eliminated_label.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_eliminated_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_eliminated_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_eliminated_label.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	_eliminated_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_eliminated_label.visible = false
	add_child(_eliminated_label)


func refresh(state: GameUiState) -> void:
	var self_state := state.self_state
	var hero_id := CardText.optional_text(self_state.get("heroCardId"))
	_hero_card.refresh(
		hero_id,
		int(self_state.get("hp", 0)),
		state.hp_cap,
	)
	if hero_id != "" and _has_detail():
		detail.track(_hero_card, {"detail_kind": "hero", "heroId": hero_id})

	var eliminated := state.self_eliminated()
	_hero_card.visible = not eliminated
	_meta.visible = not eliminated
	_eliminated_label.visible = eliminated
	_sync_passive_chips(hero_id)
	_track_passives()
	_refresh_powers(state, eliminated)
	_body.relayout()


## 只读展示某位玩家的英雄与技能：战斗阶段顶部对手行使用，与自己英雄行同布局。
##
## 对手的技能次数与可用性不在视图里，主动技能按英雄卡静态技能表推出并全部置灰；
## 不显示名字、名次、血量条等身份信息，生命只落在英雄卡的生命牌上。
func present_readonly(hero_id: String, hp: int, hp_cap: int) -> void:
	_hero_card.refresh(hero_id, hp, hp_cap)
	_hero_card.visible = true
	_meta.visible = true
	_eliminated_label.visible = false
	if hero_id != "" and _has_detail():
		detail.track(_hero_card, {"detail_kind": "hero", "heroId": hero_id})
	_sync_passive_chips(hero_id)
	_track_passives()
	_refresh_powers_readonly(_active_skill_ids(hero_id))
	_body.relayout()


## 技能按钮的全局矩形：瞄准弧线的起点；未知技能返回空矩形。
func power_rect(skill_id: String) -> Rect2:
	var button: Control = _power_buttons.get(skill_id)
	return button.get_global_rect() if button != null else Rect2()


## 英雄卡：战斗结束对冲演出的我方来源；淘汰隐藏时返回 null。
func hero_card() -> Control:
	if _hero_card == null or not _hero_card.visible:
		return null
	return _hero_card


func _has_detail() -> bool:
	return detail != null and is_instance_valid(detail)


func _refresh_powers(state: GameUiState, eliminated: bool) -> void:
	var powers: Array = state.self_state.get("heroPowers", [])
	_sync_power_buttons(powers)
	var blocked := (
		state.phase != Protocol.PHASE_RECRUIT
		or state.stale
		or state.expired
		or state.target_pending
	)
	for power: Variant in powers:
		if not (power is Dictionary):
			continue
		var skill_id := CardText.optional_text(power.get("skillId"))
		var button: GameIconButton = _power_buttons.get(skill_id)
		if button == null:
			continue
		var uses := int(power.get("usesLeft", 0))
		var cost := CardDB.skill_cost(skill_id)
		button.visible = not eliminated
		button.set_cost(cost)
		button.set_uses(uses)
		button.disabled = blocked or not bool(power.get("canUse", false))
		button.set_active(false)
		var lines := PackedStringArray([
			CardDB.skill_name(skill_id),
			tr("ui.game.side_panel.hero_power_uses") % uses,
		])
		if cost >= 0:
			lines.append(tr("ui.game.detail.cost_value") % cost)
		var voyage_remaining: Variant = power.get("voyageRemaining")
		if voyage_remaining != null:
			lines.append(tr("ui.game.side_panel.voyage_status") % [
				int(voyage_remaining), int(power.get("voyagePending", 0)),
			])
		var reason: Variant = power.get("disabledReason")
		if reason != null:
			lines.append(UIWording.error_text(str(reason)))
		button.tooltip_text = "" if _has_detail() else "\n".join(lines)
		if _has_detail():
			detail.track(button, {
				"detail_kind": "skill",
				"skillId": skill_id,
				"usesLeft": uses,
				"disabledReason": reason,
			})


## 按英雄卡的被动技能顺序保持标记集合；英雄变化时重建。
func _sync_passive_chips(hero_id: String) -> void:
	var ids := PackedStringArray()
	for raw_id: Variant in CardDB.hero(hero_id).get("skills", []):
		var skill_id := str(raw_id)
		var skill := CardDB.skill(skill_id)
		if skill.is_empty() or skill.get("cost") != null:
			continue
		ids.append(skill_id)
	var current := PackedStringArray()
	for skill_id: Variant in _passive_chips:
		current.append(skill_id)
	if current == ids:
		return
	for chip: Variant in _passive_chips.values():
		_passives.remove_child(chip)
		chip.queue_free()
	_passive_chips.clear()
	for index in ids.size():
		var skill_id := ids[index]
		var chip := PassiveSkillChip.new()
		chip.name = "HeroPassive%d" % index
		chip.skill_id = skill_id
		chip.tooltip_text = "" if _has_detail() else _passive_tooltip(skill_id)
		_passives.add_child(chip)
		_passive_chips[skill_id] = chip


## 被动技能登记：详情层存在时全部被动技能按技能详情展示。
func _track_passives() -> void:
	if not _has_detail():
		return
	for skill_id: Variant in _passive_chips:
		detail.track(_passive_chips[skill_id], {
			"detail_kind": "skill",
			"skillId": str(skill_id),
		})


## 详情层晚于节点注入时补登记已有技能，并把原生 tooltip 让给详情层。
func _track_skills() -> void:
	if not _has_detail():
		return
	for chip: Variant in _passive_chips.values():
		chip.tooltip_text = ""
	_track_passives()
	for skill_id: Variant in _power_buttons:
		var button: GameIconButton = _power_buttons[skill_id]
		button.tooltip_text = ""
		detail.track(button, {
			"detail_kind": "skill",
			"skillId": str(skill_id),
		})


## 被动技能悬停文案：先标明被动，再给名称与完整效果。
func _passive_tooltip(skill_id: String) -> String:
	var label := tr("ui.game.side_panel.passive_skill")
	var skill_title := CardDB.skill_name(skill_id)
	var lines := PackedStringArray([
		label if skill_title == "" else "%s：%s" % [label, skill_title],
	])
	var key := "skill.%s.text" % skill_id
	var text := tr(key)
	if text != key:
		lines.append(text)
	return "\n".join(lines)


## 英雄卡上的主动技能 id：按 `skills` 顺序取 `cost` 非 null 的条目。
func _active_skill_ids(hero_id: String) -> PackedStringArray:
	var ids := PackedStringArray()
	for raw_id: Variant in CardDB.hero(hero_id).get("skills", []):
		var skill_id := str(raw_id)
		var skill := CardDB.skill(skill_id)
		if skill.is_empty() or skill.get("cost") == null:
			continue
		ids.append(skill_id)
	return ids


## 只读技能列：按 id 保持按钮集合，全部置灰、不接信号、不显示剩余次数。
func _refresh_powers_readonly(ids: PackedStringArray) -> void:
	_sync_power_button_ids(ids, false)
	for skill_id in ids:
		var button: GameIconButton = _power_buttons.get(skill_id)
		if button == null:
			continue
		var cost := CardDB.skill_cost(skill_id)
		button.visible = true
		button.set_cost(cost)
		button.set_uses(1)
		button.uses_visible = false
		button.disabled = true
		button.set_active(false)
		var lines := PackedStringArray([CardDB.skill_name(skill_id)])
		if cost >= 0:
			lines.append(tr("ui.game.detail.cost_value") % cost)
		button.tooltip_text = "" if _has_detail() else "\n".join(lines)
		if _has_detail():
			detail.track(button, {"detail_kind": "skill", "skillId": skill_id})


## 按视图中主动技能的 id 与顺序保持按钮集合；列表变化时重建。
func _sync_power_buttons(powers: Array) -> void:
	var ids := PackedStringArray()
	for power: Variant in powers:
		if not (power is Dictionary):
			continue
		var skill_id := CardText.optional_text(power.get("skillId"))
		if skill_id != "":
			ids.append(skill_id)
	_sync_power_button_ids(ids, true)


## 按技能 id 保持按钮集合；只读行不连接信号，避免误发意图。
func _sync_power_button_ids(ids: PackedStringArray, interactive: bool) -> void:
	var current := PackedStringArray()
	for skill_id: Variant in _power_buttons:
		current.append(skill_id)
	if current == ids:
		return
	for button: Variant in _power_buttons.values():
		_powers.remove_child(button)
		button.queue_free()
	_power_buttons.clear()
	for index in ids.size():
		var skill_id := ids[index]
		var button := GameIconButton.new("hero_power", "HeroPower%d" % index)
		button.name = "HeroPowerButton%d" % index
		button.skill_id = skill_id
		button.uses_visible = true
		button.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
		if interactive:
			button.pressed.connect(func() -> void: hero_power_pressed.emit(skill_id))
			button.button_down.connect(func() -> void: hero_power_down.emit(skill_id))
		_powers.add_child(button)
		_power_buttons[skill_id] = button
		_body.relayout()


## 被动技能标记：与主动技能按钮同尺寸、同框体的静态图标格，只提供悬停详情，
## 不发信号、不置灰、不显示费用与次数角标。位图铺满格子并按圆角裁切，矢量图标比例同 `GameIconButton`。
class PassiveSkillChip extends Control:
	const ICON_INSET_RATIO := 0.25
	const ICON_EXTENT_RATIO := 0.5
	const ICON_STROKE := 2.0

	var skill_id := "":
		set(value):
			skill_id = value
			_sync_icon()
	var _box: StyleBoxFlat
	var _icon_clip: Panel
	var _icon_art: TextureRect

	func _init() -> void:
		var side := float(UITheme.stage_metric("shop-icon-size"))
		custom_minimum_size = Vector2(side, side)
		size = Vector2(side, side)
		mouse_filter = Control.MOUSE_FILTER_STOP
		focus_mode = Control.FOCUS_NONE
		_box = UITheme.button_style("slot", "normal")
		_icon_clip = Panel.new()
		_icon_clip.name = "IconClip"
		_icon_clip.mouse_filter = Control.MOUSE_FILTER_IGNORE
		_icon_clip.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		# 面板自身的圆角绘制就是子节点的裁切遮罩，位图不会露出方角。
		_icon_clip.clip_children = CanvasItem.CLIP_CHILDREN_AND_DRAW
		_icon_clip.add_theme_stylebox_override("panel", _box)
		_icon_art = TextureRect.new()
		_icon_art.name = "IconArt"
		_icon_art.mouse_filter = Control.MOUSE_FILTER_IGNORE
		_icon_art.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		_icon_art.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		_icon_art.stretch_mode = TextureRect.STRETCH_SCALE
		_icon_clip.add_child(_icon_art)
		_icon_clip.visible = false
		add_child(_icon_clip)
		FrameMaterial.apply(self, FrameMaterial.Style.BEVEL, {"guide": false})
		FrameMaterial.set_guide_preference(self, false)
		queue_redraw()

	func _sync_icon() -> void:
		if _icon_art == null:
			return
		var texture := SkillIcons.texture(skill_id)
		_icon_art.texture = texture
		if _icon_clip != null:
			_icon_clip.visible = texture != null
		queue_redraw()

	func _draw() -> void:
		if SkillIcons.has_icon(skill_id):
			return
		draw_style_box(_box, Rect2(Vector2.ZERO, size))
		var side := minf(size.x, size.y)
		var inset := side * ICON_INSET_RATIO
		var extent := side * ICON_EXTENT_RATIO
		Icons.draw(
			self,
			"passive_skill",
			Rect2(inset, inset, extent, extent),
			UITheme.color("color-text"),
			ICON_STROKE,
		)
