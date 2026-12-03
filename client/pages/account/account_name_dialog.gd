class_name AccountNameDialog
extends PopupLayer
## 改名弹窗：展示名输入、本地长度校验、保存中禁用与失败留在弹窗内提示。
##
## 保存成功或失败由页面驱动 `close_dialog` / `show_error`；组件不直接访问网络。

signal save_requested(name: String)
signal closed

var _field: FormField
var _error: Label
var _save_button: Button
var _initial_name := ""
var _saving := false


func _init() -> void:
    super(PopupLayer.Placement.CENTER, UITheme.opacity("scrim-alpha-gallery"))
    name = "NameEditorOverlay"
    mouse_filter = Control.MOUSE_FILTER_STOP
    z_index = 20

    var panel := UIControls.styled_panel("raised")
    set_content(panel)

    var body := UIControls.column("space-md")
    panel.add_child(UIControls.margin(body, UITheme.space("space-lg")))

    body.add_child(
        UIControls.label(
            tr("ui.account.name_editor_title"), UITheme.font_size("font-title"), false
        )
    )

    _field = FormField.new(tr("ui.account.display_name"), "")
    _field.edit.name = "NameField"
    body.add_child(_field)

    body.add_child(
        UIControls.label(tr("ui.account.name_rule"), UITheme.font_size("font-body-sm"))
    )

    _error = UIControls.label("", UITheme.font_size("font-body-sm"))
    _error.name = "NameError"
    body.add_child(_error)

    var footer := UIControls.row("space-md")
    footer.alignment = BoxContainer.ALIGNMENT_END
    body.add_child(footer)

    var cancel := UIControls.styled_button(
        tr("ui.account.name_cancel"), "default", UITheme.stage_metric("action-button-height")
    )
    cancel.name = "CancelNameButton"
    cancel.pressed.connect(func() -> void: close_dialog())
    footer.add_child(cancel)

    _save_button = UIControls.styled_button(
        tr("ui.account.name_save"), "primary", UITheme.stage_metric("action-button-height")
    )
    _save_button.name = "SaveNameButton"
    _save_button.pressed.connect(_save)
    footer.add_child(_save_button)


## 打开弹窗：初始值为当前展示名，取消不改动。
func open_dialog(current_name: String) -> void:
    _initial_name = current_name
    _saving = false
    _error.text = ""
    _save_button.disabled = false
    _save_button.text = tr("ui.account.name_save")
    _field.edit.text = current_name
    open_layer()


## 失败时保留弹窗与输入，在弹窗内展示错误。
func show_error(text: String) -> void:
    _saving = false
    _save_button.disabled = false
    _save_button.text = tr("ui.account.name_save")
    _error.text = text


## 关闭弹窗；保存中默认拒绝关闭，页面确认结果后可强制关闭。
func close_dialog(force := false) -> void:
    if _saving and not force:
        return
    closed.emit()
    queue_free()


func _save() -> void:
    if _saving:
        return
    var value := _field.edit.text.strip_edges()
    var chars := value.length()
    if chars < 2 or chars > 20:
        _error.text = tr("error.DISPLAY_NAME_INVALID")
        return
    if value == _initial_name:
        close_dialog()
        return
    _saving = true
    _error.text = ""
    _save_button.disabled = true
    _save_button.text = tr("ui.account.name_saving")
    save_requested.emit(value)
