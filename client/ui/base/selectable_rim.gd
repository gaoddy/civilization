class_name SelectableRim
extends Control
## 可选外圈：在宿主内容外侧留出的空隙里画可选态描边、悬停流光与目标态四角角标。
##
## 视觉层，不参与布局、不拦截输入，也不读取业务状态；宿主组件负责把内容向内收出
## `selectable-gutter`，再调用 `attach()` 挂上本层。可选值由调用方用
## `set_available()` 给出，目标态由瞄准层用 `set_target()` 给出。
##
## 描边贴住空隙内沿：`gutter` 为宿主内容的内缩量，外圈半径跟随宿主圆角。
## 可选态低幅呼吸，悬停时提亮并加一道流光；目标态改画四角角标，角标参数取
## `AimMarkStyle`（随资源包），本层只传尺寸与时钟。

const HOLDER_NAME := "SelectableRimHolder"
const LAYER_NAME := "SelectableRimLayer"
## 可选态描边透明度：呼吸基值与幅度。
const AVAILABLE_ALPHA := 0.36
const AVAILABLE_ALPHA_SPAN := 0.22
## 悬停描边透明度与流光峰值。
const HOVER_ALPHA := 0.82
const FLOW_ALPHA := 0.55
## 流光沿周长覆盖的比例。
const FLOW_WINDOW := 0.18
## 周长采样步长（画布单位）：越小越顺滑，悬停时只有一份在画。
const PERIMETER_STEP := 5.0

var gutter := 0.0
var color := Color.WHITE
var radius := 0.0
var mark_texture: Texture2D = null
var mark_style: Dictionary = {}
var mark_size := 0.0

var available := false
var target := false
var hovered := false
## 瞄准层接管指针时，宿主自身收不到悬停信号，由瞄准层直接给出目标悬停态。
var target_hovered := false
## 目标态时把宿主面板底色与描边临时透明：外圈空隙透出页面背景，只留外圈描边与四角角标。
## 由 `attach_panel()` 开启；退出目标态后还原挂接时捕获的面板样式。
var clear_panel_on_target := false

var _host: Control = null
var _holder: Node2D = null
var _time := 0.0
## 外圈样式盒复用：可选态每个候选逐帧呼吸，避免每帧新建 StyleBoxFlat。
var _ring_box: StyleBoxFlat = null
## 进入目标态前宿主的面板样式；退出目标态时原样写回。
var _panel_style: StyleBoxFlat = null


## 给 `host` 挂一层可选外圈；重复调用返回已有实例，不叠加多份。
## `opts` 支持 `gutter`、`color`、`radius`、`mark_texture`、`mark_style`、
## `mark_size`。
static func attach(host: Control, opts: Dictionary = {}) -> SelectableRim:
	if host == null:
		return null
	var existing := host.get_node_or_null(HOLDER_NAME) as Node2D
	if existing != null:
		return existing.get_node_or_null(LAYER_NAME) as SelectableRim
	var holder := Node2D.new()
	holder.name = HOLDER_NAME
	host.add_child(holder)
	var rim := new()
	rim.name = LAYER_NAME
	rim._host = host
	rim._holder = holder
	rim.mouse_filter = Control.MOUSE_FILTER_IGNORE
	rim.gutter = float(opts.get("gutter", UITheme.stage_metric("selectable-gutter")))
	var color_value: Variant = opts.get("color")
	rim.color = color_value if color_value is Color else UITheme.color("color-accent")
	rim.radius = float(opts.get("radius", UITheme.radius("radius-md")))
	var texture_value: Variant = opts.get("mark_texture")
	rim.mark_texture = texture_value if texture_value is Texture2D else null
	var style_value: Variant = opts.get("mark_style")
	rim.mark_style = style_value if style_value is Dictionary else {}
	rim.mark_size = float(opts.get("mark_size", UITheme.stage_metric("selectable-mark-size")))
	holder.add_child(rim)
	rim._sync_rect()
	host.resized.connect(rim._sync_rect)
	host.mouse_entered.connect(rim._set_hovered.bind(true))
	host.mouse_exited.connect(rim._set_hovered.bind(false))
	# 外圈始终压在内容之上：宿主新增子节点后把持有层提到末尾。
	host.child_entered_tree.connect(rim._raise_holder)
	rim.set_process(false)
	return rim


