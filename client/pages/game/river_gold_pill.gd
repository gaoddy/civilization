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


func _init() -> void:
	name = NODE_NAME
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	var width := UITheme.stage_metric("river-gold-width")
	var height := UITheme.stage_metric("river-gold-height")
	custom_minimum_size = Vector2(width, height)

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

	var icon_side := maxi(10, roundi(float(height) * 0.62))
	var coin := CoinIcon.new()
	coin.name = ICON_NODE_NAME
	coin.custom_minimum_size = Vector2(icon_side, icon_side)
	coin.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	row.add_child(coin)


## 写入剩余金币与本回合到手上限；上限低于剩余（出售等额外收入）时按剩余显示。
func set_amount(gold: int, cap: int) -> void:
	var total := maxi(cap, gold)
	_label.text = "%d/%d" % [gold, total]
	accessibility_name = "%s %d/%d" % [tr("ui.game.side_panel.gold"), gold, total]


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
