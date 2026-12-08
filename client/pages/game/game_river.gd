class_name GameRiver
extends PanelContainer
## 河道行：高 44（手机 30），位于商店与棋盘之间、双方棋盘之间。
##
## 招募模式：左端剩余金币，中央回合数，右端 `GameStatus` 的倒计时形态（悬停翻成「结束招募」）。
## 战斗模式：左端剩余金币，中央回合数，右端同一组件的「战斗中」形态；胜负由战斗结束的英雄对冲演出承载。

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
var _gold_tile: Label = null


func _init(river_mode := Mode.RECRUIT) -> void:
    mode = river_mode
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
    _turn_label = UIControls.label("", UITheme.font_size("font-body"), false)
    _turn_label.name = "RecruitTurnLabel"
    _turn_label.set_anchors_preset(Control.PRESET_FULL_RECT)
    _turn_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
    _turn_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
    _turn_label.add_theme_color_override("font_color", UITheme.color("color-text-dim"))
    _turn_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
    layout.add_child(_turn_label)

    _status = GameStatus.new(
        "RecruitCountdownFlip", "RecruitTimerLabel", "RecruitEndButton", "accent"
    )
    _status.set_countdown_text("—")
    _status.end_recruit_pressed.connect(func() -> void: end_recruit_pressed.emit())
    layout.add_child(_status)

    _gold_tile = _build_gold(layout, "RecruitGoldTile")


func _build_combat(layout: Control) -> void:
    _combat_turn_label = UIControls.label("", UITheme.font_size("font-display"), false)
    _combat_turn_label.name = "CombatTurnLabel"
    _combat_turn_label.set_anchors_preset(Control.PRESET_FULL_RECT)
    _combat_turn_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
    _combat_turn_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
    _combat_turn_label.add_theme_color_override("font_color", UITheme.color("color-accent"))
    _combat_turn_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
    layout.add_child(_combat_turn_label)

    _status = GameStatus.new(
        "CombatStatusBlock", "CombatStatusPill", "CombatEndButton", "info"
    )
    _status.set_combat(tr("ui.game.side_panel.combat"))
    layout.add_child(_status)

    _gold_tile = _build_gold(layout, "CombatGoldTile")


## 河道左端金币胶囊：两条河道用不同节点名，避免隐藏实例被 `find_child` 命中。
func _build_gold(layout: Control, node_name: String) -> Label:
    var gold := UIControls.pill_label("", "accent", "font-caption")
    gold.name = node_name
    var width := UITheme.stage_metric("river-gold-width")
    var height := UITheme.stage_metric("river-gold-height")
    gold.custom_minimum_size = Vector2(width, height)
    gold.set_anchors_preset(Control.PRESET_CENTER_LEFT)
    gold.offset_left = UITheme.space("space-xs")
    gold.offset_right = UITheme.space("space-xs") + width
    gold.offset_top = -height * 0.5
    gold.offset_bottom = height * 0.5
    gold.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
    gold.mouse_filter = Control.MOUSE_FILTER_IGNORE
    layout.add_child(gold)
    return gold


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
    _refresh_gold(state)
    if mode == Mode.RECRUIT:
        _refresh_recruit(state)
    else:
        _refresh_combat()


## 金币在两条河道都显示；淘汰后只观战，隐藏金币。
func _refresh_gold(state: GameUiState) -> void:
    _gold_tile.text = "%d %s" % [
        int(state.self_state.get("gold", 0)), tr("ui.game.side_panel.gold")
    ]
    _gold_tile.visible = not state.self_eliminated()


func _refresh_recruit(state: GameUiState) -> void:
    _turn_label.text = _turn_text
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
    _combat_turn_label.text = _turn_text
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


func _river_style() -> StyleBoxFlat:
    var box := StyleBoxFlat.new()
    box.bg_color = UITheme.alpha("color-surface-sunken", 0.35)
    box.border_color = UITheme.alpha("color-border", 0.6)
    box.border_width_top = 1
    box.border_width_bottom = 1
    box.set_content_margin_all(0)
    return box
