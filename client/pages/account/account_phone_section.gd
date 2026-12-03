class_name AccountPhoneSection
extends VBoxContainer
## 手机号绑定区：绑定状态、手机号即登录账号说明、绑定表单、账号状态与重试。
##
## 组件只发请求信号并接收页面给的展示状态；倒计时由页面推进，组件只刷新发送按钮。

signal send_code_requested(phone: String)
signal bind_requested(phone: String, code: String)
signal retry_requested

var _phone_status: Label
var _phone_login_note: Label
var _form: VBoxContainer
var _phone_field: LineEdit
var _code_field: LineEdit
var _send_code_button: Button
var _bind_button: Button
var _status: Label
var _retry_button: Button

var _busy := false
var _countdown_left := 0.0


func _init() -> void:
    UIControls.set_separation(self, "space-lg")

    _phone_status = UIControls.label("", UITheme.font_size("font-body"))
    _phone_status.name = "PhoneStatus"
    add_child(_phone_status)

    _phone_login_note = UIControls.label(
        tr("ui.account.phone_login_account"), UITheme.font_size("font-body-sm")
    )
    _phone_login_note.name = "PhoneLoginNote"
    _phone_login_note.visible = false
    add_child(_phone_login_note)

    _form = UIControls.column("space-md")
    _form.name = "BindForm"
    add_child(_form)

    var phone_row := FormField.new(tr("ui.account.phone"), "")
    _phone_field = phone_row.edit
    _phone_field.name = "PhoneField"
    _form.add_child(phone_row)

    var code_row := FormField.new(tr("ui.account.phone_code"), "")
    _code_field = code_row.edit
    _code_field.name = "CodeField"
    _form.add_child(code_row)

    _send_code_button = UIControls.button(tr("ui.account.send_code"))
    _send_code_button.name = "SendCodeButton"
    _send_code_button.pressed.connect(_on_send_code_pressed)
    _form.add_child(_send_code_button)

    _bind_button = UIControls.styled_button(
        tr("ui.account.bind"), "primary", UITheme.stage_metric("action-button-height")
    )
    _bind_button.name = "BindButton"
    _bind_button.pressed.connect(_on_bind_pressed)
    _form.add_child(_bind_button)

    add_child(
        UIControls.label(tr("ui.account.bound_note"), UITheme.font_size("font-body-sm"))
    )

    _status = UIControls.label("", UITheme.font_size("font-body"))
    _status.name = "AccountStatus"
    add_child(_status)

    _retry_button = UIControls.button(tr("ui.account.retry"))
    _retry_button.name = "RetryButton"
    _retry_button.visible = false
    _retry_button.pressed.connect(func() -> void: retry_requested.emit())
    add_child(_retry_button)


## 四种账号状态下的手机号展示：未绑定显示表单，已绑定只显示掩码。
func set_state(
    has_account: bool,
    phone_bound: bool,
    steam_bound: bool,
    masked_phone: String,
    load_failed: bool
) -> void:
    _phone_status.text = (
        tr("ui.account.phone_bound") % masked_phone
        if phone_bound
        else tr("ui.account.phone_unbound")
    )
    # 手机号即登录账号：只展示掩码与说明，不提供绑定表单。
    _phone_login_note.visible = has_account and phone_bound and not steam_bound
    _form.visible = has_account and not phone_bound and not load_failed
    _retry_button.visible = load_failed


## 请求进行中禁用绑定，并同步发送按钮的可用状态。
func set_busy(busy: bool) -> void:
    _busy = busy
    _bind_button.disabled = busy
    _refresh_code_button()


## 页面推进倒计时或发送请求状态；只刷新发送按钮，不改绑定按钮。
func update_send_code(seconds: float, busy: bool) -> void:
    _countdown_left = seconds
    _busy = busy
    _refresh_code_button()


func set_status(text: String) -> void:
    _status.text = text


func status_text() -> String:
    return _status.text


func _refresh_code_button() -> void:
    if _countdown_left > 0.0:
        _send_code_button.text = tr("ui.account.send_code_wait") % ceili(_countdown_left)
        _send_code_button.disabled = true
        return
    _send_code_button.text = tr("ui.account.send_code")
    _send_code_button.disabled = _busy


func _on_send_code_pressed() -> void:
    send_code_requested.emit(_phone_field.text)


func _on_bind_pressed() -> void:
    bind_requested.emit(_phone_field.text, _code_field.text)
