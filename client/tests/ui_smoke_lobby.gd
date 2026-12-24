extends "res://tests/smoke_case.gd"
## 大厅冒烟：两栏比例、卡片、匹配切换、建房导航、断线与错误提示。


## 记录发送的假连接：大厅持有可用的连接状态，发送的消息不影响断言。
class RecordingSocket:
	extends RefCounted

	var sent: Array = []

	func get_ready_state() -> int:
		return WebSocketPeer.STATE_OPEN

	func poll() -> void:
		pass

	func get_available_packet_count() -> int:
		return 0

	func send_text(text: String) -> int:
		sent.append(text)
		return OK


## 连接中的假连接：断线自动重连时句柄存在但尚未就绪。
class ConnectingSocket:
	extends RefCounted

	func get_ready_state() -> int:
		return WebSocketPeer.STATE_CONNECTING

	func poll() -> void:
		pass

	func get_available_packet_count() -> int:
		return 0


func _ready() -> void:
	_seed()
	Net.socket = RecordingSocket.new()
	var lobby := await _check_scene("res://pages/lobby/lobby.tscn", false)
	if lobby != null:
		await _check_layout(lobby)
		await _check_frame_fill(lobby)
		await _check_hall_texture(lobby)
		await _check_match_toggle(lobby)
		await _check_guide_scope(lobby)
		await _check_queue_timer(lobby)
		await _check_creating_blocks_match(lobby)
		await _check_disconnect(lobby)
		await _check_error(lobby)
		await _check_match_found(lobby)
		await _check_auth_error(lobby)
		lobby.queue_free()
		await get_tree().process_frame

	await _check_queue_prefill()
	await _check_room_navigation()
	await _check_player_card_navigation()
	await _check_phone_height()
	await _check_reconnect_entry()
	ScreenProfile.set_device_for_test("")
	Net.socket = null
	_finish()


func _seed() -> void:
	GameStore.player_id = "p_me"
	GameStore.player_code = "100001"
	GameStore.display_name = "测试玩家"
	GameStore.account = {}
	GameStore.phase = Protocol.PHASE_LOBBY
	GameStore.room_code = "ABC123"
	GameStore.room_players = []
	GameStore.room_closed_reason = ""
	GameStore.queueing = false
	GameStore.queue_state = {}
	GameStore.friends = [
		{
			"displayName": "在线好友",
			"playerCode": "100002",
			"playerId": "p_online",
			"status": "online",
		},
	]


func _check_frame_fill(lobby: Node) -> void:
	# 页面级材质在首帧布局后统一接入，等两帧再断言。
	for _frame in 3:
		await get_tree().process_frame
	for node_name: Variant in ["LobbyPlayerCard", "LobbyRankCard"]:
		_expect_frame_fill(lobby.find_child(node_name, true, false), node_name)

	var friends := lobby.find_child("FriendsPanel", true, false)
	_expect(friends != null, "大厅应有好友抽屉")
	if friends != null:
		friends.open()
		await get_tree().process_frame
		_expect_frame_fill(
			friends.find_child("FriendsPanelCard", true, false), "FriendsPanelCard"
		)
		friends.close()


## 框体材质贴着面板外沿：PanelContainer 的内容内边距不能把材质层挤进内容区。
func _expect_frame_fill(panel: Node, node_name: String) -> void:
	_expect(panel != null, "大厅缺少 %s" % node_name)
	if panel == null:
		return
	# 只取面板自己的材质层：面板内可能嵌有带数字底板的胶囊，递归查找会命中子控件的层。
	var holder := panel.get_node_or_null(FrameMaterial.HOLDER_NAME)
	var overlay := (
		holder.get_node_or_null(FrameMaterial.OVERLAY_NAME) as Control if holder != null else null
	)
	_expect(overlay != null, "%s 应带框体材质" % node_name)
	if overlay == null:
		return
	_expect(overlay.position == Vector2.ZERO, "%s 框体材质应从面板左上角开始" % node_name)
	_expect(
		overlay.size.is_equal_approx((panel as Control).size),
		"%s 框体材质应铺满面板，实际 %s / %s" % [
			node_name, str(overlay.size), str((panel as Control).size),
		],
	)


