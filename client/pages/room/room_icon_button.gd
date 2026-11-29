class_name RoomIconButton
extends Button
## 房间座位格的角标图标按钮：右上角移除成员。
##
## 只发出继承的 `pressed` 信号，不构造业务意图；图标由 `Icons` 绘制，
## 文案与可访问名称由调用方写入 `tooltip_text`。

const ICON_INSET_RATIO := 0.22
const ICON_STROKE := 2.0

var icon_name := ""
## 图标视觉边长；点击区不小于 `UITheme.hit_small()`，图标在点击区内居中。
var visual_side := 0.0


func _init(icon := "remove_member", side := -1) -> void:
    icon_name = icon
    visual_side = float(side if side >= 0 else UITheme.stage_metric("room-seat-kick-size"))
    var hit := maxi(int(visual_side), UITheme.hit_small())
    custom_minimum_size = Vector2(hit, hit)
    size = Vector2(hit, hit)
    text = ""
    focus_mode = Control.FOCUS_ALL
    mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
    _apply_styles()
    mouse_entered.connect(queue_redraw)
    mouse_exited.connect(queue_redraw)
    resized.connect(queue_redraw)


func _draw() -> void:
    var hit := minf(size.x, size.y)
    if hit <= 1.0 or visual_side <= 0.0:
        return
    var icon_side := minf(visual_side, hit)
    var inset := (hit - icon_side) * 0.5 + icon_side * ICON_INSET_RATIO
    var extent := icon_side - icon_side * ICON_INSET_RATIO * 2.0
    Icons.draw(
        self,
        icon_name,
        Rect2(inset, inset, extent, extent),
        _icon_color(),
        ICON_STROKE,
    )


func _icon_color() -> Color:
    if disabled:
        return UITheme.color("color-text-muted")
    if is_hovered():
        return UITheme.color("color-text")
    return UITheme.color("color-text-dim")


## 角标按钮使用透明底的 ghost 外观，圆角取胶囊，点击区即按钮本身。
func _apply_styles() -> void:
    for state in ["normal", "hover", "pressed", "focus", "disabled"]:
        var box := UITheme.button_style("ghost", state)
        box.set_content_margin_all(0)
        box.set_corner_radius_all(UITheme.radius("radius-pill"))
        add_theme_stylebox_override(state, box)
