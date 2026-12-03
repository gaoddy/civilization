class_name ResultActions
extends HBoxContainer
## 结算页底部操作栏：固定「确定」入口，点击只发信号，导航由页面决定。


signal confirm_pressed


func _init() -> void:
    name = "ResultActions"
    UIControls.set_separation(self, "space-md-plus")
    var confirm := UIControls.button(tr("ui.result.confirm"))
    confirm.name = "ConfirmButton"
    confirm.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    confirm.pressed.connect(func() -> void: confirm_pressed.emit())
    add_child(confirm)
