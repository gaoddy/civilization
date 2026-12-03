class_name AccountAvatarDialog
extends PopupLayer
## 头像选择弹窗：列出全部头像、选中项描边、保存中禁用。
##
## 只发 `save_requested`；头像列表来自 `CardDB`，保存与结果处理由页面负责。

signal save_requested(avatar_id: String)
signal closed

var _save_button: Button
## 弹窗内 `id -> UserAvatar`，用于刷新选中描边。
var _tiles: Dictionary = {}
var _current_id := ""
var _pending := ""
var _saving := false


func _init() -> void:
    super(PopupLayer.Placement.CENTER, UITheme.opacity("scrim-alpha-gallery"))
    name = "AvatarPickerOverlay"
    mouse_filter = Control.MOUSE_FILTER_STOP
    z_index = 20

    var panel := UIControls.styled_panel("raised")
    set_content(panel)

    var body := UIControls.column("space-md")
    panel.add_child(UIControls.margin(body, UITheme.space("space-lg")))

    body.add_child(
        UIControls.label(
            tr("ui.account.avatar_picker_title"), UITheme.font_size("font-title"), false
        )
    )

    var grid := UIControls.grid(5, "space-sm")
    grid.name = "PickerGrid"
    for id in CardDB.user_avatar_ids():
        grid.add_child(_avatar_tile(id))
    body.add_child(grid)

    var footer := UIControls.row("space-md")
    footer.alignment = BoxContainer.ALIGNMENT_END
    body.add_child(footer)

    var cancel := UIControls.styled_button(
        tr("ui.account.avatar_cancel"), "default", UITheme.stage_metric("action-button-height")
    )
    cancel.name = "CancelPickButton"
    cancel.pressed.connect(func() -> void: close_dialog())
    footer.add_child(cancel)

    _save_button = UIControls.styled_button(
        tr("ui.account.avatar_save"), "primary", UITheme.stage_metric("action-button-height")
    )
    _save_button.name = "SavePickButton"
    _save_button.pressed.connect(_save)
    footer.add_child(_save_button)


## 打开弹窗：待选值从当前头像开始，取消不改动。
func open_picker(current_id: String) -> void:
    _current_id = current_id
    _pending = current_id
    _saving = false
    _save_button.disabled = false
    _save_button.text = tr("ui.account.avatar_save")
    open_layer()


## 关闭弹窗；保存中默认拒绝关闭，页面确认结果后可强制关闭。
func close_dialog(force := false) -> void:
    if _saving and not force:
        return
    closed.emit()
    queue_free()


## 单个头像格：选中项金色描边；按下只更新待选值，保存时才发送。
func _avatar_tile(id: String) -> Button:
    var button := UIControls.button("")
    button.name = "AvatarTile_%s" % id
    button.flat = true
    button.focus_mode = Control.FOCUS_NONE
    button.custom_minimum_size = Vector2(56, 56)
    button.tooltip_text = CardDB.user_avatar_name(id)
    button.pressed.connect(_pick.bind(id))
    var frame := UserAvatar.create(id, 56)
    frame.set_anchors_preset(Control.PRESET_FULL_RECT)
    frame.mouse_filter = Control.MOUSE_FILTER_IGNORE
    button.add_child(frame)
    _tiles[id] = frame
    return button


func _pick(id: String) -> void:
    if _saving:
        return
    _pending = id
    _refresh_tiles()


func _refresh_tiles() -> void:
    for id in _tiles:
        var frame: UserAvatar = _tiles[id]
        var ring := (
            UITheme.color("color-accent")
            if id == _pending
            else UITheme.color("color-border-strong")
        )
        frame.configure(UITheme.color("color-surface-raised"), ring)


func _save() -> void:
    if _saving:
        return
    if _pending == _current_id:
        close_dialog()
        return
    _saving = true
    _save_button.disabled = true
    _save_button.text = tr("ui.account.avatar_saving")
    save_requested.emit(_pending)
