extends Control
## 账号页：展示名、玩家编号与手机号绑定；只读 `AccountView`，不接触网络层。
##
## 进入页面发一次 `RequestAccount` 刷新；绑定成功用返回的 `AccountView` 局部刷新。
## 页面不展示 Steam ID、票据或其他敏感标识。

const COUNTDOWN_SECONDS := 60

var _status: Label
var _form: VBoxContainer
var _name_value: Label
var _code_value: Label
var _phone_status: Label
var _phone_field: LineEdit
var _code_field: LineEdit
var _send_code_button: Button
var _bind_button: Button
var _retry_button: Button

var _avatar_section: VBoxContainer
var _avatar_current: UserAvatar
var _avatar_name: Label
var _change_avatar_button: Button
var _save_avatar_button: Button
var _avatar_overlay: Control
## 弹窗内 `id -> UserAvatar`，用于刷新选中描边。
var _avatar_tiles: Dictionary = {}

var _awaiting_account := false
var _load_failed := false
var _busy := false
var _countdown_left := 0.0

## 头像弹窗：待保存的 id 与保存中状态；保存中禁止关闭，结果由 AccountView / Error 驱动。
var _avatar_pending := ""
var _avatar_saving := false


func _ready() -> void:
    UILayout.safe_area(self, PageBackgrounds.surface("account"))
    _build()
    FrameMaterial.dress_page(self, FrameMaterial.Style.BEVEL, 6)

    # 非对局页面应用未来社会（时代 6）装饰
    var era_transition := EraTransition.new()
    add_child(era_transition)
    era_transition.set_era_immediate(6)

    GameStore.account_changed.connect(_on_account_changed)
    GameStore.phone_code_sent.connect(_on_code_sent)
    GameStore.error_received.connect(_on_error)
    _awaiting_account = true
    _render()
    GameStore.request_account()


func _process(delta: float) -> void:
    if _countdown_left <= 0.0:
        return
    _countdown_left = maxf(_countdown_left - delta, 0.0)
    _update_code_button()


func _build() -> void:
    add_child(UIControls.background(PageBackgrounds.ambient("account")))

    var margin := MarginContainer.new()
    margin.set_anchors_preset(Control.PRESET_FULL_RECT)
    for side in ["left", "right", "top", "bottom"]:
        margin.add_theme_constant_override("margin_" + side, UITheme.space("space-2xl"))
    add_child(margin)

    var scroll := ScrollContainer.new()
    scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
    margin.add_child(scroll)

    var column := VBoxContainer.new()
    column.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    column.size_flags_vertical = Control.SIZE_EXPAND_FILL
    column.add_theme_constant_override("separation", UITheme.space("space-lg"))
    scroll.add_child(column)

    var top := HBoxContainer.new()
    top.add_theme_constant_override("separation", UITheme.space("space-lg"))
    top.add_child(UIControls.label(tr("ui.account.title"), UITheme.font_size("font-hero"), false))
    var spacer := Control.new()
    spacer.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    top.add_child(spacer)
    var back := UIControls.back_button(tr("ui.account.back"))
    back.pressed.connect(_on_back_pressed)
    top.add_child(back)
    column.add_child(top)
    column.add_child(HSeparator.new())

    _name_value = _add_row(column, tr("ui.account.display_name"), "AccountName")
    _code_value = _add_row(column, tr("ui.account.player_code"), "AccountCode")

    column.add_child(HSeparator.new())
    _build_avatar_section(column)
    column.add_child(HSeparator.new())

    _phone_status = UIControls.label("", UITheme.font_size("font-body"))
    _phone_status.name = "PhoneStatus"
    column.add_child(_phone_status)

    _form = VBoxContainer.new()
    _form.name = "BindForm"
    _form.add_theme_constant_override("separation", UITheme.space("space-md"))
    column.add_child(_form)

    var phone_row := LoginField.new(tr("ui.account.phone"), "")
    _phone_field = phone_row.edit
    _phone_field.name = "PhoneField"
    _form.add_child(phone_row)

    var code_row := LoginField.new(tr("ui.account.phone_code"), "")
    _code_field = code_row.edit
    _code_field.name = "CodeField"
    _form.add_child(code_row)

    _send_code_button = UIControls.button(tr("ui.account.send_code"))
    _send_code_button.name = "SendCodeButton"
    _send_code_button.pressed.connect(_on_send_code_pressed)
    _form.add_child(_send_code_button)

    _bind_button = UIControls.styled_button(
        tr("ui.account.bind"), "primary", UITheme.stage_metric("action-button-height")
    )
    _bind_button.name = "BindButton"
    _bind_button.pressed.connect(_on_bind_pressed)
    _form.add_child(_bind_button)

    var note := UIControls.label(tr("ui.account.bound_note"), UITheme.font_size("font-body-sm"))
    column.add_child(note)

    _status = UIControls.label("", UITheme.font_size("font-body"))
    _status.name = "AccountStatus"
    column.add_child(_status)

    _retry_button = UIControls.button(tr("ui.account.retry"))
    _retry_button.name = "RetryButton"
    _retry_button.visible = false
    _retry_button.pressed.connect(_on_retry_pressed)
    column.add_child(_retry_button)


