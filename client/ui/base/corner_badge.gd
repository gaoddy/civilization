class_name CornerBadge
extends Control
## 圆形角标：圆盘底盘、描边与受光，内容按变体居中绘制或放进子节点。
##
## 费用变体是不透明金底、2px 深色圆边与白字数字；时代变体是深底、时代色铜边与
## 顶部受光，象形由 `EraGlyph` 画在底盘上。卡面四角、图标按钮与棋盘技能共用同一套
## 底盘、边长档与落点。
##
## 变体与时代 id 导出：拖拽预览与战斗克隆都由 `Node.duplicate()` 生成卡面，
## 非导出变量在副本里会回退默认值。

## 角标变体。
enum Kind { COST, ERA }
## 角标落点：按钮顶部中央边线（圆心压线）、左上角内收、左侧垂直居中。
enum Slot { TOP_CENTER_EDGE, TOP_LEFT, LEFT_CENTER }

## 费用牌深色圆边的宽度。
const COST_BORDER := 2.0

@export var kind := Kind.COST
## 时代 id；仅 `Kind.ERA` 使用。
@export var era_id := ""

var _plate_side := 0.0
var _font_size := 0


## 费用变体：金底白字，文本与字号由调用方给出；空值与「—」不画底盘。
static func cost(
	text := "",
	font_size := 0,
	label_name := "CostValue",
	node_name := "CostBadge",
) -> CornerBadge:
	var badge := CornerBadge.new()
	badge.name = node_name
	badge._setup_badge(Kind.COST, font_size, label_name)
	badge.set_text(text)
	return badge


## 子类（如 `EraGlyph`）复用的初始化：只建底板与文本子节点，不画内容。
func _setup_badge(kind_value: Kind, font_size: int, label_name: String, side := 0.0) -> void:
	kind = kind_value
	_font_size = font_size if font_size > 0 else UITheme.font_size("font-micro")
	_plate_side = side if side > 0.0 else float(_font_size + 4)
	custom_minimum_size = Vector2(_plate_side, _plate_side)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	if kind == Kind.COST:
		var label := UIControls.label("", _font_size, false)
		label.name = label_name
		label.set_anchors_preset(Control.PRESET_FULL_RECT)
		label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		label.add_theme_color_override("font_color", UITheme.color("color-white"))
		label.mouse_filter = Control.MOUSE_FILTER_IGNORE
		add_child(label)
	resized.connect(queue_redraw)


func _draw() -> void:
	if not draws_chrome():
		return
	if kind == Kind.ERA:
		_draw_era()
	else:
		_draw_cost()
	_draw_content()


## 内容绘制：费用由子节点 Label 承担；时代由 `EraGlyph` 覆盖画象形。
func _draw_content() -> void:
	pass


## 费用：纯亮金圆底，外圈 2px 深色圆边压在图标框上，白字落在圆心。
func _draw_cost() -> void:
	var center := size * 0.5
	var radius := minf(size.x, size.y) * 0.5
	draw_circle(center, radius, UITheme.color("color-bg"))
	draw_circle(center, maxf(radius - COST_BORDER, 0.0), UITheme.color("color-accent"))


## 时代：深底 + 时代色铜边 + 顶部受光，与卡框同一套合金色。
func _draw_era() -> void:
	var tint := FrameMaterial.tint_for_era(era_id)
	var center := size * 0.5
	var radius := minf(size.x, size.y) * 0.5
	draw_circle(center, radius, UITheme.alpha("color-bg", 0.88))
	draw_arc(center, radius - 0.5, 0.0, TAU, 32, UITheme.fade(tint, 0.85), 1.0, true)
	draw_arc(
		center,
		radius - 1.6,
		-PI * 0.85,
		-PI * 0.15,
		16,
		UITheme.fade(UITheme.color("color-accent").lightened(0.45), 0.42),
		1.0,
		true,
	)


## 是否画底盘：费用在空值与「—」时只留文字或不画；时代始终有底盘。
func draws_chrome() -> bool:
	if kind == Kind.ERA:
		return true
	var label := get_child(0) as Label
	if label == null:
		return false
	var value := label.text.strip_edges()
	return value != "" and value != "—"


func set_text(text: String) -> void:
	var label := get_child(0) as Label
	if label != null and label.text != text:
		label.text = text
		queue_redraw()


## 当前数字文本；测试与角标刷新按文本比对。
func get_text() -> String:
	var label := get_child(0) as Label
	return label.text if label != null else ""


## 费用变体：负数隐藏并清空，非负显示数字。
func set_cost(value: int) -> void:
	visible = value >= 0
	set_text(str(value) if value >= 0 else "")


## 按容器尺寸设定边长：图标按钮角标与棋盘技能随按钮缩放。
func set_plate_side(value: float) -> void:
	_plate_side = value
	custom_minimum_size = Vector2(value, value)
	if size != Vector2(value, value):
		size = Vector2(value, value)
	queue_redraw()


func set_font_size(value: int) -> void:
	_font_size = value
	var label := get_child(0) as Label
	if label != null:
		label.add_theme_font_size_override("font_size", value)
	queue_redraw()


## 边长与字号一起按角标档位设定。
func fit_side(side: float) -> void:
	set_plate_side(side)
	set_font_size(font_for_side(side))


## 角标边长 → 字号档：边长越大字号越大，费用牌与按钮角标共用。
static func font_for_side(side: float) -> int:
	if side >= 24.0:
		return UITheme.font_size("font-body")
	if side >= 20.0:
		return UITheme.font_size("font-body-sm")
	if side >= 18.0:
		return UITheme.font_size("font-caption")
	return UITheme.font_size("font-micro")


## 按落点摆放：边长取当前牌面，`inset` 只对左上与左侧落点生效。
func place(slot: Slot, inset := 0.0) -> void:
	place_in(self, slot, minf(size.x, size.y), inset)


## 角标落点的统一几何：锚点 + 偏移，费用牌与次数角标共用。
static func place_in(control: Control, slot: Slot, side: float, inset := 0.0) -> void:
	match slot:
		Slot.TOP_CENTER_EDGE:
			# 圆心落在顶部中央边线上：水平居中，垂直半枚探出框外。
			control.set_anchors_preset(Control.PRESET_CENTER_TOP)
			control.offset_left = -side * 0.5
			control.offset_right = side * 0.5
			control.offset_top = -side * 0.5
			control.offset_bottom = side * 0.5
		Slot.TOP_LEFT:
			control.set_anchors_preset(Control.PRESET_TOP_LEFT)
			control.offset_left = inset
			control.offset_right = inset + side
			control.offset_top = inset
			control.offset_bottom = inset + side
		Slot.LEFT_CENTER:
			control.set_anchors_preset(Control.PRESET_CENTER_LEFT)
			control.offset_left = inset
			control.offset_right = inset + side
			control.offset_top = -side * 0.5
			control.offset_bottom = side * 0.5
