class_name PasswordField
extends VBoxContainer
## 密码表单行：标题 + 掩码输入 + 显示/隐藏切换。
##
## 输入框由调用方读取；切换只改 `secret` 与按钮文案，不持有业务状态。

var edit: LineEdit
var reveal_button: Button
var _hidden := true


func _init(title := "", value := "", reveal_name := "PasswordRevealButton") -> void:
	add_child(UIControls.label(title, UITheme.font_size("font-body")))
	var row := UIControls.row("space-sm")
	add_child(row)
	edit = UIControls.line_edit()
	edit.text = value
	edit.secret = true
	edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(edit)
	reveal_button = UIControls.styled_button(
		tr("ui.login.password_show"), "ghost", UIControls.button_height()
	)
	reveal_button.name = reveal_name
	reveal_button.pressed.connect(_toggle_reveal)
	row.add_child(reveal_button)
	_sync_reveal()


func _toggle_reveal() -> void:
	_hidden = not _hidden
	_sync_reveal()


func _sync_reveal() -> void:
	edit.secret = _hidden
	var text := (
		tr("ui.login.password_show")
		if _hidden
		else tr("ui.login.password_hide")
	)
	reveal_button.text = text
	reveal_button.accessibility_name = text
