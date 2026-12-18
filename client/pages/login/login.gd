extends Control
## 登录：开发渠道走手机号 + 密码登录与注册；Steam 渠道自动取票登录。
##
## 两个渠道共用连接与认证消息，页面只按 `Platform.channel()` 决定展示分支。
## 开发渠道登录过且本机令牌有效时跳过登录界面直接续登，令牌失效再回落到登录表单。

## 展示区块由 `LoginPanel` 承载；页面只保留认证流程与导航。
var _panel: LoginPanel
var _center: CenterContainer
var _language_wrap: Control
var _ui_built := false

var _steam_ticket := ""
var _steam_persona := ""

var _local_failed := false
## 启动时读取的本机续登令牌；非空表示正在跳过登录界面直接续登。
var _auto_token := ""
## 本次提交走注册还是登录；连接建立后按它发送对应消息。
var _pending_register := false
## 本地调试自动流程是否已尝试从登录回落到注册。
var _local_auto_register_tried := false


func _ready() -> void:
	UILayout.safe_area(self, PageBackgrounds.surface("login"))
	add_child(UIControls.background(PageBackgrounds.ambient("login")))
	FrameMaterial.dress_page(self)

	Net.connected.connect(_on_connected)
	Net.disconnected.connect(_on_disconnected)
	GameStore.auth_changed.connect(_on_auth_changed)
	GameStore.error_received.connect(_on_error)
	GameStore.login_required.connect(_on_login_required)
	if GameStore.session_replaced:
		# 被顶下线后停在登录页等用户主动重试：Steam 与调试包都不自动重登，
		# 否则两个客户端会互相顶号。
		_ensure_panel()
		_show_session_replaced()
		return
	if not Platform.is_steam():
		_auto_token = SessionStore.saved_token()
		if _auto_token != "":
			# 登录过：不显示登录界面，直接用令牌续登；失败再回落到登录表单。
			_begin_token_login.call_deferred()
			return
	_ensure_panel()
	if Platform.is_steam():
		_begin_steam_login.call_deferred()
	_start_local_auto_flow()


## 登录表单与语言切换只在需要用户操作时构建；续登成功直接导航离开。
func _ensure_panel() -> void:
	if _ui_built:
		return
	_ui_built = true
	_center = CenterContainer.new()
	_center.name = "LoginCenter"
	_center.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(_center)

	_panel = LoginPanel.new(Platform.is_steam())
	_panel.login_pressed.connect(_on_login_pressed)
	_panel.retry_pressed.connect(_on_retry_pressed)
	_panel.exit_pressed.connect(_on_exit_pressed)
	_panel.name_submit_pressed.connect(_on_steam_name_submit)
	_panel.mode_changed.connect(_on_mode_changed)
	_center.add_child(_panel)

	_build_language_switch()


func _set_panel_visible(visible_now: bool) -> void:
	if not _ui_built:
		return
	_center.visible = visible_now
	_language_wrap.visible = visible_now


func _reveal_panel() -> void:
	_ensure_panel()
	_set_panel_visible(true)


## 右上角语言切换：未登录也能切换；选择后由 `Locale` 重载当前页面。
func _build_language_switch() -> void:
	var language_row := UIControls.row("space-sm")
	language_row.name = "LanguageRow"
	language_row.alignment = BoxContainer.ALIGNMENT_END
	language_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var language_switch := LanguageSwitch.new(Locale.current())
	language_switch.locale_selected.connect(_on_language_selected)
	language_row.add_child(language_switch)

	var language_box := UIControls.column("space-sm")
	language_box.name = "LanguageBox"
	language_box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	language_box.add_child(language_row)
	_language_wrap = UIControls.margin(language_box, UITheme.space("space-lg"))
	_language_wrap.name = "LanguageWrap"
	_language_wrap.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_language_wrap)


func _on_language_selected(code: String) -> void:
	Locale.select(code)


