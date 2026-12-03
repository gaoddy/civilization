extends Control
## 大厅：内容区 7:3 两栏。左栏大厅图与底栏入口，右栏玩家卡、段位/排队卡与快捷操作。
##
## 好友抽屉、提示弹窗与断线弹窗都挂在本页，公共组件自己管状态；
## 页面只负责拼装、导航与把服务端状态转给组件。
## 建房与入房都导航到房间等待页；本页不承载房间内界面。

var _left: VBoxContainer
var _right: VBoxContainer
var _middle: VBoxContainer
var _hall: LobbyHallImage
var _player: LobbyPlayerCard
var _rank: LobbyRankCard
var _queue_card: LobbyQueueCard
var _quick: LobbyQuickActions
var _left_actions: LobbyLeftActions
var _friends: FriendsPanel
var _invite_popup: InvitePopup
var _notice: LobbyNoticeDialog
var _connection: ConnectionDialog

var _connected := false
var _creating := false
var _joining := false
## 匹配成功到进入对局之间保留排队卡，显示成功文案。
var _matched := false
## 已经发出过一次离开大厅的导航；避免选英雄与开局两个信号重复切场景。
var _leaving := false


func _ready() -> void:
    UILayout.safe_area(self, PageBackgrounds.surface("lobby"))
    _build()
    FrameMaterial.dress_page(self, FrameMaterial.Style.BEVEL, 6)

    # 非对局页面应用未来社会（时代 6）装饰
    var era_transition := EraTransition.new()
    add_child(era_transition)
    era_transition.set_era_immediate(6)

    _connect_signals()
    _connected = Net.is_open()
    _render_identity()
    _render_rank()
    _render_friends()
    _apply_mode()
    if not _connected:
        _connection.show_disconnected()
    _show_room_closed_reason()
    _maybe_local_join()


func _build() -> void:
    add_child(UIControls.background(PageBackgrounds.ambient("lobby")))

    var margin := MarginContainer.new()
    margin.set_anchors_preset(Control.PRESET_FULL_RECT)
    for side in ["left", "right", "top", "bottom"]:
        margin.add_theme_constant_override(
            "margin_" + side, UITheme.stage_metric("lobby-page-margin")
        )
    add_child(margin)

    var columns := HBoxContainer.new()
    columns.name = "LobbyColumns"
    columns.add_theme_constant_override("separation", UITheme.space("space-2xl"))
    margin.add_child(columns)

    _left = _column("LobbyLeft", 7)
    columns.add_child(_left)
    _hall = LobbyHallImage.new()
    _hall.size_flags_vertical = Control.SIZE_EXPAND_FILL
    _left.add_child(_hall)
    _left_actions = LobbyLeftActions.new()
    _left.add_child(_left_actions)

    _right = _column("LobbyRight", 3)
    columns.add_child(_right)
    _player = LobbyPlayerCard.new()
    _right.add_child(_player)

    _middle = VBoxContainer.new()
    _middle.name = "LobbyMiddle"
    _middle.size_flags_vertical = Control.SIZE_EXPAND_FILL
    _right.add_child(_middle)
    _rank = LobbyRankCard.new()
    _rank.size_flags_vertical = Control.SIZE_EXPAND_FILL
    _middle.add_child(_rank)
    _queue_card = LobbyQueueCard.new()
    _queue_card.size_flags_vertical = Control.SIZE_EXPAND_FILL
    _middle.add_child(_queue_card)

    _quick = LobbyQuickActions.new()
    _right.add_child(_quick)

    _friends = FriendsPanel.new()
    _friends.closed.connect(_close_friends)
    add_child(_friends)

    _notice = LobbyNoticeDialog.new()
    add_child(_notice)

    _connection = ConnectionDialog.new()
    _connection.reconnect_requested.connect(_on_reconnect_requested)
    add_child(_connection)

    # 邀请弹窗固定在页面最上层，盖住其余浮层。
    _invite_popup = InvitePopup.new()
    add_child(_invite_popup)



func _column(node_name: String, ratio: int) -> VBoxContainer:
    var column := VBoxContainer.new()
    column.name = node_name
    column.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    column.size_flags_stretch_ratio = ratio
    column.add_theme_constant_override("separation", UITheme.space("space-md"))
    return column


