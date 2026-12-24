extends Control
## 随从卡组件结构解剖台：用真实随从卡组件摆出「外层容器 / 卡面零件 / 装配顺序 / 节点树」。
##
## 入口：`make ui-preview SETUP=res://tests/previews/minion_card_structure_lab.gd`
## 交互：`G` 切换三连金框，`S` 切换潜行蒙版，`F` 切换冻结蒙版。
## 环境变量 `LAB_CAPTURE_PATH` 非空时在第 40 帧保存一张整窗 PNG 后继续运行，用于文档配图。
##
## 所有卡面都走 `CardFaceBase` / `BoardCardFace` / `MinionSlotCard` 等实装组件，
## 实验台只负责摆位、编号标注与说明文字，看到的就是对局页里的那张卡。

const SHOP_CARD_ID := "abraham-trembley"
const BOARD_CARD_ID := "edison"
const BOARD_SKILL_ID := "invention-factory"
const BOARD_SKILL_COST := 2
const BOARD_SKILL_USES := 1
const CARD_SCALE := 1.5
const STAGE_SIZE := Vector2(330, 292)
const CARD_POS := Vector2(81, 40)
const CAPTURE_ENV := "LAB_CAPTURE_PATH"
const TOGGLE_ENV := "LAB_TOGGLE"
const PAGE_ENV := "LAB_PAGE"
const CAPTURE_FRAME := 40

const ERA_IDS := ["prehistoric", "primitive", "classical", "feudal", "industrial", "modern", "future"]

const TREE_TEXT := """BoardCard (PanelContainer) · MinionSlotCard   拖拽 / 预览 / 外圈
├─ CardFace (Control) · meta: card_id / era / golden
│  ├─ Cover (Panel) + CoverArt (TextureRect) | CoverMark (Label)
│  ├─ StealthVeil (Panel)                     仅潜行
│  ├─ AttackPlate / HealthPlate (StatPlate)   → CardAttack / CardHealth
│  ├─ CardFrame (自绘) + FrameMaterialHolder → FrameMaterial (Shader)
│  ├─ CardTopRow (自绘等级星)
│  │  └─ CardCorners (CardCornerLayer)
│  │     ├─ CornerTopLeft → EraGlyph / CornerTopRight → CornerBadge
│  │     └─ CornerBottomLeft / BottomRight → AttackPlate / HealthPlate
│  └─ FreezeOverlay …                          仅商店卡冻结
├─ AbilityBadges → MinionAbility (BoardAbilityBadge)   仅棋盘卡
└─ SelectableRimHolder → SelectableRimLayer    可选外圈"""

## 标注编号：商店卡与棋盘卡共用同一套含义，只按场景出现对应编号。
const MARK_COVER := 1
const MARK_FRAME := 2
const MARK_STARS := 3
const MARK_ERA := 4
const MARK_COST := 5
const MARK_ATTACK := 6
const MARK_HEALTH := 7
const MARK_RIM := 8
const MARK_STEALTH := 9
const MARK_ABILITY := 10
const MARK_FREEZE := 11

const LEGEND := [
	[1, "封面 Cover / CoverArt", "玩法色兜底 + 卡面美术，无图降级首字水印"],
	[2, "卡框 CardFrame + 材质", "三条嵌套描边自绘；FrameMaterial 走 shader"],
	[3, "顶栏 CardTopRow", "等级星居中，胶囊深底 + 时代合金星色"],
	[4, "时代 EraGlyph", "四角容器左上槽"],
	[5, "费用 CornerBadge", "四角容器右上槽（仅商店卡）"],
	[6, "攻击 StatPlate", "四角容器左下槽 → CardAttack"],
	[7, "生命 StatPlate", "四角容器右下槽 → CardHealth"],
	[8, "外圈 SelectableRim", "挂在 MinionSlotCard 外层的可选/目标描边"],
	[9, "潜行 StealthVeil", "仅棋盘卡：盖住封面、垫在数值之下"],
	[10, "技能角标 BoardAbilityBadge", "仅棋盘卡：视图叠在卡外右上"],
	[11, "冻结 FreezeOverlay", "仅商店卡冻结：蒙层 + 冰晶 + 「冻」字"],
]

var _golden := false
var _stealth := false
var _frozen := false

var _shop_layer: Control = null
var _board_layer: Control = null
var _shop_stage: Panel = null
var _board_stage: Panel = null
var _legend_ticks: Dictionary = {}

var _frames := 0
var _capture_path := ""
var _start_page := 0
var _pages: Array[Control] = []
var _structure_page: Control = null
var _states_page: Control = null


static func build(_opts: Dictionary = {}) -> Node:
	var root := Control.new()
	root.name = "MinionCardStructureLab"
	root.set_anchors_preset(Control.PRESET_TOP_LEFT)
	root.size = Vector2(ScreenProfile.base_canvas())
	root.add_child(UIControls.background())
	var lab := new()
	lab.name = "MinionCardStructureLabController"
	root.add_child(lab)
	root.tree_entered.connect(func() -> void: lab._start.call_deferred(), CONNECT_ONE_SHOT)
	return root


func _start() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_capture_path = OS.get_environment(CAPTURE_ENV).strip_edges()
	if OS.get_environment(PAGE_ENV).strip_edges() == "states":
		_start_page = 1
	for flag in OS.get_environment(TOGGLE_ENV).strip_edges().split(",", false):
		match flag.strip_edges():
			"golden":
				_golden = true
			"stealth":
				_stealth = true
			"frozen":
				_frozen = true
	_build_ui()
	await get_tree().process_frame
	await get_tree().process_frame
	await _rebuild_cards()
	_show_page(_start_page)


