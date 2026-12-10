class_name AccountPackPreview
extends PopupLayer
## 资源包预览弹窗：该包对局页的静态整页合成，确认后切包。
##
## 只负责展示与发 `pack_chosen`；切换、持久化由账号页转给 `Appearance`。
## 合成页由 `AccountGamePreview` 按对局页结构搭建，弹窗只按视口等比缩放；
## 打开时遮罩渐显、面板缩放淡入，关闭时反向收起。

signal pack_chosen(pack_id: String)
signal closed

const IMAGE_RATIO := 16.0 / 9.0
## 整页预览最多占视口高度的比例，给标题、说明与按钮留空间。
const IMAGE_HEIGHT_RATIO := 0.62

var _pack_id := ""
var _panel: PanelContainer = null
var _use_button: Button = null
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

	# 合成页按设计画布尺寸搭建，整体缩放进裁剪容器；容器尺寸不随缩放变化。
	var frame := Control.new()
	frame.name = "PackPreviewPageFrame"
	frame.clip_contents = true
	frame.custom_minimum_size = Vector2(image_width, image_height)
	frame.mouse_filter = Control.MOUSE_FILTER_IGNORE
	frame.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	body.add_child(frame)

	var page := AccountGamePreview.new(_pack_id)
	var page_scale := image_width / page.size.x
	page.scale = Vector2(page_scale, page_scale)
	frame.add_child(page)

	var caption := UIControls.label(
		tr("ui.appearance.preview_page"), UITheme.font_size("font-caption"), false
	)
	caption.name = "PackPreviewPageCaption"
	caption.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	body.add_child(caption)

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


func _choose() -> void:
	if _closing or _use_button == null or _use_button.disabled:
		return
	pack_chosen.emit(_pack_id)
	_close()


func _close() -> void:
	if _closing:
		return
	_closing = true
	var tween := create_tween().set_parallel(true)
	tween.tween_property(scrim, "color:a", 0.0, 0.14)
	tween.tween_property(_panel, "modulate:a", 0.0, 0.14)
	tween.tween_property(_panel, "scale", Vector2(0.96, 0.96), 0.14)
	await tween.finished
	closed.emit()
	queue_free()
