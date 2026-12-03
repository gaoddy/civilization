class_name AccountNameSection
extends VBoxContainer
## 账号身份区：展示名、改名入口与玩家编号。
##
## 只接收页面传入的数据；改名入口发 `change_requested`，由页面决定弹窗与网络请求。

signal change_requested

var _name_value: Label
var _change_button: Button
var _name_hint: Label
var _code_value: Label


func _init() -> void:
    UIControls.set_separation(self, "space-lg")

    var name_row := UIControls.row("space-md")
    name_row.add_child(
        UIControls.label(tr("ui.account.display_name"), UITheme.font_size("font-body-sm"), false)
    )
    _name_value = UIControls.label("", UITheme.font_size("font-body"), false)
    _name_value.name = "AccountName"
    name_row.add_child(_name_value)
    name_row.add_child(UIControls.spacer())
    _change_button = UIControls.styled_button(
        tr("ui.account.change_name"), "default", UITheme.stage_metric("action-button-height")
    )
    _change_button.name = "ChangeNameButton"
    _change_button.pressed.connect(func() -> void: change_requested.emit())
    name_row.add_child(_change_button)
    add_child(name_row)

    _name_hint = UIControls.label("", UITheme.font_size("font-body-sm"))
    _name_hint.name = "NameHint"
    _name_hint.visible = false
    add_child(_name_hint)

    var code_row := UIControls.row("space-md")
    code_row.add_child(
        UIControls.label(tr("ui.account.player_code"), UITheme.font_size("font-body-sm"), false)
    )
    _code_value = UIControls.label("", UITheme.font_size("font-body"), false)
    _code_value.name = "AccountCode"
    code_row.add_child(_code_value)
    add_child(code_row)


## 展示名与玩家编号；两者都是账号身份信息，同区块展示。
func set_identity(display_name: String, player_code: String) -> void:
    _name_value.text = display_name
    _code_value.text = player_code


## 改名入口可用性与冷却：冷却期内禁用并在下方提示剩余天数。
func set_change_state(available: bool, cooldown_days: int) -> void:
    _change_button.visible = available
    _change_button.disabled = cooldown_days > 0
    if cooldown_days > 0:
        _name_hint.visible = true
        _name_hint.text = tr("ui.account.name_cooldown") % cooldown_days
    else:
        _name_hint.visible = false
        _name_hint.text = ""
