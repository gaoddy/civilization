extends "res://tests/smoke_case.gd"
## Steam 登录冒烟：假后端断言自动登录、失败重试、无手机号表单与账号 / 成就 / 邀请状态搬运。

const FakeBackend = preload("res://tests/fake_platform_backend.gd")
const LOGIN_SCENE := "res://pages/login/login.tscn"


## 记录发出的消息：续登断言不依赖真实服务端。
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


var _join_events: Array = []


func _ready() -> void:
	SessionStore.clear_token()
	Platform.lobby_join_requested.connect(_on_lobby_join_requested)
	_check_display_name()
	_check_platform_url()
	_check_token_storage()
	await _check_account_and_achievements()
	await _check_login_steam_failure()
	await _check_steam_name_prompt()
	await _check_login_steam_success()
	await _check_lobby_transport()
	await _check_dev_login_form()
	await _check_saved_token_autologin()
	Platform.clear_backend_for_test()
	GameStore.reset_session()
	SessionStore.clear_token()
	Net.disconnect_from_server()
	_finish()


func _on_lobby_join_requested(room_code: String, invite_token: String) -> void:
	_join_events.append([room_code, invite_token])


func _use_fake(reason := "") -> Object:
	var fake: Variant = FakeBackend.new()
	fake.reason = reason
	Platform.set_backend_for_test(fake, Platform.CHANNEL_STEAM)
	return fake


func _check_display_name() -> void:
	_expect(GameStore.steam_display_name("  Steam 玩家  ") == "Steam 玩家", "展示名去空白")
	var long_name := "一二三四五六七八九十一二三四五六七八九十尾"
	_expect(
		GameStore.steam_display_name(long_name) == "一二三四五六七八九十一二三四五六七八九十",
		"展示名按字符截断到 20",
	)
	_expect(GameStore.steam_display_name("   ") == "", "空展示名不传")


func _check_platform_url() -> void:
	_expect(Net.default_url_for(false) == "ws://127.0.0.1:8080/ws", "非 Steam 桌面回落本机地址")
	_expect(Net.default_url_for(false, true) == "ws://127.0.0.1:8080/ws", "Steam 无配置回落本机地址")


func _check_account_and_achievements() -> void:
	GameStore.reset_session()
	var fake: Variant = _use_fake()
	GameStore.handle(
		Protocol.MSG_ACCOUNT_VIEW,
		{
			"playerId": "p1",
			"playerCode": "100001",
			"displayName": "甲",
			"steamBound": true,
			"phoneBound": false,
		},
	)
	_expect(str(GameStore.account.get("playerCode", "")) == "100001", "账号视图保存玩家编号")
	_expect(GameStore.account.get("steamBound") == true, "账号视图保存 Steam 绑定状态")

	var state := {
		"unlocked": [
			{"achievementId": "a1", "steamApiName": "ACH_ONE"},
			{"achievementId": "a2", "steamApiName": "ACH_TWO"},
		]
	}
	GameStore.handle(Protocol.MSG_ACHIEVEMENT_STATE, state)
	_expect(str(fake.unlocked) == str(["ACH_ONE", "ACH_TWO"]), "认证下发的成就逐个同步")
	GameStore.handle(Protocol.MSG_ACHIEVEMENT_STATE, state)
	_expect(fake.unlocked.size() == 2, "重复成就状态不重复同步")
	GameStore.handle(
		Protocol.MSG_ACHIEVEMENT_UNLOCKED,
		{"achievementId": "a3", "steamApiName": "ACH_THREE"},
	)
	_expect(str(fake.unlocked) == str(["ACH_ONE", "ACH_TWO", "ACH_THREE"]), "局内解锁按 API 名透传")
	await get_tree().process_frame


func _check_login_steam_failure() -> void:
	GameStore.reset_session()
	var fake: Variant = _use_fake("not_running")
	var instance: Variant = await _check_scene(LOGIN_SCENE, false)
	if instance == null:
		return
	await get_tree().process_frame
	_expect(
		instance.find_child("SteamNamePrompt", true, false) != null
		and not instance.find_child("SteamNamePrompt", true, false).visible,
		"Steam 登录默认不展开名字输入",
	)
	_expect(
		instance.find_children("*", "LineEdit", true, false).all(
			func(edit: LineEdit) -> bool: return not edit.is_visible_in_tree()
		),
		"Steam 登录不显示手机号表单",
	)
	var status: Node = instance.find_child("StatusLabel", true, false)
	_expect(status != null and str(status.text) == tr("ui.login.steam.not_running"), "未运行 Steam 时给唯一文案")
	var retry: Node = instance.find_child("RetryButton", true, false)
	_expect(retry != null and retry.visible, "失败后显示重试")
	_expect(instance.find_child("ExitButton", true, false) != null, "失败后仍可退出")

	fake.reason = ""
	retry.emit_signal("pressed")
	await get_tree().process_frame
	await get_tree().process_frame
	_expect(str(status.text) == tr("ui.login.steam.connecting"), "重试重新取票并进入连接")
	_expect(not retry.visible, "重试成功后收起重试按钮")
	Net.disconnect_from_server()
	instance.queue_free()
	await get_tree().process_frame


