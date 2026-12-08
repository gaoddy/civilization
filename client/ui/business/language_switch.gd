class_name LanguageSwitch
extends HBoxContainer
## 界面语言二选一：中文 / English。
##
## 只展示当前选择并发信号，不读写设置；切换与刷新由页面调用 `Locale` 完成。

signal locale_selected(code: String)

const OPTIONS := ["zh-Hans", "en"]


func _init(active: String) -> void:
    name = "LanguageSwitch"
    UIControls.set_separation(self, "space-sm")
    for index in OPTIONS.size():
        var code: String = OPTIONS[index]
        var button := UIControls.styled_button(
            tr("ui.language.%s" % code),
            "primary" if code == active else "default",
        )
        button.name = "LocaleOption%d" % index
        button.pressed.connect(func() -> void: locale_selected.emit(code))
        add_child(button)
