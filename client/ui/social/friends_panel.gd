class_name FriendsPanel
extends PopupLayer
## 好友浮层：添加好友、处理申请、管理好友与从最近队友回加。
##
## 数据由页面通过 `set_data` 注入，组件只发意图信号，不直接读全局状态或发送消息。
## 宿主负责订阅 `social_changed`、转发数据与消息；服务端错误仍由宿主转进浮层。
## Esc 与关闭按钮发出 `closed`，由页面决定收起；遮罩与居中由 `PopupLayer` 承担。

signal closed
## 添加好友：页面把玩家码发给服务端。
signal friend_request_sent(code: String)
## 处理好友申请：页面按接受/拒绝发消息。
signal friend_responded(player_id: String, accept: bool)
## 删除好友。
signal friend_removed(player_id: String)
## 邀请好友进入房间。
signal friend_invited(player_id: String)

## 页面注入的社交快照；渲染只读这份本地数据。
var _friends: Array = []
var _incoming: Array = []
var _outgoing: Array = []
var _recent: Array = []

var _panel: PanelContainer
var _header: HBoxContainer
var _scroll: ScrollContainer
var _footer: VBoxContainer
var _status: Label
var _add_input: LineEdit
var _incoming_title: Label
var _incoming_box: VBoxContainer
var _friends_box: VBoxContainer
var _recent_box: VBoxContainer
var _outgoing_label: Label
## 邀请模式：好友行出现邀请按钮，由房主从大厅座位列表打开。
var _invite_mode := false


func _init() -> void:
    super(PopupLayer.Placement.EDGE_LEFT, UITheme.opacity("scrim-alpha-friends"))
    name = "FriendsPanel"
    mouse_filter = Control.MOUSE_FILTER_STOP
    edge_margin = 0
    dismiss_on_scrim = true

    _panel = UIControls.card_panel("raised")
    _panel.name = "FriendsPanelCard"
    set_content(_panel)

    var root := VBoxContainer.new()
    root.add_theme_constant_override("separation", UITheme.space("space-md"))
    _panel.add_child(root)

    _header = HBoxContainer.new()
    _header.name = "FriendsHeader"
    _header.add_theme_constant_override("separation", UITheme.space("space-sm"))
    root.add_child(_header)
    _header.add_child(UIControls.label(tr("ui.lobby.friends_section"), UITheme.font_size("font-title-lg"), false))
    var spacer := Control.new()
    spacer.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    _header.add_child(spacer)
    var close_button := UIControls.button(tr("ui.lobby.close"))
    close_button.name = "FriendsClose"
    close_button.pressed.connect(_on_close)
    _header.add_child(close_button)

    _scroll = ScrollContainer.new()
    _scroll.name = "FriendsScroll"
    _scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
    _scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
    root.add_child(_scroll)

    var body := VBoxContainer.new()
    body.name = "FriendsBody"
    body.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    body.add_theme_constant_override("separation", UITheme.space("space-sm"))
    _scroll.add_child(body)

    _outgoing_label = UIControls.label("", UITheme.font_size("font-body-sm"))
    _outgoing_label.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
    body.add_child(_outgoing_label)

    _incoming_title = UIControls.label(tr("ui.lobby.incoming_section"), UITheme.font_size("font-title"), false)
    _incoming_title.name = "IncomingSectionTitle"
    body.add_child(_incoming_title)
    _incoming_box = VBoxContainer.new()
    _incoming_box.name = "IncomingRequests"
    _incoming_box.add_theme_constant_override("separation", UITheme.space("space-sm"))
    body.add_child(_incoming_box)

    _friends_box = VBoxContainer.new()
    _friends_box.name = "FriendList"
    _friends_box.add_theme_constant_override("separation", UITheme.space("space-sm"))
    body.add_child(_friends_box)

    body.add_child(UIControls.label(tr("ui.lobby.recent_section"), UITheme.font_size("font-title"), false))
    _recent_box = VBoxContainer.new()
    _recent_box.name = "RecentPlayers"
    _recent_box.add_theme_constant_override("separation", UITheme.space("space-sm"))
    body.add_child(_recent_box)

    # 底部固定区：添加好友与状态行不随列表滚动。
    _footer = VBoxContainer.new()
    _footer.name = "FriendsFooter"
    _footer.add_theme_constant_override("separation", UITheme.space("space-sm"))
    root.add_child(_footer)

    _status = UIControls.label("", UITheme.font_size("font-body-sm"))
    _status.name = "FriendsStatus"
    _footer.add_child(_status)

    var add_row := HBoxContainer.new()
    add_row.name = "FriendsAddRow"
    add_row.add_theme_constant_override("separation", UITheme.space("space-md"))
    _footer.add_child(add_row)
    _add_input = UIControls.line_edit(tr("ui.lobby.add_friend_placeholder"), 220)
    _add_input.name = "FriendCodeInput"
    _add_input.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    add_row.add_child(_add_input)
    var add := UIControls.button(tr("ui.lobby.add_friend"))
    add.name = "AddFriendButton"
    add.pressed.connect(_on_add_friend_pressed)
    add_row.add_child(add)


func _ready() -> void:
    # 安全区包裹会重新挂载子节点并再触发一次 `_ready`，连接前先判重。
    if not resized.is_connected(_sync_layout):
        resized.connect(_sync_layout)
    _sync_layout()
    _render()


