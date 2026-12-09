class_name AccountAppearanceSection
extends VBoxContainer
## 账号外观板块：对局页资源包清单与当前选择。
##
## 只展示清单并发 `pack_selected`；切换、持久化与生效由页面转给 `Appearance`。
## 缩略图取该包对局分区材质，缺图回退默认包。

signal pack_selected(pack_id: String)

const THUMB_WIDTH := 176
const THUMB_HEIGHT := 99

var _cards := {}
var _state_labels := {}


func _init() -> void:
	name = "AppearanceSection"
	UIControls.set_separation(self, "space-sm")

	add_child(
		UIControls.label(tr("ui.appearance.title"), UITheme.font_size("font-body-sm"), false)
	)
	var hint := UIControls.label(tr("ui.appearance.hint"), UITheme.font_size("font-body-sm"))
	hint.name = "AppearanceHint"
	hint.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	add_child(hint)

	var row := UIControls.row("space-md")
	row.name = "AppearancePacks"
	for pack: Dictionary in Appearance.PACKS:
		var pack_id := str(pack.get("id", ""))
		var card := _build_card(pack_id)
		_cards[pack_id] = card
		row.add_child(card)
	add_child(row)

	refresh()


## 按当前选择刷新选中态与状态标签；页面在切换后调用。
func refresh() -> void:
	for pack_id: String in _cards:
		var selected := pack_id == Appearance.current()
		(_cards[pack_id] as SelectableBox).set_selected(selected)
		var state: Label = _state_labels[pack_id]
		state.visible = selected


func _build_card(pack_id: String) -> SelectableBox:
	var card := SelectableBox.new()
	# 名字带包 id：同名节点加入容器会被引擎改成自动名，预览断言按子串统计会漏。
	card.name = "AppearancePackCard_%s" % pack_id
	card.configure(UITheme.panel_style("raised-tight"))

	var column := UIControls.column("space-2xs")
	card.content().add_child(column)

	var thumb := TextureRect.new()
	thumb.name = "PackThumb"
	thumb.custom_minimum_size = Vector2(THUMB_WIDTH, THUMB_HEIGHT)
	thumb.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	thumb.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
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

	var state := UIControls.label(tr("ui.appearance.selected"), UITheme.font_size("font-body-sm"), false)
	state.name = "PackState"
	state.visible = false
	column.add_child(state)
	_state_labels[pack_id] = state

	card.activated.connect(func() -> void: pack_selected.emit(pack_id))
	return card
