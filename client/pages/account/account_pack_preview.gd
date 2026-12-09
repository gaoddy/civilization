class_name AccountPackPreview
extends PopupLayer
## 资源包预览弹窗：整张对局分区材质 + HUD 材质条，确认后切包。
##
## 只负责展示与发 `pack_chosen`；切换、持久化由账号页转给 `Appearance`。
## 打开时遮罩渐显、面板缩放淡入，大图做缓慢往返缩放；关闭时反向收起。

signal pack_chosen(pack_id: String)
signal closed

const IMAGE_RATIO := 16.0 / 9.0
## HUD 材质条的单项高度与图标边长。
const STRIP_HEIGHT := 36
## 大图最多占视口高度的比例，给标题、材质条与按钮留空间。
const IMAGE_HEIGHT_RATIO := 0.46

var _pack_id := ""
var _panel: PanelContainer = null
var _image: TextureRect = null
var _use_button: Button = null
var _zoom_tween: Tween = null
var _closing := false
var _built := false


func _init(pack_id: String) -> void:
	super(PopupLayer.Placement.CENTER, UITheme.opacity("scrim-alpha-gallery"))
	_pack_id = pack_id
	name = "PackPreviewOverlay"
	mouse_filter = Control.MOUSE_FILTER_STOP
	z_index = 30
	dismiss_on_scrim = true
	dismissed.connect(_close)


## 页面在加入场景树后调用：按当前视口构建面板并播放开场动画。
func open_preview() -> void:
	if not _built:
		_build()
		_built = true
	open_layer()
	_animate_open()


func _build() -> void:
	var viewport := get_viewport_rect().size
	var image_width := minf(viewport.x * 0.84, 960.0)
	var image_height := image_width / IMAGE_RATIO
	var limit := viewport.y * IMAGE_HEIGHT_RATIO
	if image_height > limit:
		image_height = limit
		image_width = image_height * IMAGE_RATIO
	image_width = floorf(image_width)
	image_height = floorf(image_height)

	_panel = UIControls.styled_panel("raised")
	_panel.custom_minimum_size = Vector2(
		image_width + float(UITheme.space("space-lg")) * 2.0, 0.0
	)
	set_content(_panel)

	var body := UIControls.column("space-sm")
	_panel.add_child(UIControls.margin(body, UITheme.space("space-lg")))

	var header := UIControls.row("space-sm")
	header.add_child(
		UIControls.label(
			tr(Appearance.name_key(_pack_id)), UITheme.font_size("font-title-lg"), false
		)
	)
	if Appearance.is_free(_pack_id):
		header.add_child(UIControls.pill_label(tr("ui.appearance.free"), "success", "font-body-sm"))
	header.add_child(UIControls.spacer())
	body.add_child(header)

	# 大图放在裁剪容器里，缓慢缩放时不会溢出面板。
	var frame := Control.new()
	frame.name = "PackPreviewImage"
	frame.clip_contents = true
	frame.custom_minimum_size = Vector2(image_width, image_height)
	frame.mouse_filter = Control.MOUSE_FILTER_IGNORE
	frame.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	body.add_child(frame)

	_image = TextureRect.new()
	_image.name = "PackPreviewTexture"
	_image.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_image.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	_image.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	_image.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var path := Appearance.preview_path(_pack_id)
	if ResourceLoader.exists(path):
		_image.texture = ResourceLoader.load(path) as Texture2D
	frame.add_child(_image)

	body.add_child(
		UIControls.label(
			tr("ui.appearance.preview_hud"), UITheme.font_size("font-caption"), false
		)
	)
	body.add_child(_build_hud_strip())

	var footer := UIControls.row("space-md")
	footer.alignment = BoxContainer.ALIGNMENT_END
	body.add_child(footer)

	var close_button := UIControls.styled_button(
		tr("ui.lobby.close"), "default", UITheme.stage_metric("action-button-height")
	)
	close_button.name = "PackPreviewClose"
	close_button.pressed.connect(_close)
	footer.add_child(close_button)

	_use_button = UIControls.styled_button(
		tr("ui.appearance.preview_use"), "primary", UITheme.stage_metric("action-button-height")
	)
	_use_button.name = "PackPreviewUse"
	_use_button.disabled = _pack_id == Appearance.current()
	if _use_button.disabled:
		_use_button.text = tr("ui.appearance.selected")
	_use_button.pressed.connect(_choose)
	footer.add_child(_use_button)


