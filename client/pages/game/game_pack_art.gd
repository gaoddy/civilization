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
const AIM_GUIDE_LINE := "aim_guide_line.png"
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

## 底板上的文字色：四包底板都是浅纸/石面，统一用墨字。
const PLATE_TEXT_COLORS := {
	"default": "ink-1000",
	"china_ink": "ink-1000",
	"china_palace": "ink-1000",
	"greece_marble": "ink-1000",
}

static var _textures: Dictionary = {}
static var _styles: Dictionary = {}
static var _fonts: Dictionary = {}


## 包内 HUD 贴图；当前包与默认包都缺图时返回 null。
static func texture(asset_name: String) -> Texture2D:
	return texture_for(Appearance.current(), asset_name)


## 指定包的 HUD 贴图，不受当前选择影响；账号页预览其它包时使用。
static func texture_for(pack_id: String, asset_name: String) -> Texture2D:
	var path := Appearance.pack_hud_asset(pack_id, asset_name)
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


## 底板可读内容区：源图比例 (x, y, w, h)，避开两端与上下装饰。
## 回合绶带、金币胶囊与倒计时牌的内容区各包不同，文字按这张表收进可读区域。
const PLATE_CONTENT := {
	"turn_plate.png": {
		"default": Rect2(0.17, 0.16, 0.66, 0.56),
		"china_ink": Rect2(0.17, 0.10, 0.66, 0.48),
		"china_palace": Rect2(0.17, 0.12, 0.66, 0.48),
		"greece_marble": Rect2(0.17, 0.16, 0.66, 0.56),
	},
	"gold_plate.png": {
		"default": Rect2(0.14, 0.18, 0.72, 0.64),
		"china_ink": Rect2(0.22, 0.10, 0.56, 0.80),
		"china_palace": Rect2(0.12, 0.18, 0.76, 0.64),
		"greece_marble": Rect2(0.15, 0.22, 0.70, 0.53),
	},
	"countdown_plate.png": {
		"default": Rect2(0.10, 0.14, 0.80, 0.72),
		"china_ink": Rect2(0.08, 0.10, 0.84, 0.80),
		"china_palace": Rect2(0.10, 0.10, 0.80, 0.68),
		"greece_marble": Rect2(0.10, 0.12, 0.80, 0.76),
	},
}
## 内容区高度取整时的最小高度，避免极小底板算出负高度。
const PLATE_CONTENT_MIN_HEIGHT := 1.0


## 当前包在指定底板上的可读内容区（源图比例）；缺条目时退回整张图。
static func plate_content(asset_name: String) -> Rect2:
	return plate_content_for(Appearance.current(), asset_name)


## 指定包在指定底板上的可读内容区；账号页预览其它包时使用。
static func plate_content_for(pack_id: String, asset_name: String) -> Rect2:
	var per_pack: Dictionary = PLATE_CONTENT.get(asset_name, {})
	return per_pack.get(pack_id, per_pack.get("default", Rect2(0.0, 0.0, 1.0, 1.0)))


## 把源图内容区映射到目标底板矩形：两端按高度等比缩放，中段横向拉伸。
static func plate_content_rect(asset_name: String, plate_rect: Rect2) -> Rect2:
	return plate_content_rect_for(Appearance.current(), asset_name, plate_rect)


## 指定包的内容区映射；预览按包取图时使用。
static func plate_content_rect_for(pack_id: String, asset_name: String, plate_rect: Rect2) -> Rect2:
	var loaded := texture_for(pack_id, asset_name)
	if loaded == null or plate_rect.size.x <= 0.0 or plate_rect.size.y <= 0.0:
		return plate_rect
	var source := loaded.get_size()
	var content := plate_content_for(pack_id, asset_name)
	var x0 := _plate_map_x(content.position.x, source, plate_rect.size)
	var x1 := _plate_map_x(content.end.x, source, plate_rect.size)
	var top := content.position.y * plate_rect.size.y
	var bottom := content.end.y * plate_rect.size.y
	return Rect2(plate_rect.position + Vector2(x0, top), Vector2(x1 - x0, bottom - top))


## 反推底板尺寸：内容区高度恰好等于 `content_size.y`，宽度二分补齐到内容区宽。
static func plate_size_for_content(asset_name: String, content_size: Vector2) -> Vector2:
	var loaded := texture(asset_name)
	var content := plate_content(asset_name)
	if loaded == null or content.size.x <= 0.0:
		return content_size
	var source := loaded.get_size()
	var height := maxf(content_size.y / content.size.y, PLATE_CONTENT_MIN_HEIGHT)
	var low := 0.0
	var high := content_size.x + source.x * height / source.y
	for _step in range(24):
		var mid := (low + high) * 0.5
		var rect := Rect2(Vector2.ZERO, Vector2(mid, height))
		if plate_content_rect(asset_name, rect).size.x >= content_size.x:
			high = mid
		else:
			low = mid
	return Vector2(high, height)


## 底板左上角相对内容区左上角的偏移：调用方按「内容区原点」定位底板。
static func plate_origin_for_content(asset_name: String, plate_size: Vector2) -> Vector2:
	var content := plate_content_rect(asset_name, Rect2(Vector2.ZERO, plate_size))
	return -content.position


## 在固定尺寸底板内收小字号：宽度含 `reserve_width`（如图标与间距），高度按字号计。
static func fit_font_size(
	font: Font, text: String, content: Vector2, start: int, min_size: int, reserve_width := 0.0
) -> int:
	if font == null or text == "":
		return start
	var size := start
	while size > min_size:
		var width := font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, size).x
		if width + reserve_width <= content.x and float(size) <= content.y:
			return size
		size -= 1
	return min_size


static func _plate_map_x(fraction: float, source: Vector2, target: Vector2) -> float:
	var cap_px := PLATE_CAP_RATIO * source.x * target.y / source.y
	if fraction <= PLATE_CAP_RATIO:
		return fraction / PLATE_CAP_RATIO * cap_px
	if fraction >= 1.0 - PLATE_CAP_RATIO:
		return target.x - (1.0 - fraction) / PLATE_CAP_RATIO * cap_px
	var middle := (fraction - PLATE_CAP_RATIO) / (1.0 - 2.0 * PLATE_CAP_RATIO)
	return cap_px + middle * (target.x - 2.0 * cap_px)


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
