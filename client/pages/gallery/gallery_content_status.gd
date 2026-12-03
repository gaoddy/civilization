class_name GalleryContentStatus
extends CenterContainer
## 图鉴内容加载 / 失败提示：居中说明与失败重试入口。
##
## 只按页面传入的状态展示；重试只发信号，数据请求由页面转接。


signal retry_requested

var _label: Label
var _retry: Button


func _init() -> void:
    name = "GalleryContentStatus"
    set_anchors_preset(Control.PRESET_FULL_RECT)
    mouse_filter = Control.MOUSE_FILTER_IGNORE

    var status := UIControls.column("space-md")
    status.name = "GalleryContentColumn"
    status.alignment = BoxContainer.ALIGNMENT_CENTER
    add_child(status)

    _label = UIControls.label("", UITheme.font_size("font-body"), false)
    _label.name = "GalleryContentLabel"
    _label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
    UIControls.apply_text_color(_label, UITheme.color("color-text-dim"))
    status.add_child(_label)

    _retry = UIControls.styled_button(
        tr("ui.content.retry"), "primary", UITheme.stage_metric("action-button-height")
    )
    _retry.name = "GalleryContentRetry"
    _retry.pressed.connect(func() -> void: retry_requested.emit())
    status.add_child(_retry)


## loaded 时整块隐藏；未加载时按失败与否切换文案，只有失败才显示重试。
func set_state(loaded: bool, failed: bool) -> void:
    visible = not loaded
    if loaded:
        return
    _label.text = tr("ui.content.failed") if failed else tr("ui.content.loading")
    _retry.visible = failed