## 材质条：底板、方形边框、四个商店图标与数字字形，全部取该包的 HUD 贴图。
func _build_hud_strip() -> HFlowContainer:
	var strip := HFlowContainer.new()
	strip.name = "PackPreviewHud"
	strip.add_theme_constant_override("h_separation", UITheme.space("space-sm"))
	strip.add_theme_constant_override("v_separation", UITheme.space("space-sm"))
	for file_name: String in [
		GamePackArt.TURN_PLATE,
		GamePackArt.GOLD_PLATE,
		GamePackArt.COUNTDOWN_PLATE,
		GamePackArt.FRAME,
		GamePackArt.COIN_ICON,
		GamePackArt.ICON_UPGRADE,
		GamePackArt.ICON_REROLL,
		GamePackArt.ICON_FREEZE,
	]:
		var item := _hud_texture(file_name)
		if item != null:
			strip.add_child(item)
	var digits := _digits_sample()
	if digits != null:
		strip.add_child(digits)
	return strip


func _hud_texture(file_name: String) -> TextureRect:
	var path := Appearance.pack_hud_asset(_pack_id, file_name)
	if path == "" or not ResourceLoader.exists(path):
		return null
	var wide := file_name in [
		GamePackArt.TURN_PLATE, GamePackArt.GOLD_PLATE, GamePackArt.COUNTDOWN_PLATE
	]
	var item := TextureRect.new()
	item.texture = ResourceLoader.load(path) as Texture2D
	item.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	item.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	item.custom_minimum_size = Vector2(
		roundi(float(STRIP_HEIGHT) * (2.0 if wide else 1.0)), STRIP_HEIGHT
	)
	item.mouse_filter = Control.MOUSE_FILTER_IGNORE
	item.accessibility_name = file_name.get_basename()
	return item


## 数字字形样本：直接读该包的 BMFont，展示 0-9、`.` 与 `k`。
func _digits_sample() -> Label:
	var path := Appearance.pack_hud_asset(_pack_id, GamePackArt.DIGITS_FONT)
	var font := GamePackArt.font_at(path)
	if font == null:
		return null
	var label := UIControls.label("0123456789.k", UITheme.font_size("font-title-lg"), false)
	label.name = "PackPreviewDigits"
	label.add_theme_font_override("font", font)
	label.add_theme_color_override("font_color", GamePackArt.plate_text_color_for(_pack_id))
	label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	return label


func _animate_open() -> void:
	var target_alpha := scrim.color.a
	scrim.color.a = 0.0
	_panel.modulate.a = 0.0
	_panel.pivot_offset = _panel.size * 0.5
	_panel.scale = Vector2(0.94, 0.94)
	var tween := create_tween().set_parallel(true)
	tween.tween_property(scrim, "color:a", target_alpha, 0.18)
	tween.tween_property(_panel, "modulate:a", 1.0, 0.18)
	tween.tween_property(_panel, "scale", Vector2.ONE, 0.24).set_trans(
		Tween.TRANS_CUBIC
	).set_ease(Tween.EASE_OUT)
	_start_zoom()


## 等面板完成一次布局后再起往返缩放，枢轴取图片中心。
func _start_zoom() -> void:
	await get_tree().process_frame
	if _closing or _image == null:
		return
	_image.pivot_offset = _image.size * 0.5
	_zoom_tween = create_tween().set_loops()
	_zoom_tween.tween_property(_image, "scale", Vector2(1.06, 1.06), 7.0).set_trans(
		Tween.TRANS_SINE
	)
	_zoom_tween.tween_property(_image, "scale", Vector2.ONE, 7.0).set_trans(
		Tween.TRANS_SINE
	)


func _choose() -> void:
	if _closing or _use_button == null or _use_button.disabled:
		return
	pack_chosen.emit(_pack_id)
	_close()


func _close() -> void:
	if _closing:
		return
	_closing = true
	if _zoom_tween != null:
		_zoom_tween.kill()
	var tween := create_tween().set_parallel(true)
	tween.tween_property(scrim, "color:a", 0.0, 0.14)
	tween.tween_property(_panel, "modulate:a", 0.0, 0.14)
	tween.tween_property(_panel, "scale", Vector2(0.96, 0.96), 0.14)
	await tween.finished
	closed.emit()
	queue_free()
