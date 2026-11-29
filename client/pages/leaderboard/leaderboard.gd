extends Control
## 全服排行榜：展示服务端下发的积分前 100 名，点击任意一行进入个人主页。
##
## 页面只搬运服务端字段；名次、段位与积分不在本地重算。

var _list: VBoxContainer
var _status: Label
var _received := false


func _ready() -> void:
    UILayout.safe_area(self, PageBackgrounds.surface("leaderboard"))
    _build()
    FrameMaterial.dress_page(self, FrameMaterial.Style.BEVEL, 6)

    # 非对局页面应用未来社会（时代 6）装饰
    var era_transition := EraTransition.new()
    add_child(era_transition)
    era_transition.set_era_immediate(6)

    GameStore.leaderboard_changed.connect(_on_leaderboard_changed)
    _render()
    GameStore.request_leaderboard()


func _build() -> void:
    add_child(UIControls.background(PageBackgrounds.ambient("leaderboard")))

    var margin := MarginContainer.new()
    margin.set_anchors_preset(Control.PRESET_FULL_RECT)
    for side in ["left", "right", "top", "bottom"]:
        margin.add_theme_constant_override("margin_" + side, UITheme.space("space-2xl"))
    add_child(margin)

    var layout := VBoxContainer.new()
    layout.add_theme_constant_override("separation", UITheme.space("space-lg"))
    margin.add_child(layout)

    var header := Control.new()
    header.name = "LeaderboardHeader"
    header.custom_minimum_size = Vector2(0, UITheme.pill_button_height())
    layout.add_child(header)

    # 标题绝对居中：返回按钮由右侧覆盖条承接，不参与标题的水平排布。
    var title_center := CenterContainer.new()
    title_center.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
    title_center.mouse_filter = Control.MOUSE_FILTER_IGNORE
    header.add_child(title_center)
    var title := UIControls.label(
        tr("ui.leaderboard.title"), UITheme.font_size("font-hero"), false
    )
    title.name = "LeaderboardTitle"
    title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
    title.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
    title_center.add_child(title)
    # 头部高度跟随标题行高与工具按钮的较大者，标题文字与返回按钮垂直对齐。
    header.custom_minimum_size.y = maxi(
        UITheme.pill_button_height(), int(title.get_combined_minimum_size().y)
    )

    var right_bar := HBoxContainer.new()
    right_bar.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
    right_bar.alignment = BoxContainer.ALIGNMENT_END
    right_bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
    header.add_child(right_bar)
    var back := UIControls.back_button(tr("ui.leaderboard.back"))
    back.size_flags_vertical = Control.SIZE_SHRINK_CENTER
    back.pressed.connect(_on_back_pressed)
    right_bar.add_child(back)

    _status = UIControls.label(tr("ui.leaderboard.loading"), UITheme.font_size("font-body"))
    _status.name = "LeaderboardStatus"
    layout.add_child(_status)

    var scroll := ScrollContainer.new()
    scroll.name = "LeaderboardScroll"
    scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
    scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
    layout.add_child(scroll)

    _list = VBoxContainer.new()
    _list.name = "LeaderboardList"
    _list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    _list.add_theme_constant_override("separation", UITheme.space("space-sm"))
    scroll.add_child(_list)


func _on_leaderboard_changed() -> void:
    _received = true
    _render()


func _render() -> void:
    UIControls.clear(_list)
    var entries = GameStore.leaderboard
    var list: Array = entries if entries is Array else []
    _status.visible = list.is_empty()
    _status.text = (
        tr("ui.leaderboard.empty") if _received else tr("ui.leaderboard.loading")
    )
    for entry in list:
        if not (entry is Dictionary):
            continue
        var row := LeaderboardRow.new()
        row.icon = UserAvatar.texture_for(str(entry.get("avatarId", "")), 24)
        row.text = tr("ui.leaderboard.row") % [
            _int_of(entry, "rank"),
            str(entry.get("displayName", "")),
            UIWording.tier_text(str(entry.get("tier", ""))),
            _int_of(entry, "rating"),
        ]
        row.name = "LeaderboardRow"
        var player_id := str(entry.get("playerId", ""))
        if player_id != "":
            row.activated.connect(func(): _open_profile(player_id))
        _list.add_child(row)


func _open_profile(player_id: String) -> void:
    GameStore.open_profile(player_id, UINavigation.PAGE_LEADERBOARD)
    UINavigation.navigate(self, UINavigation.PAGE_PROFILE)


func _on_back_pressed() -> void:
    UINavigation.navigate(self, UINavigation.PAGE_LOBBY)


## Android 系统返回：与页面返回按钮一致，回大厅。
func system_back() -> bool:
    _on_back_pressed()
    return true


## 服务端字段缺失或为空时按 0 处理。
static func _int_of(source: Dictionary, key: String) -> int:
    var value = source.get(key, 0)
    return 0 if value == null else int(value)