## 本地调试服务：服务就绪后用预填的开发账号自动提交登录。
func _start_local_auto_flow() -> void:
	if not LocalServer.enabled or not LocalServer.auto_flow:
		return
	if _panel == null or _panel.login_button == null:
		return
	if LocalServer.is_server_ready():
		_on_login_pressed()
		return
	# 先订阅再延迟触发：LocalServer 的 failed 也通过 call_deferred 发出，
	# 在延迟回调里才订阅会漏掉启动阶段的失败。
	LocalServer.server_ready.connect(_on_local_server_ready, CONNECT_ONE_SHOT)
	LocalServer.failed.connect(_on_local_server_failed, CONNECT_ONE_SHOT)
	_auto_login.call_deferred()


func _begin_token_login() -> void:
	if not is_inside_tree():
		return
	Net.connect_to(Net.default_url())


func _on_login_pressed() -> void:
	var register := _panel.is_register_mode()
	if not _validate_form(register):
		return
	_pending_register = register
	_panel.set_busy(true)
	_panel.status.text = tr("ui.login.connecting") % Net.default_url()
	_panel.status.accessibility_name = _panel.status.text
	if GameStore.session_replaced:
		# 顶号后连接已被主动停下：先重新拉起连接，由 `connected` 回调继续认证。
		GameStore.session_replaced = false
		Net.resume()
		return
	if Net.is_open():
		_on_connected()
	else:
		Net.connect_to(Net.default_url())


func _on_mode_changed(_register: bool) -> void:
	_pending_register = _register


## 提交前本地校验；不通过时停留在当前模式并提示原因，保留已输入内容。
func _validate_form(register: bool) -> bool:
	var phone_value := _panel.phone.text.strip_edges()
	if not LoginPanel.is_valid_phone(phone_value):
		_show_status(UIWording.error_text(Protocol.ERROR_PHONE_INVALID))
		return false
	var password_value := _panel.password.text
	if not LoginPanel.is_valid_password(password_value):
		_show_status(UIWording.error_text(Protocol.ERROR_PASSWORD_INVALID))
		return false
	if not register:
		return true
	if _panel.confirm_password.text != password_value:
		_show_status(tr("ui.login.password_mismatch"))
		return false
	var name_value := _panel.display_name.text.strip_edges()
	var name_length := name_value.length()
	if (
		name_length < LoginPanel.DISPLAY_NAME_MIN_CHARS
		or name_length > LoginPanel.DISPLAY_NAME_MAX_CHARS
	):
		_show_status(UIWording.error_text(Protocol.ERROR_DISPLAY_NAME_INVALID))
		return false
	return true


func _show_status(text: String) -> void:
	_panel.status.text = text
	_panel.status.accessibility_name = text


## 按当前模式发送登录或注册消息；手机号与密码由登录表单读取。
func _send_auth() -> void:
	var phone_value := _panel.phone.text.strip_edges()
	var password_value := _panel.password.text
	_panel.status.text = tr("ui.login.authenticating")
	_panel.status.accessibility_name = _panel.status.text
	if _pending_register:
		GameStore.register_account(phone_value, password_value, _panel.display_name.text)
	else:
		GameStore.login_password(phone_value, password_value)


## 调试包：本地服务就绪后用预填的开发账号自动提交登录。
func _auto_login() -> void:
	# failed 与自动登录都在 deferred 批次里，失败可能先到；此时不再进入连接态。
	if _local_failed:
		return
	if LocalServer.is_server_ready():
		_on_login_pressed()
		return
	_panel.set_busy(true)
	_panel.status.text = tr("ui.login.connecting") % Net.default_url()


func _on_local_server_ready() -> void:
	_on_login_pressed()


func _on_local_server_failed(reason: String) -> void:
	_local_failed = true
	_reveal_panel()
	_panel.set_busy(false)
	_show_status(reason)


