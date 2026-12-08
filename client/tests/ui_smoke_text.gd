extends Node
## 文本表内容夹具：下方中文值断言校验文本表与取词接口，不是界面文案断言。

var _failures := 0


func _ready() -> void:
    _check_font_coverage()
    _check(CardDB.display_name("adam-smith") == "亚当·斯密", "卡名")
    _check(CardDB.display_name("seedling") == "幼苗", "衍生物卡名")
    _check(CardDB.display_text("adam-smith").contains("成长"), "技能文本")
    _check(
        CardDB.display_text("windmill").contains("回合开始时获得 +0/+1"),
        "普通技能文本"
    )
    _check(
        CardDB.display_text("windmill", true).contains("回合开始时获得 +0/+2"),
        "金色技能文本翻倍"
    )
    _check(
        CardDB.display_text("dengue-virus", true).contains("达到 3 层"),
        "金色文案阈值不翻倍"
    )
    _check(
        CardDB.display_text("alan-turing", true) == CardDB.display_text("alan-turing"),
        "无金色文案时回落普通文案"
    )
    _check(CardDB.era_name(5) == "工业", "时代名")
    _check(UIWording.enum_text("playstyle", "mammal") == "哺乳纲", "玩法名")
    _check(CardDB.playstyle_name("neutral") == "中立", "CardDB 玩法名")
    _check(UIWording.enum_text("taxon", "felidae") == "猫科", "分类名")
    _check(CardDB.taxon_name("hominidae") == "人科", "CardDB 分类名")
    _check(CardDB.taxon_path("felidae") == ["动物界", "脊索动物门", "哺乳纲", "食肉目", "猫科"], "分类路径")
    _check(CardDB.taxon_path("").is_empty(), "空分类路径")
    _check(CardDB.taxon_path("does-not-exist").is_empty(), "未知分类路径")
    _check(UIWording.enum_text("evolve", "divine_shield") == "护盾", "进化选项")
    _check(UIWording.error_text("ROOM_NOT_FOUND") == "房间不存在", "错误码文案")
    _check(UIWording.error_text_by_id("error.AUTH_FAILED.invalid_code") == "短信验证码错误", "错误详情")
    _check(UIWording.error_text_by_id("error.DOES_NOT_EXIST") == "", "缺键回退为空串")
    if _failures > 0:
        get_tree().quit(1)
        return
    print("UI_SMOKE_OK")
    get_tree().quit(0)


func _check_font_coverage() -> void:
    # 内置子集必须覆盖文本表全部字符：iOS 不依赖系统字体回退。
    var font: Font = ThemeDB.get_default_theme().default_font
    _check(font != null, "默认主题字体")
    if font == null:
        return
    var tables := _text_tables()
    _check(tables != "", "文本表可读")
    var missing := ""
    for index in tables.length():
        var code := tables.unicode_at(index)
        if code < 0x20:
            continue
        if not font.has_char(code) and not missing.contains(tables[index]):
            missing += tables[index]
    _check(missing == "", "默认字体缺字：" + missing)


## 合并全部语言文本表：英文只增加 ASCII，中文表决定 CJK 字符集。
func _text_tables() -> String:
    var merged := ""
    var dir := DirAccess.open("res://text")
    if dir == null:
        return merged
    for name in dir.get_files():
        if name.ends_with(".csv"):
            merged += FileAccess.get_file_as_string("res://text/" + name)
    return merged


func _check(ok: bool, label: String) -> void:
    if not ok:
        push_error("TEXT_SMOKE_FAIL: " + label)
        _failures += 1
