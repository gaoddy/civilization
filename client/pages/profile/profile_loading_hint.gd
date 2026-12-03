class_name ProfileLoadingHint
extends CenterContainer
## 个人主页加载态：资料还没到或收到的不是当前目标玩家时只显示一句提示。


func _init(text: String) -> void:
    name = "ProfileStatusWrap"
    size_flags_horizontal = Control.SIZE_EXPAND_FILL
    var status := UIControls.label(text, UITheme.font_size("font-body"), false)
    status.name = "ProfileStatus"
    UIControls.apply_text_color(status, UITheme.color("color-text-dim"))
    add_child(status)