## Steam 自动登录：启动检查 → 取票 → 连接服务端 → 发认证。
func _begin_steam_login() -> void:
	_panel.retry_button.visible = false
	_panel.retry_button.disabled = true
	var startup := Platform.startup_error
	if startup != "":
		_show_steam_failure(startup)
		return
	_panel.status.text = tr("ui.login.steam.signing_in")
	await _steam_sign_in()


func _steam_sign_in() -> void:
	var result: Dictionary = await Platform.sign_in()
	if not bool(result.get("ok", false)):
		_show_steam_failure(str(result.get("reason", "unavailable")))
		return
	_steam_ticket = str(result.get("ticket", ""))
	_steam_persona = str(result.get("personaName", ""))
	_panel.status.text = tr("ui.login.steam.connecting")
	if Net.is_open():
		_send_steam_auth()
	else:
		Net.connect_to(Net.default_url())


func _send_steam_auth() -> void:
	if _steam_ticket == "":
		_show_steam_failure("auth_failed")
		return
	_panel.status.text = tr("ui.login.steam.authenticating")
	GameStore.login_steam(_steam_ticket, _steam_persona)


func _on_retry_pressed() -> void:
	_panel.retry_button.visible = false
	_panel.retry_button.disabled = true
	if GameStore.session_replaced:
		GameStore.session_replaced = false
		Net.resume()
	var startup := Platform.retry_startup()
	if startup != "":
		_show_steam_failure(startup)
		return
	_panel.status.text = tr("ui.login.steam.signing_in")
	await _steam_sign_in()


func _on_exit_pressed() -> void:
	get_tree().quit()


## 失败状态只保留一个文案，并给出唯一出口：「重试」。
func _show_steam_failure(reason: String) -> void:
	_reveal_panel()
	_panel.name_prompt.visible = false
	_panel.status.text = _steam_failure_text(reason)
	_panel.retry_button.visible = true
	_panel.retry_button.disabled = false


## 昵称被占用或非法：展开名字输入区，玩家换名后用同一票据重发。
func _show_steam_name_prompt(code: String) -> void:
	_panel.retry_button.visible = false
	_panel.name_prompt.visible = true
	_panel.name_submit.disabled = false
	_panel.name_submit.text = tr("ui.login.steam.name_submit")
	_panel.status.text = UIWording.error_detail(code)
	_panel.steam_name.grab_focus()


func _on_steam_name_submit() -> void:
	var value := _panel.steam_name.text.strip_edges()
	if value.length() < 2 or value.length() > 20:
		_panel.status.text = UIWording.error_text(Protocol.ERROR_DISPLAY_NAME_INVALID)
		return
	if _steam_ticket == "":
		_show_steam_failure("auth_failed")
		return
	_panel.name_submit.disabled = true
	_panel.status.text = tr("ui.login.steam.authenticating")
	GameStore.login_steam(_steam_ticket, _steam_persona, value)


func _steam_failure_text(reason: String) -> String:
	match reason:
		"not_running":
			return tr("ui.login.steam.not_running")
		"not_logged_in":
			return tr("ui.login.steam.not_logged_in")
		"network":
			return tr("ui.login.steam.network_error")
		"timeout", "auth_failed":
			return tr("ui.login.steam.failed")
		"unavailable":
			return tr("ui.login.steam.unavailable")
		"STEAM_DISABLED":
			return tr("ui.login.steam.unavailable")
		"SESSION_REPLACED":
			return UIWording.error_text(Protocol.ERROR_SESSION_REPLACED)
		_:
			return UIWording.error_text(reason)


func _on_connected() -> void:
	if _auto_token != "":
		GameStore.login_token(_auto_token)
		return
	if Platform.is_steam():
		_send_steam_auth()
		return
	_send_auth()


