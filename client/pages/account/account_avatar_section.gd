class_name AccountAvatarSection
extends VBoxContainer
## 头像板块：当前头像、名称与打开选择弹窗的入口。
##
## 入口只发 `change_requested`；头像数据由页面在 `AccountView` 更新后传入。

signal change_requested

var _current: UserAvatar
var _avatar_name: Label
var _change_button: Button


func _init() -> void:
    name = "AvatarSection"
    UIControls.set_separation(self, "space-sm")

    add_child(
        UIControls.label(tr("ui.account.avatar_title"), UITheme.font_size("font-body-sm"), false)
    )

    var row := UIControls.row("space-lg")
    add_child(row)

    _current = UserAvatar.create("", 64, UITheme.color("color-accent"))
    _current.name = "CurrentAvatar"
    row.add_child(_current)

    var info := UIControls.column("space-2xs")
    info.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    info.alignment = BoxContainer.ALIGNMENT_CENTER
    _avatar_name = UIControls.label("", UITheme.font_size("font-title"), false)
    _avatar_name.name = "AvatarName"
    info.add_child(_avatar_name)
    row.add_child(info)

    _change_button = UIControls.styled_button(
        tr("ui.account.change_avatar"), "default", UITheme.stage_metric("action-button-height")
    )
    _change_button.name = "ChangeAvatarButton"
    _change_button.pressed.connect(func() -> void: change_requested.emit())
    row.add_child(_change_button)


## 账号已加载时显示头像板块。
func set_available(available: bool) -> void:
    visible = available


func set_avatar(avatar_id: String) -> void:
    _current.set_art(UserAvatar.path_for(avatar_id))
    _avatar_name.text = CardDB.user_avatar_name(avatar_id)
