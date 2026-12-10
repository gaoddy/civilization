class_name SuggestionDialog
extends PopupLayer
## 建议弹窗：分类、对象与正文；只发出提交意图，不直接访问网络。
##
## 从卡牌详情进入时默认分类为卡牌、对象为当前卡牌；从英雄详情进入时默认分类为
## 英雄、对象为当前英雄。切到机制或其他分类时隐藏对象；卡牌、英雄、技能可选择
## 具体对象。提交结果由页面调用 `show_success` / `show_error`。

signal submit_requested(category: String, target_id: String, content: String)
signal closed

const MAX_CONTENT := 1000
const DIALOG_WIDTH_DESKTOP := 480
const DIALOG_WIDTH_PHONE := 420
const CONTENT_HEIGHT_DESKTOP := 120
const CONTENT_HEIGHT_PHONE := 100
const CATEGORIES := [
	{"id": "card", "label": "ui.suggestion.category_card"},
	{"id": "mechanic", "label": "ui.suggestion.category_mechanic"},
	{"id": "skill", "label": "ui.suggestion.category_skill"},
	{"id": "hero", "label": "ui.suggestion.category_hero"},
	{"id": "other", "label": "ui.suggestion.category_other"},
]

var _category := "card"
var _target_id := ""
var _origin_id := ""
var _origin_hero := false
var _submitting := false
var _items_cache := {}

var _title: Label
var _form: VBoxContainer
var _footer: HBoxContainer
var _success: VBoxContainer
var _category_buttons: Dictionary = {}
var _target_row: HBoxContainer
var _target_button: ToolbarButton
var _content: TextEdit
var _counter: Label
var _error: Label
var _submit_button: Button
var _picker: SuggestionTargetPicker


func _init() -> void:
	super(PopupLayer.Placement.CENTER, UITheme.opacity("scrim-alpha-gallery"))
	name = "SuggestionDialog"
	mouse_filter = Control.MOUSE_FILTER_STOP
	z_index = 20

	var panel := UIControls.styled_panel("raised")
	var phone := ScreenProfile.device_kind() == ScreenProfile.DEVICE_PHONE
	panel.custom_minimum_size = Vector2(
		DIALOG_WIDTH_PHONE if phone else DIALOG_WIDTH_DESKTOP, 0
	)
	set_content(panel)

	var body := UIControls.column("space-md")
	panel.add_child(UIControls.margin(body, UITheme.space("space-lg")))

	_title = UIControls.label(tr("ui.suggestion.title"), UITheme.font_size("font-title"), false)
	_title.name = "SuggestionTitle"
	body.add_child(_title)

	_form = UIControls.column("space-sm")
	body.add_child(_form)
	_form.add_child(
		UIControls.label(tr("ui.suggestion.category"), UITheme.font_size("font-body-sm"), false)
	)
	_form.add_child(_build_categories())

	_target_row = UIControls.row("space-sm")
	_target_row.name = "SuggestionTargetRow"
	_form.add_child(_target_row)
	_target_row.add_child(
		UIControls.label(tr("ui.suggestion.target"), UITheme.font_size("font-body-sm"), false)
	)
	_target_button = ToolbarButton.new("", "neutral")
	_target_button.name = "SuggestionTargetSelect"
	_target_button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_target_button.pressed.connect(_open_target_picker)
	_target_row.add_child(_target_button)

	_form.add_child(
		UIControls.label(tr("ui.suggestion.content"), UITheme.font_size("font-body-sm"), false)
	)
	_content = _build_content(phone)
	_form.add_child(_content)
	_counter = UIControls.label("", UITheme.font_size("font-caption"), false)
	_counter.name = "SuggestionCounter"
	_counter.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	_counter.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	_form.add_child(_counter)

	_error = UIControls.label("", UITheme.font_size("font-body-sm"))
	_error.name = "SuggestionError"
	_error.add_theme_color_override("font_color", UITheme.color("color-danger"))
	_form.add_child(_error)

	_footer = UIControls.row("space-md")
	_footer.alignment = BoxContainer.ALIGNMENT_END
	body.add_child(_footer)
	var cancel := UIControls.styled_button(
		tr("ui.suggestion.cancel"), "default", UITheme.stage_metric("action-button-height")
	)
	cancel.name = "SuggestionCancel"
	cancel.accessibility_name = tr("ui.suggestion.cancel")
	cancel.pressed.connect(close_dialog)
	_footer.add_child(cancel)
	_submit_button = UIControls.styled_button(
		tr("ui.suggestion.submit"), "primary", UITheme.stage_metric("action-button-height")
	)
	_submit_button.name = "SuggestionSubmit"
	_submit_button.accessibility_name = tr("ui.suggestion.submit")
	_submit_button.pressed.connect(_submit)
	_footer.add_child(_submit_button)

	_success = UIControls.column("space-md")
	_success.name = "SuggestionSuccess"
	_success.visible = false
	body.add_child(_success)
	_success.add_child(
		UIControls.label(tr("ui.suggestion.success"), UITheme.font_size("font-body"))
	)
	var close := UIControls.styled_button(
		tr("ui.suggestion.close"), "primary", UITheme.stage_metric("action-button-height")
	)
	close.name = "SuggestionSuccessClose"
	close.accessibility_name = tr("ui.suggestion.close")
	close.pressed.connect(func() -> void: close_dialog(true))
	_success.add_child(close)