func _on_auth_changed() -> void:
	# 认证结果与接管下行（`RoomUpdate` / `Snapshot`）通常同批到达：把落地页面的决定
	# 推迟到本帧下行处理完，避免先进大厅再跳转；接管消息晚到时由大厅页按信号补导航。
	_navigate_after_auth.call_deferred()


func _navigate_after_auth() -> void:
	if not is_inside_tree():
		return
	if not GameStore.hero_pick.is_empty() or not GameStore.view.is_empty():
		UINavigation.navigate(self, UINavigation.PAGE_GAME)
		return
	if GameStore.room_id != "" and not GameStore.room_players.is_empty():
		UINavigation.navigate(self, UINavigation.PAGE_ROOM)
		return
	UINavigation.navigate(self, UINavigation.PAGE_LOBBY)


## 顶号提示：Steam 与调试包都只展示文案并停在登录页，登录动作等用户主动触发。
func _show_session_replaced() -> void:
	_reveal_panel()
	if Platform.is_steam():
		_show_steam_failure(Protocol.ERROR_SESSION_REPLACED)
		return
	_panel.set_busy(false)
	var replaced_text := UIWording.error_text(Protocol.ERROR_SESSION_REPLACED)
	_panel.status.text = replaced_text
	_panel.status.accessibility_name = UIWording.accessible_text(
		replaced_text, UIWording.error_detail(Protocol.ERROR_SESSION_REPLACED)
	)


## 顶号在登录页生效：用户已在本页时直接刷新提示，不重复切场景。
func _on_login_required() -> void:
	_reveal_panel()
	_show_session_replaced()


func _on_disconnected() -> void:
	# 顶号后的连接关闭会紧跟提示到达，不能把提示覆盖成「连接已断开」。
	if GameStore.session_replaced:
		_reveal_panel()
		_show_session_replaced()
		return
	# 续登前连接关闭：显示登录表单，保留本机令牌供下次启动重试。
	_reveal_panel()
	if Platform.is_steam():
		_show_steam_failure("network")
		return
	_panel.set_busy(false)
	_show_status(tr("ui.login.disconnected"))


func _on_error() -> void:
	if GameStore.session_replaced:
		_reveal_panel()
		_show_session_replaced()
		return
	var code := str(GameStore.last_error.get("code", ""))
	if _auto_token != "":
		# 续登令牌失效或不可用：清掉本机令牌，回落到登录表单。
		_auto_token = ""
		SessionStore.clear_token()
		_ensure_panel()
		if LocalServer.enabled and LocalServer.auto_flow:
			# 本地调试服务重启后会话必然重签，直接走预填账号自动登录，不展示表单。
			_set_panel_visible(false)
			_start_local_auto_flow()
			return
		_set_panel_visible(true)
	if Platform.is_steam():
		if (
			code == Protocol.ERROR_DISPLAY_NAME_TAKEN
			or code == Protocol.ERROR_DISPLAY_NAME_INVALID
		):
			_show_steam_name_prompt(code)
			return
		_show_steam_failure(code)
		return
	# 本地调试自动流程：服务端重启后内存账号丢失，首次登录失败自动改用注册。
	if (
		LocalServer.enabled
		and LocalServer.auto_flow
		and not _pending_register
		and not _local_auto_register_tried
		and code == Protocol.ERROR_AUTH_FAILED
	):
		_local_auto_register_tried = true
		_panel.set_register_mode(true)
		_pending_register = true
		_send_auth()
		return
	_reveal_panel()
	_panel.set_busy(false)
	var error_text := UIWording.error_text(code)
	if code == Protocol.ERROR_AUTH_FAILED:
		# 密码登录失败统一用服务端给出的凭据错误文案，不区分未注册与密码错误。
		var credentials_detail := UIWording.error_detail(code)
		if credentials_detail != "":
			error_text = credentials_detail
	_panel.status.text = error_text
	_panel.status.accessibility_name = UIWording.accessible_text(
		error_text, UIWording.error_detail(code)
	)