## 数字表面：胶囊与角标应带铺满自身的底板。
func _expect_plate(control: Control, node_name: String) -> void:
	_expect(control != null, "大厅缺少 %s" % node_name)
	if control == null:
		return
	var plate := control.find_child(FrameMaterial.PLATE_OVERLAY_NAME, true, false) as Control
	_expect(plate != null, "%s 应带数字底板" % node_name)
	if plate == null:
		return
	_expect(
		plate.size.is_equal_approx(control.size),
		"%s 数字底板应铺满控件，实际 %s / %s" % [node_name, str(plate.size), str(control.size)],
	)


func _check_layout(lobby: Node) -> void:
	var columns := lobby.find_child("LobbyColumns", true, false) as Control
	var left := lobby.find_child("LobbyLeft", true, false) as Control
	var right := lobby.find_child("LobbyRight", true, false) as Control
	_expect(columns != null, "大厅应有两栏容器")
	_expect(left != null and right != null, "大厅应有左右两栏")
	if left != null and right != null:
		var total := left.size.x + right.size.x
		var share := left.size.x / total if total > 0.0 else 0.0
		_expect(absf(share - 0.7) <= 0.02, "大厅左右两栏应约 7:3，实际 %.3f" % share)

	for node_name: Variant in [
		"LobbyHallImage",
		"LobbyPlayerCard",
		"LobbyRankCard",
		"MatchButton",
		"CreateRoomButton",
		"FriendsButton",
		"GalleryButton",
		"LeaderboardButton",
	]:
		_expect(lobby.find_child(node_name, true, false) != null, "大厅缺少 %s" % node_name)

	var tier := lobby.find_child("RankTier", true, false) as Label
	var score := lobby.find_child("RankScore", true, false) as Label
	_expect(tier != null and tier.text == tr("ui.lobby.rank_none"), "无段位时应显示暂无段位")
	_expect(score != null and score.text.contains("0"), "无段位时积分应显示 0")

	var text := _node_text(lobby)
	for child in lobby.find_children("*", "Button", true, false):
		text += str(child.text) + "\n"
	_expect(not text.contains("文明战旗"), "大厅不应出现产品名")
	_expect(not text.contains("大厅"), "大厅不应出现页面标题")

	if columns != null:
		var view: Vector2 = lobby.get_viewport().get_visible_rect().size
		_expect(columns.get_global_rect().end.y <= view.y + 1.0, "桌面右栏底边不应超出视口")


func _check_hall_texture(lobby: Node) -> void:
	var hall := lobby.find_child("LobbyHallImage", true, false) as Control
	var left := lobby.find_child("LobbyLeft", true, false) as Control
	if hall == null:
		_expect(false, "大厅应有大厅图容器")
		return
	var rect := hall.find_child("HallTexture", true, false) as TextureRect
	if rect == null:
		_expect(false, "大厅图应有纹理层")
	else:
		_expect(rect.texture != null, "大厅图纹理应能加载")
		_expect(rect.expand_mode == TextureRect.EXPAND_IGNORE_SIZE, "大厅图应忽略纹理原始尺寸")
		_expect(
			rect.stretch_mode == TextureRect.STRETCH_KEEP_ASPECT_COVERED,
			"大厅图应以 cover 方式铺满"
		)
	if left != null:
		_expect(absf(hall.size.x - left.size.x) <= 1.0, "大厅图应铺满左栏宽度")


