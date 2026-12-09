extends Control
## 账号页：展示名、玩家编号与手机号绑定；只读 `AccountView`，不接触网络层。
##
## 进入页面发一次 `RequestAccount` 刷新；绑定成功用返回的 `AccountView` 局部刷新。
## 页面不展示 Steam ID、票据或其他敏感标识。
## 展示区块由 `AccountNameSection` / `AccountAvatarSection` / `AccountPhoneSection` /
## `AccountAppearanceSection` 与 `AccountNameDialog` / `AccountAvatarDialog` 承载；
## 页面只做骨架、装配与状态分发。

const COUNTDOWN_SECONDS := 60

var _name_section: AccountNameSection
var _avatar_section: AccountAvatarSection
var _phone_section: AccountPhoneSection
var _appearance_section: AccountAppearanceSection
## 资源包预览弹窗；同一时间只开一个。
var _pack_preview: AccountPackPreview

var _awaiting_account := false
var _load_failed := false
var _busy := false
var _countdown_left := 0.0

## 改名弹窗：保存中禁止重复提交，失败保留输入并在弹窗内提示。
var _name_dialog: AccountNameDialog
var _name_saving := false

## 头像弹窗：保存中禁止关闭，结果由 AccountView / Error 驱动。
var _avatar_dialog: AccountAvatarDialog
var _avatar_saving := false


func _ready() -> void:
	UILayout.safe_area(self, PageBackgrounds.surface("account"))
	_build()
	FrameMaterial.dress_page(self)

	GameStore.account_changed.connect(_on_account_changed)
	GameStore.phone_code_sent.connect(_on_code_sent)
	GameStore.error_received.connect(_on_error)
	_awaiting_account = true
	_render()
	GameStore.request_account()
	# 倒计时只在发送验证码后运行，归零即停，避免整页常驻逐帧回调。
	set_process(false)


func _process(delta: float) -> void:
	_countdown_left = maxf(_countdown_left - delta, 0.0)
	_update_code_button()
	if _countdown_left <= 0.0:
		set_process(false)


func _build() -> void:
	add_child(UIControls.background(PageBackgrounds.ambient("account")))

	var scroll := ScrollContainer.new()
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	var margin := UIControls.margin(scroll, UITheme.space("space-2xl"))
	margin.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(margin)

	var column := UIControls.column("space-lg")
	column.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	column.size_flags_vertical = Control.SIZE_EXPAND_FILL
	scroll.add_child(column)

	var top := UIControls.row("space-lg")
	top.add_child(UIControls.label(tr("ui.account.title"), UITheme.font_size("font-hero"), false))
	top.add_child(UIControls.spacer())
	var back := UIControls.back_button(tr("ui.account.back"))
	back.pressed.connect(_on_back_pressed)
	top.add_child(back)
	column.add_child(top)
	column.add_child(UIControls.separator())

	_name_section = AccountNameSection.new()
	_name_section.change_requested.connect(_open_name_editor)
	column.add_child(_name_section)

	column.add_child(UIControls.separator())
	_avatar_section = AccountAvatarSection.new()
	_avatar_section.change_requested.connect(_open_avatar_picker)
	column.add_child(_avatar_section)
	column.add_child(UIControls.separator())

	_phone_section = AccountPhoneSection.new()
	_phone_section.send_code_requested.connect(_on_send_code_requested)
	_phone_section.bind_requested.connect(_on_bind_requested)
	_phone_section.retry_requested.connect(_on_retry_pressed)
	column.add_child(_phone_section)

	column.add_child(UIControls.separator())
	var language_section := UIControls.column("space-md")
	language_section.name = "LanguageSection"
	language_section.add_child(
		UIControls.label(tr("ui.account.language_title"), UITheme.font_size("font-body-sm"), false)
	)
	var language_row := UIControls.row("space-sm")
	language_row.name = "LanguageRow"
	var language_switch := LanguageSwitch.new(Locale.current())
	language_switch.locale_selected.connect(_on_language_selected)
	language_row.add_child(language_switch)
	language_section.add_child(language_row)
	column.add_child(language_section)

	column.add_child(UIControls.separator())
	_appearance_section = AccountAppearanceSection.new()
	_appearance_section.preview_requested.connect(_open_pack_preview)
	column.add_child(_appearance_section)


func _on_language_selected(code: String) -> void:
	Locale.select(code)


## 打开资源包预览：卡片不直接切包，先看完整材质再确认。
func _open_pack_preview(pack_id: String) -> void:
	if _pack_preview != null:
		return
	_pack_preview = AccountPackPreview.new(pack_id)
	_pack_preview.pack_chosen.connect(_on_pack_chosen)
	_pack_preview.closed.connect(_on_pack_preview_closed)
	add_child(_pack_preview)
	_pack_preview.open_preview()


## 切换对局页资源包：立即持久化；下一次进入对局页按新包取图。
func _on_pack_chosen(pack_id: String) -> void:
	Appearance.select(pack_id)
	_appearance_section.refresh()


func _on_pack_preview_closed() -> void:
	_pack_preview = null


## 打开改名弹窗：初始值为当前展示名，取消不改动。
func _open_name_editor() -> void:
	if _name_dialog != null:
		return
	_name_dialog = AccountNameDialog.new()
	_name_dialog.save_requested.connect(_on_name_save_requested)
	_name_dialog.closed.connect(_on_name_dialog_closed)
	add_child(_name_dialog)
	_name_dialog.open_dialog(
		str(GameStore.account.get("displayName", GameStore.display_name))
	)


func _on_name_dialog_closed() -> void:
	_name_dialog = null


func _on_name_save_requested(value: String) -> void:
	_name_saving = true
	GameStore.set_display_name(value)