func _show_page(index: int) -> void:
	for page_index in _pages.size():
		_pages[page_index].visible = page_index == index


func _build_ui() -> void:
	var margin := MarginContainer.new()
	margin.name = "LabMargin"
	margin.set_anchors_preset(Control.PRESET_FULL_RECT)
	for side: Variant in ["margin_left", "margin_top", "margin_right", "margin_bottom"]:
		margin.add_theme_constant_override(side, 14)
	add_child(margin)

	var host := Control.new()
	host.name = "LabHost"
	host.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	host.size_flags_vertical = Control.SIZE_EXPAND_FILL
	margin.add_child(host)
	_structure_page = _build_structure_page()
	host.add_child(_structure_page)
	_states_page = _build_states_page()
	_states_page.visible = false
	host.add_child(_states_page)
	_pages = [_structure_page, _states_page]


func _build_structure_page() -> Control:
	var page := VBoxContainer.new()
	page.name = "StructurePage"
	page.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	page.alignment = BoxContainer.ALIGNMENT_CENTER
	page.add_theme_constant_override("separation", 10)

	# 第一行：两张真实卡 + 节点树。
	var top := HBoxContainer.new()
	top.name = "LabTop"
	top.add_theme_constant_override("separation", 12)
	page.add_child(top)
	_shop_stage = _make_stage("ShopStage", "① 商店卡 ShopCard（真实组件）")
	top.add_child(_shop_stage)
	_board_stage = _make_stage("BoardStage", "② 棋盘卡 BoardCard（真实组件）")
	top.add_child(_board_stage)
	_shop_layer = _make_stage_layer(_shop_stage, "ShopCardLayer")
	_board_layer = _make_stage_layer(_board_stage, "BoardCardLayer")
	top.add_child(_build_tree_column())

	# 第二行：卡面装配顺序 + 编号图例。
	var middle := HBoxContainer.new()
	middle.name = "LabMiddle"
	middle.add_theme_constant_override("separation", 12)
	page.add_child(middle)
	middle.add_child(_build_assembly_panel())
	middle.add_child(_build_legend_panel())

	# 第三行：继承关系与数据流。
	var bottom := HBoxContainer.new()
	bottom.name = "LabBottom"
	bottom.add_theme_constant_override("separation", 12)
	page.add_child(bottom)
	bottom.add_child(_build_relation_panel())
	bottom.add_child(_build_flow_panel())
	return page


func _make_stage(node_name: String, title: String) -> Panel:
	var stage := Panel.new()
	stage.name = node_name
	stage.custom_minimum_size = STAGE_SIZE
	stage.size = STAGE_SIZE
	stage.add_theme_stylebox_override("panel", UITheme.panel_style("sunken"))
	var caption := UIControls.label(title, UITheme.font_size("font-caption"), false)
	caption.name = "StageTitle"
	caption.position = Vector2(10, 6)
	caption.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	stage.add_child(caption)
	return stage


func _make_stage_layer(stage: Panel, layer_name: String) -> Control:
	var layer := Control.new()
	layer.name = layer_name
	layer.set_anchors_preset(Control.PRESET_FULL_RECT)
	layer.mouse_filter = Control.MOUSE_FILTER_IGNORE
	stage.add_child(layer)
	return layer


func _build_tree_column() -> Control:
	var column := VBoxContainer.new()
	column.name = "StructureColumn"
	column.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	column.add_theme_constant_override("separation", 6)

	var title := UIControls.label("随从卡组件结构", UITheme.font_size("font-display"), false)
	title.add_theme_color_override("font_color", UITheme.color("color-text"))
	column.add_child(title)
	var subtitle := UIControls.label(
		"Godot 运行态拆解 · 全部节点由代码构建，无 .tscn 预制体 · 按 2 查看边框与状态对照",
		UITheme.font_size("font-caption"),
		false,
	)
	subtitle.add_theme_color_override("font_color", UITheme.color("color-text-dim"))
	column.add_child(subtitle)

	var panel := UIControls.card_panel("row")
	panel.name = "TreePanel"
	panel.size_flags_vertical = Control.SIZE_EXPAND_FILL
	column.add_child(panel)
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 4)
	panel.add_child(box)
	var head := UIControls.label(
		"节点树 · BoardCard（商店卡无 AbilityBadges，多 FreezeOverlay 与费用角）",
		UITheme.font_size("font-micro"),
		false,
	)
	head.add_theme_color_override("font_color", UITheme.color("color-accent"))
	box.add_child(head)
	var tree := UIControls.label(TREE_TEXT, UITheme.font_size("font-caption"), false)
	tree.name = "NodeTree"
	tree.add_theme_constant_override("line_spacing", 0)
	tree.add_theme_color_override("font_color", UITheme.color("color-text"))
	box.add_child(tree)
	return column


