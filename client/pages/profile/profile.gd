extends Control
## 个人主页：身份卡、当前积分 / 历史最高 / 前 4 名比例三联，与最近 10 局战绩。
##
## 数据全部来自服务端 `PlayerProfile`；最近战绩是否可见由服务端 `recentVisible`
## 决定，客户端不做额外判断，也不在本地算分。
## 桌面左右两栏（身份卡 + 数据与战绩），手机单列（身份行在上、数据与战绩在下）。

var _content: VBoxContainer
var _return_page := ""


func _ready() -> void:
    UILayout.safe_area(self, PageBackgrounds.surface("profile"))
    _return_page = GameStore.profile_return_page
    if _return_page == "":
        _return_page = UINavigation.PAGE_LOBBY
    _build()
    FrameMaterial.dress_page(self, FrameMaterial.Style.BEVEL, 6)

    # 非对局页面应用未来社会（时代 6）装饰
    var era_transition := EraTransition.new()
    add_child(era_transition)
    era_transition.set_era_immediate(6)

    GameStore.profile_changed.connect(_render)
    _render()
    GameStore.request_profile(GameStore.profile_target)


func _build() -> void:
    add_child(UIControls.background(PageBackgrounds.ambient("profile")))

    var margin := MarginContainer.new()
    margin.set_anchors_preset(Control.PRESET_FULL_RECT)
    for side in ["left", "right", "top", "bottom"]:
        margin.add_theme_constant_override("margin_" + side, UITheme.space("space-2xl"))
    add_child(margin)

    var layout := VBoxContainer.new()
    layout.add_theme_constant_override("separation", UITheme.space("space-lg"))
    margin.add_child(layout)

    layout.add_child(_header())

    var scroll := ScrollContainer.new()
    scroll.name = "ProfileScroll"
    scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
    scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
    layout.add_child(scroll)

    _content = VBoxContainer.new()
    _content.name = "ProfileContent"
    _content.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    _content.size_flags_vertical = Control.SIZE_EXPAND_FILL
    _content.add_theme_constant_override("separation", UITheme.space("space-lg"))
    scroll.add_child(_content)


## 头部：标题绝对居中，返回按钮贴右，与排行榜页保持一致。
func _header() -> Control:
    var header := Control.new()
    header.name = "ProfileHeader"
    header.custom_minimum_size = Vector2(0, UITheme.pill_button_height())

    var title_center := CenterContainer.new()
    title_center.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
    title_center.mouse_filter = Control.MOUSE_FILTER_IGNORE
    header.add_child(title_center)
    var title := UIControls.label(
        tr("ui.profile.title"), UITheme.font_size("font-hero"), false
    )
    title.name = "ProfileTitle"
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
    var back := UIControls.back_button(tr("ui.profile.back"))
    back.size_flags_vertical = Control.SIZE_SHRINK_CENTER
    back.pressed.connect(_on_back_pressed)
    right_bar.add_child(back)
    return header


func _render() -> void:
    UIControls.clear(_content)
    var profile := _current_profile()
    if profile.is_empty():
        _content.add_child(_loading_hint())
        return

    var phone := ScreenProfile.device_kind() == ScreenProfile.DEVICE_PHONE
    var columns: BoxContainer = VBoxContainer.new() if phone else HBoxContainer.new()
    columns.name = "ProfileColumns"
    columns.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    columns.size_flags_vertical = Control.SIZE_EXPAND_FILL
    columns.add_theme_constant_override("separation", UITheme.space("space-lg"))
    _content.add_child(columns)
    columns.add_child(_identity_card(profile, not phone))
    columns.add_child(_main_column(profile))


## 加载态：资料还没到或收到的不是当前目标玩家时只显示一句提示。
func _loading_hint() -> CenterContainer:
    var center := CenterContainer.new()
    center.name = "ProfileStatusWrap"
    center.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    var status := UIControls.label(tr("ui.profile.loading"), UITheme.font_size("font-body"))
    status.name = "ProfileStatus"
    status.add_theme_color_override("font_color", UITheme.color("color-text-dim"))
    center.add_child(status)
    return center


