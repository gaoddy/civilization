class_name GameRiver
extends PanelContainer
## 河道行：高 44（手机 30），位于商店与棋盘之间、双方棋盘之间。
##
## 两种模式的回合数都固定在最左；招募模式在横向中央显示「剩余/上限」金币胶囊，
## 右端是 `GameStatus` 的倒计时形态（悬停翻成「结束招募」）；
## 战斗模式中央留空、不显示金币，右端是同一组件的「战斗中」形态；
## 胜负由战斗结束的英雄对冲演出承载。

enum Mode { RECRUIT, COMBAT }

signal end_recruit_pressed

var mode := Mode.RECRUIT

var _turn_text := ""
var _deadline := ""
var _phase := ""
var _recruited := false
var _end_text := ""
var _end_flippable := false
var _end_enabled := false

var _turn_label: Label = null
var _status: GameStatus = null
var _combat_turn_label: Label = null
var _gold_pill: RiverGoldPill = null
## 回合文字底板：只承担视觉，定位按文字宽度计算，不改标签矩形。
var _turn_badge: PackPlate = null


func _init(river_mode := Mode.RECRUIT) -> void:
	mode = river_mode
	# 只有招募河道有倒计时；战斗河道不定义逐帧逻辑。
	set_process(mode == Mode.RECRUIT)
	name = "RecruitRiver" if mode == Mode.RECRUIT else "CombatRiver"
	custom_minimum_size = Vector2(0, UITheme.stage_metric("river-height"))
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_theme_stylebox_override("panel", _river_style())
	var layout := Control.new()
	layout.name = "RiverLayout"
	layout.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(layout)
	if mode == Mode.RECRUIT:
		_build_recruit(layout)
	else:
		_build_combat(layout)
	resized.connect(_layout_turn_badge)


func _build_recruit(layout: Control) -> void:
	_turn_badge = _build_turn_badge(layout)
	_turn_label = UIControls.label("", _turn_font_size(), false)
	_turn_label.name = "RecruitTurnLabel"
	_align_turn_label(_turn_label)
	_apply_pack_text(_turn_label)
	layout.add_child(_turn_label)

	_status = GameStatus.new(
		"RecruitCountdownFlip", "RecruitTimerLabel", "RecruitEndButton", "accent"
	)
	_status.set_countdown_text("—")
	_status.end_recruit_pressed.connect(func() -> void: end_recruit_pressed.emit())
	layout.add_child(_status)

	_gold_pill = RiverGoldPill.new()
	_center_gold_pill(_gold_pill)
	layout.add_child(_gold_pill)


func _build_combat(layout: Control) -> void:
	_turn_badge = _build_turn_badge(layout)
	_combat_turn_label = UIControls.label("", _turn_font_size(), false)
	_combat_turn_label.name = "CombatTurnLabel"
	_align_turn_label(_combat_turn_label)
	_apply_pack_text(_combat_turn_label)
	layout.add_child(_combat_turn_label)

	_status = GameStatus.new(
		"CombatStatusBlock", "CombatStatusPill", "CombatEndButton", "info"
	)
	_status.set_combat(tr("ui.game.side_panel.combat"))
	layout.add_child(_status)


## 回合底板：有包内贴图才创建；挂在布局里、位于文字之下，鼠标穿透。
func _build_turn_badge(layout: Control) -> PackPlate:
	var loaded := GamePackArt.texture(GamePackArt.TURN_PLATE)
	if loaded == null:
		return null
	var art := PackPlate.new()
	art.name = "TurnBadge"
	art.texture = loaded
	art.set_anchors_preset(Control.PRESET_CENTER_LEFT)
	layout.add_child(art)
	return art


## 底板可用时：文字改成落在该包底板上的颜色，数字换成包内字形字体。
## 数字图集已归一为单色遮罩，颜色仍由 `font_color` 统一决定。
func _apply_pack_text(label: Label) -> void:
	var color := (
		GamePackArt.plate_text_color() if _turn_badge != null
		else UITheme.color("color-text-dim")
	)
	label.add_theme_color_override("font_color", color)
	var digits := GamePackArt.digits_font()
	if digits != null:
		label.add_theme_font_override("font", digits)


## 回合字号：招募与战斗共用，手机取紧凑档。
func _turn_font_size() -> int:
	if ScreenProfile.device_kind() == ScreenProfile.DEVICE_PHONE:
		return UITheme.font_size("font-body-sm")
	return UITheme.font_size("font-body")


