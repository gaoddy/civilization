class_name RiverGoldPill
extends PanelContainer
## 招募河道居中的金币胶囊：「剩余/上限」+ 金币图标，图标固定在数值右侧。
##
## 只承担展示，金额由 `set_amount` 写入；尺寸取 `river-gold-width` / `river-gold-height`，
## 淘汰后由调用方隐藏。

const NODE_NAME := "RecruitGoldTile"
const ICON_NODE_NAME := "RiverGoldCoin"
const VALUE_NODE_NAME := "RiverGoldValue"

var _label: Label = null
## 底板可读内容区尺寸：字号按它收小，图标与文字都不压住两端装饰。
var _content_size := Vector2.ZERO
var _icon_side := 0


func _init() -> void:
	name = NODE_NAME
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	var width := UITheme.stage_metric("river-gold-width")
	var height := UITheme.stage_metric("river-gold-height")
	custom_minimum_size = Vector2(width, height)
	var plate_rect := Rect2(Vector2.ZERO, Vector2(width, height))
	_content_size = plate_rect.size

	# 资源包底板自带边与材质：两端等比、中段拉伸，面板本身留空；
	# 缺图时回退主题胶囊并叠框体材质。
	var plate := GamePackArt.texture(GamePackArt.GOLD_PLATE)
	if plate != null:
		var art := PackPlate.new()
		art.name = "PackPlate"
		art.texture = plate
		art.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		add_child(art)
		add_theme_stylebox_override("panel", StyleBoxEmpty.new())
		_content_size = GamePackArt.plate_content_rect(GamePackArt.GOLD_PLATE, plate_rect).size
	else:
		var box := UITheme.pill_style("accent")
		# 与 `UIControls.pill_label` 一致：底色压半透，数字底板才透得出来。
		box.bg_color.a = minf(box.bg_color.a, 0.55)
		add_theme_stylebox_override("panel", box)
		FrameMaterial.apply(self, FrameMaterial.Style.BEVEL, {
			"tint": UITheme.color("color-accent"),
			"surface": true,
		})

	var row := HBoxContainer.new()
	row.alignment = BoxContainer.ALIGNMENT_CENTER
	row.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.size_flags_vertical = Control.SIZE_EXPAND_FILL
	row.add_theme_constant_override("separation", UITheme.space("space-xs"))
	row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(row)

	_label = UIControls.label("", UITheme.font_size("font-caption"), false)
	_label.name = VALUE_NODE_NAME
	_label.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_label.add_theme_color_override("font_color", UITheme.color("color-accent"))
	if plate != null:
		_label.add_theme_color_override("font_color", GamePackArt.plate_text_color())
	var digits := GamePackArt.digits_font()
	if digits != null:
		_label.add_theme_font_override("font", digits)
	row.add_child(_label)

	_icon_side = maxi(10, roundi(float(height) * 0.62))
	var coin := CoinIcon.new()
	coin.name = ICON_NODE_NAME
	coin.custom_minimum_size = Vector2(_icon_side, _icon_side)
	coin.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	row.add_child(coin)


## 写入剩余金币与本回合到手上限；上限低于剩余（出售等额外收入）时按剩余显示。
## 面板尺寸固定，字号按底板内容区收紧，避免数字压住两端装饰。
func set_amount(gold: int, cap: int) -> void:
	var total := maxi(cap, gold)
	_label.text = "%d/%d" % [gold, total]
	_fit_label()
	accessibility_name = "%s %d/%d" % [tr("ui.game.side_panel.gold"), gold, total]


func _fit_label() -> void:
	var font := _label.get_theme_font("font")
	var reserve := float(_icon_side) + float(UITheme.space("space-xs"))
	var start := UITheme.font_size("font-body-sm")
	if ScreenProfile.device_kind() != ScreenProfile.DEVICE_PHONE:
		start = UITheme.font_size("font-body")
	var size := GamePackArt.fit_font_size(
		font,
		_label.text,
		_content_size,
		start,
		UITheme.font_size("font-micro"),
		reserve,
	)
	_label.add_theme_font_size_override("font_size", size)


## 金币图标：位图钱币铺满控件；缺图时回退 24×24 网格上的矢量圆形方孔钱。
class CoinIcon extends Control:
	const TEXTURE_PATH := "res://assets/common/ui/icons/coin.png"

	var _texture := UIArt.texture(TEXTURE_PATH)

	func _init() -> void:
		mouse_filter = Control.MOUSE_FILTER_IGNORE
		var packed := GamePackArt.texture(GamePackArt.COIN_ICON)
		if packed != null:
			_texture = packed
		resized.connect(queue_redraw)

	func _draw() -> void:
		if size.x <= 0.0 or size.y <= 0.0:
			return
		var rect := Rect2(Vector2.ZERO, size)
		if _texture != null:
			draw_texture_rect(_texture, rect, false)
			return
		Icons.draw(self, "coin", rect, UITheme.color("color-accent"), 1.8)