## 身份卡：桌面纵向居中，占据左栏整高；手机改横向一行，避免压缩战绩区高度。
func _identity_card(profile: Dictionary, fill_height: bool) -> PanelContainer:
    var card := PanelContainer.new()
    card.name = "ProfileIdentityCard"
    card.add_theme_stylebox_override("panel", UITheme.panel_style("raised"))
    if fill_height:
        card.custom_minimum_size.x = UITheme.metric("profile-side-width")
        card.size_flags_vertical = Control.SIZE_EXPAND_FILL
    else:
        card.size_flags_horizontal = Control.SIZE_EXPAND_FILL

    var body: BoxContainer = VBoxContainer.new() if fill_height else HBoxContainer.new()
    body.name = "ProfileIdentityBody"
    body.alignment = BoxContainer.ALIGNMENT_CENTER
    body.add_theme_constant_override("separation", UITheme.space("space-lg"))
    card.add_child(body)

    var avatar := _avatar(profile)
    body.add_child(avatar)

    var info := VBoxContainer.new()
    info.alignment = BoxContainer.ALIGNMENT_CENTER
    info.size_flags_horizontal = Control.SIZE_EXPAND_FILL if not fill_height else Control.SIZE_FILL
    info.add_theme_constant_override("separation", UITheme.space("space-xs"))
    body.add_child(info)

    var display_name := str(profile.get("displayName", ""))
    var text_align := HORIZONTAL_ALIGNMENT_CENTER if fill_height else HORIZONTAL_ALIGNMENT_LEFT
    var name_label := UIControls.label(display_name, UITheme.font_size("font-title-xl"))
    name_label.name = "ProfileName"
    name_label.horizontal_alignment = text_align
    info.add_child(name_label)

    var tier_caption := UIControls.label(
        tr("ui.profile.tier"), UITheme.font_size("font-caption")
    )
    tier_caption.horizontal_alignment = text_align
    tier_caption.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
    info.add_child(tier_caption)

    var tier_value := UIControls.label(
        UIWording.tier_text(str(profile.get("tier", ""))), UITheme.font_size("font-display")
    )
    tier_value.name = "ProfileTier"
    tier_value.horizontal_alignment = text_align
    tier_value.add_theme_color_override("font_color", UITheme.color("color-accent"))
    info.add_child(tier_value)
    return card


## 头像块：昵称首字，颜色与大厅玩家卡一致。
func _avatar(profile: Dictionary) -> PanelContainer:
    var avatar := PanelContainer.new()
    avatar.name = "ProfileAvatar"
    var side := UITheme.stage_metric("profile-avatar-size")
    avatar.custom_minimum_size = Vector2(side, side)
    avatar.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
    avatar.size_flags_vertical = Control.SIZE_SHRINK_CENTER
    avatar.add_theme_stylebox_override("panel", UITheme.panel_style("accent"))

    var center := CenterContainer.new()
    avatar.add_child(center)
    var display_name := str(profile.get("displayName", ""))
    var initial := UIControls.label(
        display_name.substr(0, 1) if display_name != "" else "?",
        UITheme.font_size("font-display"),
        false,
    )
    initial.add_theme_color_override("font_color", UITheme.color("color-accent"))
    center.add_child(initial)
    return avatar


## 右栏：三格数据在上，最近战绩卡吸收剩余高度。
func _main_column(profile: Dictionary) -> VBoxContainer:
    var column := VBoxContainer.new()
    column.name = "ProfileMain"
    column.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    column.size_flags_vertical = Control.SIZE_EXPAND_FILL
    column.add_theme_constant_override("separation", UITheme.space("space-lg"))
    column.add_child(_stats_row(profile))
    column.add_child(_recent_card(profile))
    return column


func _stats_row(profile: Dictionary) -> HBoxContainer:
    var row := HBoxContainer.new()
    row.name = "ProfileStats"
    row.add_theme_constant_override("separation", UITheme.space("space-md"))

    var visible := bool(profile.get("recentVisible", false))
    var ratio := _float_of(profile, "top4Ratio")
    row.add_child(_stat_tile(
        tr("ui.profile.rating"),
        str(_int_of(profile, "rating")),
        "ProfileRating",
    ))
    row.add_child(_stat_tile(
        tr("ui.profile.highest_tier"),
        UIWording.tier_text(str(profile.get("highestTier", ""))),
        "ProfileHighestTier",
    ))
    row.add_child(_stat_tile(
        tr("ui.profile.top4"),
        (
            tr("ui.profile.top4_value") % roundi(ratio * 100.0)
            if visible
            else tr("ui.profile.hidden")
        ),
        "ProfileTop4",
    ))
    return row


## 数据格：小标题在上、数值在下；三格等宽，只承载一个字段。
func _stat_tile(caption: String, value: String, node_name: String) -> PanelContainer:
    var tile := PanelContainer.new()
    tile.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    tile.custom_minimum_size = Vector2(0, UITheme.stage_metric("profile-stat-height"))
    tile.add_theme_stylebox_override("panel", UITheme.panel_style("sunken"))

    var box := VBoxContainer.new()
    box.alignment = BoxContainer.ALIGNMENT_CENTER
    box.add_theme_constant_override("separation", UITheme.space("space-2xs"))
    tile.add_child(box)

    var caption_label := UIControls.label(caption, UITheme.font_size("font-caption"))
    caption_label.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
    box.add_child(caption_label)

    var value_label := UIControls.label(value, UITheme.font_size("font-display"))
    value_label.name = node_name
    value_label.add_theme_color_override("font_color", UITheme.color("color-text"))
    box.add_child(value_label)
    return tile


