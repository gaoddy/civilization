class_name GameTurnBadge
extends Control
## 河道最左的回合数：固定尺寸（桌面 120×44、手机 96×30）。
## 文字在包内可读内容区内水平居中，垂直居中于组件；可读内容区只决定左右留白与可用字号。
##
## 只负责呈现：回合文案由调用方翻译后传入（`set_text`），组件不读全局状态。
## 高度随河道行高度，底板铺满组件；缺 `turn_plate` 时不建底板，文字直接居中。

var _label: Label = null
## 资源包底板：有包内贴图才创建，节点名固定 `TurnBadge` 供测试与文档定位。
var _plate: PackPlate = null
var _box := Vector2.ZERO


## `badge_name` 为组件根节点名（RecruitTurnBadge / CombatTurnBadge）；
## `label_name` 保持 RecruitTurnLabel / CombatTurnLabel，供既有测试定位。
func _init(badge_name: String, label_name: String) -> void:
	name = badge_name
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_box = Vector2(
		UITheme.stage_metric("river-turn-width"), UITheme.stage_metric("river-height")
	)
	custom_minimum_size = _box
	set_anchors_preset(Control.PRESET_LEFT_WIDE)
	offset_left = UITheme.space("space-lg")
	offset_right = offset_left + _box.x
	offset_top = 0.0
	offset_bottom = 0.0

	_plate = _build_plate()
	_label = UIControls.label("", _start_font_size(), false)
	_label.name = label_name
	_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_label.set_anchors_preset(Control.PRESET_TOP_LEFT)
	_place_label()
	_apply_style()
	add_child(_label)


## 底板：铺满固定盒，三段绘制由 PackPlate 承担；缺图返回 null。
func _build_plate() -> PackPlate:
	var loaded := GamePackArt.texture(GamePackArt.TURN_PLATE)
	if loaded == null:
		return null
	var art := PackPlate.new()
	art.name = "TurnBadge"
	art.texture = loaded
	art.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	add_child(art)
	return art


## 文字矩形取底板可读内容区的宽高，垂直居中于组件；无底板时退化为整个固定盒。
## `PLATE_CONTENT` 的上下留白并不对称（各包上下沿不同），直接沿用会让文字偏高或偏低。
func _content_rect() -> Rect2:
	if _plate != null:
		var content := GamePackArt.plate_content_rect(
			GamePackArt.TURN_PLATE, Rect2(Vector2.ZERO, _box)
		)
		var top := (_box.y - content.size.y) * 0.5
		return Rect2(Vector2(content.position.x, top), content.size)
	return Rect2(Vector2.ZERO, _box)


func _place_label() -> void:
	var content := _content_rect()
	_label.offset_left = content.position.x
	_label.offset_top = content.position.y
	_label.offset_right = content.end.x
	_label.offset_bottom = content.end.y


## 文字色与数字字形：底板可用时取包内底色与字形，缺图沿用主题弱化色。
func _apply_style() -> void:
	var color := (
		GamePackArt.plate_text_color() if _plate != null
		else UITheme.color("color-text-dim")
	)
	_label.add_theme_color_override("font_color", color)
	var digits := GamePackArt.digits_font()
	if digits != null:
		_label.add_theme_font_override("font", digits)


## 起始字号：桌面 font-body、手机 font-body-sm，与招募/战斗共用。
func _start_font_size() -> int:
	if ScreenProfile.device_kind() == ScreenProfile.DEVICE_PHONE:
		return UITheme.font_size("font-body-sm")
	return UITheme.font_size("font-body")


## 写入已翻译的回合文案；固定内容区放不下时按内容区收紧字号。
func set_text(text: String) -> void:
	_label.text = text
	var font := _label.get_theme_font("font")
	var size := GamePackArt.fit_font_size(
		font,
		text,
		_content_rect().size,
		_start_font_size(),
		UITheme.font_size("font-micro"),
	)
	_label.add_theme_font_size_override("font_size", size)
