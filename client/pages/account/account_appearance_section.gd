class_name AccountAppearanceSection
extends VBoxContainer
## 账号外观板块：2 列网格完整展示每个资源包的对局分区材质。
##
## 只展示清单并发 `preview_requested`；点击卡片由页面打开预览弹窗，
## 选中、持久化与生效仍由页面转给 `Appearance`。
## 缩略图取该包对局分区材质，缺图回退默认包；宽高按 16:9 等比给出，不裁切主体。

signal preview_requested(pack_id: String)

const COLUMNS := 2
## 卡片内文字行（标题 + 提示）的估算高度，用于给面板一个确定的最小尺寸。
const LABEL_BLOCK_HEIGHT := 54.0

var _cards := {}
var _state_labels := {}


func _init() -> void:
	name = "AppearanceSection"
	UIControls.set_separation(self, "space-sm")

	add_child(
		UIControls.label(tr("ui.appearance.title"), UITheme.font_size("font-body-sm"), false)
	)
	var hint := UIControls.label(tr("ui.appearance.preview_hint"), UITheme.font_size("font-body-sm"))
	hint.name = "AppearanceHint"
	hint.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	add_child(hint)

	var margin := float(UITheme.space("space-md"))
	var gap := float(UITheme.space("space-md"))
	var canvas_width := float(ScreenProfile.base_canvas().x)
	var content_width := canvas_width - float(UITheme.space("space-2xl")) * 2.0
	var card_width := floorf((content_width - gap * float(COLUMNS - 1)) / float(COLUMNS))
	var thumb_width := card_width - margin * 2.0
	var thumb_height := roundf(thumb_width * 9.0 / 16.0)
	var card_height := thumb_height + margin * 2.0 + LABEL_BLOCK_HEIGHT

	var grid := UIControls.grid(COLUMNS, "space-md")
	grid.name = "AppearancePacks"
	for pack: Dictionary in Appearance.PACKS:
		var pack_id := str(pack.get("id", ""))
		var card := _build_card(pack_id, Vector2(card_width, card_height), Vector2(0.0, thumb_height))
		_cards[pack_id] = card
		grid.add_child(card)
	add_child(grid)

	refresh()


## 按当前选择刷新选中态与状态标签；页面在切换后调用。
func refresh() -> void:
	for pack_id: String in _cards:
		var selected := pack_id == Appearance.current()
		(_cards[pack_id] as SelectableBox).set_selected(selected)
		var state: Label = _state_labels[pack_id]
		state.visible = selected


func _build_card(pack_id: String, card_size: Vector2, thumb_size: Vector2) -> SelectableBox:
	var card := SelectableBox.new()
	# 名字带包 id：同名节点加入容器会被引擎改成自动名，预览断言按子串统计会漏。
	card.name = "AppearancePackCard_%s" % pack_id
	card.custom_minimum_size = card_size
	card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	card.accessibility_name = tr(Appearance.name_key(pack_id))
	card.configure(UITheme.panel_style("raised-tight"))

	var column := UIControls.column("space-2xs")
	column.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	card.content().add_child(column)

	var thumb := TextureRect.new()
	thumb.name = "PackThumb"
	thumb.custom_minimum_size = thumb_size
	thumb.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	thumb.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	thumb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	thumb.size_flags_vertical = Control.SIZE_EXPAND_FILL
	thumb.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var path := Appearance.preview_path(pack_id)
	if ResourceLoader.exists(path):
		thumb.texture = ResourceLoader.load(path) as Texture2D
	column.add_child(thumb)

	var label_row := UIControls.row("space-xs")
	label_row.add_child(
		UIControls.label(tr(Appearance.name_key(pack_id)), UITheme.font_size("font-title"), false)
	)
	label_row.add_child(UIControls.spacer())
	if Appearance.is_free(pack_id):
		label_row.add_child(UIControls.pill_label(tr("ui.appearance.free"), "success", "font-body-sm"))
	column.add_child(label_row)

	var state := UIControls.pill_label(tr("ui.appearance.selected"), "accent", "font-body-sm")
	state.name = "PackState"
	state.visible = false
	label_row.add_child(state)
	_state_labels[pack_id] = state

	var caption := UIControls.label(tr("ui.appearance.preview_open"), UITheme.font_size("font-caption"))
	caption.name = "PackPreviewCaption"
	caption.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	column.add_child(caption)

	card.activated.connect(func() -> void: preview_requested.emit(pack_id))
	return card
