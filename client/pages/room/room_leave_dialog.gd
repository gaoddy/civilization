class_name RoomLeaveDialog
extends ConfirmationDialog
## 离开房间的二次确认：只负责文案与节点名，确认结果仍由页面处理。


func _init() -> void:
    name = "LeaveConfirm"
    title = tr("ui.room.leave")
    dialog_text = tr("ui.room.leave_confirm")
    ok_button_text = tr("ui.room.leave_confirm_action")
    cancel_button_text = tr("ui.lobby.close")
