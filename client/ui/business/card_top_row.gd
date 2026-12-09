class_name CardTopRow
extends Control
## 卡面顶栏：等级星居中，四个角的内容交给 `CardCornerLayer` 的角槽。
##
## 时代在左上、费用或奖励在右上；攻击与生命由卡面构建方放进左下与右下槽位。
## 四角共用 `card-corner-side` 与 `card-corner-inset`，因此等大、等距；
## 只有等级星带深底胶囊，星条压在封面立绘上并避让两侧角标。
##
## 全部状态字段导出：拖拽预览与战斗克隆由 `Node.duplicate()` 生成卡面，
## 非导出变量在副本里会回退，导出后副本才能保持同一张卡的外观。

## 子节点名：外部测试与 `set_stats` 类逻辑按名查找。
const COST_NAME := "CostBadge"
const COST_VALUE_NAME := "CostValue"
const REWARD_NAME := "CardBadge"
const REWARD_BADGE_NAME := "RewardBadge"
const ERA_NAME := "EraGlyph"

## 等级（1–7）。棋盘卡同样有等级，由卡表取值。
@export var level := 1
## 时代 id；空串不画时代象形。
@export var era := ""
## 费用位文本：购买卡为展示费用，自己棋盘的随从为发动技能费用；空串不画旋钮。
@export var cost := ""
## 奖励牌锁定的发现星级；空串不画角标。金色不再单独出角标，由金框与金色星点表达。
@export var reward := ""
## 三连：星点换成足金。
@export var golden := false

var _layer: CardCornerLayer = null
var _rail := Rect2()
var _star_center := Vector2.ZERO
var _star_r := 3.4


static func create(
	level_value: int,
	era_id := "",
	cost_text := "",
	reward_text := "",
	is_golden := false,
) -> CardTopRow:
	var node := CardTopRow.new()
	node.name = "CardTopRow"
	node.level = level_value
	node.era = era_id
	node.cost = cost_text
	node.reward = reward_text
	node.golden = is_golden
	node.mouse_filter = Control.MOUSE_FILTER_IGNORE
	node.set_anchors_preset(Control.PRESET_FULL_RECT)
	node.resized.connect(node._relayout)
	return node


## 卡面构建方在角标确定后统一写入；早于入树调用也可以。
func configure(
	level_value: int,
	era_id: String,
	cost_text: String,
	reward_text: String,
	is_golden: bool,
) -> void:
	level = level_value
	era = era_id
	cost = cost_text
	reward = reward_text
	golden = is_golden
	refresh()


func _ready() -> void:
	refresh()


## 四角容器：挂在顶栏内部，随顶栏铺满卡面；副本按名字复用已有容器。
func corner_layer() -> CardCornerLayer:
	if _layer != null and is_instance_valid(_layer):
		return _layer
	_layer = get_node_or_null(CardCornerLayer.NODE_NAME) as CardCornerLayer
	if _layer == null:
		_layer = CardCornerLayer.create()
		add_child(_layer)
	return _layer


func refresh() -> void:
	_sync_corners()
	_relayout()


func _relayout() -> void:
	_layout()
	queue_redraw()


## 顶栏实际占用的条带（局部坐标，含等级胶囊与两个上角槽位）：整条顶栏铺满卡面做
## 输入穿透，测试与页面避让需要的是这条可见带，而不是整张卡面。
func band_rect() -> Rect2:
	var band := Rect2()
	var has_band := false
	if _rail.size.x > 0.0:
		band = _rail
		has_band = true
	var layer := corner_layer()
	for corner: String in [CardCornerLayer.TOP_LEFT, CardCornerLayer.TOP_RIGHT]:
		var slot := layer.slot(corner)
		if slot == null or slot.get_child_count() == 0:
			continue
		var rect := Rect2(slot.position, slot.size)
		band = band.merge(rect) if has_band else rect
		has_band = true
	return band if has_band else Rect2()


func _draw() -> void:
	if _rail.size.x <= 0.0:
		return
	_panel(_rail, _rail.size.y * 0.5, UITheme.alpha("color-bg", 0.88), UITheme.alpha("color-accent-strong", 0.55))
	# 胶囊顶沿一条暗金线：把星条从立绘上「托」出来，和旧星条保持同一材质语言。
	draw_rect(
		Rect2(
			_rail.position + Vector2(_rail.size.y * 0.5, 1.0),
			Vector2(maxf(_rail.size.x - _rail.size.y, 1.0), 1.0),
		),
		UITheme.alpha("color-golden", 0.14),
	)
	_draw_stars()