func _build_assembly_panel() -> Control:
	var panel := UIControls.card_panel("row")
	panel.name = "AssemblyPanel"
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 6)
	panel.add_child(box)
	var head := UIControls.label(
		"卡面装配顺序 · CardFaceBase 静态构造入口依次叠加（同一张卡，逐步加层）",
		UITheme.font_size("font-micro"),
		false,
	)
	head.add_theme_color_override("font_color", UITheme.color("color-accent"))
	box.add_child(head)

	var row := HBoxContainer.new()
	row.name = "AssemblyRow"
	row.add_theme_constant_override("separation", 4)
	box.add_child(row)

	var steps: Array = [
		["create_face()", "封面 Cover / CoverArt"],
		["add_bare_stats()", "攻 / 血 StatPlate"],
		["add_frame()", "卡框 CardFrame + 材质"],
		["add_corner_badges()", "顶栏星 + 四角角标"],
		["MinionSlotCard", "+ 外框 + SelectableRim"],
	]
	for index in steps.size():
		if index > 0:
			var plus := UIControls.label("+", UITheme.font_size("font-body-sm"), false)
			plus.size_flags_vertical = Control.SIZE_SHRINK_CENTER
			plus.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
			row.add_child(plus)
		var step: Array = steps[index]
		row.add_child(_assembly_tile(index, str(step[0]), str(step[1])))
	return panel


func _assembly_tile(step: int, api_name: String, caption: String) -> Control:
	var card_id := SHOP_CARD_ID
	var entry := CardDB.card(card_id)
	var cell := VBoxContainer.new()
	cell.name = "Step%d" % step
	cell.add_theme_constant_override("separation", 3)

	var holder: Control
	if step < 4:
		var panel := UIControls.card_panel("raised-flush")
		panel.custom_minimum_size = Vector2(
			UITheme.stage_metric("minion-card-width"),
			UITheme.stage_metric("minion-card-height"),
		)
		holder = panel
	else:
		var outer := BoardCard.new()
		outer.add_theme_stylebox_override("panel", UITheme.panel_style("raised-flush"))
		outer.custom_minimum_size = Vector2(
			UITheme.stage_metric("minion-card-width"),
			UITheme.stage_metric("minion-card-height"),
		)
		outer.size = outer.custom_minimum_size
		outer.install_rim()
		outer.drag_allowed = true
		holder = outer
	cell.add_child(holder)

	var face := CardFaceBase.create_face(card_id, false)
	holder.add_child(face)
	if step >= 1 and CardText.has_stats(entry):
		CardFaceBase.add_bare_stats(
			face,
			CardText.stat_text(entry.get("attack")),
			CardText.stat_text(entry.get("health")),
		)
	if step >= 2:
		CardFaceBase.add_frame(face)
	if step >= 3:
		CardFaceBase.add_corner_badges(
			face,
			str(CardDB.display_cost(card_id)),
			str(entry.get("era", "")),
		)

	var api := UIControls.label(api_name, UITheme.font_size("font-micro"), false)
	api.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	api.add_theme_color_override("font_color", UITheme.color("color-accent"))
	cell.add_child(api)
	var desc := UIControls.label(caption, UITheme.font_size("font-micro"), false)
	desc.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	desc.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	cell.add_child(desc)
	return cell


func _build_legend_panel() -> Control:
	var panel := UIControls.card_panel("row")
	panel.name = "LegendPanel"
	panel.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 5)
	panel.add_child(box)
	var head := UIControls.label(
		"编号说明 · 卡面节点与类名（编号与上方卡面标注一致）",
		UITheme.font_size("font-micro"),
		false,
	)
	head.add_theme_color_override("font_color", UITheme.color("color-accent"))
	box.add_child(head)
	var grid := GridContainer.new()
	grid.name = "LegendGrid"
	grid.columns = 2
	grid.add_theme_constant_override("h_separation", 12)
	grid.add_theme_constant_override("v_separation", 4)
	box.add_child(grid)
	for item: Variant in LEGEND:
		grid.add_child(_legend_row(int(item[0]), str(item[1]), str(item[2])))
	return panel


func _legend_row(number: int, name_text: String, detail: String) -> Control:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 5)
	row.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.name = "Legend%d" % number
	var num := _marker_badge(number)
	num.name = "LegendNumber"
	row.add_child(num)
	var text := VBoxContainer.new()
	text.add_theme_constant_override("separation", 0)
	text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(text)
	var title := UIControls.label(name_text, UITheme.font_size("font-caption"), false)
	title.add_theme_color_override("font_color", UITheme.color("color-text"))
	title.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	text.add_child(title)
	var desc := UIControls.label(detail, UITheme.font_size("font-micro"), false)
	desc.add_theme_color_override("font_color", UITheme.color("color-text-dim"))
	desc.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	text.add_child(desc)
	_legend_ticks[number] = row
	return row


func _build_relation_panel() -> Control:
	var panel := UIControls.card_panel("row")
	panel.name = "RelationPanel"
	panel.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 3)
	panel.add_child(box)
	var head := UIControls.label("继承与组合", UITheme.font_size("font-micro"), false)
	head.add_theme_color_override("font_color", UITheme.color("color-accent"))
	box.add_child(head)
	var line := UIControls.label(
		"MinionSlotCard → ShopCard / BoardCard　｜　MinionSlotPanel → SellDrop　｜　MinionSlotRow → BoardDrop",
		UITheme.font_size("font-caption"),
		false,
	)
	line.add_theme_color_override("font_color", UITheme.color("color-text"))
	box.add_child(line)
	var line2 := UIControls.label(
		"CardFaceBase → ShopCardFace / BoardCardFace（RefCounted 静态构造）　｜　节点名 CardAttack / CardHealth 是契约",
		UITheme.font_size("font-caption"),
		false,
	)
	line2.add_theme_color_override("font_color", UITheme.color("color-text-dim"))
	box.add_child(line2)
	var line3 := UIControls.label(
		"卡面只读 CardDB 与服务端视图；drag_allowed 与技能角标可用性由页面按 affordances 汇总注入，卡面不判断规则。",
		UITheme.font_size("font-micro"),
		false,
	)
	line3.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	box.add_child(line3)
	return panel


