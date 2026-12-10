extends "res://tests/smoke_case.gd"
## 账号页冒烟：四种页面状态、验证码倒计时、绑定失败保留输入与大厅入口可见性。

const ACCOUNT_SCENE := "res://pages/account/account.tscn"
const LOBBY_SCENE := "res://pages/lobby/lobby.tscn"
const FakeBackend = preload("res://tests/fake_platform_backend.gd")


func _ready() -> void:
	await _check_unbound_form()
	await _check_bound_state()
	await _check_load_failure()
	await _check_send_code_countdown()
	await _check_bind_failure_keeps_input()
	await _check_avatar_picker()
	await _check_phone_login_note()
	await _check_name_editor()
	await _check_name_cooldown()
	await _check_pack_preview()
	await _check_lobby_entry_visibility()
	Platform.clear_backend_for_test()
	GameStore.reset_session()
	Net.disconnect_from_server()
	_finish()


func _seed_account(
	phone_bound: bool,
	masked_phone := "",
	avatar := "",
	steam_bound := true,
	changeable_at: Variant = null
) -> void:
	GameStore.reset_session()
	GameStore.handle(
		Protocol.MSG_ACCOUNT_VIEW,
		{
			"playerId": "p1",
			"playerCode": "100001",
			"displayName": "甲",
			"avatarId": avatar,
			"steamBound": steam_bound,
			"phoneBound": phone_bound,
			"maskedPhone": masked_phone,
			"displayNameChangeableAt": changeable_at,
		},
	)


func _check_unbound_form() -> void:
	_seed_account(false)
	var instance: Variant = await _check_scene(ACCOUNT_SCENE, false)
	if instance == null:
		return
	await get_tree().process_frame
	var form: Node = instance.find_child("BindForm", true, false)
	_expect(form != null and form.visible, "未绑定时显示绑定表单")
	var status: Node = instance.find_child("PhoneStatus", true, false)
	_expect(status != null and str(status.text) == tr("ui.account.phone_unbound"), "未绑定文案")
	_expect(instance.find_child("PhoneField", true, false) != null, "提供手机号输入")
	_expect(instance.find_child("CodeField", true, false) != null, "提供验证码输入")
	_expect(instance.find_child("SendCodeButton", true, false) != null, "提供获取验证码")
	_expect(instance.find_child("BindButton", true, false) != null, "提供绑定按钮")
	_expect(instance.find_child("RetryButton", true, false).visible == false, "加载成功后不收起重试")
	instance.queue_free()
	await get_tree().process_frame


func _check_bound_state() -> void:
	_seed_account(true, "138****0000")
	var instance: Variant = await _check_scene(ACCOUNT_SCENE, false)
	if instance == null:
		return
	await get_tree().process_frame
	var form: Node = instance.find_child("BindForm", true, false)
	_expect(form != null and not form.visible, "已绑定时隐藏绑定表单")
	var status: Node = instance.find_child("PhoneStatus", true, false)
	_expect(
		status != null and str(status.text) == tr("ui.account.phone_bound") % "138****0000",
		"已绑定显示服务端掩码",
	)
	instance.queue_free()
	await get_tree().process_frame


func _check_load_failure() -> void:
	GameStore.reset_session()
	var instance: Variant = await _check_scene(ACCOUNT_SCENE, false)
	if instance == null:
		return
	await get_tree().process_frame
	_expect(
		str(instance.find_child("AccountStatus", true, false).text) == tr("ui.account.loading"),
		"进入页面先显示加载中",
	)
	GameStore.handle(Protocol.MSG_ERROR, {"code": "INTERNAL_ERROR"})
	await get_tree().process_frame
	_expect(instance.find_child("RetryButton", true, false).visible, "加载失败显示重试")
	_expect(not instance.find_child("BindForm", true, false).visible, "加载失败不显示空表单")
	instance.queue_free()
	await get_tree().process_frame


