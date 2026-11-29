extends "res://tests/smoke_case.gd"
## 房间页管理操作冒烟：房主可见移除/解散/开始/补位，非房主不可见，RoomClosed 提示并回大厅。

const FakeBackend = preload("res://tests/fake_platform_backend.gd")


func _ready() -> void:
    await _check_host_controls()
    await _check_non_host_controls()
    await _check_invite_dialog()
    await _check_room_closed_navigation()
    await _check_offline_clicks()
    await _check_steam_invite()
    _finish()


## 房主 + 两名成员：座位格左上角带准备状态图标，成员座位有移除图标按钮。
func _check_host_controls() -> void:
    _seed_room(true)
    _fake_connect()
    var instance := await _check_scene("res://pages/room/room.tscn", false)
    if instance == null:
        return

    var grid = instance.find_child("RoomSeatGrid", true, false)
    _expect(grid != null and grid.get_child_count() == 8, "房主视图应渲染 8 个座位格")
    if grid != null:
        var host_cell = grid.get_child(0)
        var ready_cell = grid.get_child(1)
        var unready_cell = grid.get_child(2)
        _expect(
            _node_text(host_cell).contains(TranslationServer.translate("ui.room.host")),
            "房主座位应有房主徽标：%s" % _node_text(host_cell),
        )
        _expect(
            _status_tooltip(ready_cell) == TranslationServer.translate("ui.room.seat_ready"),
            "已准备成员左上角应显示已准备图标",
        )
        _expect(
            _status_tooltip(unready_cell) == TranslationServer.translate("ui.room.seat_unready"),
            "未准备成员左上角应显示未准备图标",
        )
        var avatar = host_cell.find_child("SeatAvatar", true, false)
        _expect(
            avatar != null
            and int(avatar.custom_minimum_size.x) == UITheme.stage_metric("room-seat-avatar-size"),
            "座位头像应按房间令牌放大",
        )

    for player_id in ["p1", "p2"]:
        var kick = instance.find_child("Kick_%s" % player_id, true, false)
        _expect(kick != null and kick.is_visible_in_tree(), "房主应看到成员 %s 的移除按钮" % player_id)
        if kick != null:
            _expect(str(kick.text) == "", "移除按钮应为图标按钮，不显示文字")
            _expect(
                str(kick.tooltip_text) == TranslationServer.translate("ui.room.kick"),
                "移除图标按钮应提供「移除」悬停提示",
            )
            _expect(
                str(kick.get("icon_name")) == "remove_member",
                "移除按钮应使用移除成员图标",
            )
    _expect(instance.find_child("Kick_p0", true, false) == null, "房主不应看到移除本人的按钮")

    var dissolve = instance.find_child("DissolveButton", true, false)
    _expect(dissolve != null and dissolve.is_visible_in_tree(), "房主应看到解散房间按钮")
    var start = instance.find_child("StartButton", true, false)
    _expect(start != null and start.is_visible_in_tree(), "房主应看到开始按钮")
    _expect(
        start != null
        and start.custom_minimum_size == Vector2(
            UITheme.stage_metric("room-start-button-width"),
            UITheme.stage_metric("room-start-button-height"),
        ),
        "开始按钮应按房间令牌放大",
    )
    var bot_fill = instance.find_child("BotFillButton", true, false)
    _expect(bot_fill != null and bot_fill.is_visible_in_tree(), "房主应看到补位开关")
    _expect(bot_fill != null and not bot_fill.disabled, "已连接时房主补位开关应可点")
    var ready = instance.find_child("ReadyButton", true, false)
    _expect(
        ready != null and str(ready.text) == TranslationServer.translate("ui.room.ready"),
        "本人未准备时应显示「准备」",
    )

    instance.queue_free()
    await get_tree().process_frame
    _reset_room_state()


