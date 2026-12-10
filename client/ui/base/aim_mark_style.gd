class_name AimMarkStyle
extends RefCounted
## 技能指向角标的按包动画参数：解析包内 JSON，并按参数算出四角权重与绘制。
##
## 参数表随资源包下发：默认包 `assets/common/ui/hud/aim_marks.json`，风格包
## `assets/packs/<id>/common/ui/hud/aim_marks.json`；缺文件、坏 JSON 或缺字段都
## 回退本文件的默认值，默认值复刻接入前的静态角标（透明度 0.62、不缩放）。
##
## 四角顺序按顺时针：左上、右上、右下、左下；`sequence` 与 `sweep` 都按这个顺序推进。
## 时钟由调用方传入（瞄准层用 `_time`），本模块不读系统时间，无头冒烟可按固定时刻断言。

const MODE_STATIC := "static"
const MODE_BREATH := "breath"
const MODE_SEQUENCE := "sequence"
const MODE_SWEEP := "sweep"
const MODES := [MODE_STATIC, MODE_BREATH, MODE_SEQUENCE, MODE_SWEEP]

## 四角数量：左上、右上、右下、左下。
const CORNER_COUNT := 4
## 贴图只取角区的比例：四角各取源图四分之一区域，不随卡面比例拉伸。
const CORNER_SOURCE_RATIO := 0.34
## 角标相对卡片内缩的距离。
const CORNER_INSET := 3.0
## 悬停角标的呼吸区间：在 `hover_alpha` 之上压暗这么多，保持接入前的起伏幅度。
const HOVER_ALPHA_SPAN := 0.24

## 默认值复刻静态角标：不缩放、不呼吸，行为与未接入动画时一致。
const DEFAULTS := {
	"version": 1,
	"mode": MODE_STATIC,
	"period": 1.2,
	"alpha_min": 0.62,
	"alpha_max": 0.62,
	"scale_min": 1.0,
	"scale_max": 1.0,
	"stagger": 0.14,
	"width": 0.32,
	"direction": 1,
	"hover_scale": 1.14,
	"hover_alpha": 0.96,
}

static var _cache: Dictionary = {}


## 参数表文件名；缺失时由 `Appearance` 回退默认包。
static func file_name() -> String:
	return "aim_marks.json"


## 当前资源包的参数表，结果按解析路径缓存。
static func for_pack(pack_id := "") -> Dictionary:
	var id := pack_id if pack_id != "" else Appearance.current()
	var path := Appearance.pack_hud_asset(id, file_name())
	if path == "":
		return defaults()
	if not _cache.has(path):
		_cache[path] = _load(path)
	return (_cache[path] as Dictionary).duplicate()


## 默认参数：静态角标。
static func defaults() -> Dictionary:
	return DEFAULTS.duplicate()


## 解析 JSON 数据：非法结构、未知模式与越界数值都回退默认值，不抛错。
static func parse(data: Variant) -> Dictionary:
	var style := defaults()
	if not (data is Dictionary):
		return style
	var source: Dictionary = data
	if source.has("version") and not (source["version"] is int or source["version"] is float):
		return style
	var mode := str(source.get("mode", MODE_STATIC))
	if not MODES.has(mode):
		mode = MODE_STATIC
	style["mode"] = mode
	style["period"] = _number(source, "period", style["period"], 0.2, 10.0)
	style["alpha_min"] = _number(source, "alpha_min", style["alpha_min"], 0.0, 1.0)
	style["alpha_max"] = _number(source, "alpha_max", style["alpha_max"], 0.0, 1.0)
	style["scale_min"] = _number(source, "scale_min", style["scale_min"], 0.5, 1.5)
	style["scale_max"] = _number(source, "scale_max", style["scale_max"], 0.5, 1.5)
	style["stagger"] = _number(source, "stagger", style["stagger"], -1.0, 1.0)
	style["width"] = _number(source, "width", style["width"], 0.05, 1.0)
	style["direction"] = -1.0 if _number(source, "direction", 1.0, -1.0, 1.0) < 0.0 else 1.0
	style["hover_scale"] = _number(source, "hover_scale", style["hover_scale"], 0.5, 1.5)
	style["hover_alpha"] = _number(source, "hover_alpha", style["hover_alpha"], 0.0, 1.0)
	# 下限高于上限时交换，避免 JSON 手写顺序造成四角常暗。
	if float(style["alpha_min"]) > float(style["alpha_max"]):
		style["alpha_min"] = style["alpha_max"]
	if float(style["scale_min"]) > float(style["scale_max"]):
		style["scale_min"] = style["scale_max"]
	return style


