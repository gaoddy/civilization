class_name RoomStatusIcon
extends Control
## 房间座位格左上角的准备状态图标：已准备为绿色圆章对勾，未准备为灰色圆章时钟。
##
## 只做呈现，由座位格按 `ready` 传入；悬停提示给出「已准备 / 未准备」，不接收点击。

const ICON_STROKE := 1.8
const ICON_INSET_RATIO := 0.22
const BACKGROUND_ALPHA := 0.16
const UNREADY_BACKGROUND_ALPHA := 0.9

var ready_state := false


func setup(value: bool, side := -1) -> void:
    ready_state = value
    var resolved := side if side >= 0 else UITheme.stage_metric("room-seat-status-size")
    custom_minimum_size = Vector2(resolved, resolved)
    size = Vector2(resolved, resolved)
    tooltip_text = tr("ui.room.seat_ready") if ready_state else tr("ui.room.seat_unready")
    mouse_filter = Control.MOUSE_FILTER_PASS
    queue_redraw()


func _draw() -> void:
    var diameter := minf(size.x, size.y)
    if diameter <= 1.0:
        return
    var tint := UITheme.color("color-success") if ready_state else UITheme.color("color-text-muted")
    var background := tint
    background.a = BACKGROUND_ALPHA
    if not ready_state:
        background = UITheme.color("color-surface-sunken")
        background.a = UNREADY_BACKGROUND_ALPHA
    draw_circle(size * 0.5, diameter * 0.5, background)
    var inset := diameter * ICON_INSET_RATIO
    var extent := diameter - inset * 2.0
    Icons.draw(
        self,
        "check" if ready_state else "pending",
        Rect2(inset, inset, extent, extent),
        tint,
        ICON_STROKE,
    )