func _build_flow_panel() -> Control:
	var panel := UIControls.card_panel("row")
	panel.name = "FlowPanel"
	panel.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 3)
	panel.add_child(box)
	var head := UIControls.label("数据流与交互", UITheme.font_size("font-micro"), false)
	head.add_theme_color_override("font_color", UITheme.color("color-accent"))
	box.add_child(head)
	var line := UIControls.label(
		"GameUiState → 视图构建 → payload + drag_allowed → 拖拽 → BoardDrop / SellDrop 信号 → 页面校验 epoch → 服务端",
		UITheme.font_size("font-caption"),
		false,
	)
	line.add_theme_color_override("font_color", UITheme.color("color-text"))
	box.add_child(line)
	var line2 := UIControls.label(
		"刷新：棋盘按 state.epoch 不重建；战斗按 minionId 复用节点，只调 BoardCardFace.set_stats() 就地改数值。",
		UITheme.font_size("font-micro"),
		false,
	)
	line2.add_theme_color_override("font_color", UITheme.color("color-text-dim"))
	box.add_child(line2)
	var hint := UIControls.label(
		"按 1 结构总览 · 按 2 状态与边框　｜　按键 G 三连金框 · S 潜行 · F 冻结　｜　make ui-preview SETUP=res://tests/previews/minion_card_structure_lab.gd",
		UITheme.font_size("font-micro"),
		false,
	)
	hint.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	box.add_child(hint)
	return panel


func _build_states_page() -> Control:
	var page := VBoxContainer.new()
	page.name = "StatesPage"
	page.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	page.alignment = BoxContainer.ALIGNMENT_CENTER
	page.add_theme_constant_override("separation", 10)

	var header := HBoxContainer.new()
	header.name = "StatesHeader"
	header.add_theme_constant_override("separation", 12)
	page.add_child(header)
	var title := UIControls.label("随从卡状态与边框", UITheme.font_size("font-display"), false)
	title.add_theme_color_override("font_color", UITheme.color("color-text"))
	header.add_child(title)
	var subtitle := UIControls.label(
		"边框材质 · 可选外圈五态 · 卡面叠加 · 技能角标 · 拖拽反馈　｜　按 1 回到结构总览",
		UITheme.font_size("font-caption"),
		false,
	)
	subtitle.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	subtitle.add_theme_color_override("font_color", UITheme.color("color-text-dim"))
	header.add_child(subtitle)

	page.add_child(_states_frame_section())
	page.add_child(_states_rim_section())
	page.add_child(_states_bottom_row())
	return page


func _states_frame_section() -> Control:
	var panel := _states_section(
		"FrameSection",
		"① 卡框与卡面叠加 · CardFrame 三线自绘 + FrameMaterial Shader（时代色 / 金框 / 引导流光）+ 蒙层",
	)
	var box := _section_box(panel)
	var row := HBoxContainer.new()
	row.name = "FrameRow"
	row.add_theme_constant_override("separation", 14)
	box.add_child(row)
	var entries: Array = [
		[_plain_card(SHOP_CARD_ID, {}), "普通", "时代合金框 + 同色等级星"],
		[_plain_card(SHOP_CARD_ID, {"golden": true}), "三连金框", "足金框加厚 + 金色星"],
		[_plain_card(BOARD_CARD_ID, {"stealth": true, "cost": false}), "潜行 StealthVeil", "封面压暗，数值/框/顶栏在上"],
		[_plain_card(SHOP_CARD_ID, {"frozen": true}), "冻结 FreezeOverlay", "蒙层 + 冰晶线 + 「冻」字"],
		[_plain_card(SHOP_CARD_ID, {"dim": true}), "不可操作", "UIControls.apply_dim() 整卡置灰"],
		[_guide_specimen(), "可拖拽提示", "FrameMaterial guide 流光 + 外圈"],
	]
	for item: Variant in entries:
		row.add_child(_spec_cell(item[0] as Control, str(item[1]), str(item[2])))
	return panel


func _states_rim_section() -> Control:
	var panel := _states_section(
		"RimSection",
		"② 可选外圈 · SelectableRim 五态（游戏内资源包取色）；拖拽落点与目标选择共用一个外圈层",
	)
	var box := _section_box(panel)
	var row := HBoxContainer.new()
	row.name = "RimRow"
	row.add_theme_constant_override("separation", 14)
	box.add_child(row)
	var entries: Array = [
		[{"rim_mode": "rest"}, "静息", "未就绪或不可操作：无外圈"],
		[{"rim_mode": "available"}, "可选", "available=true：低幅呼吸描边"],
		[{"rim_mode": "hover"}, "悬停", "hovered=true：提亮 + 沿周长流光"],
		[{"rim_mode": "target"}, "目标", "target=true：外圈压暗 + 四角角标"],
		[{"rim_mode": "target_hover"}, "目标命中", "target_hovered=true：角标放大提亮"],
	]
	for item: Variant in entries:
		var opts: Dictionary = item[0]
		row.add_child(_spec_cell(_plain_card(SHOP_CARD_ID, opts), str(item[1]), str(item[2])))
	return panel