## 打开弹窗；卡牌详情传 `hero=false`，英雄详情传 `hero=true`。
func open_dialog(origin_id: String, hero: bool) -> void:
	_origin_id = origin_id
	_origin_hero = hero
	_category = "hero" if hero else "card"
	_target_id = origin_id
	_submitting = false
	_content.text = ""
	_error.text = ""
	_title.text = tr("ui.suggestion.title")
	_form.visible = true
	_footer.visible = true
	_target_row.visible = true
	_success.visible = false
	_submit_button.disabled = false
	_submit_button.text = tr("ui.suggestion.submit")
	_refresh_categories()
	_refresh_target()
	_update_counter()
	open_layer()
	_content.grab_focus()


## 提交成功：保留弹窗，切换为成功态。
func show_success() -> void:
	_submitting = false
	_title.text = tr("ui.suggestion.success_title")
	_form.visible = false
	_footer.visible = false
	_success.visible = true


## 提交失败：恢复可提交状态并展示错误。
func show_error(text: String) -> void:
	_submitting = false
	_submit_button.disabled = false
	_submit_button.text = tr("ui.suggestion.submit")
	_error.text = text


## 关闭弹窗；提交中默认拒绝关闭，成功后由按钮强制关闭。
func close_dialog(force := false) -> void:
	if _submitting and not force:
		return
	closed.emit()
	queue_free()


func _unhandled_input(event: InputEvent) -> void:
	if not is_layer_open():
		return
	if event.is_action_pressed("ui_cancel"):
		if _picker != null and is_instance_valid(_picker):
			_picker.close_picker()
		else:
			close_dialog()
		get_viewport().set_input_as_handled()


func _build_categories() -> HBoxContainer:
	var row := UIControls.row("space-2xs")
	row.name = "SuggestionCategoryRow"
	var group := ButtonGroup.new()
	for entry: Variant in CATEGORIES:
		var id := str(entry.get("id", ""))
		var label := tr(str(entry.get("label", "")))
		var button := ToolbarButton.new(label, "neutral")
		button.name = "Category" + id.capitalize()
		button.toggle_mode = true
		button.button_group = group
		button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		button.accessibility_name = label
		button.pressed.connect(func() -> void: _select_category(id))
		row.add_child(button)
		_category_buttons[id] = button
	return row


func _build_content(phone: bool) -> TextEdit:
	var edit := TextEdit.new()
	edit.name = "SuggestionContent"
	edit.accessibility_name = tr("ui.suggestion.content")
	edit.placeholder_text = tr("ui.suggestion.content_placeholder")
	edit.wrap_mode = TextEdit.LINE_WRAPPING_BOUNDARY
	edit.custom_minimum_size = Vector2(
		0, CONTENT_HEIGHT_PHONE if phone else CONTENT_HEIGHT_DESKTOP
	)
	edit.add_theme_font_size_override("font_size", UITheme.font_size("font-body"))
	edit.add_theme_color_override("font_color", UITheme.color("color-text"))
	edit.add_theme_color_override("font_placeholder_color", UITheme.color("color-text-muted"))
	edit.add_theme_color_override("caret_color", UITheme.color("color-accent"))
	var normal := UITheme.panel_style("surface")
	normal.set_content_margin_all(UITheme.space("space-sm"))
	edit.add_theme_stylebox_override("normal", normal)
	edit.add_theme_stylebox_override("focus", normal)
	edit.text_changed.connect(_update_counter)
	return edit