## 座位格左上角准备状态图标的悬停提示；无图标返回空串。
func _status_tooltip(cell: Node) -> String:
    var icon := cell.find_child("ReadyStatus", true, false)
    return "" if icon == null else str(icon.tooltip_text)


## 非房主：移除、解散与开始都不可见，补位开关禁用。
func _check_non_host_controls() -> void:
    _seed_room(false)
    _fake_connect()
    var instance := await _check_scene("res://pages/room/room.tscn", false)
    if instance == null:
        return

    var dissolve = instance.find_child("DissolveButton", true, false)
    _expect(
        dissolve == null or not dissolve.is_visible_in_tree(),
        "非房主不应看到解散房间按钮",
    )
    var start = instance.find_child("StartButton", true, false)
    _expect(
        start == null or not start.is_visible_in_tree(),
        "非房主不应看到开始按钮",
    )
    for player_id in ["p1", "p2"]:
        _expect(
            instance.find_child("Kick_%s" % player_id, true, false) == null,
            "非房主不应看到成员 %s 的移除按钮" % player_id,
        )
    var bot_fill = instance.find_child("BotFillButton", true, false)
    _expect(bot_fill != null and bot_fill.disabled, "非房主补位开关应禁用")

    instance.queue_free()
    await get_tree().process_frame
    _reset_room_state()


## 邀请入口：点开后弹窗列出好友，在线可点、离线置灰，邀请后关闭弹窗。
func _check_invite_dialog() -> void:
    _seed_room(true)
    _fake_connect()
    GameStore.friends = [
        {"playerId": "f1", "displayName": "好友一号", "status": "online"},
        {"playerId": "f2", "displayName": "好友二号", "status": "offline"},
    ]
    var instance := await _check_scene("res://pages/room/room.tscn", false)
    if instance == null:
        GameStore.friends = []
        return

    var entry = instance.find_child("InviteEntryButton", true, false)
    _expect(entry != null, "房间页应有邀请好友入口")
    var dialog = instance.find_child("RoomInviteDialog", true, false)
    _expect(dialog != null and not dialog.visible, "邀请弹窗默认收起")
    if entry != null:
        entry.pressed.emit()
    await get_tree().process_frame
    _expect(dialog != null and dialog.visible, "点击邀请入口应打开弹窗")

    var online = instance.find_child("Invite_f1", true, false)
    var offline = instance.find_child("Invite_f2", true, false)
    _expect(online != null and not online.disabled, "在线好友应可邀请")
    _expect(offline != null and offline.disabled, "离线好友应置灰")
    if online != null:
        online.pressed.emit()
    await get_tree().process_frame
    _expect(dialog != null and not dialog.visible, "点好友后应关闭邀请弹窗")

    instance.queue_free()
    await get_tree().process_frame
    GameStore.friends = []
    _reset_room_state()


## RoomClosed(kicked)：先写状态文案，再切到大堂。
func _check_room_closed_navigation() -> void:
    _seed_room(true)
    var instance := await _check_scene("res://pages/room/room.tscn", false)
    if instance == null:
        return
    var status = instance.find_child("StatusLabel", true, false)

    # current_scene 必须是 root 的直接子节点：把房间页挂到 root 后再设为当前场景，
    # change_scene 只替换它，冒烟用例节点仍留在树中继续断言。
    remove_child(instance)
    get_tree().root.add_child(instance)
    get_tree().current_scene = instance
    GameStore.room_closed_reason = "kicked"
    GameStore.room_closed.emit()
    _expect(
        status != null and str(status.text) == TranslationServer.translate("ui.room.kicked_notice"),
        "RoomClosed(kicked) 应显示被移出提示，实际：%s" % ("" if status == null else str(status.text)),
    )

    await get_tree().process_frame
    await get_tree().process_frame
    var current := get_tree().current_scene
    _expect(
        current != null and str(current.scene_file_path) == "res://pages/lobby/lobby.tscn",
        "RoomClosed 后应切换到大堂，实际：%s"
        % ("<null>" if current == null else str(current.scene_file_path)),
    )

    if current != null and current != self:
        current.queue_free()
    get_tree().current_scene = self
    await get_tree().process_frame
    _reset_room_state()