func _states_bottom_row() -> Control:
	var row := HBoxContainer.new()
	row.name = "StatesBottom"
	row.add_theme_constant_override("separation", 12)

	var ability_panel := _states_section(
		"AbilitySection",
		"③ 技能角标 BoardAbilityBadge（可用 / 禁用）",
	)
	var ability_box := _section_box(ability_panel)
	var ability_row := HBoxContainer.new()
	ability_row.alignment = BoxContainer.ALIGNMENT_CENTER
	ability_row.add_theme_constant_override("separation", 12)
	ability_box.add_child(ability_row)
	ability_row.add_child(_ability_cell(true, "可用 can_use=true", "外圈呼吸；点击/按下发信号"))
	ability_row.add_child(_ability_cell(false, "禁用 can_use=false", "整枚压暗；不响应点击"))
	var ability_note := UIControls.label(
		"服务端 abilities 注入 cost / usesLeft / canUse；角标是卡外 AbilityBadges 子层，不进入卡面。",
		UITheme.font_size("font-micro"),
		false,
	)
	ability_note.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	ability_note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ability_box.add_child(ability_note)
	row.add_child(ability_panel)

	var drag_panel := _states_section(
		"DragSection",
		"④ 拖拽反馈 · MinionSlotCard._get_drag_data()",
	)
	var drag_box := _section_box(drag_panel)
	var drag_row := HBoxContainer.new()
	drag_row.add_theme_constant_override("separation", 10)
	drag_box.add_child(drag_row)
	var placeholder := UIControls.card_panel("sunken")
	placeholder.name = "DragSpacer"
	placeholder.custom_minimum_size = _card_size()
	var spacer_label := UIControls.label("原卡隐藏\n同位透明占位", UITheme.font_size("font-micro"))
	spacer_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	spacer_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	spacer_label.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	placeholder.add_child(spacer_label)
	drag_row.add_child(_spec_cell(placeholder, "起手原位", "SlotDragSpacer 保持行宽"))
	var source := _plain_card(SHOP_CARD_ID, {"rim_mode": "available"})
	var preview := source.duplicate() as Control
	preview.modulate = UITheme.alpha("color-white", UITheme.opacity("preview-dim"))
	drag_row.add_child(_spec_cell(preview, "拖拽预览", "duplicate() 副本减淡预览"))
	row.add_child(drag_panel)

	var era_panel := _states_section(
		"EraSection",
		"⑤ 时代合金色 · FrameMaterial.tint_for_era()",
	)
	var era_box := _section_box(era_panel)
	var era_row := HBoxContainer.new()
	era_row.add_theme_constant_override("separation", 8)
	era_box.add_child(era_row)
	for index in ERA_IDS.size():
		var era_id := str(ERA_IDS[index])
		var cell := VBoxContainer.new()
		cell.add_theme_constant_override("separation", 2)
		var swatch := Panel.new()
		swatch.custom_minimum_size = Vector2(38, 38)
		swatch.add_theme_stylebox_override("panel", UITheme.panel_style("raised-flush"))
		FrameMaterial.apply(swatch, FrameMaterial.Style.BEVEL, {
			"tint": FrameMaterial.tint_for_era(era_id),
			"era_index": index,
			"glow_strength": 0.0,
		})
		cell.add_child(swatch)
		var name_label := UIControls.label(
			TranslationServer.translate("enum.era.%s" % era_id),
			UITheme.font_size("font-micro"),
			false,
		)
		name_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		name_label.add_theme_color_override("font_color", UITheme.color("color-text-dim"))
		cell.add_child(name_label)
		era_row.add_child(cell)
	var era_note := UIControls.label(
		"卡面 meta.era 决定合金色与星色；meta.golden 换足金；悬停发光与引导流光只给可操作表面。",
		UITheme.font_size("font-micro"),
		false,
	)
	era_note.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	era_note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	era_box.add_child(era_note)
	row.add_child(era_panel)
	return row


func _states_section(node_name: String, heading: String) -> Control:
	var panel := UIControls.card_panel("row")
	panel.name = node_name
	var box := VBoxContainer.new()
	box.name = "SectionBox"
	box.add_theme_constant_override("separation", 6)
	panel.add_child(box)
	var head := UIControls.label(heading, UITheme.font_size("font-micro"), false)
	head.add_theme_color_override("font_color", UITheme.color("color-accent"))
	box.add_child(head)
	return panel


func _section_box(panel: Control) -> VBoxContainer:
	return panel.get_node_or_null("SectionBox") as VBoxContainer


func _spec_cell(card: Control, title_text: String, subtitle_text: String) -> Control:
	var cell := VBoxContainer.new()
	cell.add_theme_constant_override("separation", 2)
	cell.add_child(card)
	var title := UIControls.label(title_text, UITheme.font_size("font-caption"), false)
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	title.add_theme_color_override("font_color", UITheme.color("color-text"))
	cell.add_child(title)
	var subtitle := UIControls.label(subtitle_text, UITheme.font_size("font-micro"), false)
	subtitle.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	subtitle.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	cell.add_child(subtitle)
	return cell


func _card_size() -> Vector2:
	return Vector2(
		UITheme.stage_metric("minion-card-width"),
		UITheme.stage_metric("minion-card-height"),
	)