## 底板按文字实际宽度收口：标签矩形保持原样，只有视觉层跟随文字。
## 底板尺寸由内容区反推，文字始终落在底板可读区域内，不压住两端装饰。
func _layout_turn_badge() -> void:
	if _turn_badge == null:
		return
	var label := _turn_label if _turn_label != null else _combat_turn_label
	if label == null:
		return
	var font := label.get_theme_font("font")
	var font_size := label.get_theme_font_size("font_size")
	var pad := UITheme.space("space-sm")
	var vpad := 2.0
	var text_width := font.get_string_size(
		label.text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size
	).x
	var content_size := Vector2(text_width + pad * 2.0, float(font_size) + vpad * 2.0)
	var plate_size := GamePackArt.plate_size_for_content(GamePackArt.TURN_PLATE, content_size)
	var origin := GamePackArt.plate_origin_for_content(GamePackArt.TURN_PLATE, plate_size)
	# 内容区左沿对齐文字左沿，内容区中心对齐河道垂直中心。
	var content_left := UITheme.space("space-lg") - pad
	var content_top := (
		UITheme.stage_metric("river-height") * 0.5 - content_size.y * 0.5
	)
	_turn_badge.offset_left = content_left + origin.x
	_turn_badge.offset_right = _turn_badge.offset_left + plate_size.x
	_turn_badge.offset_top = content_top + origin.y - UITheme.stage_metric("river-height") * 0.5
	_turn_badge.offset_bottom = _turn_badge.offset_top + plate_size.y


## 回合数固定贴河道最左，垂直居中；左边距与页面外边距同档。
func _align_turn_label(label: Label) -> void:
	label.set_anchors_preset(Control.PRESET_FULL_RECT)
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_LEFT
	label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	label.offset_left = UITheme.space("space-lg")
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE


## 金币胶囊落在河道横向中央。
func _center_gold_pill(pill: RiverGoldPill) -> void:
	var width := UITheme.stage_metric("river-gold-width")
	var height := UITheme.stage_metric("river-gold-height")
	pill.set_anchors_preset(Control.PRESET_CENTER)
	pill.offset_left = -width * 0.5
	pill.offset_right = width * 0.5
	pill.offset_top = -height * 0.5
	pill.offset_bottom = height * 0.5


func _process(_delta: float) -> void:
	if mode == Mode.RECRUIT:
		_update_countdown()


func refresh(state: GameUiState) -> void:
	# `MSG_PHASE_CHANGED` 先更新 `GameStore.deadline`，此时 `view.phaseDeadline`
	# 仍是上一阶段的旧值；因此以 `GameStore.deadline` 为准，视图字段仅作回退。
	_phase = state.phase
	var view_deadline := str(state.view.get("phaseDeadline", ""))
	_deadline = GameStore.deadline if GameStore.deadline != "" else view_deadline
	_recruited = state.recruited
	_turn_text = tr("ui.game.side_panel.turn") % int(state.view.get("turn", GameStore.turn))
	if mode == Mode.RECRUIT:
		_refresh_recruit(state)
	else:
		_refresh_combat()


## 金币只在招募河道显示；淘汰后只观战，隐藏金币。
func _refresh_gold(state: GameUiState) -> void:
	var gold := int(state.self_state.get("gold", 0))
	# 旧视图缺 `goldCap` 时回退剩余值，避免显示「N/0」。
	var cap := int(state.self_state.get("goldCap", gold))
	_gold_pill.set_amount(gold, cap)
	_gold_pill.visible = not state.self_eliminated()


func _refresh_recruit(state: GameUiState) -> void:
	_turn_label.text = _turn_text
	_refresh_gold(state)
	_end_text = (
		tr("ui.game.side_panel.recruited") if state.recruited else tr("ui.game.side_panel.end_recruit")
	)
	_end_flippable = _phase == Protocol.PHASE_RECRUIT and not state.recruited
	var aff: Dictionary = state.self_state.get("affordances", {})
	_end_enabled = not (
		state.recruited
		or state.stale
		or state.expired
		or state.target_pending
		or not bool(aff.get("canEndRecruit", false))
	)
	_status.set_end_recruit(_end_flippable, _end_enabled, _end_text)
	_update_countdown()
	_layout_turn_badge()


func _refresh_combat() -> void:
	_combat_turn_label.text = _turn_text
	_status.set_combat(tr("ui.game.side_panel.combat"))
	_layout_turn_badge()


## 当前阶段剩余秒数：已成功解析的截止时间返回非负秒数（归零后保持 0），
## 空串或不可解析时才返回 -1，页面据此区分「没有截止时间」与「已过期」。
func seconds_left() -> int:
	if _deadline == "":
		return -1
	var deadline := UIFormat.unix_from_rfc3339(_deadline)
	if deadline <= 0.0:
		return -1
	return maxi(int(ceil(deadline - Time.get_unix_time_from_system())), 0)


func has_deadline() -> bool:
	return _deadline != "" and UIFormat.unix_from_rfc3339(_deadline) > 0.0


func _update_countdown() -> void:
	if _status == null:
		return
	var text := "—"
	if _recruited:
		text = tr("ui.game.side_panel.recruited")
	else:
		var left := seconds_left()
		if left > 0:
			text = tr("ui.game.side_panel.remaining_seconds") % left
		elif left == 0:
			text = tr("ui.game.side_panel.waiting_settle")
	_status.set_countdown_text(text)


func _river_style() -> StyleBox:
	var packed := GamePackArt.plate_style(GamePackArt.RIVER_BAND)
	if packed != null:
		return packed
	var box := StyleBoxFlat.new()
	box.bg_color = UITheme.alpha("color-surface-sunken", 0.35)
	box.border_color = UITheme.alpha("color-border", 0.6)
	box.border_width_top = 1
	box.border_width_bottom = 1
	box.set_content_margin_all(0)
	return box