func _layout() -> void:
	var w := size.x
	if w <= 0.0 or size.y <= 0.0:
		return
	var s := w / UITheme.metric("card-width")
	var side := CardCornerLayer.side()
	var inset := CardCornerLayer.inset()
	var cy := inset + side * 0.5
	var gap := float(UITheme.space("space-xs"))
	var left := inset + side + gap
	var right := w - inset - side - gap
	# 等级先尝试卡片水平中线；放不下时退回两个上角槽位之间居中。
	_star_center = Vector2(w * 0.5, cy)
	var steps := float(maxi(level, 1) - 1)
	var denom := maxf(2.0 + 2.1 * steps, 1.0)
	var base_r := clampf(3.4 * s, 1.9, 3.4)
	var star_pad := maxf(roundf(7.0 * s), 4.0)
	var half := minf(_star_center.x - left, right - _star_center.x)
	if base_r * denom * 0.5 + star_pad > half:
		_star_center = Vector2((left + right) * 0.5, cy)
		half = maxf(right - left, 6.0) * 0.5
	_star_r = base_r
	var stars_w := _star_r * denom
	if stars_w * 0.5 + star_pad > half:
		star_pad = 2.0
		_star_r = clampf((half - star_pad) * 2.0 / denom, 1.4, base_r)
		stars_w = _star_r * denom
	_rail = Rect2(_star_center.x - stars_w * 0.5 - star_pad, inset, stars_w + star_pad * 2.0, side)


## 星级：只画点亮的四角星，未点亮槽位不再占宽度；星色取时代合金色，三连换成足金。
func _draw_stars() -> void:
	var count := maxi(level, 0)
	if count <= 0:
		return
	var gap := _star_r * 2.1
	var total := gap * float(count - 1) + _star_r * 2.0
	var origin := _star_center.x - total * 0.5 + _star_r
	var color := _star_color()
	for index in count:
		var point := Vector2(origin + gap * float(index), _star_center.y)
		draw_colored_polygon(_star_points(point, _star_r * 1.6), UITheme.fade(color, 0.28))
		draw_colored_polygon(_star_points(point, _star_r), color.darkened(0.55))
		draw_colored_polygon(_star_points(point, _star_r * 0.78), color)


func _panel(rect: Rect2, radius: float, bg: Color, border: Color) -> void:
	var box := StyleBoxFlat.new()
	box.bg_color = bg
	box.border_color = border
	box.set_border_width_all(1)
	box.set_corner_radius_all(maxi(1, roundi(radius)))
	draw_style_box(box, rect)


func _star_color() -> Color:
	if golden:
		return UITheme.color("color-star")
	return FrameMaterial.tint_for_era(era).lightened(0.38)


static func _star_points(center: Vector2, radius: float) -> PackedVector2Array:
	var points := PackedVector2Array()
	for index in 8:
		var angle := -PI * 0.5 + index * PI * 0.25
		var r := radius if index % 2 == 0 else radius * 0.32
		points.append(center + Vector2(cos(angle), sin(angle)) * r)
	return points


## 两个上角：时代象形在左上；费用优先，没有费用时右上看奖励星级。
func _sync_corners() -> void:
	var layer := corner_layer()
	var side := CardCornerLayer.side()
	if era != "":
		var glyph := EraGlyph.create(era, int(side))
		glyph.name = ERA_NAME
		layer.put(CardCornerLayer.TOP_LEFT, glyph)
	else:
		layer.clear(CardCornerLayer.TOP_LEFT)
	if cost != "":
		var plate := StatPlate.create(StatPlate.COST, cost, _corner_font_size(side), COST_VALUE_NAME)
		plate.name = COST_NAME
		layer.put(CardCornerLayer.TOP_RIGHT, plate)
	elif reward != "":
		layer.put(CardCornerLayer.TOP_RIGHT, _make_reward_badge(side))
	else:
		layer.clear(CardCornerLayer.TOP_RIGHT)


## 角内数字与四角同档：桌面 20 配 12 号字，手机 18 配 11 号字。
static func _corner_font_size(side: float) -> int:
	return clampi(roundi(side * 0.62), 9, 13)


## 奖励角标：深底圆牌 + 语义色描边 + 居中数字，直径与四角同档。
func _make_reward_badge(side: float) -> Panel:
	var badge := Panel.new()
	badge.name = REWARD_BADGE_NAME
	var style := StyleBoxFlat.new()
	style.bg_color = UITheme.alpha("color-bg", 0.88)
	style.border_color = UITheme.color("color-accent-strong")
	style.set_border_width_all(1)
	style.set_corner_radius_all(roundi(side * 0.5))
	style.set_content_margin_all(0)
	badge.add_theme_stylebox_override("panel", style)
	badge.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var label := UIControls.label(reward, _corner_font_size(side), false)
	label.name = REWARD_NAME
	label.set_anchors_preset(Control.PRESET_FULL_RECT)
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	label.add_theme_color_override("font_color", UITheme.color("color-text"))
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	badge.add_child(label)
	return badge
