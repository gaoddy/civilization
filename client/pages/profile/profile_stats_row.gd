class_name ProfileStatsRow
extends HBoxContainer
## 个人主页数据三联：当前积分、历史最高段位与前 4 名比例。
##
## 三格等宽，只承载一个字段；数据格是内部结构，不单独成组件。


func _init() -> void:
    name = "ProfileStats"
    UIControls.set_separation(self, "space-md")


func set_profile(profile: Dictionary) -> void:
    var visible := bool(profile.get("recentVisible", false))
    var ratio := _float_of(profile, "top4Ratio")
    add_child(_tile(
        tr("ui.profile.rating"),
        str(_int_of(profile, "rating")),
        "ProfileRating",
    ))
    add_child(_tile(
        tr("ui.profile.highest_tier"),
        UIWording.tier_text(str(profile.get("highestTier", ""))),
        "ProfileHighestTier",
    ))
    add_child(_tile(
        tr("ui.profile.top4"),
        (
            tr("ui.profile.top4_value") % roundi(ratio * 100.0)
            if visible
            else tr("ui.profile.hidden")
        ),
        "ProfileTop4",
    ))


## 数据格：小标题在上、数值在下；三格等宽，只承载一个字段。
func _tile(caption: String, value: String, node_name: String) -> PanelContainer:
    var tile := UIControls.styled_panel("sunken")
    tile.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    tile.custom_minimum_size = Vector2(0, UITheme.stage_metric("profile-stat-height"))

    var box := UIControls.column("space-2xs")
    box.alignment = BoxContainer.ALIGNMENT_CENTER
    tile.add_child(box)

    var caption_label := UIControls.label(caption, UITheme.font_size("font-caption"))
    UIControls.apply_text_color(caption_label, UITheme.color("color-text-muted"))
    box.add_child(caption_label)

    var value_label := UIControls.label(value, UITheme.font_size("font-display"))
    value_label.name = node_name
    UIControls.apply_text_color(value_label, UITheme.color("color-text"))
    box.add_child(value_label)
    return tile


## 服务端字段缺失或为空时按 0 处理。
static func _int_of(source: Dictionary, key: String) -> int:
    var value = source.get(key, 0)
    return 0 if value == null else int(value)


## 服务端字段缺失或为空时按 0.0 处理。
static func _float_of(source: Dictionary, key: String) -> float:
    var value = source.get(key, 0.0)
    return 0.0 if value == null else float(value)