func _check_match_toggle(lobby: Node) -> void:
	var match_button := lobby.find_child("MatchButton", true, false) as Button
	var create_button := lobby.find_child("CreateRoomButton", true, false) as Button
	var queue_card := lobby.find_child("LobbyQueueCard", true, false) as Control
	var rank_card := lobby.find_child("LobbyRankCard", true, false) as Control
	if match_button == null:
		return

	match_button.pressed.emit()
	await get_tree().process_frame
	_expect(GameStore.queueing, "点开始匹配应进入排队")
	_expect(match_button.text == tr("ui.lobby.cancel_match"), "排队中主按钮应变为取消匹配")
	_expect(queue_card != null and queue_card.visible, "排队中应显示排队卡")
	_expect(rank_card != null and not rank_card.visible, "排队中段位卡应让位")
	_expect(create_button != null and create_button.disabled, "排队中不能创建房间")
	_expect(
		queue_card != null and not _node_text(queue_card).contains("匹配范围"),
		"排队卡不应显示匹配范围"
	)
	_expect(lobby.find_child("QueueWindow", true, false) == null, "排队卡不应有积分窗口节点")

	match_button.pressed.emit()
	await get_tree().process_frame
	_expect(not GameStore.queueing, "再点应取消排队")
	_expect(match_button.text == tr("ui.lobby.start_match"), "取消后主按钮应回到开始匹配")
	_expect(queue_card != null and not queue_card.visible, "取消后应隐藏排队卡")


## 大厅只保留「开始匹配」的引导流光：其余按钮静态，进入排队后匹配按钮的流光也移除。
func _check_guide_scope(lobby: Node) -> void:
	var match_button := lobby.find_child("MatchButton", true, false) as Button
	if match_button == null:
		_expect(false, "大厅缺少匹配按钮")
		return
	_expect(_guide_on(match_button), "未排队时开始匹配应带引导流光")
	for node_name: Variant in [
		"CreateRoomButton",
		"FriendsButton",
		"GalleryButton",
		"LeaderboardButton",
	]:
		var button := lobby.find_child(node_name, true, false) as Button
		_expect(button != null, "大厅缺少 %s" % node_name)
		if button != null:
			_expect(not _guide_on(button), "大厅次要按钮不应带流光：%s" % node_name)

	match_button.pressed.emit()
	await get_tree().process_frame
	_expect(GameStore.queueing, "开始匹配后应进入排队")
	_expect(not _guide_on(match_button), "排队后匹配按钮应移除流光")

	match_button.pressed.emit()
	await get_tree().process_frame
	_expect(not GameStore.queueing, "再点应取消排队")
	_expect(_guide_on(match_button), "取消排队后开始匹配应恢复流光")


## 按钮当前是否开启引导流光；材质未接入或参数缺失时视为关闭。
func _guide_on(button: Button) -> bool:
	var overlay := button.find_child(FrameMaterial.OVERLAY_NAME, true, false) as ColorRect
	var material := overlay.material as ShaderMaterial if overlay != null else null
	if material == null:
		return false
	return float(material.get_shader_parameter("guide") or 0.0) > 0.5


## 等待时长由客户端本地时钟累计：开始匹配即起算，服务端下发 `waitingMs` 不重置。
func _check_queue_timer(lobby: Node) -> void:
	var match_button := lobby.find_child("MatchButton", true, false) as Button
	var timer := lobby.find_child("QueueTimer", true, false) as Label
	if match_button == null or timer == null:
		_expect(false, "排队卡应提供计时与匹配按钮")
		return

	match_button.pressed.emit()
	await get_tree().process_frame
	_expect(GameStore.queueing, "开始匹配后应进入排队")
	_expect(timer.text == "00:00", "刚入队应从 00:00 起算，实际 %s" % timer.text)
	# 排队卡在页面装载时隐藏，进入排队后才显示；材质不能只在页面装载时接一次。
	await get_tree().process_frame
	_expect_frame_fill(lobby.find_child("LobbyQueueCard", true, false), "LobbyQueueCard")
	_expect_plate(lobby.find_child("QueueCount", true, false), "QueueCount")
	_expect_plate(timer.get_parent().get_parent(), "QueueTimerPlate")

	# 计时器每 0.5 秒刷新一次，采样留出一个刷新周期的余量。
	await get_tree().create_timer(1.8).timeout
	var started := _clock_seconds(timer.text)
	_expect(started >= 1, "排队后计时应开始走，实际 %s" % timer.text)

	# 服务端只在人数变化时下发快照，且 waitingMs 可能为 0；不得把本地计时清零。
	GameStore.handle(Protocol.MSG_QUEUE_STATE, {"waitingMs": 0, "waitingPlayers": 2})
	await get_tree().process_frame
	var after_snapshot := _clock_seconds(timer.text)
	_expect(after_snapshot >= started, "服务端 waitingMs=0 不应把计时归零，实际 %s" % timer.text)

	await get_tree().create_timer(1.4).timeout
	_expect(_clock_seconds(timer.text) > after_snapshot, "收到快照后计时应继续走，实际 %s" % timer.text)

	match_button.pressed.emit()
	await get_tree().process_frame
	_expect(not GameStore.queueing, "测试结束应取消排队")