func _recent_card(profile: Dictionary) -> PanelContainer:
    var card := PanelContainer.new()
    card.name = "ProfileRecentCard"
    card.add_theme_stylebox_override("panel", UITheme.panel_style("raised"))
    card.size_flags_vertical = Control.SIZE_EXPAND_FILL

    var box := VBoxContainer.new()
    box.add_theme_constant_override("separation", UITheme.space("space-md"))
    card.add_child(box)

    var visible := bool(profile.get("recentVisible", false))
    var recent = profile.get("recent", [])
    var recent_list: Array = recent if recent is Array else []

    var header := HBoxContainer.new()
    header.add_theme_constant_override("separation", UITheme.space("space-md"))
    box.add_child(header)
    header.add_child(UIControls.label(
        tr("ui.profile.recent_title"),
        UITheme.font_size("font-title-xl"),
        false,
    ))
    var spacer := Control.new()
    spacer.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    header.add_child(spacer)
    if visible and not recent_list.is_empty():
        var count := UIControls.label(
            tr("ui.profile.recent_count") % recent_list.size(),
            UITheme.font_size("font-caption"),
            false,
        )
        count.name = "ProfileRecentCount"
        count.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
        header.add_child(count)

    if not visible:
        box.add_child(_muted_hint(tr("ui.profile.recent_hidden")))
        return card
    if recent_list.is_empty():
        box.add_child(_muted_hint(tr("ui.profile.empty_recent")))
        return card

    var rows := VBoxContainer.new()
    rows.name = "ProfileRecent"
    rows.add_theme_constant_override("separation", UITheme.space("space-sm"))
    box.add_child(rows)
    for entry in recent_list:
        if entry is Dictionary:
            rows.add_child(_recent_row(entry))
    return card


## 单局战绩：名次在左，积分变化与结算后积分按固定列宽右对齐，逐行可扫。
func _recent_row(entry: Dictionary) -> PanelContainer:
    var row := PanelContainer.new()
    row.name = "ProfileRecentRow"
    row.add_theme_stylebox_override("panel", UITheme.panel_style("row"))

    var line := HBoxContainer.new()
    line.add_theme_constant_override("separation", UITheme.space("space-md"))
    row.add_child(line)

    var placement := _int_of(entry, "placement")
    var placement_label := UIControls.label(
        tr("ui.profile.recent_placement") % placement, UITheme.font_size("font-title")
    )
    placement_label.name = "Placement"
    placement_label.custom_minimum_size.x = UITheme.stage_metric("profile-placement-width")
    placement_label.add_theme_color_override("font_color", _placement_color(placement))
    line.add_child(placement_label)

    var spacer := Control.new()
    spacer.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    line.add_child(spacer)

    var delta := _int_of(entry, "ratingDelta")
    var signed_delta := ("+" if delta >= 0 else "") + str(delta)
    var delta_label := UIControls.label(
        tr("ui.profile.recent_delta") % signed_delta, UITheme.font_size("font-title")
    )
    delta_label.name = "Delta"
    delta_label.custom_minimum_size.x = UITheme.stage_metric("profile-delta-width")
    delta_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
    delta_label.add_theme_color_override(
        "font_color", UITheme.color("color-success" if delta >= 0 else "color-danger")
    )
    line.add_child(delta_label)

    var after_label := UIControls.label(
        tr("ui.profile.recent_after") % _int_of(entry, "ratingAfter"),
        UITheme.font_size("font-title"),
    )
    after_label.name = "After"
    after_label.custom_minimum_size.x = UITheme.stage_metric("profile-after-width")
    after_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
    after_label.add_theme_color_override("font_color", UITheme.color("color-text-dim"))
    line.add_child(after_label)
    return row


## 名次颜色：冠军金色，二至三名高亮，其余按次要文本。
func _placement_color(placement: int) -> Color:
    if placement == 1:
        return UITheme.color("color-accent")
    if placement <= 3:
        return UITheme.color("color-highlight")
    return UITheme.color("color-text-dim")


func _muted_hint(text: String) -> Label:
    var hint := UIControls.label(text, UITheme.font_size("font-body"))
    hint.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
    return hint


## 当前页面目标玩家的资料；收到其他玩家的旧结果时保持加载态，避免串号。
func _current_profile() -> Dictionary:
    var value = GameStore.profile
    if not (value is Dictionary) or value.is_empty():
        return {}
    var target := GameStore.profile_target
    if target != "" and str(value.get("playerId", "")) != target:
        return {}
    return value


func _on_back_pressed() -> void:
    UINavigation.navigate(self, _return_page)


## Android 系统返回：回到进入个人主页前的页面。
func system_back() -> bool:
    _on_back_pressed()
    return true


## 服务端字段缺失或为空时按 0 处理。
static func _int_of(source: Dictionary, key: String) -> int:
    var value = source.get(key, 0)
    return 0 if value == null else int(value)


static func _float_of(source: Dictionary, key: String) -> float:
    var value = source.get(key, 0.0)
    return 0.0 if value == null else float(value)
