class_name RoomInviteDialog
extends PopupLayer
## 房间等待页的邀请入口弹窗：列出好友，在线且不在本房间的好友可邀请。
##
## 邀请成功后关闭弹窗，由页面写状态行；本弹窗不发送请求。

signal invite_pressed(player_id: String, friend_name: String)

var _list: VBoxContainer


func _init() -> void:
    super(PopupLayer.Placement.CENTER, UITheme.opacity("scrim-alpha"))
    name = "RoomInviteDialog"
    mouse_filter = Control.MOUSE_FILTER_STOP

    var card := UIControls.card_panel("raised")
    card.name = "InviteCard"
    card.custom_minimum_size = Vector2(UITheme.metric("status-dialog-width"), 0)
    set_content(card)

    var box := VBoxContainer.new()
    box.name = "InviteColumn"
    box.add_theme_constant_override("separation", UITheme.space("space-md"))
    card.add_child(UIControls.margin(box, UITheme.space("space-lg")))

    box.add_child(UIControls.section_title(tr("ui.room.invite_section")))

    var scroll := ScrollContainer.new()
    scroll.name = "InviteScroll"
    scroll.custom_minimum_size = Vector2(0, 168)
    scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
    box.add_child(scroll)

    _list = VBoxContainer.new()
    _list.name = "InviteFriends"
    _list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    _list.add_theme_constant_override("separation", UITheme.space("space-sm"))
    scroll.add_child(_list)

    var row := HBoxContainer.new()
    row.alignment = BoxContainer.ALIGNMENT_END
    box.add_child(row)
    var close := UIControls.styled_button(
        tr("ui.lobby.close"), "primary", UITheme.stage_metric("action-button-height")
    )
    close.name = "InviteCloseButton"
    close.pressed.connect(close_layer)
    row.add_child(close)

    dismiss_on_scrim = true


func render(friends: Array) -> void:
    UIControls.clear(_list)
    if friends.is_empty():
        _list.add_child(UIControls.empty_hint(tr("ui.room.no_friends_to_invite")))
        return
    for friend in friends:
        var player_id := str(friend.get("playerId", ""))
        var friend_name := str(friend.get("displayName", player_id))
        var button := UIControls.button(friend_name)
        button.name = "Invite_%s" % player_id
        button.disabled = str(friend.get("status", "")) != "online"
        button.pressed.connect(_on_friend_pressed.bind(player_id, friend_name))
        _list.add_child(button)


func _on_friend_pressed(player_id: String, friend_name: String) -> void:
    close_layer()
    invite_pressed.emit(player_id, friend_name)
