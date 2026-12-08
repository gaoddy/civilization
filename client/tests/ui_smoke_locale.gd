extends Node
## 语言切换夹具：系统语言映射、英文文案与内容回退。
##
## 内容文本（卡名等）不在界面翻译范围内，英文界面必须回退到简体中文。

var _failures := 0


func _ready() -> void:
    _check(Locale.locale_for_system("zh_Hans_CN") == "zh-Hans", "中文系统")
    _check(Locale.locale_for_system("zh-Hant_TW") == "zh-Hans", "中文系统回落简体")
    _check(Locale.locale_for_system("en_US") == "en", "英文系统")
    _check(Locale.locale_for_system("ja_JP") == "en", "其他语言回落英文")

    TranslationServer.set_locale("en")
    _check(UIWording.error_text("ROOM_NOT_FOUND") == "Room not found", "英文错误文案")
    _check(CardDB.era_name(5) == "Industrial", "英文时代名")
    _check(
        TranslationServer.translate("card.adam-smith.name") == "亚当·斯密",
        "内容回退中文"
    )

    TranslationServer.set_locale("zh-Hans")
    _check(UIWording.error_text("ROOM_NOT_FOUND") == "房间不存在", "中文恢复")
    _check(CardDB.era_name(5) == "工业", "中文时代名恢复")
    if _failures > 0:
        get_tree().quit(1)
        return
    print("UI_SMOKE_OK")
    get_tree().quit(0)


func _check(ok: bool, label: String) -> void:
    if not ok:
        push_error("LOCALE_SMOKE_FAIL: " + label)
        _failures += 1
