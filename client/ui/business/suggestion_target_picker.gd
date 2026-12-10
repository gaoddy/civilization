class_name SuggestionTargetPicker
extends PopupLayer
## 建议对象选择器：搜索名称或 id，点选后回传对象 id。
##
## 条目由调用方给出，组件不读取卡牌数据；空查询显示前 80 项，输入后实时过滤。

signal target_selected(id: String)
signal closed

const MAX_ROWS := 80

var _items: Array = []
var _current := ""
var _search: LineEdit
var _list: VBoxContainer
var _hint: Label


func _init() -> void:
	super(PopupLayer.Placement.CENTER, UITheme.opacity("scrim-alpha-gallery"))
	name = "SuggestionTargetPicker"
	mouse_filter = Control.MOUSE_FILTER_STOP
	z_index = 30
	dismiss_on_scrim = true
	dismissed.connect(close_picker)

	var panel := UIControls.styled_panel("raised")
	panel.custom_minimum_size = Vector2(420, 0)
	set_content(panel)

	var body := UIControls.column("space-sm")
	panel.add_child(UIControls.margin(body, UITheme.space("space-lg")))
	body.add_child(
		UIControls.label(
			tr("ui.suggestion.picker_title"), UITheme.font_size("font-title"), false
		)
	)

	_search = UIControls.line_edit(tr("ui.suggestion.picker_search"))
	_search.name = "SuggestionTargetSearch"
	_search.accessibility_name = tr("ui.suggestion.picker_search")
	_search.text_changed.connect(_populate)
	body.add_child(_search)

	var scroll := ScrollContainer.new()
	scroll.name = "SuggestionTargetScroll"
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	scroll.custom_minimum_size = Vector2(0, 240)
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(scroll)

	_list = VBoxContainer.new()
	_list.name = "SuggestionTargetList"
	_list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_list.add_theme_constant_override("separation", UITheme.space("space-2xs"))
	scroll.add_child(_list)

	_hint = UIControls.label("", UITheme.font_size("font-caption"))
	_hint.name = "SuggestionTargetHint"
	_hint.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	body.add_child(_hint)

	var footer := UIControls.row("space-md")
	footer.alignment = BoxContainer.ALIGNMENT_END
	body.add_child(footer)
	var cancel := UIControls.styled_button(
		tr("ui.suggestion.cancel"), "default", UITheme.stage_metric("action-button-height")
	)
	cancel.name = "SuggestionTargetCancel"
	cancel.accessibility_name = tr("ui.suggestion.cancel")
	cancel.pressed.connect(close_picker)
	footer.add_child(cancel)


## 打开选择器；`current_id` 对应条目以主色高亮。
func open_picker(items: Array, current_id: String) -> void:
	_items = items
	_current = current_id
	_search.text = ""
	_populate("")
	open_layer()
	_search.grab_focus()


func close_picker() -> void:
	closed.emit()
	queue_free()


func _unhandled_input(event: InputEvent) -> void:
	if not is_layer_open():
		return
	if event.is_action_pressed("ui_cancel"):
		close_picker()
		get_viewport().set_input_as_handled()


func _populate(query: String) -> void:
	UIControls.clear(_list)
	var needle := query.strip_edges().to_lower()
	var matches: Array = []
	for item: Variant in _items:
		var id := str(item.get("id", ""))
		var display := str(item.get("name", id))
		if needle != "" and not (
			display.to_lower().contains(needle) or id.to_lower().contains(needle)
		):
			continue
		matches.append(item)

	var shown := mini(matches.size(), MAX_ROWS)
	for index in range(shown):
		_add_row(matches[index], index)
	if matches.is_empty():
		_hint.text = tr("ui.suggestion.picker_empty")
	elif matches.size() > MAX_ROWS:
		_hint.text = tr("ui.suggestion.picker_hint") % MAX_ROWS
	else:
		_hint.text = ""


func _add_row(item: Variant, index: int) -> void:
	var id := str(item.get("id", ""))
	var display := str(item.get("name", id))
	var button := UIControls.styled_button(
		display,
		"primary" if id == _current else "default",
		UITheme.stage_metric("action-button-height"),
	)
	button.name = "SuggestionTargetOption%d" % index
	button.set_meta("target_id", id)
	button.alignment = HORIZONTAL_ALIGNMENT_LEFT
	button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	button.accessibility_name = "%s %s" % [display, id]
	button.pressed.connect(func() -> void:
		target_selected.emit(id)
		close_picker()
	)
	_list.add_child(button)