## 四角在某一时刻的权重（0 最暗，1 最亮），按顺时针顺序返回。
static func weights(style: Dictionary, time: float) -> PackedFloat32Array:
	var out := PackedFloat32Array()
	out.resize(CORNER_COUNT)
	out.fill(0.5)
	var mode := str(style.get("mode", MODE_STATIC))
	if mode == MODE_STATIC:
		return out
	var period := maxf(float(style.get("period", 1.2)), 0.2)
	var phase_time := time / period
	var width := clampf(float(style.get("width", 0.32)), 0.05, 1.0)
	var exponent := 1.0 / width
	match mode:
		MODE_BREATH:
			out.fill(0.5 + 0.5 * sin(TAU * phase_time))
		MODE_SEQUENCE:
			var stagger := clampf(float(style.get("stagger", 0.14)), -1.0, 1.0)
			for index in CORNER_COUNT:
				var phase := fposmod(phase_time - float(index) * stagger, 1.0)
				out[index] = pow(0.5 + 0.5 * cos(TAU * phase), exponent)
		MODE_SWEEP:
			var direction := float(style.get("direction", 1.0))
			for index in CORNER_COUNT:
				var phase := fposmod(phase_time - direction * float(index) * 0.25, 1.0)
				out[index] = 0.15 + 0.85 * pow(0.5 + 0.5 * cos(TAU * phase), exponent)
	return out


## 按权重算单个角标的透明度与缩放。
static func alpha_for(style: Dictionary, weight: float) -> float:
	var w := clampf(weight, 0.0, 1.0)
	return lerpf(float(style.get("alpha_min", 0.62)), float(style.get("alpha_max", 0.62)), w)


static func scale_for(style: Dictionary, weight: float) -> float:
	var w := clampf(weight, 0.0, 1.0)
	return lerpf(float(style.get("scale_min", 1.0)), float(style.get("scale_max", 1.0)), w)


## 画四角角标；`hovered` 时按悬停参数放大提亮，忽略逐角权重，保持整体呼吸。
static func draw_corners(
	canvas: CanvasItem,
	rect: Rect2,
	texture: Texture2D,
	style: Dictionary,
	time: float,
	hovered: bool,
	mark_size := -1.0,
	inset := -1.0
) -> void:
	if canvas == null or texture == null or rect.size == Vector2.ZERO:
		return
	var texture_size := texture.get_size()
	if texture_size.x <= 0.0 or texture_size.y <= 0.0:
		return
	var inner := rect.grow(-(CORNER_INSET if inset < 0.0 else inset))
	if inner.size.x <= 0.0 or inner.size.y <= 0.0:
		return
	var base_mark := (
		float(UITheme.stage_metric("aim-mark-size"))
		if mark_size <= 0.0
		else mark_size
	)
	if hovered:
		base_mark *= float(style.get("hover_scale", 1.14)) * (1.0 + 0.04 * hover_pulse(style, time))
	base_mark = minf(base_mark, minf(inner.size.x, inner.size.y) * 0.5)
	if base_mark <= 0.0:
		return
	var weights := weights(style, time)
	var source_size := texture_size * CORNER_SOURCE_RATIO
	var source_tail := texture_size - source_size
	var regions := [
		Rect2(Vector2.ZERO, source_size),
		Rect2(Vector2(source_tail.x, 0.0), source_size),
		Rect2(source_tail, source_size),
		Rect2(Vector2(0.0, source_tail.y), source_size),
	]
	for index in CORNER_COUNT:
		var mark := base_mark
		var alpha := hover_alpha(style, time) if hovered else alpha_for(style, weights[index])
		if not hovered:
			mark *= scale_for(style, weights[index])
		if alpha <= 0.0:
			continue
		var destination := _corner_origin(inner, mark, index)
		canvas.draw_texture_rect_region(
			texture,
			Rect2(destination, Vector2(mark, mark)),
			regions[index],
			UITheme.alpha("color-white", clampf(alpha, 0.0, 1.0)),
		)


