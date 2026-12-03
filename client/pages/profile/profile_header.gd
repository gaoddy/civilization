class_name ProfileHeader
extends Control
## 个人主页页头：标题绝对居中，返回按钮贴右，与排行榜页头保持同一布局。
##
## 只发 `back_requested`；返回目标由页面决定。


signal back_requested


func _init(title_text := "", back_text := "") -> void:
    name = "ProfileHeader"
    custom_minimum_size = Vector2(0, UITheme.pill_button_height())

    var title_center := CenterContainer.new()
    title_center.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
    title_center.mouse_filter = Control.MOUSE_FILTER_IGNORE
    add_child(title_center)
    var title := UIControls.label(title_text, UITheme.font_size("font-hero"), false)
    title.name = "ProfileTitle"
    title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
    title.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
    title_center.add_child(title)
    # 头部高度跟随标题行高与工具按钮的较大者，标题文字与返回按钮垂直对齐。
    custom_minimum_size.y = maxi(
        UITheme.pill_button_height(), int(title.get_combined_minimum_size().y)
    )

    var right_bar := UIControls.row()
    right_bar.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
    right_bar.alignment = BoxContainer.ALIGNMENT_END
    right_bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
    add_child(right_bar)
    var back := UIControls.back_button(back_text)
    back.size_flags_vertical = Control.SIZE_SHRINK_CENTER
    back.pressed.connect(func() -> void: back_requested.emit())
    right_bar.add_child(back)