## 状态样卡：与商店/棋盘卡面同一套 CardFaceBase 调用顺序，按 opts 切状态。
## opts：golden / stealth / frozen / dim / cost / rim_mode。
func _plain_card(card_id: String, opts: Dictionary) -> Control:
	var panel := PanelContainer.new()
	panel.add_theme_stylebox_override("panel", UITheme.panel_style("raised-flush"))
	panel.custom_minimum_size = _card_size()
	var rim_mode := str(opts.get("rim_mode", ""))
	if rim_mode != "":
		var rim := GameSelectableRim.attach_panel(panel)
		_apply_rim_mode(rim, rim_mode)
	var entry := CardDB.card(card_id)
	var face := CardFaceBase.create_face(card_id, false)
	face.set_meta("golden", bool(opts.get("golden", false)))
	if bool(opts.get("stealth", false)):
		CardFaceBase.add_stealth_veil(face)
	CardFaceBase.add_bare_stats(
		face,
		CardText.stat_text(entry.get("attack")),
		CardText.stat_text(entry.get("health")),
	)
	CardFaceBase.add_frame(face)
	var cost := str(CardDB.display_cost(card_id)) if bool(opts.get("cost", true)) else ""
	CardFaceBase.add_corner_badges(face, cost, str(entry.get("era", "")))
	if bool(opts.get("frozen", false)):
		CardFaceBase.add_freeze(face)
	panel.add_child(face)
	if bool(opts.get("dim", false)):
		UIControls.apply_dim(panel)
	return panel


func _apply_rim_mode(rim: SelectableRim, mode: String) -> void:
	match mode:
		"available":
			rim.set_available(true)
		"hover":
			rim.set_available(true)
			rim.set_hovered(true)
		"target":
			rim.set_target(true)
		"target_hover":
			rim.set_target(true)
			rim.set_target_hovered(true)
		_:
			pass


func _guide_specimen() -> Control:
	var panel := ShopCard.new()
	panel.add_theme_stylebox_override("panel", UITheme.panel_style("raised-flush"))
	panel.custom_minimum_size = _card_size()
	panel.install_rim()
	var entry := CardDB.card(SHOP_CARD_ID)
	var face := CardFaceBase.create_face(SHOP_CARD_ID, false)
	CardFaceBase.add_bare_stats(
		face,
		CardText.stat_text(entry.get("attack")),
		CardText.stat_text(entry.get("health")),
	)
	CardFaceBase.add_frame(face)
	CardFaceBase.add_corner_badges(
		face,
		str(CardDB.display_cost(SHOP_CARD_ID)),
		str(entry.get("era", "")),
	)
	panel.add_child(face)
	panel.drag_allowed = true
	return panel


func _ability_cell(can_use: bool, title_text: String, subtitle_text: String) -> Control:
	var cell := VBoxContainer.new()
	cell.add_theme_constant_override("separation", 4)
	var wrap := CenterContainer.new()
	wrap.custom_minimum_size = Vector2(0, 34)
	var badge := BoardAbilityBadge.new()
	badge.minion_id = "m1"
	badge.skill_id = BOARD_SKILL_ID
	badge.cost = BOARD_SKILL_COST
	badge.uses_left = BOARD_SKILL_USES
	badge.can_use = can_use
	badge.custom_minimum_size = Vector2(84, 30)
	badge.size = Vector2(84, 30)
	badge.mouse_filter = Control.MOUSE_FILTER_IGNORE
	wrap.add_child(badge)
	cell.add_child(wrap)
	badge.refresh()
	badge.call_deferred("refresh")
	var title := UIControls.label(title_text, UITheme.font_size("font-caption"), false)
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	title.add_theme_color_override("font_color", UITheme.color("color-text"))
	cell.add_child(title)
	var subtitle := UIControls.label(subtitle_text, UITheme.font_size("font-micro"), false)
	subtitle.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	subtitle.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	cell.add_child(subtitle)
	return cell


func _rebuild_cards() -> void:
	_clear_layer(_shop_layer)
	_clear_layer(_board_layer)
	_mount_card(_shop_layer, _build_shop_card())
	_mount_card(_board_layer, _build_board_card())
	_sync_legend_ticks()
	await get_tree().process_frame
	await get_tree().process_frame
	_draw_shop_markers()
	_draw_board_markers()


func _clear_layer(layer: Control) -> void:
	for child in layer.get_children():
		layer.remove_child(child)
		child.queue_free()


func _mount_card(layer: Control, card: Control) -> void:
	var holder := Control.new()
	holder.name = "CardHolder"
	holder.position = CARD_POS
	holder.size = Vector2(
		UITheme.stage_metric("minion-card-width"),
		UITheme.stage_metric("minion-card-height"),
	) * CARD_SCALE
	holder.mouse_filter = Control.MOUSE_FILTER_IGNORE
	card.position = Vector2.ZERO
	card.size = Vector2(
		UITheme.stage_metric("minion-card-width"),
		UITheme.stage_metric("minion-card-height"),
	)
	card.scale = Vector2(CARD_SCALE, CARD_SCALE)
	card.mouse_filter = Control.MOUSE_FILTER_IGNORE
	holder.add_child(card)
	layer.add_child(holder)


