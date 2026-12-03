class_name LoginPanel
extends VBoxContainer
## 登录表单区块：标题、渠道分支、输入与状态。
##
## 只构建与展示；提交、重试、退出与改名提交都以信号交给页面，
## 认证与连接流程仍由 `login.gd` 驱动。

signal login_pressed
signal retry_pressed
signal exit_pressed
signal name_submit_pressed

var status: Label
var phone: LineEdit
var code: LineEdit
var display_name: LineEdit
var login_button: Button
var retry_button: Button
var exit_button: Button
var name_prompt: VBoxContainer
var steam_name: LineEdit
var name_submit: Button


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
    add_child(UIControls.separator())

    phone = _add_field(tr("ui.login.phone"), "13900000000")
    code = _add_field(tr("ui.login.code"), "123456")
    display_name = _add_field(tr("ui.login.display_name"), tr("ui.login.default_display_name"))

    login_button = UIControls.button(tr("ui.login.submit"))
    login_button.name = "LoginButton"
    login_button.pressed.connect(func() -> void: login_pressed.emit())
    add_child(login_button)

    status = UIControls.label("", UITheme.font_size("font-body"))
    status.name = "StatusLabel"
    add_child(status)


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