func _check_send_code_countdown() -> void:
	_seed_account(false)
	var instance: Variant = await _check_scene(ACCOUNT_SCENE, false)
	if instance == null:
		return
	instance.set_process(false)
	await get_tree().process_frame
	var send: Node = instance.find_child("SendCodeButton", true, false)
	GameStore.handle(
		Protocol.MSG_PHONE_CODE_SENT,
		{"expiresAt": "2030-01-01T00:10:00Z"},
	)
	_expect(send.disabled, "发送成功后倒计时期间禁用")
	_expect(str(send.text).begins_with("60"), "倒计时从 60 秒开始")
	instance._process(61.0)
	_expect(not send.disabled, "倒计时结束恢复可用")
	_expect(str(send.text) == tr("ui.account.send_code"), "倒计时结束恢复文案")
	instance.queue_free()
	await get_tree().process_frame


func _check_bind_failure_keeps_input() -> void:
	_seed_account(false)
	var instance: Variant = await _check_scene(ACCOUNT_SCENE, false)
	if instance == null:
		return
	await get_tree().process_frame
	var phone: Node = instance.find_child("PhoneField", true, false)
	var code: Node = instance.find_child("CodeField", true, false)
	var bind: Node = instance.find_child("BindButton", true, false)
	phone.text = "13900000001"
	code.text = "123456"
	bind.emit_signal("pressed")
	_expect(bind.disabled, "绑定请求中禁用按钮")
	GameStore.handle(Protocol.MSG_ERROR, {"code": "CODE_INVALID"})
	await get_tree().process_frame
	_expect(not bind.disabled, "绑定失败恢复按钮")
	_expect(phone.text == "13900000001" and code.text == "123456", "绑定失败保留输入")
	_expect(
		str(instance.find_child("AccountStatus", true, false).text) == UIWording.error_text("CODE_INVALID"),
		"绑定失败显示错误文案",
	)
	instance.queue_free()
	await get_tree().process_frame


func _check_avatar_picker() -> void:
	_seed_account(true, "138****0000", "davinci")
	var instance: Variant = await _check_scene(ACCOUNT_SCENE, false)
	if instance == null:
		return
	await get_tree().process_frame
	var section: Node = instance.find_child("AvatarSection", true, false)
	_expect(section != null and section.visible, "账号加载后显示头像板块")
	_expect(instance.find_child("CurrentAvatar", true, false) != null, "显示当前头像")
	_expect(
		str(instance.find_child("AvatarName", true, false).text)
		== CardDB.user_avatar_name("davinci"),
		"显示当前头像名称",
	)

	var change: Node = instance.find_child("ChangeAvatarButton", true, false)
	change.pressed.emit()
	await get_tree().process_frame
	_expect(instance.find_child("AvatarPickerOverlay", true, false) != null, "打开头像弹窗")
	var tiles: Variant = instance.find_children("AvatarTile_*", "Button", true, false)
	_expect(
		tiles.size() == CardDB.user_avatar_ids().size(),
		"弹窗列出全部 %d 个头像" % CardDB.user_avatar_ids().size(),
	)
	instance.find_child("CancelPickButton", true, false).pressed.emit()
	await get_tree().process_frame
	_expect(
		instance.find_child("AvatarPickerOverlay", true, false) == null, "取消后关闭弹窗不改动"
	)

	# 保存成功：服务端回 AccountView，弹窗关闭并刷新当前头像。
	change.pressed.emit()
	await get_tree().process_frame
	instance.find_child("AvatarTile_tesla", true, false).pressed.emit()
	instance.find_child("SavePickButton", true, false).pressed.emit()
	await get_tree().process_frame
	_expect(
		instance.find_child("AvatarPickerOverlay", true, false) != null, "保存中保留弹窗"
	)
	GameStore.handle(
		Protocol.MSG_ACCOUNT_VIEW,
		{
			"playerId": "p1",
			"playerCode": "100001",
			"displayName": "甲",
			"avatarId": "tesla",
			"steamBound": true,
			"phoneBound": true,
			"maskedPhone": "138****0000",
		},
	)
	await get_tree().process_frame
	_expect(instance.find_child("AvatarPickerOverlay", true, false) == null, "保存成功关闭弹窗")
	_expect(
		str(instance.find_child("AvatarName", true, false).text) == CardDB.user_avatar_name("tesla"),
		"保存后刷新当前头像",
	)

	# 保存失败：保留原头像并提示。
	change.pressed.emit()
	await get_tree().process_frame
	instance.find_child("AvatarTile_edison", true, false).pressed.emit()
	instance.find_child("SavePickButton", true, false).pressed.emit()
	await get_tree().process_frame
	GameStore.handle(Protocol.MSG_ERROR, {"code": "BAD_PAYLOAD"})
	await get_tree().process_frame
	_expect(instance.find_child("AvatarPickerOverlay", true, false) == null, "失败关闭弹窗")
	_expect(
		str(instance.find_child("AvatarName", true, false).text) == CardDB.user_avatar_name("tesla"),
		"失败保留原头像",
	)
	_expect(
		str(instance.find_child("AccountStatus", true, false).text)
		== tr("ui.account.avatar_failed"),
		"失败提示",
	)
	instance.queue_free()
	await get_tree().process_frame


