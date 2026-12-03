class_name ProfileRecentCard
extends PanelContainer
## 个人主页最近战绩卡：标题与局数、不可见 / 空态提示，或逐行战绩。
##
## 可见性与最近 10 局截断都由服务端决定；组件只搬运字段与格式化展示。
## 单局行是内部结构，不单独成组件。

func _init() -> void:
    name = "ProfileRecentCard"
    UIControls.apply_panel_style(self, "raised")
    size_flags_vertical = Control.SIZE_EXPAND_FILL


func set_profile(profile: Dictionary) -> void:
    var box := UIControls.column("space-md")
    add_child(box)

    var visible := bool(profile.get("recentVisible", false))
    var recent = profile.get("recent", [])
    var recent_list: Array = recent if recent is Array else []

    var header := UIControls.row("space-md")
    box.add_child(header)
    header.add_child(UIControls.label(
        tr("ui.profile.recent_title"),
        UITheme.font_size("font-title-xl"),
        false,
    ))
    header.add_child(UIControls.spacer())
    if visible and not recent_list.is_empty():
        var count := UIControls.label(
            tr("ui.profile.recent_count") % recent_list.size(),
            UITheme.font_size("font-caption"),
            false,
        )
        count.name = "ProfileRecentCount"
        UIControls.apply_text_color(count, UITheme.color("color-text-muted"))
        header.add_child(count)

    if not visible:
        box.add_child(_muted_hint(tr("ui.profile.recent_hidden")))
        return
    if recent_list.is_empty():
        box.add_child(_muted_hint(tr("ui.profile.empty_recent")))
        return

    var rows := UIControls.column("space-sm")
    rows.name = "ProfileRecent"
    box.add_child(rows)
    for entry in recent_list:
        if entry is Dictionary:
            rows.add_child(_row(entry))


## 单局战绩：名次在左，积分变化与结算后积分按固定列宽右对齐，逐行可扫。
func _row(entry: Dictionary) -> PanelContainer:
    var row := UIControls.styled_panel("row")
    row.name = "ProfileRecentRow"

    var line := UIControls.row("space-md")
    row.add_child(line)

    var placement := _int_of(entry, "placement")
    var placement_label := UIControls.label(
        tr("ui.profile.recent_placement") % placement, UITheme.font_size("font-title")
    )
    placement_label.name = "Placement"
    placement_label.custom_minimum_size.x = UITheme.stage_metric("profile-placement-width")
    UIControls.apply_text_color(placement_label, _placement_color(placement))
    line.add_child(placement_label)

    line.add_child(UIControls.spacer())

    var delta := _int_of(entry, "ratingDelta")
    var signed_delta := ("+" if delta >= 0 else "") + str(delta)
    var delta_label := UIControls.label(
        tr("ui.profile.recent_delta") % signed_delta, UITheme.font_size("font-title")
    )
    delta_label.name = "Delta"
    delta_label.custom_minimum_size.x = UITheme.stage_metric("profile-delta-width")
    delta_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
    UIControls.apply_text_color(
        delta_label, UITheme.color("color-success" if delta >= 0 else "color-danger")
    )
    line.add_child(delta_label)

    var after_label := UIControls.label(
        tr("ui.profile.recent_after") % _int_of(entry, "ratingAfter"),
        UITheme.font_size("font-title"),
    )
    after_label.name = "After"
    after_label.custom_minimum_size.x = UITheme.stage_metric("profile-after-width")
    after_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
    UIControls.apply_text_color(after_label, UITheme.color("color-text-dim"))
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
    UIControls.apply_text_color(hint, UITheme.color("color-text-muted"))
    return hint


## 服务端字段缺失或为空时按 0 处理。
static func _int_of(source: Dictionary, key: String) -> int:
    var value = source.get(key, 0)
    return 0 if value == null else int(value)
