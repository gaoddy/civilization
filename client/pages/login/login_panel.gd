class_name LoginPanel
extends VBoxContainer
## 登录表单区块：标题、渠道分支、登录 / 注册模式、输入与状态。
##
## 只构建与展示；提交、重试、退出、改名提交与模式切换都以信号交给页面，
## 认证与连接流程仍由 `login.gd` 驱动。

signal login_pressed
signal retry_pressed
signal exit_pressed
signal name_submit_pressed
signal mode_changed(register: bool)

const PASSWORD_MIN_CHARS := 8
const PASSWORD_MAX_CHARS := 32
const PHONE_MIN_DIGITS := 6
const PHONE_MAX_DIGITS := 15
const DISPLAY_NAME_MIN_CHARS := 2
const DISPLAY_NAME_MAX_CHARS := 20

var status: Label
var phone: LineEdit
var password: LineEdit
var password_reveal: Button
var confirm_password: LineEdit
var confirm_password_reveal: Button
var display_name: LineEdit
var login_button: Button
var login_mode_button: Button
var register_mode_button: Button
var login_form: VBoxContainer
var register_form: VBoxContainer
var retry_button: Button
var exit_button: Button
var name_prompt: VBoxContainer
var steam_name: LineEdit
var name_submit: Button

var _tabs_row: HBoxContainer
var _register_mode := false


func _init(steam: bool) -> void:
	name = "LoginPanel"
	custom_minimum_size = Vector2(440, 0)
	UIControls.set_separation(self, "space-md-plus")
	add_child(UIControls.label(tr("ui.login.title"), UITheme.font_size("font-display-lg")))
	if steam:
		_build_steam()
	else:
		_build_dev()


func _build_dev() -> void:
	add_child(UIControls.label(tr("ui.login.subtitle"), UITheme.font_size("font-body")))
	_build_mode_tabs()
	add_child(UIControls.separator())

	phone = _add_field(tr("ui.login.phone"), "13900000000")
	var password_field := _add_password_field(
		self,
		tr("ui.login.password"),
		"abc12345",
		"PasswordRevealButton"
	)
	password = password_field.edit
	password_reveal = password_field.reveal_button

	register_form = UIControls.column("space-md-plus")
	register_form.name = "RegisterFields"
	register_form.visible = false
	add_child(register_form)
	var confirm_field := _add_password_field(
		register_form,
		tr("ui.login.confirm_password"),
		"abc12345",
		"ConfirmPasswordRevealButton"
	)
	confirm_password = confirm_field.edit
	confirm_password_reveal = confirm_field.reveal_button
	display_name = _add_field_to(register_form, tr("ui.login.display_name"), tr("ui.login.default_display_name"))
	register_form.add_child(
		UIControls.label(tr("ui.login.password_rule"), UITheme.font_size("font-body-sm"))
	)

	login_button = UIControls.button(tr("ui.login.submit"))
	login_button.name = "LoginButton"
	login_button.pressed.connect(func() -> void: login_pressed.emit())
	add_child(login_button)

	status = UIControls.label("", UITheme.font_size("font-body"))
	status.name = "StatusLabel"
	add_child(status)


func _build_mode_tabs() -> void:
	_tabs_row = UIControls.row("space-sm")
	_tabs_row.name = "LoginModeTabs"
	login_mode_button = UIControls.styled_button(
		tr("ui.login.mode.login"), "primary", UIControls.button_height()
	)
	login_mode_button.name = "LoginModeButton"
	login_mode_button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	login_mode_button.pressed.connect(func() -> void: set_register_mode(false))
	register_mode_button = UIControls.styled_button(
		tr("ui.login.mode.register"), "default", UIControls.button_height()
	)
	register_mode_button.name = "RegisterModeButton"
	register_mode_button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	register_mode_button.pressed.connect(func() -> void: set_register_mode(true))
	_tabs_row.add_child(login_mode_button)
	_tabs_row.add_child(register_mode_button)
	add_child(_tabs_row)