## 缺贴图时的程序化角标：同样是四角顺序，逐角明暗由权重决定。
static func draw_fallback_corners(
	canvas: CanvasItem,
	rect: Rect2,
	color: Color,
	style: Dictionary,
	time: float,
	hovered: bool,
	mark_size := -1.0,
	inset := -1.0
) -> void:
	if canvas == null or rect.size == Vector2.ZERO:
		return
	var inner := rect.grow(-(CORNER_INSET if inset < 0.0 else inset))
	if inner.size.x <= 0.0 or inner.size.y <= 0.0:
		return
	var mark := (
		float(UITheme.stage_metric("aim-mark-size")) * 0.55
		if mark_size <= 0.0
		else mark_size
	)
	mark = minf(mark, minf(inner.size.x, inner.size.y) * 0.5)
	var width := UITheme.factor("aim-arc-width", 3.5) * 1.6
	var weights := weights(style, time)
	for index in CORNER_COUNT:
		var alpha := hover_alpha(style, time) if hovered else alpha_for(style, weights[index])
		if alpha <= 0.0:
			continue
		var origin := _corner_origin(inner, mark, index)
		var through := _corner_inward(index) * mark
		var along := _corner_along(index) * mark
		canvas.draw_line(origin, origin + along, UITheme.fade(color, alpha), width, true)
		canvas.draw_line(origin, origin + through, UITheme.fade(color, alpha), width, true)


## 悬停呼吸：与接入前的 `aim-pulse` 同一节奏，参数只改幅度。
static func hover_pulse(style: Dictionary, time: float) -> float:
	var period := maxf(float(style.get("period", 1.2)), 0.2)
	return 0.5 + 0.5 * sin(time * TAU / period)


static func hover_alpha(style: Dictionary, time: float) -> float:
	var peak := float(style.get("hover_alpha", 0.96))
	return lerpf(peak - HOVER_ALPHA_SPAN, peak, hover_pulse(style, time))


## 角标左上角：0 左上、1 右上、2 右下、3 左下。
static func _corner_origin(inner: Rect2, mark: float, index: int) -> Vector2:
	match index:
		1:
			return Vector2(inner.end.x - mark, inner.position.y)
		2:
			return inner.end - Vector2(mark, mark)
		3:
			return Vector2(inner.position.x, inner.end.y - mark)
		_:
			return inner.position


## 每条角标沿边方向：顺时针，与四角顺序一致。
static func _corner_along(index: int) -> Vector2:
	match index:
		1:
			return Vector2(-1.0, 0.0)
		2:
			return Vector2(-1.0, 0.0)
		3:
			return Vector2(1.0, 0.0)
		_:
			return Vector2(1.0, 0.0)


## 每条角标朝卡内的方向。
static func _corner_inward(index: int) -> Vector2:
	match index:
		1:
			return Vector2(0.0, 1.0)
		2:
			return Vector2(0.0, -1.0)
		3:
			return Vector2(0.0, -1.0)
		_:
			return Vector2(0.0, 1.0)


static func _number(data: Dictionary, key: String, fallback: Variant, low: float, high: float) -> float:
	var value: Variant = data.get(key, fallback)
	if not (value is int or value is float):
		return float(fallback)
	return clampf(float(value), low, high)


static func _load(path: String) -> Dictionary:
	var resource: Variant = load(path)
	if resource is JSON:
		return parse((resource as JSON).data)
	return defaults()