func _connect_signals() -> void:
    _player.activated.connect(_on_player_pressed)
    _quick.match_toggled.connect(_on_match_toggled)
    _quick.create_pressed.connect(_on_create_pressed)
    _left_actions.friends_pressed.connect(_on_friends_pressed)
    _left_actions.gallery_pressed.connect(_on_gallery_pressed)
    _left_actions.account_pressed.connect(_on_account_pressed)
    _left_actions.leaderboard_pressed.connect(_on_leaderboard_pressed)
    _friends.friend_request_sent.connect(_on_friend_request_sent)
    _friends.friend_responded.connect(_on_friend_responded)
    _friends.friend_removed.connect(_on_friend_removed)
    _friends.friend_invited.connect(_on_friend_invited)
    GameStore.room_changed.connect(_on_room_changed)
    GameStore.room_closed.connect(_on_room_closed)
    GameStore.error_received.connect(_on_error)
    GameStore.auth_changed.connect(_on_auth_changed)
    GameStore.account_changed.connect(_render_rank)
    GameStore.account_changed.connect(_render_identity)
    GameStore.social_changed.connect(_render_friends)
    GameStore.queue_changed.connect(_apply_mode)
    GameStore.match_found.connect(_on_match_found)
    GameStore.hero_pick_started.connect(_on_hero_pick_started)
    GameStore.game_started.connect(_on_game_started)
    GameStore.game_resumed.connect(_on_game_resumed)
    Net.disconnected.connect(_on_disconnected)
    Net.connected.connect(_on_connected)


func _render_identity() -> void:
    _player.set_identity(GameStore.display_name, GameStore.player_code, GameStore.avatar_id)


## 段位与积分随账号视图刷新；未收到账号视图时显示空段位。
func _render_rank() -> void:
    _rank.set_ranked(GameStore.my_tier(), GameStore.my_rating())


## 好友入口只显示在线好友数，并把社交快照转给抽屉。
func _render_friends() -> void:
    var online := 0
    for friend in GameStore.friends:
        if str(friend.get("status", "")) == "online":
            online += 1
    _left_actions.set_online_friends(online)
    _friends.set_data(
        GameStore.friends,
        GameStore.incoming_requests,
        GameStore.outgoing_requests,
        GameStore.recent_players,
    )


## 默认与匹配两种模式互斥：排队时用排队卡替换段位卡，快捷操作常驻。
func _apply_mode() -> void:
    var queueing: bool = GameStore.queueing or _matched
    _queue_card.visible = queueing
    _rank.visible = not queueing
    _quick.set_state(
        {
            "queueing": GameStore.queueing,
            "connected": _connected,
            "creating": _creating,
            "joining": _joining,
            "matched": _matched,
        }
    )


func _on_match_toggled(was_queueing: bool) -> void:
    if was_queueing:
        GameStore.leave_queue()
    else:
        if not _connected:
            return
        GameStore.join_queue()
    _apply_mode()


func _on_match_found(_seat: int) -> void:
    _matched = true
    _queue_card.set_matched()
    _apply_mode()


func _on_create_pressed() -> void:
    if not _connected:
        return
    _creating = true
    _apply_mode()
    Net.send(Protocol.MSG_CREATE_ROOM, {})


func _on_friends_pressed() -> void:
    _friends.open()


func _close_friends() -> void:
    _friends.close()


func _on_friend_request_sent(code: String) -> void:
    Net.send(Protocol.MSG_FRIEND_REQUEST, {"toPlayerCode": code})


func _on_friend_responded(player_id: String, accept: bool) -> void:
    Net.send(Protocol.MSG_FRIEND_RESPOND, {"fromPlayerId": player_id, "accept": accept})


func _on_friend_removed(player_id: String) -> void:
    Net.send(Protocol.MSG_FRIEND_REMOVE, {"friendId": player_id})


func _on_friend_invited(player_id: String) -> void:
    Net.send(Protocol.MSG_INVITE_TO_ROOM, {"friendId": player_id})


func _on_gallery_pressed() -> void:
    UINavigation.navigate(self, UINavigation.PAGE_GALLERY)


func _on_account_pressed() -> void:
    UINavigation.navigate(self, UINavigation.PAGE_ACCOUNT)


func _on_leaderboard_pressed() -> void:
    UINavigation.navigate(self, UINavigation.PAGE_LEADERBOARD)