func _check_login_steam_success() -> void:
	GameStore.reset_session()
	_use_fake()
	var instance: Variant = await _check_scene(LOGIN_SCENE, false)
	if instance == null:
		return
	await get_tree().process_frame
	var status: Node = instance.find_child("StatusLabel", true, false)
	_expect(status != null and str(status.text) == tr("ui.login.steam.connecting"), "自动登录进入连接状态")
	var retry: Node = instance.find_child("RetryButton", true, false)
	_expect(retry != null and not retry.visible, "自动登录不显示重试")
	Net.disconnect_from_server()
	instance.queue_free()
	await get_tree().process_frame


func _check_lobby_transport() -> void:
	var fake: Variant = _use_fake()
	var created: bool = await Platform.create_lobby("ABC234", "inv_1", "2030-01-01T00:00:00Z")
	_expect(created and Platform.is_in_lobby(), "大厅创建成功后标记已入大厅")
	Platform.invite_friends()
	_expect(fake.invited, "邀请面板在已入大厅时打开")

	fake.join_request = {"room_code": "ABC234", "invite_token": "inv_1"}
	await get_tree().process_frame
	_expect(str(_join_events) == str([["ABC234", "inv_1"]]), "好友入房请求转成房间码与邀请 token")

	Platform.leave_lobby()
	_expect(fake.left and not Platform.is_in_lobby(), "离开大厅后清空大厅状态")

	fake.lobby_ok = false
	_expect(not (await Platform.create_lobby("ABC234", "inv_2", "2030-01-01T00:00:00Z")), "大厅创建失败返回 false")