func _build_shop_card() -> Control:
	var panel := ShopCard.new()
	panel.name = "ShopCard"
	panel.add_theme_stylebox_override("panel", UITheme.panel_style("raised-flush"))
	panel.custom_minimum_size = Vector2(
		UITheme.stage_metric("minion-card-width"),
		UITheme.stage_metric("minion-card-height"),
	)
	panel.install_rim()
	var entry := CardDB.card(SHOP_CARD_ID)
	var face := CardFaceBase.create_face(SHOP_CARD_ID, false)
	face.set_meta("golden", _golden)
	if CardText.has_stats(entry):
		CardFaceBase.add_bare_stats(
			face,
			CardText.stat_text(entry.get("attack")),
			CardText.stat_text(entry.get("health")),
		)
	CardFaceBase.add_frame(face)
	CardFaceBase.add_corner_badges(
		face,
		str(CardDB.display_cost(SHOP_CARD_ID)),
		str(entry.get("era", "")),
	)
	if _frozen:
		CardFaceBase.add_freeze(face)
	panel.add_child(face)
	panel.drag_allowed = true
	return panel


func _build_board_card() -> Control:
	var minion := {
		"minionId": "m1",
		"cardId": BOARD_CARD_ID,
		"attack": 10,
		"health": 8,
		"golden": _golden,
		"stealth": _stealth,
	}
	var panel := BoardCardFace.build_card(minion, 0)
	panel.size = Vector2(
		UITheme.stage_metric("minion-card-width"),
		UITheme.stage_metric("minion-card-height"),
	)
	panel.drag_allowed = true
	_add_ability_badge(panel)
	return panel


## 与 `GameRecruitView._add_ability_badges` 同位置同尺寸的单枚角标：
## 作为卡外右上叠加层，锚定右上并按命中高度放置。
func _add_ability_badge(panel: Control) -> void:
	var overlay := Control.new()
	overlay.name = "AbilityBadges"
	overlay.mouse_filter = Control.MOUSE_FILTER_IGNORE
	overlay.set_anchors_preset(Control.PRESET_FULL_RECT)
	panel.add_child(overlay)

	var width := UITheme.space("space-3xl") + UITheme.space("space-lg")
	var top := UITheme.space("space-xs") + UITheme.font_size("font-caption") + UITheme.space("space-md")
	var height := UITheme.hit_small()
	var badge := BoardAbilityBadge.new()
	badge.name = "MinionAbility0_0"
	badge.minion_id = "m1"
	badge.skill_id = BOARD_SKILL_ID
	badge.cost = BOARD_SKILL_COST
	badge.uses_left = BOARD_SKILL_USES
	badge.can_use = true
	badge.custom_minimum_size = Vector2(width, height)
	badge.size = Vector2(width, height)
	badge.set_anchors_preset(Control.PRESET_TOP_RIGHT)
	badge.offset_left = -UITheme.space("space-xs") - width
	badge.offset_right = -UITheme.space("space-xs")
	badge.offset_top = top
	badge.offset_bottom = top + height
	badge.mouse_filter = Control.MOUSE_FILTER_IGNORE
	overlay.add_child(badge)
	badge.refresh()
	badge.call_deferred("refresh")


func _draw_shop_markers() -> void:
	var holder := _shop_layer.get_node_or_null("CardHolder") as Control
	if holder == null:
		return
	var card := holder.get_child(0) as Control
	var face := card.find_child("CardFace", true, false) as Control
	if face == null:
		return
	var specs: Array = []
	var cover := face.find_child("CoverArt", true, false) as Control
	if cover == null:
		cover = face.find_child("Cover", true, false) as Control
	specs.append(_spec(MARK_COVER, _node_point(_shop_stage, cover, Vector2(0.24, 0.44)), Vector2(-68, -4)))
	specs.append(_spec(MARK_FRAME, _node_point(_shop_stage, face.find_child("CardFrame", true, false) as Control, Vector2(1.0, 0.5)), Vector2(52, 0)))
	specs.append(_spec(MARK_STARS, _top_row_point(_shop_stage, card), Vector2(0, -44)))
	specs.append(_spec(MARK_ERA, _node_point(_shop_stage, face.find_child("EraGlyph", true, false) as Control), Vector2(-62, -16)))
	specs.append(_spec(MARK_COST, _node_point(_shop_stage, face.find_child("CostBadge", true, false) as Control), Vector2(62, -16)))
	specs.append(_spec(MARK_ATTACK, _node_point(_shop_stage, face.find_child("AttackPlate", true, false) as Control), Vector2(-62, 12)))
	specs.append(_spec(MARK_HEALTH, _node_point(_shop_stage, face.find_child("HealthPlate", true, false) as Control), Vector2(62, 12)))
	specs.append(_spec(MARK_RIM, _node_point(_shop_stage, card, Vector2(0.5, 1.0)), Vector2(0, 24)))
	if _frozen:
		specs.append(_spec(MARK_FREEZE, _node_point(_shop_stage, face.find_child("FreezeOverlay", true, false) as Control), Vector2(0, 62)))
	_place_markers(_shop_stage, _shop_layer, specs)