## 保存成功：关闭弹窗并按新 `AccountView` 刷新；失败由 `_on_error` 在弹窗内提示。
func _finish_name_save() -> void:
	_name_saving = false
	if _name_dialog != null:
		_name_dialog.close_dialog(true)
	_phone_section.set_status("")
	_render()


## 展示名剩余冷却天数；无冷却或时间无效返回 0。
func _name_cooldown_days() -> int:
	var raw: Variant = GameStore.account.get("displayNameChangeableAt", null)
	if raw == null:
		return 0
	var text := str(raw).strip_edges()
	if text == "":
		return 0
	var unix := _parse_iso_unix(text)
	if unix <= 0.0:
		return 0
	var remaining := unix - Time.get_unix_time_from_system()
	if remaining <= 0.0:
		return 0
	return ceili(remaining / 86400.0)


## 解析服务端的 RFC3339 时刻；本地只用于展示冷却，不参与规则判断。
static func _parse_iso_unix(text: String) -> float:
	var value := text.trim_suffix("Z")
	var dot := value.find(".")
	if dot != -1:
		value = value.substr(0, dot)
	return Time.get_unix_time_from_datetime_string(value)


## 打开选择弹窗：待选值从当前头像开始，取消不改动。
func _open_avatar_picker() -> void:
	if _avatar_dialog != null:
		return
	_avatar_dialog = AccountAvatarDialog.new()
	_avatar_dialog.save_requested.connect(_on_avatar_save_requested)
	_avatar_dialog.closed.connect(_on_avatar_dialog_closed)
	add_child(_avatar_dialog)
	_avatar_dialog.open_picker(GameStore.avatar_id)


func _on_avatar_dialog_closed() -> void:
	_avatar_dialog = null


func _on_avatar_save_requested(avatar_id: String) -> void:
	_avatar_saving = true
	GameStore.set_avatar(avatar_id)


## 保存失败：撤下弹窗，保留原头像并在账号状态行提示。
func _finish_avatar_save(succeeded: bool) -> void:
	_avatar_saving = false
	if _avatar_dialog != null:
		_avatar_dialog.close_dialog(true)
	_render()
	_phone_section.set_status("" if succeeded else tr("ui.account.avatar_failed"))


## 四种状态：加载中、加载失败、未绑定（显示表单）、已绑定（只显示掩码）。
func _render() -> void:
	var has_account := not GameStore.account.is_empty()
	var phone_bound := bool(GameStore.account.get("phoneBound", false))
	var steam_bound := bool(GameStore.account.get("steamBound", false))
	_name_section.set_identity(
		str(GameStore.account.get("displayName", GameStore.display_name)),
		str(GameStore.account.get("playerCode", GameStore.player_code)),
	)
	_phone_section.set_state(
		has_account,
		phone_bound,
		steam_bound,
		str(GameStore.account.get("maskedPhone", "")),
		_load_failed,
	)
	_phone_section.set_busy(_busy)
	_avatar_section.set_available(has_account and not _load_failed)
	if has_account:
		_avatar_section.set_avatar(GameStore.avatar_id)
	var cooldown_days := _name_cooldown_days() if has_account and not _load_failed else 0
	_name_section.set_change_state(has_account and not _load_failed, cooldown_days)
	_update_code_button()
	if _load_failed:
		if _phone_section.status_text() == "":
			_phone_section.set_status(tr("ui.account.load_failed"))
	elif not has_account:
		_phone_section.set_status(tr("ui.account.loading"))
	else:
		_phone_section.set_status("")


func _update_code_button() -> void:
	_phone_section.update_send_code(_countdown_left, _busy)


func _on_account_changed() -> void:
	_awaiting_account = false
	_load_failed = false
	_busy = false
	if _name_saving:
		_finish_name_save()
		return
	if _avatar_saving:
		_finish_avatar_save(true)
		return
	_phone_section.set_status("")
	_render()


func _on_code_sent() -> void:
	_busy = false
	_countdown_left = float(COUNTDOWN_SECONDS)
	_phone_section.set_status(tr("ui.account.code_sent"))
	_update_code_button()
	set_process(true)


func _on_error() -> void:
	var code := str(GameStore.last_error.get("code", ""))
	if _name_saving:
		# 改名失败：保留弹窗与输入，在弹窗内展示错误（冷却会带剩余天数）。
		_name_saving = false
		if _name_dialog != null:
			_name_dialog.show_error(UIWording.error_detail(code))
		return
	if _avatar_saving:
		_finish_avatar_save(false)
		return
	if _awaiting_account:
		_awaiting_account = false
		_load_failed = true
		_busy = false
		_phone_section.set_status("")
		_render()
	else:
		_busy = false
		_render()
	_phone_section.set_status(UIWording.error_text(code))


func _on_send_code_requested(phone: String) -> void:
	if _busy or _countdown_left > 0.0:
		return
	_busy = true
	_phone_section.set_status(tr("ui.account.sending_code"))
	_update_code_button()
	GameStore.request_phone_code(phone)


func _on_bind_requested(phone: String, code: String) -> void:
	if _busy:
		return
	_busy = true
	_render()
	_phone_section.set_status(tr("ui.account.binding"))
	GameStore.bind_phone(phone, code)


func _on_retry_pressed() -> void:
	_load_failed = false
	_awaiting_account = true
	_phone_section.set_status("")
	_render()
	GameStore.request_account()


func _on_back_pressed() -> void:
	UINavigation.navigate(self, UINavigation.PAGE_LOBBY)


## Android 系统返回：执行与页面常驻返回按钮相同的动作。
func system_back() -> bool:
	_on_back_pressed()
	return true
