class_name GamePackArt
extends RefCounted
## 对局页 HUD 的资源包贴图：河流、回合、金币、倒计时、边框、图标与指向视觉。
##
## 路径统一由 `Appearance.hud_asset()` 解析，当前包缺图回退默认包，最后回退代码绘制。
## 贴图与样式按解析后的路径缓存：每个包一组，切换包后取到的是另一条路径，不会串图。

const RIVER_BAND := "river_band.png"
const TURN_PLATE := "turn_plate.png"
const GOLD_PLATE := "gold_plate.png"
const COUNTDOWN_PLATE := "countdown_plate.png"
const FRAME := "frame.png"
const COIN_ICON := "coin_icon.png"
const ICON_UPGRADE := "icon_upgrade.png"
const ICON_REROLL := "icon_reroll.png"
const ICON_FREEZE := "icon_freeze.png"
const AIM_ARROW := "aim_arrow.png"
const AIM_TARGET_FRAME := "aim_target_frame.png"
## 数字图集与 BMFont 描述：0-9、`.`、`k` 共 12 格，4 列 × 3 行。
const DIGITS := "digits.png"
const DIGITS_FONT := "digits.fnt"

## 底板两端装饰占源图宽度的比例：两端等比缩放，中段横向拉伸。
const PLATE_CAP_RATIO := 0.24
## 位图字体缩放模式：Godot 4 的 `FIXED_SIZE_SCALE_ENABLED`（FontFile 未导出该枚举名）。
const BITMAP_FONT_SCALE_ENABLED := 2
const FALLBACK_FONT := "res://assets/common/fonts/NotoSansSC-Regular-subset.ttf"

## 指向线色：默认包沿用主题强调色，风格包取对应材质方言的深色，保证落在纸面上可读。
const AIM_COLORS := {
	"china_ink": {"line": "color-pack-ink-aim", "select": "color-pack-ink-select"},
	"china_palace": {"line": "color-pack-palace-aim", "select": "color-pack-palace-select"},
	"greece_marble": {"line": "color-pack-marble-aim", "select": "color-pack-marble-select"},
}

## 底板上的文字色：宫阙底板是深朱红漆心，用浅字；其余三包底板是浅纸/石面，用墨字。
const PLATE_TEXT_COLORS := {
	"default": "ink-1000",
	"china_ink": "ink-1000",
	"china_palace": "snow-100",
	"greece_marble": "ink-1000",
}

static var _textures: Dictionary = {}
static var _styles: Dictionary = {}
static var _fonts: Dictionary = {}


## 包内 HUD 贴图；当前包与默认包都缺图时返回 null。
static func texture(asset_name: String) -> Texture2D:
	var path := Appearance.hud_asset(asset_name)
	if path == "":
		return null
	if not _textures.has(path):
		_textures[path] = UIArt.texture(path)
	return _textures[path] as Texture2D


static func has(asset_name: String) -> bool:
	return texture(asset_name) != null


## 底板按三段绘制：两端随高度等比缩放，中段横向拉伸，任意宽高都不压扁装饰。
## 用于回合绶带、金币胶囊与倒计时牌；河道长条仍用整块拉伸。
static func draw_plate(canvas: CanvasItem, loaded: Texture2D, rect: Rect2) -> void:
	if loaded == null or rect.size.x <= 0.0 or rect.size.y <= 0.0:
		return
	var texture_size := loaded.get_size()
	if texture_size.x <= 0.0 or texture_size.y <= 0.0:
		return
	var cap_source := texture_size.x * PLATE_CAP_RATIO
	var cap_width := minf(cap_source * (rect.size.y / texture_size.y), rect.size.x * 0.5)
	if cap_width <= 0.0:
		return
	canvas.draw_texture_rect_region(
		loaded,
		Rect2(rect.position, Vector2(cap_width, rect.size.y)),
		Rect2(0.0, 0.0, cap_source, texture_size.y),
	)
	canvas.draw_texture_rect_region(
		loaded,
		Rect2(
			rect.position + Vector2(rect.size.x - cap_width, 0.0),
			Vector2(cap_width, rect.size.y),
		),
		Rect2(texture_size.x - cap_source, 0.0, cap_source, texture_size.y),
	)
	var middle_width := rect.size.x - cap_width * 2.0
	if middle_width > 0.0:
		canvas.draw_texture_rect_region(
			loaded,
			Rect2(rect.position + Vector2(cap_width, 0.0), Vector2(middle_width, rect.size.y)),
			Rect2(cap_source, 0.0, texture_size.x - cap_source * 2.0, texture_size.y),
		)


## 数字字形字体：包内 `digits.fnt`（BMFont）按任意字号缩放，缺字回退项目字体。
## 缺图或导入失败时返回 null，调用方保持主题字体。
static func digits_font() -> Font:
	return font_at(Appearance.hud_asset(DIGITS_FONT))


## 指定路径的数字字形字体；账号页预览其它包时直接传该包的 `digits.fnt`。
static func font_at(path: String) -> Font:
	if path == "":
		return null
	if _fonts.has(path):
		return _fonts[path] as Font
	var loaded := load(path) as FontFile
	if loaded == null:
		return null
	var font := loaded.duplicate() as FontFile
	font.set_fixed_size_scale_mode(BITMAP_FONT_SCALE_ENABLED)
	var fallback := load(FALLBACK_FONT) as Font
	if fallback != null:
		font.set_fallbacks([fallback])
	_fonts[path] = font
	return font


## 贴图构成的整块拉伸样式；河道长条按控件矩形整体缩放。
static func plate_style(asset_name: String) -> StyleBoxTexture:
	var path := Appearance.hud_asset(asset_name)
	if path == "":
		return null
	if _styles.has(path):
		return _styles[path] as StyleBoxTexture
	var loaded := texture(asset_name)
	if loaded == null:
		return null
	var box := StyleBoxTexture.new()
	box.texture = loaded
	box.set_content_margin_all(0)
	_styles[path] = box
	return box


## 边框材质：给对局页装饰控件叠一层贴图边框，中心透明。返回是否叠上。
static func apply_frame(target: Control, node_name := "PackFrame") -> bool:
	if target == null:
		return false
	var loaded := texture(FRAME)
	if loaded == null:
		return false
	var art := TextureRect.new()
	art.name = node_name
	art.texture = loaded
	art.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	art.stretch_mode = TextureRect.STRETCH_SCALE
	art.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	art.mouse_filter = Control.MOUSE_FILTER_IGNORE
	target.add_child(art)
	return true


## 落在资源包底板上的文字色；缺图回退时调用方仍用主题色。
static func plate_text_color() -> Color:
	return plate_text_color_for(Appearance.current())


## 指定包的底板文字色；账号页预览其它包时使用。
static func plate_text_color_for(pack_id: String) -> Color:
	return UITheme.color(str(PLATE_TEXT_COLORS.get(pack_id, "snow-100")))


static func aim_line_color() -> Color:
	return _aim_color("line", "color-accent")


static func aim_select_color() -> Color:
	return _aim_color("select", "color-highlight")


static func _aim_color(key: String, token: String) -> Color:
	var entry: Dictionary = AIM_COLORS.get(Appearance.current(), {})
	return UITheme.color(str(entry.get(key, token)))