func _add_row(parent: VBoxContainer, title: String, node_name: String) -> Label:
    var row := HBoxContainer.new()
    row.add_theme_constant_override("separation", UITheme.space("space-md"))
    row.add_child(UIControls.label(title, UITheme.font_size("font-body-sm"), false))
    var value := UIControls.label("", UITheme.font_size("font-body"), false)
    value.name = node_name
    row.add_child(value)
    parent.add_child(row)
    return value


## 头像板块：当前头像 + 名称 + 打开选择弹窗的入口。
func _build_avatar_section(parent: VBoxContainer) -> void:
    _avatar_section = VBoxContainer.new()
    _avatar_section.name = "AvatarSection"
    _avatar_section.add_theme_constant_override("separation", UITheme.space("space-sm"))
    parent.add_child(_avatar_section)

    _avatar_section.add_child(
        UIControls.label(tr("ui.account.avatar_title"), UITheme.font_size("font-body-sm"), false)
    )

    var row := HBoxContainer.new()
    row.add_theme_constant_override("separation", UITheme.space("space-lg"))
    _avatar_section.add_child(row)

    _avatar_current = UserAvatar.create("", 64, UITheme.color("color-accent"))
    _avatar_current.name = "CurrentAvatar"
    row.add_child(_avatar_current)

    var info := VBoxContainer.new()
    info.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    info.alignment = BoxContainer.ALIGNMENT_CENTER
    info.add_theme_constant_override("separation", UITheme.space("space-2xs"))
    _avatar_name = UIControls.label("", UITheme.font_size("font-title"), false)
    _avatar_name.name = "AvatarName"
    info.add_child(_avatar_name)
    row.add_child(info)

    _change_avatar_button = UIControls.styled_button(
        tr("ui.account.change_avatar"), "default", UITheme.stage_metric("action-button-height")
    )
    _change_avatar_button.name = "ChangeAvatarButton"
    _change_avatar_button.pressed.connect(_open_avatar_picker)
    row.add_child(_change_avatar_button)


## 打开选择弹窗：待选值从当前头像开始，取消不改动。
func _open_avatar_picker() -> void:
    if _avatar_overlay != null:
        return
    _avatar_pending = GameStore.avatar_id
    _build_avatar_overlay()