## 切换登录 / 注册模式：切换字段与主按钮文案，保留已输入手机号并清空状态提示。
func set_register_mode(register: bool) -> void:
	if _register_mode == register and _tabs_row != null:
		return
	_register_mode = register
	if register_form != null:
		register_form.visible = register
	if login_button != null:
		login_button.text = tr("ui.login.register_submit") if register else tr("ui.login.submit")
	if login_mode_button != null and register_mode_button != null:
		UIControls.apply_button_style(login_mode_button, "default" if register else "primary")
		UIControls.apply_button_style(register_mode_button, "primary" if register else "default")
	if status != null:
		status.text = ""
		status.accessibility_name = ""
	mode_changed.emit(register)


func is_register_mode() -> bool:
	return _register_mode


## 提交进行中禁用提交与模式切换，避免连接期间切换表单导致载荷与展示不一致。
func set_busy(busy: bool) -> void:
	login_button.disabled = busy
	if login_mode_button != null:
		login_mode_button.disabled = busy
	if register_mode_button != null:
		register_mode_button.disabled = busy


func _build_steam() -> void:
	add_child(UIControls.label(tr("ui.login.steam.subtitle"), UITheme.font_size("font-body")))
	add_child(UIControls.separator())

	status = UIControls.label(tr("ui.login.steam.starting"), UITheme.font_size("font-body"))
	status.name = "StatusLabel"
	add_child(status)

	_build_name_prompt()

	retry_button = UIControls.button(tr("ui.login.steam.retry"))
	retry_button.name = "RetryButton"
	retry_button.pressed.connect(func() -> void: retry_pressed.emit())
	retry_button.visible = false
	add_child(retry_button)

	exit_button = UIControls.button(tr("ui.login.steam.exit"))
	exit_button.name = "ExitButton"
	exit_button.pressed.connect(func() -> void: exit_pressed.emit())
	add_child(exit_button)


func _add_field(title: String, value: String) -> LineEdit:
	var field := FormField.new(title, value)
	add_child(field)
	return field.edit


func _add_password_field(
	parent: VBoxContainer, title: String, value: String, reveal_name: String
) -> PasswordField:
	var field := PasswordField.new(title, value, reveal_name)
	parent.add_child(field)
	return field


## 昵称被占用或非法时展开：玩家输入新名字，用同一票据重发认证。
func _build_name_prompt() -> void:
	name_prompt = UIControls.column("space-md")
	name_prompt.name = "SteamNamePrompt"
	name_prompt.visible = false
	add_child(name_prompt)

	steam_name = _add_field_to(name_prompt, tr("ui.login.display_name"), "")
	steam_name.name = "SteamNameField"
	steam_name.max_length = 20

	name_prompt.add_child(
		UIControls.label(tr("ui.login.steam.name_rule"), UITheme.font_size("font-body-sm"))
	)

	name_submit = UIControls.button(tr("ui.login.steam.name_submit"))
	name_submit.name = "SteamNameSubmitButton"
	name_submit.pressed.connect(func() -> void: name_submit_pressed.emit())
	name_prompt.add_child(name_submit)


func _add_field_to(parent: VBoxContainer, title: String, value: String) -> LineEdit:
	var field := FormField.new(title, value)
	parent.add_child(field)
	return field.edit


## 手机号格式：可选 `+` 前缀，其余全为数字，总位数 6–15；与服务端一致。
static func is_valid_phone(value: String) -> bool:
	var digits := value.substr(1) if value.begins_with("+") else value
	if digits.length() < PHONE_MIN_DIGITS or digits.length() > PHONE_MAX_DIGITS:
		return false
	for index in digits.length():
		var code := digits.unicode_at(index)
		if code < 48 or code > 57:
			return false
	return true


## 密码规则：8–32 个字符，且同时包含 ASCII 字母与数字；与服务端一致。
static func is_valid_password(value: String) -> bool:
	if value.length() < PASSWORD_MIN_CHARS or value.length() > PASSWORD_MAX_CHARS:
		return false
	var has_letter := false
	var has_digit := false
	for index in value.length():
		var code := value.unicode_at(index)
		if (code >= 65 and code <= 90) or (code >= 97 and code <= 122):
			has_letter = true
		elif code >= 48 and code <= 57:
			has_digit = true
	return has_letter and has_digit