func _check_dev_login_form() -> void:
	Platform.clear_backend_for_test()
	GameStore.reset_session()
	GameStore.session_replaced = false
	SessionStore.clear_token()
	Net.socket = null
	var valid_pwd := "abc" + "12345"
	var other_pwd := "abc" + "12346"
	var instance: Variant = await _check_scene(LOGIN_SCENE, false)
	if instance == null:
		return
	await get_tree().process_frame
	_expect(
		instance.find_children("*", "LineEdit", true, false).size() == 4,
		"登录表单包含手机号、密码、确认密码与显示名输入框"
	)
	var login_button: Button = instance.find_child("LoginButton", true, false)
	var status: Label = instance.find_child("StatusLabel", true, false)
	_expect(login_button != null, "保留登录按钮")
	_expect(str(login_button.text) == tr("ui.login.submit"), "默认登录模式按钮文案")
	_expect(instance.find_child("RetryButton", true, false) == null, "开发登录没有 Steam 重试按钮")
	_expect(instance.find_child("LoginModeButton", true, false) != null, "有登录模式入口")
	_expect(instance.find_child("RegisterModeButton", true, false) != null, "有注册模式入口")

	var panel: Variant = instance._panel
	var phone: LineEdit = panel.phone
	var pwd: LineEdit = panel.password
	var confirm: LineEdit = panel.confirm_password
	var name_field: LineEdit = panel.display_name
	var pwd_reveal: Button = instance.find_child("PasswordRevealButton", true, false)
	var confirm_reveal: Button = instance.find_child("ConfirmPasswordRevealButton", true, false)
	_expect(pwd.secret and confirm.secret, "密码输入框按掩码显示")
	_expect(pwd_reveal != null and confirm_reveal != null, "两个密码输入框都有显示切换")
	_expect(phone.is_visible_in_tree() and pwd.is_visible_in_tree(), "登录模式显示手机号与密码")
	_expect(not confirm.is_visible_in_tree() and not name_field.is_visible_in_tree(), "登录模式隐藏注册字段")
	pwd_reveal.pressed.emit()
	_expect(
		not pwd.secret and str(pwd_reveal.text) == tr("ui.login.password_hide"),
		"点击显示后主密码框明文显示"
	)
	pwd_reveal.pressed.emit()
	_expect(
		pwd.secret and str(pwd_reveal.text) == tr("ui.login.password_show"),
		"再次点击恢复掩码"
	)

	phone.text = "138 0000"
	pwd.text = valid_pwd
	login_button.pressed.emit()
	_expect(
		str(status.text) == UIWording.error_text(Protocol.ERROR_PHONE_INVALID),
		"非法手机号在本地拦截"
	)
	phone.text = "13900000000"
	pwd.text = "abc123"
	login_button.pressed.emit()
	_expect(
		str(status.text) == UIWording.error_text(Protocol.ERROR_PASSWORD_INVALID),
		"不合规密码在本地拦截"
	)

	instance.find_child("RegisterModeButton", true, false).pressed.emit()
	await get_tree().process_frame
	_expect(
		pwd.is_visible_in_tree() and confirm.is_visible_in_tree() and name_field.is_visible_in_tree(),
		"注册模式显示密码、确认密码两个输入框与展示名"
	)
	confirm_reveal.pressed.emit()
	_expect(
		not confirm.secret and str(confirm_reveal.text) == tr("ui.login.password_hide"),
		"确认密码支持查看明文"
	)
	confirm_reveal.pressed.emit()
	_expect(confirm.secret, "确认密码可恢复掩码")
	_expect(str(login_button.text) == tr("ui.login.register_submit"), "注册模式按钮文案")
	_expect(str(status.text) == "", "切换模式清空状态提示")
	_expect(str(phone.text) == "13900000000", "切换模式保留手机号")

	pwd.text = valid_pwd
	confirm.text = other_pwd
	name_field.text = "玩家甲"
	login_button.pressed.emit()
	_expect(
		str(status.text) == tr("ui.login.password_mismatch"),
		"确认密码不一致在本地拦截"
	)
	confirm.text = valid_pwd
	name_field.text = "甲"
	login_button.pressed.emit()
	_expect(
		str(status.text) == UIWording.error_text(Protocol.ERROR_DISPLAY_NAME_INVALID),
		"展示名过短在本地拦截"
	)

	instance.find_child("LoginModeButton", true, false).pressed.emit()
	await get_tree().process_frame
	var socket := RecordingSocket.new()
	Net.socket = socket
	Net._was_open = true
	phone.text = "13800000001"
	pwd.text = valid_pwd
	login_button.pressed.emit()
	var login_payload := _payload_for(socket, Protocol.MSG_AUTH_REQUEST)
	_expect(str(login_payload.get("phone", "")) == "13800000001", "登录发送手机号")
	_expect(login_payload.has("password"), "登录发送密码")
	_expect(not login_payload.has("code"), "登录不发送验证码")
	_expect(login_payload.size() == 2, "登录载荷只有手机号与密码")

	socket.sent.clear()
	panel.set_busy(false)
	panel.set_register_mode(true)
	phone.text = "13800000002"
	pwd.text = valid_pwd
	confirm.text = valid_pwd
	name_field.text = "玩家乙"
	login_button.pressed.emit()
	var register_payload := _payload_for(socket, Protocol.MSG_REGISTER_REQUEST)
	_expect(str(register_payload.get("phone", "")) == "13800000002", "注册发送手机号")
	_expect(str(register_payload.get("displayName", "")) == "玩家乙", "注册发送展示名")
	_expect(register_payload.has("password"), "注册发送密码")

	Net.socket = null
	GameStore.last_error = {
		"code": "AUTH_FAILED",
		"messageId": "error.AUTH_FAILED.invalid_credentials",
	}
	instance._on_error()
	_expect(str(status.text) == "手机号或密码错误", "错误凭据统一提示")
	_expect(not login_button.disabled, "错误后恢复提交")

	Net.socket = null
	Net.disconnect_from_server()
	instance.queue_free()
	await get_tree().process_frame
	GameStore.last_error = {}
	GameStore.reset_session()
	SessionStore.clear_token()


func _payload_for(socket: RecordingSocket, kind: String) -> Dictionary:
	for text: Variant in socket.sent:
		var parsed: Variant = JSON.parse_string(str(text))
		if not (parsed is Dictionary):
			continue
		if str(parsed.get("type", "")) != kind:
			continue
		var payload: Variant = parsed.get("payload", {})
		if payload is Dictionary:
			return payload
	return {}