## 把面板内容按 `gutter` 向内收；只处理 `StyleBoxFlat` 面板，重复调用不叠加。
static func inset_panel(host: Control, gutter: float) -> void:
	if host == null or gutter <= 0.0:
		return
	var style := host.get_theme_stylebox("panel")
	if not (style is StyleBoxFlat):
		return
	var box := (style as StyleBoxFlat).duplicate() as StyleBoxFlat
	box.content_margin_left += gutter
	box.content_margin_top += gutter
	box.content_margin_right += gutter
	box.content_margin_bottom += gutter
	host.add_theme_stylebox_override("panel", box)


## 挂外圈并把面板内容内缩，卡片容器与面板按钮共用。
static func attach_panel(host: Control, opts: Dictionary = {}) -> SelectableRim:
	var rim := attach(host, opts)
	if rim != null:
		inset_panel(host, rim.gutter)
		rim.clear_panel_on_target = true
	return rim


## 把自由布局的子控件按 `gutter` 向内收，Button 内的图标格使用。
static func inset_child(child: Control, gutter: float) -> void:
	if child == null or gutter <= 0.0:
		return
	child.offset_left = gutter
	child.offset_top = gutter
	child.offset_right = -gutter
	child.offset_bottom = -gutter


func set_available(value: bool) -> void:
	if available == value:
		return
	available = value
	_sync_process()
	queue_redraw()


func set_target(value: bool) -> void:
	if target == value:
		return
	target = value
	if not value:
		target_hovered = false
	_sync_target_panel()
	_sync_process()
	queue_redraw()


## 目标态清空宿主面板的底色与描边，退出时还原；面板内容边距不变，布局不受影响。
func _sync_target_panel() -> void:
	if not clear_panel_on_target or _host == null or not is_instance_valid(_host):
		return
	if target:
		if _panel_style == null:
			var style := _host.get_theme_stylebox("panel")
			if not (style is StyleBoxFlat):
				return
			_panel_style = style as StyleBoxFlat
		var clear := _panel_style.duplicate() as StyleBoxFlat
		clear.bg_color = UITheme.color("color-transparent")
		clear.border_color = UITheme.color("color-transparent")
		_host.add_theme_stylebox_override("panel", clear)
	elif _panel_style != null:
		_host.add_theme_stylebox_override("panel", _panel_style)
		_panel_style = null


## 目标悬停：与宿主自身的悬停分开记录，瞄准层接管指针时仍能表达命中。
func set_target_hovered(value: bool) -> void:
	if target_hovered == value:
		return
	target_hovered = value
	_sync_process()
	queue_redraw()


func set_hovered(value: bool) -> void:
	_set_hovered(value)


func _set_hovered(value: bool) -> void:
	if hovered == value:
		return
	hovered = value
	_sync_process()
	queue_redraw()


func _sync_process() -> void:
	set_process(available or target or hovered or target_hovered)


func _sync_rect() -> void:
	if _host == null:
		return
	position = Vector2.ZERO
	size = _host.size
	queue_redraw()


func _raise_holder(_child: Node) -> void:
	if _host == null or _holder == null:
		return
	# 宿主可能正在批量添加子节点，立即移动会触发 Godot 的「父节点正忙」错误。
	_raise_holder_deferred.call_deferred()


func _raise_holder_deferred() -> void:
	if not is_instance_valid(_host) or not is_instance_valid(_holder):
		return
	var last := _host.get_child_count() - 1
	if last < 0 or _holder.get_index() == last:
		return
	_host.move_child(_holder, last)


func _process(delta: float) -> void:
	if not is_visible_in_tree():
		return
	_time += delta
	queue_redraw()


func _draw() -> void:
	if not available and not hovered and not target:
		return
	if target:
		_draw_target()
		return
	var width := UITheme.factor(
		"selectable-rim-width-hover" if hovered else "selectable-rim-width", 1.5
	)
	var alpha := HOVER_ALPHA if hovered else _available_alpha()
	var rect := _ring_rect(width)
	if rect.size.x <= 0.0 or rect.size.y <= 0.0:
		return
	_draw_ring(rect, alpha, width)
	if hovered:
		_draw_flow(rect, width)


func _available_alpha() -> float:
	var period := maxf(UITheme.factor("selectable-pulse", 2.4), 0.2)
	var pulse := 0.5 + 0.5 * sin(_time * TAU / period)
	return AVAILABLE_ALPHA + AVAILABLE_ALPHA_SPAN * pulse