## 计时文本换算成秒；格式不符返回 -1。
static func _clock_seconds(text: String) -> int:
	var parts := text.split(":")
	if parts.size() != 2:
		return -1
	return int(parts[0]) * 60 + int(parts[1])


func _check_creating_blocks_match(lobby: Node) -> void:
	var match_button := lobby.find_child("MatchButton", true, false) as Button
	lobby.set("_creating", true)
	lobby.call("_apply_mode")
	await get_tree().process_frame
	_expect(match_button != null and match_button.disabled, "创建房间在途不应能开始匹配")
	lobby.set("_creating", false)
	lobby.call("_apply_mode")
	await get_tree().process_frame


func _check_match_found(lobby: Node) -> void:
	var card := lobby.find_child("LobbyQueueCard", true, false) as Control
	GameStore.queueing = true
	GameStore.queue_changed.emit()
	await get_tree().process_frame
	_expect(card != null and card.visible, "排队中应显示排队卡")
	GameStore.queueing = false
	GameStore.queue_changed.emit()
	GameStore.match_found.emit(0)
	await get_tree().process_frame
	var timer := lobby.find_child("QueueTimer", true, false) as Label
	_expect(card != null and card.visible, "匹配成功后排队卡应保持可见")
	_expect(
		timer != null and timer.text == tr("ui.lobby.match_found"),
		"匹配成功后应显示成功文案"
	)


## 认证类错误优先于其余提示：清空会话并回登录；离树后导航被丢弃，便于断言。
func _check_auth_error(lobby: Node) -> void:
	GameStore.player_id = "p_me"
	GameStore.last_error = {"code": "AUTH_FAILED"}
	var parent := lobby.get_parent()
	if parent != null:
		parent.remove_child(lobby)
	GameStore.error_received.emit()
	await get_tree().process_frame
	_expect(GameStore.player_id == "", "认证错误应清空会话回登录")


func _check_disconnect(lobby: Node) -> void:
	var dialog := lobby.find_child("ConnectionDialog", true, false)
	var reconnect := lobby.find_child("ReconnectButton", true, false) as Button
	var match_button := lobby.find_child("MatchButton", true, false) as Button
	Net.disconnected.emit()
	await get_tree().process_frame
	_expect(dialog != null and dialog.visible, "断线应显示连接弹窗")
	_expect(reconnect != null and not reconnect.disabled, "断线弹窗重连按钮应可用")
	_expect(match_button != null and match_button.disabled, "断线应禁用快捷操作")

	Net.connected.emit()
	await get_tree().process_frame
	_expect(dialog != null and not dialog.visible, "重连后应收起连接弹窗")
	_expect(match_button != null and not match_button.disabled, "重连后快捷操作应恢复")


## 断线自动重连期间：连接句柄存在但尚未就绪时不得报断线；
## 只有句柄为空（真正断开）才提示并可重连。
func _check_reconnect_entry() -> void:
	_seed()
	Net.socket = ConnectingSocket.new()
	var reconnecting := await _check_scene("res://pages/lobby/lobby.tscn", false)
	if reconnecting != null:
		var reconnecting_dialog := reconnecting.find_child("ConnectionDialog", true, false)
		_expect(
			reconnecting_dialog != null and not reconnecting_dialog.visible,
			"重连中进入大厅不应显示断线弹窗",
		)
		Net.connect_failed.emit()
		await get_tree().process_frame
		_expect(
			reconnecting_dialog != null and reconnecting_dialog.visible,
			"重连尝试失败后应回到断线弹窗",
		)
		Net.connected.emit()
		await get_tree().process_frame
		var match_button := reconnecting.find_child("MatchButton", true, false) as Button
		_expect(
			match_button != null and not match_button.disabled,
			"重连成功后快捷操作应恢复",
		)
		reconnecting.queue_free()
		await get_tree().process_frame

	Net.socket = null
	var offline := await _check_scene("res://pages/lobby/lobby.tscn", false)
	if offline != null:
		var offline_dialog := offline.find_child("ConnectionDialog", true, false)
		_expect(
			offline_dialog != null and offline_dialog.visible,
			"无连接进入大厅应显示断线弹窗",
		)
		offline.queue_free()
		await get_tree().process_frame