func _draw_board_markers() -> void:
	var holder := _board_layer.get_node_or_null("CardHolder") as Control
	if holder == null:
		return
	var card := holder.get_child(0) as Control
	var face := card.find_child("CardFace", true, false) as Control
	if face == null:
		return
	var specs: Array = []
	var cover := face.find_child("CoverArt", true, false) as Control
	if cover == null:
		cover = face.find_child("Cover", true, false) as Control
	specs.append(_spec(MARK_COVER, _node_point(_board_stage, cover, Vector2(0.24, 0.44)), Vector2(-68, -4)))
	specs.append(_spec(MARK_FRAME, _node_point(_board_stage, face.find_child("CardFrame", true, false) as Control, Vector2(1.0, 0.5)), Vector2(52, 0)))
	specs.append(_spec(MARK_STARS, _top_row_point(_board_stage, card), Vector2(0, -44)))
	specs.append(_spec(MARK_ERA, _node_point(_board_stage, face.find_child("EraGlyph", true, false) as Control), Vector2(-62, -16)))
	specs.append(_spec(MARK_ATTACK, _node_point(_board_stage, face.find_child("AttackPlate", true, false) as Control), Vector2(-62, 12)))
	specs.append(_spec(MARK_HEALTH, _node_point(_board_stage, face.find_child("HealthPlate", true, false) as Control), Vector2(62, 12)))
	specs.append(_spec(MARK_RIM, _node_point(_board_stage, card, Vector2(0.5, 1.0)), Vector2(0, 24)))
	if _stealth:
		specs.append(_spec(MARK_STEALTH, _node_point(_board_stage, face.find_child("StealthVeil", true, false) as Control, Vector2(0.5, 0.5)), Vector2(-112, 36)))
	var badge := card.find_child("MinionAbility*", true, false) as Control
	if badge != null:
		specs.append(_spec(MARK_ABILITY, _node_point(_board_stage, badge), Vector2(70, 18)))
	_place_markers(_board_stage, _board_layer, specs)


func _spec(number: int, anchor: Vector2, offset: Vector2) -> Dictionary:
	return {"number": number, "anchor": anchor, "offset": offset}


## 卡片节点在舞台坐标中的点：`fraction` 为节点矩形内的相对位置 (0–1)。
func _node_point(stage: Control, node: Control, fraction := Vector2(0.5, 0.5)) -> Vector2:
	if node == null or not is_instance_valid(node):
		return STAGE_SIZE * 0.5
	var global_point: Vector2 = node.get_global_transform() * (node.size * fraction)
	return stage.get_global_transform().affine_inverse() * global_point


## 顶栏等级星条带中心：取 `band_rect()`（含胶囊与两个上角槽位）而不是整条顶栏。
func _top_row_point(stage: Control, card: Control) -> Vector2:
	var top_row := card.find_child("CardTopRow", true, false) as CardTopRow
	if top_row == null:
		return STAGE_SIZE * 0.5
	var band := top_row.band_rect()
	var local := band.get_center() if band.size.x > 0.0 else Vector2(top_row.size.x * 0.5, 12)
	var global_point: Vector2 = top_row.get_global_transform() * local
	return stage.get_global_transform().affine_inverse() * global_point


func _place_markers(stage: Control, layer: Control, specs: Array) -> void:
	for spec: Variant in specs:
		var item: Dictionary = spec
		var anchor: Vector2 = item["anchor"]
		var center: Vector2 = anchor + item["offset"]
		center.x = clampf(center.x, 12.0, STAGE_SIZE.x - 12.0)
		center.y = clampf(center.y, 12.0, STAGE_SIZE.y - 12.0)
		var line := Line2D.new()
		line.name = "Leader%d" % int(item["number"])
		line.points = PackedVector2Array([anchor, center])
		line.width = 1.2
		line.default_color = UITheme.alpha("color-accent", 0.7)
		line.antialiased = true
		layer.add_child(line)
		var badge := _marker_badge(int(item["number"]))
		badge.name = "Marker%d" % int(item["number"])
		badge.position = center - Vector2(10, 10)
		layer.add_child(badge)


func _marker_badge(number: int) -> Control:
	var badge := PanelContainer.new()
	badge.custom_minimum_size = Vector2(20, 20)
	badge.size = Vector2(20, 20)
	badge.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var style := StyleBoxFlat.new()
	style.bg_color = UITheme.color("color-surface-raised")
	style.border_color = UITheme.color("color-accent")
	style.set_border_width_all(1)
	style.set_corner_radius_all(10)
	style.set_content_margin_all(0)
	badge.add_theme_stylebox_override("panel", style)
	var label := UIControls.label(str(number), UITheme.font_size("font-caption"), false)
	label.name = "Number"
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	label.add_theme_color_override("font_color", UITheme.color("color-text"))
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	badge.add_child(label)
	return badge


## 图例行按当前呈现的角标变亮或压暗；隐藏状态的编号仍留在图例里并说明触发键。
func _sync_legend_ticks() -> void:
	for number: Variant in _legend_ticks:
		var row := _legend_ticks[number] as Control
		var visible_now := true
		match int(number):
			MARK_STEALTH:
				visible_now = _stealth
			MARK_ABILITY:
				visible_now = true
			MARK_FREEZE:
				visible_now = _frozen
		row.modulate = Color(1, 1, 1, 1.0 if visible_now else 0.45)


func _unhandled_input(event: InputEvent) -> void:
	if not (event is InputEventKey):
		return
	var key := event as InputEventKey
	if not key.pressed or key.echo:
		return
	match key.keycode:
		KEY_1:
			_show_page(0)
			return
		KEY_2:
			_show_page(1)
			return
		KEY_G:
			_golden = not _golden
		KEY_S:
			_stealth = not _stealth
		KEY_F:
			_frozen = not _frozen
		_:
			return
	_rebuild_cards.call_deferred()


func _process(_delta: float) -> void:
	if _capture_path == "":
		return
	_frames += 1
	if _frames == CAPTURE_FRAME:
		var image := get_viewport().get_texture().get_image()
		if image != null and image.save_png(_capture_path) == OK:
			print("LAB_SHOT_SAVED path=%s" % _capture_path)
		else:
			push_error("LAB_SHOT_SAVED_FAIL path=%s" % _capture_path)