## 资源包预览：弹窗内是该包的对局页静态合成，素材按传入包解析。
func _check_pack_preview() -> void:
	_seed_account(false)
	var instance: Variant = await _check_scene(ACCOUNT_SCENE, false)
	if instance == null:
		return
	await get_tree().process_frame
	instance._open_pack_preview("china_ink")
	for _frame in range(3):
		await get_tree().process_frame
	var overlay: Node = instance.find_child("PackPreviewOverlay", true, false)
	_expect(overlay != null, "点击资源包应打开预览弹窗")
	if overlay != null:
		var page: Node = overlay.find_child("PackPreviewPage", true, false)
		_expect(page != null, "预览弹窗应包含对局页合成")
		if page != null:
			_expect(
				page.find_children("PreviewSeat_*", "", true, false).size() == 8,
				"对局页预览应有 8 个座位框",
			)
			_expect(
				page.find_children("PreviewShopCard_*", "", true, false).size() == 6,
				"对局页预览应有 6 个商店卡位",
			)
			_expect(
				page.find_children("PreviewBoardCard_*", "", true, false).size() == 7,
				"对局页预览应有 7 个棋盘卡位",
			)
			_expect(
				page.find_children("PreviewHandCard_*", "", true, false).size() == 10,
				"对局页预览应有 10 张手牌占位",
			)
			var surface := page.find_child("PreviewSurface", true, false) as TextureRect
			_expect(surface != null and surface.texture != null, "预览应有分区材质")
			if surface != null and surface.texture != null:
				_expect(
					surface.texture.resource_path == Appearance.preview_path("china_ink"),
					"预览分区材质应按所选资源包取图",
				)
			var scroll := page.find_child("PreviewHandScroll", true, false) as TextureRect
			_expect(scroll != null and scroll.texture != null, "预览应有手牌卷轴")
			if scroll != null and scroll.texture != null:
				_expect(
					scroll.texture.resource_path
					== Appearance.pack_bg_asset("china_ink", "bg_hand_scroll.png"),
					"预览卷轴应按所选资源包取图",
				)
			var turn := page.find_child("PreviewTurnLabel", true, false) as Label
			_expect(turn != null and str(turn.text) == "3", "回合底板应有静态回合数")
			var gold := page.find_child("PreviewGoldLabel", true, false) as Label
			_expect(gold != null and str(gold.text) == "10/10", "金币胶囊应有静态数值")
	instance.queue_free()
	await get_tree().process_frame


func _check_lobby_entry_visibility() -> void:
	Platform.clear_backend_for_test()
	GameStore.reset_session()
	var dev_lobby: Variant = await _check_scene(LOBBY_SCENE, false)
	if dev_lobby == null:
		return
	_expect(dev_lobby.find_child("AccountButton", true, false) != null, "非 Steam 构建也有账号入口")
	dev_lobby.queue_free()
	await get_tree().process_frame

	Platform.set_backend_for_test(FakeBackend.new(), Platform.CHANNEL_STEAM)
	var steam_lobby: Variant = await _check_scene(LOBBY_SCENE, false)
	if steam_lobby == null:
		return
	_expect(steam_lobby.find_child("AccountButton", true, false) != null, "Steam 构建显示账号入口")
	steam_lobby.queue_free()
	await get_tree().process_frame