func _check_error(lobby: Node) -> void:
	var notice := lobby.find_child("LobbyNoticeDialog", true, false)
	GameStore.last_error = {"code": "ROOM_NOT_FOUND"}
	GameStore.error_received.emit()
	await get_tree().process_frame
	_expect(notice != null and notice.visible, "服务端错误应弹出提示")
	# 服务端给出细分 messageId 时按它显示文案，而不是泛化的错误码文案。
	GameStore.last_error = {
		"code": Protocol.ERROR_INVALID_STAGE,
		"messageId": "error.ALREADY_IN_ROOM",
	}
	GameStore.error_received.emit()
	await get_tree().process_frame
	var body := notice.find_child("NoticeBody", true, false) as Label
	_expect(
		body != null and body.text == TranslationServer.translate("error.ALREADY_IN_ROOM"),
		"错误提示应优先展示服务端 messageId 对应文案，实际：%s"
		% ("<null>" if body == null else body.text),
	)


## 装载时已处于排队：计时器子节点在父节点 `_enter_tree` 之后才进树，
## 首次刷新必须等它进树再启动，否则计时不会走。
func _check_queue_prefill() -> void:
	_seed()
	GameStore.queueing = true
	var lobby := await _check_scene("res://pages/lobby/lobby.tscn", false)
	if lobby != null:
		await get_tree().process_frame
		var timer := lobby.find_child("QueueRefresh", true, false) as Timer
		_expect(timer != null and not timer.is_stopped(), "装载时已排队时排队计时器应已启动")
		lobby.queue_free()
	GameStore.queueing = false
	await get_tree().process_frame


func _seed_room(count: int, all_ready: bool) -> void:
	GameStore.player_id = "p0"
	GameStore.phase = Protocol.PHASE_LOBBY
	GameStore.room_bot_fill = false
	var players := []
	for seat in count:
		players.append(
			{
				"playerId": "p%d" % seat,
				"displayName": "玩家%d" % seat,
				"seat": seat,
				"ready": all_ready or seat == 0,
				"isHost": seat == 0,
			}
		)
	GameStore.room_players = players


## 非空房间统一进入房间等待页：房主建房与宾客入房一致。
func _check_room_navigation() -> void:
	_seed()
	_seed_room(3, false)
	var lobby := await _check_scene("res://pages/lobby/lobby.tscn", false)
	if lobby == null:
		return
	# current_scene 必须是 root 的直接子节点：把大厅挂到 root 后再设为当前场景，
	# change_scene 只替换它，冒烟用例节点仍留在树中继续断言。
	remove_child(lobby)
	get_tree().root.add_child(lobby)
	get_tree().current_scene = lobby
	GameStore.room_changed.emit()
	await get_tree().process_frame
	await get_tree().process_frame
	var current := get_tree().current_scene
	_expect(
		current != null and str(current.scene_file_path) == "res://pages/room/room.tscn",
		"房主建房后应进入房间等待页，实际：%s"
		% ("<null>" if current == null else str(current.scene_file_path)),
	)
	if current != null and current != self:
		current.queue_free()
	get_tree().current_scene = self
	await get_tree().process_frame

	GameStore.room_players = []
	var lobby_empty := await _check_scene("res://pages/lobby/lobby.tscn", false)
	if lobby_empty != null:
		remove_child(lobby_empty)
		get_tree().root.add_child(lobby_empty)
		get_tree().current_scene = lobby_empty
		GameStore.room_changed.emit()
		await get_tree().process_frame
		await get_tree().process_frame
		_expect(
			get_tree().current_scene == lobby_empty,
			"空房间不应离开大厅",
		)
		if get_tree().current_scene == lobby_empty:
			get_tree().current_scene = self
		lobby_empty.queue_free()
		await get_tree().process_frame
	GameStore.room_players = []


