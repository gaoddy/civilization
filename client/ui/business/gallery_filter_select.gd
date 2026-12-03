class_name GalleryFilterSelect
extends ToolbarButton
## 图鉴筛选触发器：显示「维度 · 当前值」，点击由页面打开筛选面板。
##
## 只呈现当前值与激活态，不保存筛选条件；条目、计数与选中项由页面给出。
## 外观与高度全部沿用方角工具按钮，不再单独复制定高与样式。

var _dimension := ""


## `node_name` 为节点名；`dimension` 是维度名，例如「时代」。
func _init(node_name: String, dimension: String) -> void:
    super("", "neutral")
    name = node_name
    _dimension = dimension
    _refresh("", false)


## `value` 为当前筛选展示名；`active` 表示已选非「全部」的筛选项。
func set_state(value: String, active: bool) -> void:
    _refresh(value, active)


func _refresh(value: String, active: bool) -> void:
    text = "%s · %s ▾" % [_dimension, value]
    var font_color := UITheme.color("color-accent" if active else "color-text")
    add_theme_color_override("font_color", font_color)
    add_theme_color_override("font_hover_color", UITheme.color("color-accent"))
    add_theme_color_override("font_pressed_color", UITheme.color("color-accent"))
    add_theme_color_override("font_focus_color", font_color)
