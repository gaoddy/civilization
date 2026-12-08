extends Node
## 界面语言：初始语言解析、本机持久化与运行时切换。
##
## canonical code 使用 BCP 47（`zh-Hans` / `en`）；Godot 内部会标准化为 `zh_Hans`。
## 只负责语言本身，不构建控件，也不读取页面状态。

const SUPPORTED := ["zh-Hans", "en"]
const DEFAULT_CODE := "zh-Hans"
const SETTINGS_PATH := "user://settings.cfg"
const SETTINGS_SECTION := "locale"
const SETTINGS_KEY := "code"
## 测试、预览、线框与冒烟用它固定语言，避免本机保存值影响产物。
const ENV_OVERRIDE := "CIVILIZATION_LOCALE"

var _current := DEFAULT_CODE


func _init() -> void:
    _apply(resolve_initial())


## 当前界面语言，返回本模块的 canonical code，而不是 Godot 标准化后的写法。
func current() -> String:
    return _current


## 切换语言并刷新当前页面；同一语言不重复刷新。
func select(code: String) -> void:
    if not is_supported(code) or code == _current:
        return
    _apply(code)
    _save(code)
    var tree := get_tree()
    if tree != null:
        tree.reload_current_scene()


## 初始语言优先级：测试环境变量 → 本机保存值 → 系统语言。
func resolve_initial() -> String:
    var override := OS.get_environment(ENV_OVERRIDE)
    if is_supported(override):
        return override
    var saved := _load_saved()
    if saved != "":
        return saved
    return locale_for_system(OS.get_locale())


## 系统语言到界面语言的映射：中文用简体中文，其余语言用英文。
static func locale_for_system(raw: String) -> String:
    var language := raw.to_lower().replace("-", "_").split("_")[0]
    return "zh-Hans" if language == "zh" else "en"


static func is_supported(code: String) -> bool:
    return SUPPORTED.has(code)


func _apply(code: String) -> void:
    _current = code
    TranslationServer.set_locale(code)


func _load_saved() -> String:
    var config := ConfigFile.new()
    if config.load(SETTINGS_PATH) != OK:
        return ""
    var code := str(config.get_value(SETTINGS_SECTION, SETTINGS_KEY, ""))
    return code if is_supported(code) else ""


func _save(code: String) -> void:
    var config := ConfigFile.new()
    config.load(SETTINGS_PATH)
    config.set_value(SETTINGS_SECTION, SETTINGS_KEY, code)
    var err := config.save(SETTINGS_PATH)
    if err != OK:
        push_warning("语言选择保存失败：%s" % err)