## 无连接时点击移除/解散：Net.send 返回空串且页面不崩溃。
func _check_offline_clicks() -> void:
    _seed_room(true)
    _fake_disconnect()
    var instance := await _check_scene("res://pages/room/room.tscn", false)
    if instance == null:
        return

    var kick = instance.find_child("Kick_p1", true, false)
    var dissolve = instance.find_child("DissolveButton", true, false)
    _expect(kick != null and dissolve != null, "房主应看到移除与解散按钮")
    _expect(
        Net.send(Protocol.MSG_KICK_MEMBER, {"targetPlayerId": "p1"}) == "",
        "未连接时 KickMember 应返回空串",
    )
    _expect(
        Net.send(Protocol.MSG_DISSOLVE_ROOM, {}) == "",
        "未连接时 DissolveRoom 应返回空串",
    )
    if kick != null:
        kick.pressed.emit()
    if dissolve != null:
        dissolve.pressed.emit()
    await get_tree().process_frame
    _expect(is_instance_valid(instance) and instance.is_inside_tree(), "无连接点击管理按钮不应崩溃")

    instance.queue_free()
    await get_tree().process_frame
    _reset_room_state()


## Steam 邀请：房主在房间页请求 token 后创建大厅并打开好友邀请，状态行给出结果。
func _check_steam_invite() -> void:
    var fake := FakeBackend.new()
    Platform.set_backend_for_test(fake, Platform.CHANNEL_STEAM)
    _seed_room(true)
    _fake_connect()
    var instance := await _check_scene("res://pages/room/room.tscn", false)
    if instance == null:
        Platform.clear_backend_for_test()
        return
    var steam = instance.find_child("SteamInviteButton", true, false) as Button
    _expect(steam != null and not steam.disabled, "Steam 构建应有可用的 Steam 邀请入口")
    if steam != null:
        steam.pressed.emit()
        await get_tree().process_frame
        _expect(steam.disabled, "请求邀请 token 期间入口置灰")
        GameStore.handle(
            Protocol.MSG_ROOM_INVITE_CODE,
            {"token": "inv_room", "roomCode": "ABC123", "expiresAt": "2030-01-01T00:01:00Z"},
        )
        await get_tree().process_frame
        await get_tree().process_frame
        _expect(fake.invited, "token 到手后打开 Steam 好友邀请")
        var status = instance.find_child("StatusLabel", true, false) as Label
        _expect(
            status != null and status.text == tr("ui.room.invite_steam.sent"),
            "Steam 邀请成功后应在状态行给出结果"
        )
    instance.queue_free()
    await get_tree().process_frame
    _reset_room_state()
    Platform.clear_backend_for_test()


func _seed_room(is_host: bool) -> void:
    _fake_disconnect()
    GameStore.player_id = "p0"
    GameStore.room_id = "r_test"
    GameStore.room_code = "ABC123"
    GameStore.phase = Protocol.PHASE_LOBBY
    GameStore.view = {}
    GameStore.room_closed_reason = ""
    GameStore.room_bot_fill = false
    GameStore.room_players = [
        {"playerId": "p0", "displayName": "玩家A", "seat": 0, "ready": false, "isHost": is_host},
        {"playerId": "p1", "displayName": "玩家B", "seat": 1, "ready": true, "isHost": not is_host},
        {"playerId": "p2", "displayName": "玩家C", "seat": 2, "ready": false, "isHost": false},
    ]


func _reset_room_state() -> void:
    _fake_disconnect()
    GameStore.room_id = ""
    GameStore.room_code = ""
    GameStore.phase = ""
    GameStore.room_players = []
    GameStore.view = {}
    GameStore.room_closed_reason = ""
    GameStore.room_bot_fill = false
