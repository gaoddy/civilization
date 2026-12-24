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

## 不可购买提示的停留时长（秒）；新的拖拽拒绝会重新计时。
const BUY_HINT_SECONDS := 1.4

var mode := Mode.RECRUIT

var _turn_text := ""
var _deadline := ""
var _phase := ""
var _recruited := false
var _end_text := ""
var _end_flippable := false
var _end_enabled := false

var _turn_badge: GameTurnBadge = null
var _status: GameStatus = null
var _gold_pill: RiverGoldPill = null
var _hint_label: Label = null
var _hint_timer: Timer = null
var _gold_visible := true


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


func _build_recruit(layout: Control) -> void:
	_turn_badge = GameTurnBadge.new("RecruitTurnBadge", "RecruitTurnLabel")
	layout.add_child(_turn_badge)

	_status = GameStatus.new(
		"RecruitCountdownFlip", "RecruitTimerLabel", "RecruitEndButton", "accent"
	)
	_status.set_countdown_text("—")
	_status.end_recruit_pressed.connect(func() -> void: end_recruit_pressed.emit())
	layout.add_child(_status)

	_gold_pill = RiverGoldPill.new()
	_center_gold_pill(_gold_pill)
	layout.add_child(_gold_pill)

	# 不可购买提示落在河道中央，与金币胶囊同位；提示期间金币胶囊让位。
	var hint_center := CenterContainer.new()
	hint_center.name = "BuyHintCenter"
	hint_center.set_anchors_preset(Control.PRESET_FULL_RECT)
	hint_center.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layout.add_child(hint_center)
	_hint_label = UIControls.pill_label("", "danger", "font-title")
	_hint_label.name = "BuyHint"
	_hint_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_hint_label.visible = false
	var hint_box := _hint_label.get_theme_stylebox("normal").duplicate() as StyleBoxFlat
	if hint_box != null:
		hint_box.content_margin_left = UITheme.space("space-2xl")
		hint_box.content_margin_right = UITheme.space("space-2xl")
		hint_box.content_margin_top = UITheme.space("space-xs")
		hint_box.content_margin_bottom = UITheme.space("space-xs")
		_hint_label.add_theme_stylebox_override("normal", hint_box)
	hint_center.add_child(_hint_label)
	_hint_timer = Timer.new()
	_hint_timer.name = "BuyHintTimer"
	_hint_timer.one_shot = true
	_hint_timer.wait_time = BUY_HINT_SECONDS
	_hint_timer.timeout.connect(hide_buy_hint)
	add_child(_hint_timer)


func _build_combat(layout: Control) -> void:
	_turn_badge = GameTurnBadge.new("CombatTurnBadge", "CombatTurnLabel")
	layout.add_child(_turn_badge)

	_status = GameStatus.new(
		"CombatStatusBlock", "CombatStatusPill", "CombatEndButton", "info"
	)
	_status.set_combat(tr("ui.game.side_panel.combat"))
	layout.add_child(_status)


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
	hide_buy_hint()
	# `MSG_PHASE_CHANGED` 先更新 `GameStore.deadline`，此时 `view.phaseDeadline`
	# 仍是上一阶段的旧值；因此以 `GameStore.deadline` 为准，视图字段仅作回退。
	_phase = state.phase
	var view_deadline := str(state.view.get("phaseDeadline", ""))
	_deadline = GameStore.deadline if GameStore.deadline != "" else view_deadline
	_recruited = state.recruited
	_turn_text = tr("ui.game.side_panel.turn") % int(state.view.get("turn", GameStore.turn))
	_turn_badge.set_text(_turn_text)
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
	_gold_visible = not state.self_eliminated()
	_sync_gold_visibility()


## 河道中央浮出不可购买原因；期间金币胶囊让位，超时后自动恢复。
func show_buy_hint(reason: String) -> void:
	if _hint_label == null:
		return
	_hint_label.text = UIWording.error_text(reason)
	_hint_label.visible = true
	_sync_gold_visibility()
	_hint_timer.start()


## 收起不可购买原因并恢复金币胶囊。
func hide_buy_hint() -> void:
	if _hint_label == null:
		return
	_hint_label.visible = false
	if _hint_timer != null:
		_hint_timer.stop()
	_sync_gold_visibility()


func _sync_gold_visibility() -> void:
	if _gold_pill == null:
		return
	var hint_visible := _hint_label != null and _hint_label.visible
	_gold_pill.visible = _gold_visible and not hint_visible


func _refresh_recruit(state: GameUiState) -> void:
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


func _refresh_combat() -> void:
	_status.set_combat(tr("ui.game.side_panel.combat"))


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
