extends Node
## 座位栏实验台：单独装载左栏座位列，用来检查座位行外框、悬停状态与名次重排补间。
##
## 入口：
##   make ui-preview SETUP=res://tests/previews/seat_rail_lab.gd FIXTURE=game
## 「重排名次」把名次倒序后刷新，观察整列的位移补间；「演示悬停」给本席座位行挂悬停态。
## 对局页本身不提供触发名次变化的入口，这个实验台是补间的唯一现场入口。

var _rail: GamePlayersRail
var _state: GameUiState
var _reversed := false
var _hovered := false


static func build(_opts: Dictionary = {}) -> Node:
	var root := Control.new()
	root.name = "SeatRailLab"
	root.set_anchors_preset(Control.PRESET_FULL_RECT)
	root.add_child(UIControls.background())

	var margin := MarginContainer.new()
	margin.name = "LabMargin"
	margin.set_anchors_preset(Control.PRESET_FULL_RECT)
	for side: Variant in ["margin_left", "margin_top", "margin_right", "margin_bottom"]:
		margin.add_theme_constant_override(side, 16)
	root.add_child(margin)

	var column := VBoxContainer.new()
	column.name = "LabColumn"
	column.add_theme_constant_override("separation", 12)
	margin.add_child(column)

	var title := UIControls.label("座位栏 · 黄铜倒角", UITheme.font_size("font-title"), false)
	column.add_child(title)

	var rail := GamePlayersRail.new()
	rail.name = "LabRail"
	# 540 高让 8 席解算出桌面实际行边长 64，与对局页左栏一致。
	rail.custom_minimum_size = Vector2(88, 540)
	column.add_child(rail)

	var buttons := HBoxContainer.new()
	buttons.name = "LabButtons"
	buttons.add_theme_constant_override("separation", 12)
	column.add_child(buttons)

	var reorder := UIControls.styled_button("重排名次")
	reorder.name = "ReorderButton"
	buttons.add_child(reorder)

	var hover := UIControls.styled_button("演示悬停")
	hover.name = "HoverButton"
	buttons.add_child(hover)

	var lab := new()
	lab.name = "SeatRailLabController"
	root.add_child(lab)
	lab._rail = rail
	reorder.pressed.connect(lab._on_reorder_pressed)
	hover.pressed.connect(lab._on_hover_pressed)

	# 监听控制器自身入场：父节点入场早于子节点，父节点的 `tree_entered` 回调里还取不到树。
	lab.tree_entered.connect(func() -> void: lab._start(), CONNECT_ONE_SHOT)
	return root


func _start() -> void:
	await get_tree().process_frame
	await get_tree().process_frame
	_state = _make_state()
	_rail.refresh(_state, false)


func _make_state() -> GameUiState:
	var state := GameUiState.new()
	state.view = GameStore.view
	state.self_state = state.view.get("self", {})
	state.phase = GameStore.phase
	state.hp_cap = maxi(int(state.view.get("hpCap", 40)), 1)
	return state


## 名次在正序与倒序之间切换：只改 `rank`，行序与位移都由座位栏按名次重排。
func _on_reorder_pressed() -> void:
	_reversed = not _reversed
	var players: Array = _state.view.get("players", [])
	var count := players.size()
	for index in count:
		var player := players[index] as Dictionary
		player["rank"] = (index + 1) if _reversed else (count - index)
	_rail.refresh(_state, true)


## 给本席座位行挂/摘悬停态，检查倒角提亮。
func _on_hover_pressed() -> void:
	_hovered = not _hovered
	var row := _rail.find_child("SeatRow_%s" % GameStore.player_id, true, false)
	if row is GameSeatItem:
		(row as GameSeatItem).set_hovered(_hovered)