## 目标态：外圈压暗作底，四角角标按当前资源包参数呼吸；命中时放大提亮。
func _draw_target() -> void:
	var width := UITheme.factor("selectable-rim-width", 1.5)
	var rect := _ring_rect(width)
	if rect.size.x > 0.0 and rect.size.y > 0.0:
		_draw_ring(rect, 0.30, width)
	var bounds := Rect2(Vector2.ZERO, size)
	var marked := hovered or target_hovered
	if mark_texture != null:
		AimMarkStyle.draw_corners(
			self, bounds, mark_texture, mark_style, _time, marked, mark_size, 0.0
		)
	else:
		AimMarkStyle.draw_fallback_corners(
			self, bounds, color, mark_style, _time, marked, mark_size, 0.0
		)


## 外圈矩形：线宽贴住空隙内沿，落在内容边缘与框体边框之间。
func _ring_rect(width: float) -> Rect2:
	var inset := maxf(gutter - width, 0.0)
	return Rect2(inset, inset, size.x - inset * 2.0, size.y - inset * 2.0)


func _draw_ring(rect: Rect2, alpha: float, width: float) -> void:
	if _ring_box == null:
		_ring_box = StyleBoxFlat.new()
		_ring_box.bg_color = UITheme.color("color-transparent")
	_ring_box.border_color = UITheme.fade(color, alpha)
	_ring_box.set_border_width_all(maxi(1, roundi(width)))
	_ring_box.set_corner_radius_all(roundi(radius + width * 0.5))
	draw_style_box(_ring_box, rect)


## 悬停流光：沿外圈周长取一段亮线，带两端渐隐。
func _draw_flow(rect: Rect2, width: float) -> void:
	var points := _perimeter(rect, radius + width * 0.5)
	var count := points.size()
	if count < 4:
		return
	var period := maxf(UITheme.factor("selectable-flow", 1.8), 0.2)
	var phase := fposmod(_time / period, 1.0)
	var window := maxi(4, int(float(count) * FLOW_WINDOW))
	var start := int(phase * float(count))
	for index in window:
		var current := (start + index) % count
		var following := (current + 1) % count
		var t := float(index) / float(window)
		var alpha := sin(PI * t) * FLOW_ALPHA
		draw_line(points[current], points[following], UITheme.fade(color, alpha), width, true)


## 圆角矩形周长采样：上边、右上角、右边、右下角、下边、左下角、左边、左上角。
func _perimeter(rect: Rect2, corner: float) -> PackedVector2Array:
	var points: Array[Vector2] = []
	var r := minf(corner, minf(rect.size.x, rect.size.y) * 0.5)
	if r < 0.0:
		r = 0.0
	var x0 := rect.position.x
	var y0 := rect.position.y
	var x1 := rect.end.x
	var y1 := rect.end.y
	_add_line(points, Vector2(x0 + r, y0), Vector2(x1 - r, y0))
	_add_arc(points, Vector2(x1 - r, y0 + r), r, -PI * 0.5, 0.0)
	_add_line(points, Vector2(x1, y0 + r), Vector2(x1, y1 - r))
	_add_arc(points, Vector2(x1 - r, y1 - r), r, 0.0, PI * 0.5)
	_add_line(points, Vector2(x1 - r, y1), Vector2(x0 + r, y1))
	_add_arc(points, Vector2(x0 + r, y1 - r), r, PI * 0.5, PI)
	_add_line(points, Vector2(x0, y1 - r), Vector2(x0, y0 + r))
	_add_arc(points, Vector2(x0 + r, y0 + r), r, PI, PI * 1.5)
	return PackedVector2Array(points)


func _add_line(points: Array[Vector2], from: Vector2, to: Vector2) -> void:
	var count := maxi(1, ceili(from.distance_to(to) / PERIMETER_STEP))
	for index in count:
		points.append(from.lerp(to, float(index) / float(count)))


func _add_arc(
	points: Array[Vector2],
	center: Vector2,
	corner: float,
	start_angle: float,
	end_angle: float
) -> void:
	if corner <= 0.0:
		return
	var count := maxi(2, ceili(absf(end_angle - start_angle) * corner / PERIMETER_STEP))
	for index in count + 1:
		var angle := lerpf(start_angle, end_angle, float(index) / float(count))
		points.append(center + Vector2(cos(angle), sin(angle)) * corner)