## 点击玩家卡进入本人个人主页：整块可点，拖拽按滚动处理，返回页为大厅。
func _check_player_card_navigation() -> void:
	_seed()
	GameStore.profile_target = ""
	GameStore.profile_return_page = ""
	var lobby := await _check_scene("res://pages/lobby/lobby.tscn", false)
	if lobby == null:
		return
	# 与房间导航一致：把大厅设为当前场景，切页后冒烟用例节点仍留在树中。
	remove_child(lobby)
	get_tree().root.add_child(lobby)
	get_tree().current_scene = lobby
	var card := lobby.find_child("LobbyPlayerCard", true, false) as Control
	_expect(card != null, "大厅应有玩家卡")
	if card != null:
		_expect(card.mouse_filter == Control.MOUSE_FILTER_STOP, "玩家卡整块应接收点击")
		_expect(
			card.mouse_default_cursor_shape == Control.CURSOR_POINTING_HAND,
			"玩家卡应显示可点击光标",
		)
		_click_card(card, Vector2(40.0, 0.0))
		await get_tree().process_frame
		_expect(get_tree().current_scene == lobby, "拖拽玩家卡不应进入个人主页")
		_click_card(card, Vector2.ZERO)
	await get_tree().process_frame
	await get_tree().process_frame
	var current := get_tree().current_scene
	_expect(
		current != null and str(current.scene_file_path) == "res://pages/profile/profile.tscn",
		"点击玩家卡应进入个人主页，实际：%s"
		% ("<null>" if current == null else str(current.scene_file_path)),
	)
	_expect(GameStore.profile_target == "", "玩家卡应查看本人主页")
	_expect(
		GameStore.profile_return_page == UINavigation.PAGE_LOBBY,
		"个人主页应返回大厅",
	)
	if current != null and current != self:
		current.queue_free()
	get_tree().current_scene = self
	await get_tree().process_frame


## 在卡片中心发出一次左键按下与松开，`release_offset` 为松手相对按下的位移。
func _click_card(card: Control, release_offset: Vector2) -> void:
	var center := card.size * 0.5
	var pressed := InputEventMouseButton.new()
	pressed.button_index = MOUSE_BUTTON_LEFT
	pressed.pressed = true
	pressed.position = center
	card.gui_input.emit(pressed)
	var released := InputEventMouseButton.new()
	released.button_index = MOUSE_BUTTON_LEFT
	released.pressed = false
	released.position = center + release_offset
	card.gui_input.emit(released)


func _check_phone_height() -> void:
	ScreenProfile.set_device_for_test(ScreenProfile.DEVICE_PHONE)
	_seed()
	var lobby := await _check_scene("res://pages/lobby/lobby.tscn", false)
	if lobby == null:
		return
	var area := lobby.find_child("SafeAreaMargin", true, false) as Control
	_expect(area != null, "大厅应有安全区包裹")
	if area != null:
		area.call("apply_for_test", Vector4i(0, 0, 0, 29), 0)
		await get_tree().process_frame
		# 操作按钮按令牌固定视觉高度，触控端不再二次抬升到命中高度。
		var action_buttons := {
			"MatchButton": "lobby-primary-action-height",
			"CreateRoomButton": "lobby-secondary-action-height",
			"ReconnectButton": "action-button-height",
			"NoticeConfirmButton": "action-button-height",
		}
		for node_name: Variant in action_buttons:
			var entry := lobby.find_child(node_name, true, false) as Button
			var expected := UITheme.stage_metric(action_buttons[node_name])
			_expect(
				entry != null and int(entry.custom_minimum_size.y) == expected,
				"手机操作按钮应按令牌固定高度：%s 期望 %d，实际 %s" % [
					node_name, expected, -1 if entry == null else int(entry.custom_minimum_size.y)
				]
			)
	lobby.queue_free()
	await get_tree().process_frame
