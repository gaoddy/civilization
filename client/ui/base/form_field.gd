class_name FormField
extends VBoxContainer
## 通用表单行：标题 + 输入框；输入框由调用方读取，组件不持有业务状态。

var edit: LineEdit


func _init(title := "", value := "") -> void:
    add_child(UIControls.label(title, UITheme.font_size("font-body")))
    edit = UIControls.line_edit()
    edit.text = value
    add_child(edit)