func _build_avatar_overlay() -> void:
    _avatar_overlay = Control.new()
    _avatar_overlay.name = "AvatarPickerOverlay"
    _avatar_overlay.set_anchors_preset(Control.PRESET_FULL_RECT)
    _avatar_overlay.mouse_filter = Control.MOUSE_FILTER_STOP
    _avatar_overlay.z_index = 20
    add_child(_avatar_overlay)

    var dim := ColorRect.new()
    dim.set_anchors_preset(Control.PRESET_FULL_RECT)
    var tint := UITheme.color("color-black")
    tint.a = UITheme.opacity("scrim-alpha-gallery")
    dim.color = tint
    dim.mouse_filter = Control.MOUSE_FILTER_STOP
    _avatar_overlay.add_child(dim)

    var center := CenterContainer.new()
    center.set_anchors_preset(Control.PRESET_FULL_RECT)
    _avatar_overlay.add_child(center)

    var panel := PanelContainer.new()
    panel.add_theme_stylebox_override("panel", UITheme.panel_style("raised"))
    center.add_child(panel)

    var body := VBoxContainer.new()
    body.add_theme_constant_override("separation", UITheme.space("space-md"))
    panel.add_child(UIControls.margin(body, UITheme.space("space-lg")))

    body.add_child(
        UIControls.label(
            tr("ui.account.avatar_picker_title"), UITheme.font_size("font-title"), false
        )
    )

    var grid := GridContainer.new()
    grid.name = "PickerGrid"
    grid.columns = 5
    grid.add_theme_constant_override("h_separation", UITheme.space("space-sm"))
    grid.add_theme_constant_override("v_separation", UITheme.space("space-sm"))
    for id in CardDB.user_avatar_ids():
        grid.add_child(_avatar_tile(id))
    body.add_child(grid)

    var footer := HBoxContainer.new()
    footer.alignment = BoxContainer.ALIGNMENT_END
    footer.add_theme_constant_override("separation", UITheme.space("space-md"))
    body.add_child(footer)

    var cancel := UIControls.styled_button(
        tr("ui.account.avatar_cancel"), "default", UITheme.stage_metric("action-button-height")
    )
    cancel.name = "CancelPickButton"
    cancel.pressed.connect(_close_avatar_overlay)
    footer.add_child(cancel)

    _save_avatar_button = UIControls.styled_button(
        tr("ui.account.avatar_save"), "primary", UITheme.stage_metric("action-button-height")
    )
    _save_avatar_button.name = "SavePickButton"
    _save_avatar_button.pressed.connect(_save_avatar)
    footer.add_child(_save_avatar_button)


## 单个头像格：选中项金色描边；按下只更新待选值，保存时才发送。
func _avatar_tile(id: String) -> Button:
    var button := UIControls.button("")
    button.name = "AvatarTile_%s" % id
    button.flat = true
    button.focus_mode = Control.FOCUS_NONE
    button.custom_minimum_size = Vector2(56, 56)
    button.tooltip_text = CardDB.user_avatar_name(id)
    button.pressed.connect(_pick_avatar.bind(id))
    var frame := UserAvatar.create(id, 56)
    frame.set_anchors_preset(Control.PRESET_FULL_RECT)
    frame.mouse_filter = Control.MOUSE_FILTER_IGNORE
    button.add_child(frame)
    _avatar_tiles[id] = frame
    return button


func _pick_avatar(id: String) -> void:
    if _avatar_saving:
        return
    _avatar_pending = id
    _refresh_avatar_tiles()


func _refresh_avatar_tiles() -> void:
    for id in _avatar_tiles:
        var frame: UserAvatar = _avatar_tiles[id]
        var ring := (
            UITheme.color("color-accent")
            if id == _avatar_pending
            else UITheme.color("color-border-strong")
        )
        frame.configure(UITheme.color("color-surface-raised"), ring)


func _save_avatar() -> void:
    if _avatar_saving:
        return
    if _avatar_pending == GameStore.avatar_id:
        _close_avatar_overlay()
        return
    _avatar_saving = true
    _save_avatar_button.disabled = true
    _save_avatar_button.text = tr("ui.account.avatar_saving")
    GameStore.set_avatar(_avatar_pending)