## 开发渠道认证成功把令牌落到本机；Steam 渠道不读写本机令牌。
func _check_token_storage() -> void:
	Platform.clear_backend_for_test()
	GameStore.reset_session()
	_expect(SessionStore.saved_token() == "", "初始没有本机令牌")
	GameStore.handle(
		Protocol.MSG_AUTH_RESULT,
		{
			"playerId": "p1",
			"playerCode": "100001",
			"token": "tok-dev",
			"expiresAt": "2030-01-01T00:00:00Z",
		},
	)
	_expect(SessionStore.saved_token() == "tok-dev", "开发渠道认证成功保存令牌")
	GameStore.reset_session()
	_expect(SessionStore.saved_token() == "", "重置会话清除本机令牌")

	_use_fake()
	GameStore.handle(
		Protocol.MSG_AUTH_RESULT,
		{
			"playerId": "p2",
			"playerCode": "100002",
			"token": "tok-steam",
			"expiresAt": "2030-01-01T00:00:00Z",
		},
	)
	_expect(SessionStore.saved_token() == "", "Steam 渠道不保存本机令牌")
	Platform.clear_backend_for_test()
	GameStore.reset_session()


## 登录过：启动直接用本机令牌续登，不构建登录表单；令牌失效再回落到表单。
func _check_saved_token_autologin() -> void:
	Platform.clear_backend_for_test()
	GameStore.reset_session()
	Net.socket = null
	SessionStore.save_token("saved-token")
	_expect(SessionStore.saved_token() == "saved-token", "令牌可按本机配置读写")
	var instance: Variant = await _check_scene(LOGIN_SCENE, false)
	if instance == null:
		SessionStore.clear_token()
		return
	await get_tree().process_frame
	_expect(instance.find_child("LoginPanel", true, false) == null, "有本机令牌时不构建登录表单")
	_expect(instance.find_child("StatusLabel", true, false) == null, "续登中不显示登录界面")

	var socket := RecordingSocket.new()
	Net.socket = socket
	instance._on_connected()
	var auth := _auth_payload(socket)
	_expect(str(auth.get("token", "")) == "saved-token", "续登发送本机令牌")
	_expect(not auth.has("phone"), "续登不发送手机号")

	GameStore.handle(
		Protocol.MSG_ERROR,
		{"code": Protocol.ERROR_TOKEN_EXPIRED, "messageId": "error.TOKEN_EXPIRED.invalid_token"},
	)
	_expect(SessionStore.saved_token() == "", "令牌失效清除本机令牌")
	var panel: Node = instance.find_child("LoginPanel", true, false)
	_expect(panel != null and panel.is_visible_in_tree(), "令牌失效显示登录表单")
	var status: Node = instance.find_child("StatusLabel", true, false)
	_expect(
		status != null and str(status.text) == UIWording.error_text(Protocol.ERROR_TOKEN_EXPIRED),
		"令牌失效显示过期提示",
	)
	var button: Node = instance.find_child("LoginButton", true, false)
	_expect(button != null and not button.disabled, "令牌失效后可重新登录")

	Net.socket = null
	Net.disconnect_from_server()
	instance.queue_free()
	await get_tree().process_frame
	GameStore.last_error = {}
	SessionStore.clear_token()


func _auth_payload(socket: RecordingSocket) -> Dictionary:
	for text: Variant in socket.sent:
		var parsed: Variant = JSON.parse_string(str(text))
		if not (parsed is Dictionary):
			continue
		if str(parsed.get("type", "")) != Protocol.MSG_AUTH_REQUEST:
			continue
		var payload: Variant = parsed.get("payload", {})
		if payload is Dictionary:
			return payload
	return {}


func _check_steam_name_prompt() -> void:
	GameStore.reset_session()
	_use_fake()
	var instance: Variant = await _check_scene(LOGIN_SCENE, false)
	if instance == null:
		return
	await get_tree().process_frame

	GameStore.handle(
		Protocol.MSG_ERROR,
		{"code": "DISPLAY_NAME_TAKEN", "messageId": "error.DISPLAY_NAME_TAKEN"},
	)
	await get_tree().process_frame
	var prompt: Node = instance.find_child("SteamNamePrompt", true, false)
	_expect(prompt != null and prompt.visible, "昵称被占用时展开名字输入")
	_expect(not instance.find_child("RetryButton", true, false).visible, "输入新名字时收起重试")

	var field: Node = instance.find_child("SteamNameField", true, false)
	var submit: Node = instance.find_child("SteamNameSubmitButton", true, false)
	var status: Node = instance.find_child("StatusLabel", true, false)
	field.text = "A"
	submit.pressed.emit()
	await get_tree().process_frame
	_expect(
		str(status.text) == UIWording.error_text("DISPLAY_NAME_INVALID"),
		"过短昵称在本地拦截",
	)

	field.text = "新名字"
	submit.pressed.emit()
	await get_tree().process_frame
	_expect(submit.disabled, "重发认证期间禁用提交")
	_expect(str(status.text) == tr("ui.login.steam.authenticating"), "重发认证状态")

	Net.disconnect_from_server()
	instance.queue_free()
	await get_tree().process_frame