## 玩家卡展示本人身份，点击查看本人主页；返回页为大厅。
func _on_player_pressed() -> void:
    GameStore.open_profile("", UINavigation.PAGE_LOBBY)
    UINavigation.navigate(self, UINavigation.PAGE_PROFILE)


func _on_disconnected() -> void:
    _connected = false
    _matched = false
    _creating = false
    _joining = false
    GameStore.abandon_queue()
    _connection.show_disconnected()
    _apply_mode()


func _on_connected() -> void:
    _connected = true
    _connection.hide_dialog()
    _apply_mode()


func _on_reconnect_requested() -> void:
    _connection.show_reconnecting()
    Net.relogin()


## 任何非空房间都进入房间等待页：建房与入房路径一致。
func _on_room_changed() -> void:
    _creating = false
    _joining = false
    _matched = false
    if GameStore.room_players.is_empty():
        _apply_mode()
        return
    UINavigation.navigate(self, UINavigation.PAGE_ROOM)


## 被移出或房间解散：房间状态已清空，回到默认模式并弹出原因。
func _on_room_closed() -> void:
    _creating = false
    _joining = false
    _matched = false
    _apply_mode()
    _show_room_closed_reason()


## 自动匹配局没有房间等待页：`HeroPickStarted` 先到，由大厅直接进入对局页的选英雄阶段；
## 匹配房随后仍会下发 `GameStarted`，此时大厅已开始离开，不重复导航。
func _on_hero_pick_started() -> void:
    _navigate_to_game()


func _on_game_started() -> void:
    _navigate_to_game()


## 新登录接管：快照在场景就绪前到达时，登录页可能已先切到大厅，这里补导航。
func _on_game_resumed() -> void:
    _navigate_to_game()


func _navigate_to_game() -> void:
    if _leaving or not is_inside_tree():
        return
    _leaving = true
    UINavigation.navigate(self, UINavigation.PAGE_GAME)


func _on_auth_changed() -> void:
    _render_identity()


func _on_error() -> void:
    var code := str(GameStore.last_error.get("code", ""))
    # 认证类错误优先于其余提示：会话已失效时留在本页没有意义。
    if UINavigation.error_route(code) == UINavigation.ROUTE_LOGIN:
        _joining = false
        _creating = false
        GameStore.reset_session()
        UINavigation.navigate(self, UINavigation.PAGE_LOGIN)
        return
    # 好友抽屉打开时错误回填到抽屉状态行，不再叠一层提示弹窗。
    if _friends.visible:
        _friends.show_error(code)
        return
    _creating = false
    if UINavigation.error_route(code) == UINavigation.ROUTE_LOBBY:
        GameStore.reset_room()
    _apply_mode()
    _notice.show_notice(tr("ui.lobby.notice_title"), UIWording.error_text(code))


## 被移出或房间解散后回到大厅：在提示弹窗里展示原因，读后清空。
func _show_room_closed_reason() -> void:
    if GameStore.room_closed_reason == "":
        return
    _notice.show_notice(
        tr("ui.lobby.notice_title"),
        (
            tr("ui.room.kicked_notice")
            if GameStore.room_closed_reason == "kicked"
            else tr("ui.room.dissolved_notice")
        ),
    )
    GameStore.room_closed_reason = ""


## 调试包：本地启动器给出的房间码到达后直接入房；房间码只消费一次，不经过任何 UI。
func _maybe_local_join() -> void:
    if not LocalServer.enabled or not LocalServer.auto_flow:
        return
    var code := LocalServer.consume_room_code()
    if code != "":
        _join_local_room(code)
        return
    LocalServer.room_code_ready.connect(_on_local_room_code_ready, CONNECT_ONE_SHOT)
    LocalServer.failed.connect(_on_local_server_failed, CONNECT_ONE_SHOT)


func _on_local_room_code_ready(_code: String) -> void:
    var code := LocalServer.consume_room_code()
    if code != "":
        _join_local_room(code)


func _join_local_room(code: String) -> void:
    _joining = true
    _apply_mode()
    Net.send(Protocol.MSG_JOIN_ROOM, {"code": code})


func _on_local_server_failed(reason: String) -> void:
    _notice.show_notice(tr("ui.lobby.notice_title"), reason)