func _check_phone_login_note() -> void:
	_seed_account(true, "138****0000", "", false)
	var instance: Variant = await _check_scene(ACCOUNT_SCENE, false)
	if instance == null:
		return
	await get_tree().process_frame
	var note: Node = instance.find_child("PhoneLoginNote", true, false)
	_expect(note != null and note.visible, "手机号账号显示登录账号说明")
	_expect(
		str(note.text) == tr("ui.account.phone_login_account"), "登录账号说明文案"
	)
	_expect(not instance.find_child("BindForm", true, false).visible, "手机号账号不显示绑定表单")
	instance.queue_free()
	await get_tree().process_frame


func _check_name_editor() -> void:
	_seed_account(true, "138****0000")
	var instance: Variant = await _check_scene(ACCOUNT_SCENE, false)
	if instance == null:
		return
	await get_tree().process_frame
	var change: Node = instance.find_child("ChangeNameButton", true, false)
	_expect(change != null and change.visible and not change.disabled, "没有冷却时可修改展示名")
	change.pressed.emit()
	await get_tree().process_frame
	_expect(instance.find_child("NameEditorOverlay", true, false) != null, "打开改名弹窗")

	var field: Node = instance.find_child("NameField", true, false)
	field.text = "乙"
	instance.find_child("SaveNameButton", true, false).pressed.emit()
	await get_tree().process_frame
	_expect(
		str(instance.find_child("NameError", true, false).text)
		== tr("error.DISPLAY_NAME_INVALID"),
		"过短展示名在本地拦截",
	)

	field.text = "新名字"
	instance.find_child("SaveNameButton", true, false).pressed.emit()
	await get_tree().process_frame
	_expect(instance.find_child("NameEditorOverlay", true, false) != null, "保存中保留弹窗")

	GameStore.handle(
		Protocol.MSG_ACCOUNT_VIEW,
		{
			"playerId": "p1",
			"playerCode": "100001",
			"displayName": "新名字",
			"avatarId": "",
			"steamBound": true,
			"phoneBound": true,
			"maskedPhone": "138****0000",
			"displayNameChangeableAt": "2099-01-01T00:00:00Z",
		},
	)
	await get_tree().process_frame
	_expect(instance.find_child("NameEditorOverlay", true, false) == null, "保存成功关闭弹窗")
	_expect(
		str(instance.find_child("AccountName", true, false).text) == "新名字", "保存后刷新展示名"
	)
	_expect(instance.find_child("ChangeNameButton", true, false).disabled, "改名成功后进入冷却")
	instance.queue_free()
	await get_tree().process_frame

	# 失败保留弹窗与输入，并在弹窗内提示。
	_seed_account(true, "138****0000")
	var another: Variant = await _check_scene(ACCOUNT_SCENE, false)
	if another == null:
		return
	await get_tree().process_frame
	another.find_child("ChangeNameButton", true, false).pressed.emit()
	await get_tree().process_frame
	var name_field: Node = another.find_child("NameField", true, false)
	name_field.text = "被占用"
	another.find_child("SaveNameButton", true, false).pressed.emit()
	await get_tree().process_frame
	GameStore.handle(
		Protocol.MSG_ERROR,
		{"code": "DISPLAY_NAME_TAKEN", "messageId": "error.DISPLAY_NAME_TAKEN"},
	)
	await get_tree().process_frame
	_expect(another.find_child("NameEditorOverlay", true, false) != null, "改名失败保留弹窗")
	_expect(
		str(another.find_child("NameError", true, false).text)
		== tr("error.DISPLAY_NAME_TAKEN"),
		"改名失败在弹窗内提示",
	)
	_expect(str(name_field.text) == "被占用", "改名失败保留输入")
	another.queue_free()
	await get_tree().process_frame


func _check_name_cooldown() -> void:
	_seed_account(true, "138****0000", "", true, "2099-01-01T00:00:00Z")
	var instance: Variant = await _check_scene(ACCOUNT_SCENE, false)
	if instance == null:
		return
	await get_tree().process_frame
	var change: Node = instance.find_child("ChangeNameButton", true, false)
	_expect(change != null and change.disabled, "冷却期内禁用修改入口")
	var hint: Node = instance.find_child("NameHint", true, false)
	_expect(hint != null and hint.visible and str(hint.text) != "", "冷却期内显示剩余天数")
	instance.queue_free()
	await get_tree().process_frame
