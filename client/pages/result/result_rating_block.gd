class_name ResultRatingBlock
extends VBoxContainer
## 天梯结算积分块：积分变化、段位前后与晋级/降级提示。
##
## 房间局的积分字段为 null，调用方不创建本组件；所有数值取服务端下发值。

## 段位顺序，只用于判断晋级/降级方向；段位区间本身由服务端配置决定。
const TIER_ORDER := [
    "apprentice", "bronze", "silver", "gold", "platinum", "diamond", "master", "grandmaster",
]


func _init(delta: int, after: int, tier_before: String, tier_after: String) -> void:
    name = "RatingBlock"
    UIControls.set_separation(self, "space-sm")
    add_child(UIControls.label(tr("ui.result.rating_title"), UITheme.font_size("font-title-xl")))

    var signed_delta := ("+" if delta >= 0 else "") + str(delta)
    var delta_row := UIControls.label(
        tr("ui.result.rating_delta") % [signed_delta, after],
        UITheme.font_size("font-title-lg"),
    )
    delta_row.name = "RatingDelta"
    add_child(delta_row)

    if tier_before == "" or tier_after == "":
        return
    var tier_row := UIControls.label(
        tr("ui.result.tier_change") % [
            UIWording.tier_text(tier_before), UIWording.tier_text(tier_after)
        ],
        UITheme.font_size("font-title"),
    )
    tier_row.name = "TierChange"
    add_child(tier_row)
    var direction := _tier_direction(tier_before, tier_after)
    if direction == "":
        return
    var hint := UIControls.label(tr(direction), UITheme.font_size("font-title"))
    hint.name = "TierTrend"
    UIControls.apply_text_color(hint, UITheme.color("color-highlight"))
    add_child(hint)


## 段位方向：升序表内前后比较；不在表内或同级返回空串。
static func _tier_direction(before: String, after: String) -> String:
    var before_index := TIER_ORDER.find(before)
    var after_index := TIER_ORDER.find(after)
    if before_index < 0 or after_index < 0 or before_index == after_index:
        return ""
    return "ui.result.promoted" if after_index > before_index else "ui.result.demoted"
