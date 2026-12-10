extends Control
## 技能指向角标动效对比：同一张资源包角标贴图，三种按包参数驱动的方向并排。
##
## 入口：`make ui-preview SETUP=res://tests/previews/aim_mark_lab.gd FIXTURE=game`
## 换包看方言：`CIVILIZATION_PACK=china_ink make ui-preview SETUP=...`
## 左卡为命中悬停态，右卡为候选态；三列共用同一个时钟，便于比较节奏。
## 只比较候选角标，不画弧线、压暗与提示，避免其它视觉干扰判断。

const PAGE_SCENE := "res://pages/game/game.tscn"

## 三个方向：参数字段与包里 `aim_marks.json` 完全一致，选定后直接写进 JSON。
const DIRECTIONS := [
	{
		"name": "A 呼吸",
		"note": "四角同步呼吸，最克制",
		"style": {
			"mode": "breath",
			"period": 1.4,
			"alpha_min": 0.5,
			"alpha_max": 1.0,
			"scale_min": 1.0,
			"scale_max": 1.06,
		},
	},
	{
		"name": "B 顺序点亮",
		"note": "四角逐个点亮，顺时针走一圈",
		"style": {
			"mode": "sequence",
			"period": 1.1,
			"alpha_min": 0.3,
			"alpha_max": 1.0,
			"scale_min": 1.0,
			"scale_max": 1.08,
			"stagger": 0.16,
			"width": 0.3,
		},
	},
	{
		"name": "C 扫光",
		"note": "一道光沿边框连续扫过",
		"style": {
			"mode": "sweep",
			"period": 1.0,
			"alpha_min": 0.45,
			"alpha_max": 1.0,
			"scale_min": 1.0,
			"scale_max": 1.04,
			"width": 0.55,
			"direction": 1,
		},
	},
]

var _page: Control
var _title: Label
var _note: Label
var _labels: Array[Label] = []
var _time := 0.0


static func build(opts: Dictionary = {}) -> Node:
	var root := Control.new()
	root.name = "AimMarkLab"
	root.set_anchors_preset(Control.PRESET_FULL_RECT)
	var packed := load(PAGE_SCENE) as PackedScene
	if packed != null:
		var page := packed.instantiate() as Control
		page.name = "PreviewPage"
		root.add_child(page)
	var lab := new()
	lab.name = "AimMarkLabController"
	root.add_child(lab)
	root.tree_entered.connect(func() -> void: lab._start(), CONNECT_ONE_SHOT)
	return root


func _start() -> void:
	set_anchors_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_process(true)
	_title = _make_label("技能指向角标动效 · 三种按包参数方向", UITheme.font_size("font-title"))
	_note = _make_label(
		"当前包：%s · 左卡命中悬停 · 右卡候选" % Appearance.current(),
		UITheme.font_size("font-label")
	)
	for index in DIRECTIONS.size():
		var direction: Dictionary = DIRECTIONS[index]
		_labels.append(_make_label(
			"%s\n%s" % [str(direction["name"]), str(direction["note"])],
			UITheme.font_size("font-label")
		))
	resized.connect(_layout)
	_layout()


func _process(delta: float) -> void:
	_time += delta
	if _time > 3600.0:
		_time = 0.0
	queue_redraw()


func _draw() -> void:
	if size.x <= 0.0 or size.y <= 0.0:
		return
	draw_rect(Rect2(Vector2.ZERO, size), UITheme.alpha("color-bg", 0.78))
	var frame := GamePackArt.texture(GamePackArt.AIM_TARGET_FRAME)
	var paper := UIArt.texture(Appearance.game_asset("bg_game_surface.png"))
	for index in DIRECTIONS.size():
		var direction: Dictionary = DIRECTIONS[index]
		var style := AimMarkStyle.parse(direction["style"])
		var column := _column_rect(index)
		draw_rect(column, UITheme.alpha("color-bg", 0.55), true)
		var card_size := _card_size(column)
		var left := Rect2(
			column.position + Vector2(column.size.x * 0.5 - card_size.x - 10.0, 0.0),
			card_size
		)
		left.position.y = column.position.y + (column.size.y - card_size.y) * 0.5
		var right := Rect2(left.position + Vector2(card_size.x + 20.0, 0.0), card_size)
		_draw_card(left, paper, frame, style, true)
		_draw_card(right, paper, frame, style, false)


func _draw_card(
	rect: Rect2,
	paper: Texture2D,
	frame: Texture2D,
	style: Dictionary,
	hovered: bool
) -> void:
	draw_rect(rect, UITheme.alpha("color-bg-2", 0.92), true)
	if paper != null:
		var paper_size := paper.get_size()
		var region := Rect2(Vector2(160, 120), rect.size)
		if region.end.x <= paper_size.x and region.end.y <= paper_size.y:
			draw_texture_rect_region(paper, rect, region)
	draw_rect(rect, UITheme.fade(GamePackArt.aim_line_color(), 0.45), false, 2.0)
	if frame != null:
		AimMarkStyle.draw_corners(self, rect, frame, style, _time, hovered)
	else:
		AimMarkStyle.draw_fallback_corners(self, rect, GamePackArt.aim_line_color(), style, _time, hovered)


func _make_label(text: String, font_size: int) -> Label:
	var label := UIControls.label(text, font_size, false)
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	add_child(label)
	return label


func _layout() -> void:
	if _title == null:
		return
	_title.position = Vector2(32.0, 20.0)
	_title.size = Vector2(size.x - 64.0, 32.0)
	_note.position = Vector2(32.0, 54.0)
	_note.size = Vector2(size.x - 64.0, 24.0)
	for index in _labels.size():
		var column := _column_rect(index)
		var label := _labels[index]
		label.position = Vector2(column.position.x, column.position.y - 66.0)
		label.size = Vector2(column.size.x, 56.0)


func _column_rect(index: int) -> Rect2:
	var margin := 32.0
	var gap := 20.0
	var top := 150.0
	var width := (size.x - margin * 2.0 - gap * 2.0) / 3.0
	var height := size.y - top - 32.0
	return Rect2(Vector2(margin + float(index) * (width + gap), top), Vector2(width, height))


func _card_size(column: Rect2) -> Vector2:
	var width := minf((column.size.x - 40.0) * 0.5, 140.0)
	return Vector2(width, width * 146.0 / 112.0)