func _close_avatar_overlay() -> void:
    if _avatar_saving or _avatar_overlay == null:
        return
    _avatar_overlay.queue_free()
    _avatar_overlay = null
    _avatar_tiles.clear()
    _save_avatar_button = null


## 保存失败：撤下弹窗，保留原头像并在账号状态行提示。
func _finish_avatar_save(succeeded: bool) -> void:
    _avatar_saving = false
    if _avatar_overlay != null:
        _avatar_overlay.queue_free()
        _avatar_overlay = null
        _avatar_tiles.clear()
        _save_avatar_button = null
    if succeeded:
        _render()
        _status.text = ""
    else:
        _render()
        _status.text = tr("ui.account.avatar_failed")


## 四种状态：加载中、加载失败、未绑定（显示表单）、已绑定（只显示掩码）。
func _render() -> void:
    var has_account := not GameStore.account.is_empty()
    var phone_bound := bool(GameStore.account.get("phoneBound", false))
    _name_value.text = str(GameStore.account.get("displayName", GameStore.display_name))
    _code_value.text = str(GameStore.account.get("playerCode", GameStore.player_code))
    _phone_status.text = (
        tr("ui.account.phone_bound") % str(GameStore.account.get("maskedPhone", ""))
        if phone_bound
        else tr("ui.account.phone_unbound")
    )
    _form.visible = has_account and not phone_bound and not _load_failed
    _retry_button.visible = _load_failed
    _bind_button.disabled = _busy
    _avatar_section.visible = has_account and not _load_failed
    if has_account:
        _avatar_current.set_art(UserAvatar.path_for(GameStore.avatar_id))
        _avatar_name.text = CardDB.user_avatar_name(GameStore.avatar_id)
    _update_code_button()
    if _load_failed:
        if _status.text == "":
            _status.text = tr("ui.account.load_failed")
    elif not has_account:
        _status.text = tr("ui.account.loading")
    else:
        _status.text = ""


func _update_code_button() -> void:
    if _countdown_left > 0.0:
        _send_code_button.text = tr("ui.account.send_code_wait") % ceili(_countdown_left)
        _send_code_button.disabled = true
        return
    _send_code_button.text = tr("ui.account.send_code")
    _send_code_button.disabled = _busy


func _on_account_changed() -> void:
    _awaiting_account = false
    _load_failed = false
    _busy = false
    if _avatar_saving:
        _finish_avatar_save(true)
        return
    _status.text = ""
    _render()


func _on_code_sent() -> void:
    _busy = false
    _countdown_left = float(COUNTDOWN_SECONDS)
    _status.text = tr("ui.account.code_sent")
    _update_code_button()


func _on_error() -> void:
    var code := str(GameStore.last_error.get("code", ""))
    if _avatar_saving:
        _finish_avatar_save(false)
        return
    if _awaiting_account:
        _awaiting_account = false
        _load_failed = true
        _busy = false
        _status.text = ""
        _render()
    else:
        _busy = false
        _render()
    _status.text = UIWording.error_text(code)


func _on_send_code_pressed() -> void:
    if _busy or _countdown_left > 0.0:
        return
    _busy = true
    _status.text = tr("ui.account.sending_code")
    _update_code_button()
    GameStore.request_phone_code(_phone_field.text)


func _on_bind_pressed() -> void:
    if _busy:
        return
    _busy = true
    _render()
    _status.text = tr("ui.account.binding")
    GameStore.bind_phone(_phone_field.text, _code_field.text)


func _on_retry_pressed() -> void:
    _load_failed = false
    _awaiting_account = true
    _status.text = ""
    _render()
    GameStore.request_account()


func _on_back_pressed() -> void:
    UINavigation.navigate(self, UINavigation.PAGE_LOBBY)


## Android 系统返回：执行与页面常驻返回按钮相同的动作。
func system_back() -> bool:
    _on_back_pressed()
    return true