## 页面注入最新社交快照；每次刷新后按这份数据重算列表。
func set_data(friends: Array, incoming: Array, outgoing: Array, recent: Array) -> void:
    _friends = friends
    _incoming = incoming
    _outgoing = outgoing
    _recent = recent
    _render()


## 打开浮层；列表按当前社交状态重算。
func open() -> void:
    _invite_mode = false
    _render()
    open_layer()


## 以邀请模式打开：每行好友出现邀请按钮，在线好友可用。
func open_invite() -> void:
    _invite_mode = true
    _render()
    open_layer()


func close() -> void:
    close_layer()


## 服务端错误就地显示，不跳回大厅主页面。
func show_error(code: String) -> void:
    _status.text = UIWording.error_text(code)
    _status.tooltip_text = UIWording.error_tooltip(code)
    _status.add_theme_color_override("font_color", UITheme.color("color-danger"))
    _sync_scroll_height()


func _unhandled_input(event: InputEvent) -> void:
    if not visible or not is_visible_in_tree():
        return
    if event.is_action_pressed("ui_cancel"):
        closed.emit()
        get_viewport().set_input_as_handled()


## 左侧抽屉占满整高：宽度贴合内容，达到令牌上限或视口宽度后停止增长；
## 头部、状态行与添加行固定，列表在剩余高度内滚动。
func _sync_layout() -> void:
    _panel.custom_minimum_size = Vector2.ZERO
    var fit := int(ceil(_panel.get_combined_minimum_size().x))
    var width := mini(fit, mini(UITheme.metric("lobby-friends-drawer-width"), int(size.x)))
    _panel.custom_minimum_size = Vector2(width, size.y)
    _panel.size = Vector2(width, size.y)
    _sync_scroll_height()


## 状态行文本变化会改变底部区高度；只更新滚动区下限，不重算抽屉宽度。
func _sync_scroll_height() -> void:
    _scroll.custom_minimum_size.y = maxi(180, int(size.y - _fixed_height()))


## 抽屉内不参与滚动的固定高度：面板内边距、头部、底部区与根容器两处间距。
func _fixed_height() -> float:
    var style := _panel.get_theme_stylebox("panel")
    var margins := style.get_content_margin(SIDE_TOP) + style.get_content_margin(SIDE_BOTTOM)
    return _header.get_combined_minimum_size().y \
        + _footer.get_combined_minimum_size().y \
        + UITheme.space("space-md") * 2 \
        + margins


func _render() -> void:
    if _incoming_box == null:
        return
    _outgoing_label.visible = not _outgoing.is_empty()
    _outgoing_label.text = tr("ui.lobby.outgoing_hint") % _outgoing.size()

    # 没有待处理申请时整块申请区不显示，不渲染占位提示。
    var has_incoming := not _incoming.is_empty()
    _incoming_title.visible = has_incoming
    _incoming_box.visible = has_incoming
    UIControls.clear(_incoming_box)
    for request in _incoming:
        var row := FriendRequestRow.new(request)
        row.responded.connect(_on_respond_pressed)
        _incoming_box.add_child(row)

    UIControls.clear(_friends_box)
    if _friends.is_empty():
        _friends_box.add_child(UIControls.empty_hint(tr("ui.lobby.no_friends")))
    for friend in _friends:
        var row := FriendRow.new(friend)
        row.removed.connect(_on_remove_pressed)
        var handler := _on_invite_pressed if _invite_mode else Callable()
        row.set_invite_handler(handler, str(friend.get("status", "offline")) == "online")
        _friends_box.add_child(row)

    UIControls.clear(_recent_box)
    if _recent.is_empty():
        _recent_box.add_child(UIControls.empty_hint(tr("ui.lobby.no_recent")))
    for player in _recent:
        var row := RecentPlayerRow.new(player)
        row.add_requested.connect(_add_friend_by_code)
        _recent_box.add_child(row)
    # 列表内容变化会改变自然宽度，渲染后重新贴合一次。
    _sync_layout()


func _on_close() -> void:
    closed.emit()


func _on_add_friend_pressed() -> void:
    _add_friend_by_code(_add_input.text)


func _add_friend_by_code(raw_code: String) -> void:
    var code := raw_code.strip_edges()
    if code.length() != 6 or not code.is_valid_int():
        _set_status(tr("ui.lobby.invalid_player_code"), true)
        return
    friend_request_sent.emit(code)
    _set_status(tr("ui.lobby.request_sent") % code)


func _on_respond_pressed(player_id: String, accept: bool) -> void:
    friend_responded.emit(player_id, accept)


func _on_remove_pressed(player_id: String) -> void:
    friend_removed.emit(player_id)


func _on_invite_pressed(player_id: String) -> void:
    friend_invited.emit(player_id)
    var name := player_id
    for friend in _friends:
        if str(friend.get("playerId", "")) == player_id:
            name = str(friend.get("displayName", player_id))
            break
    _set_status(tr("ui.room.invite_sent") % name)


func _set_status(text: String, is_error := false) -> void:
    _status.text = text
    _status.tooltip_text = ""
    _status.add_theme_color_override(
        "font_color",
        UITheme.color("color-danger") if is_error else UITheme.color("color-text-muted"),
    )
    _sync_scroll_height()