func _select_category(category: String) -> void:
	if category == _category:
		return
	_category = category
	_refresh_categories()
	_target_id = _default_target(category)
	_target_row.visible = _needs_target()
	_refresh_target()
	_error.text = ""


func _refresh_categories() -> void:
	for id: Variant in _category_buttons:
		var button: ToolbarButton = _category_buttons[id]
		button.set_pressed_no_signal(str(id) == _category)
		button.set_variant("primary" if str(id) == _category else "neutral")


func _needs_target() -> bool:
	return _category != "mechanic" and _category != "other"


func _default_target(category: String) -> String:
	if not _needs_target():
		return ""
	if category == "card" and CardDB.cards.has(_origin_id):
		return _origin_id
	if category == "hero" and CardDB.heroes.has(_origin_id):
		return _origin_id
	if category == "skill":
		var entry := CardDB.hero(_origin_id) if _origin_hero else CardDB.card(_origin_id)
		for skill_id: Variant in entry.get("skills", []):
			var value := str(skill_id)
			if CardDB.skills.has(value):
				return value
	var items := _items_for(category)
	return str(items[0]["id"]) if not items.is_empty() else ""


func _items_for(category: String) -> Array:
	if _items_cache.has(category):
		return _items_cache[category]
	var out: Array = []
	match category:
		"card":
			for id: Variant in CardDB.cards:
				out.append({"id": str(id), "name": CardDB.display_name(str(id))})
		"hero":
			for id: Variant in CardDB.heroes:
				out.append({"id": str(id), "name": CardDB.display_name(str(id))})
		"skill":
			for id: Variant in CardDB.skills:
				var name := CardDB.skill_name(str(id))
				out.append({"id": str(id), "name": name if name != "" else str(id)})
	out.sort_custom(func(left: Variant, right: Variant) -> bool:
		var left_name := str(left.get("name", ""))
		var right_name := str(right.get("name", ""))
		if left_name != right_name:
			return left_name < right_name
		return str(left.get("id", "")) < str(right.get("id", ""))
	)
	_items_cache[category] = out
	return out


func _target_name(category: String, id: String) -> String:
	match category:
		"card", "hero":
			return CardDB.display_name(id)
		"skill":
			var name := CardDB.skill_name(id)
			return name if name != "" else id
		_:
			return id


func _refresh_target() -> void:
	var display := (
		tr("ui.suggestion.target_none")
		if _target_id == ""
		else _target_name(_category, _target_id)
	)
	_target_button.text = "%s ▾" % display
	_target_button.accessibility_name = "%s %s" % [tr("ui.suggestion.target"), display]


func _open_target_picker() -> void:
	if not _needs_target():
		return
	if _picker != null and is_instance_valid(_picker):
		return
	_picker = SuggestionTargetPicker.new()
	_picker.target_selected.connect(_on_target_selected)
	_picker.closed.connect(func() -> void: _picker = null)
	add_child(_picker)
	_picker.open_picker(_items_for(_category), _target_id)


func _on_target_selected(id: String) -> void:
	_target_id = id
	_refresh_target()
	_error.text = ""


func _update_counter() -> void:
	var count := _content.text.length()
	_counter.text = tr("ui.suggestion.counter") % count
	_counter.add_theme_color_override(
		"font_color",
		UITheme.color("color-danger" if count > MAX_CONTENT else "color-text-muted"),
	)


func _submit() -> void:
	if _submitting:
		return
	if _needs_target() and _target_id == "":
		show_error(tr("ui.suggestion.target_required"))
		return
	var content := _content.text.strip_edges()
	if content == "":
		show_error(tr("ui.suggestion.content_empty"))
		return
	if content.length() > MAX_CONTENT:
		show_error(UIWording.error_text("SUGGESTION_CONTENT_INVALID"))
		return
	_submitting = true
	_error.text = ""
	_submit_button.disabled = true
	_submit_button.text = tr("ui.suggestion.submitting")
	submit_requested.emit(_category, _target_id, content)
