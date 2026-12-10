extends Node
## 对局页外观资源包：清单、当前选择与本机持久化。
##
## 只负责对局页视觉资源（氛围图、分区材质、桌面手牌卷轴与 HUD 贴图）的解析与切换；
## 其他页面背景、卡面与头像不随资源包变化。默认包沿用 `client/assets/<平台>/ui/bg/`
## 现有路径，不复制文件；其余包放在 `client/assets/packs/<id>/<平台>/ui/bg/`，
## 缺图按同一平台回退顺序落到默认包。HUD 贴图同理，目录为 `<包>/<平台>/ui/hud/`，
## 成品统一放在 `common/` 下三端共用。
##
## 选择存 `user://settings.cfg` 的 `[appearance] board_pack`，与语言设置共用
## 文件但分节；非法或缺失时回退默认包。

signal pack_changed(pack_id: String)

const SETTINGS_PATH := "user://settings.cfg"
const SETTINGS_SECTION := "appearance"
const SETTINGS_KEY := "board_pack"
## 预览与冒烟用它固定资源包，避免本机保存值影响产物；不写入 settings.cfg。
const ENV_OVERRIDE := "CIVILIZATION_PACK"
const DEFAULT_PACK := "default"
const DEFAULT_ROOT := "res://assets/"
const PACK_ROOT := "res://assets/packs/"
const BG_SUBDIR := "/ui/bg/"
const HUD_SUBDIR := "/ui/hud/"

## 清单顺序即账号页展示顺序；`free` 为 false 的包留给后续付费规划，
## 本轮只有免费包，切换不做解锁校验。
const PACKS := [
	{"id": DEFAULT_PACK, "name_key": "ui.appearance.pack.default", "free": true},
	{"id": "china_ink", "name_key": "ui.appearance.pack.china_ink", "free": true},
	{"id": "china_palace", "name_key": "ui.appearance.pack.china_palace", "free": true},
	{"id": "greece_marble", "name_key": "ui.appearance.pack.greece_marble", "free": true},
]

var _current := DEFAULT_PACK


func _init() -> void:
	_current = _load_saved()


## 当前选中的资源包 id。
func current() -> String:
	return _current


## 切换资源包并持久化；未知 id 与重复选择直接忽略。
func select(pack_id: String) -> void:
	if not has_pack(pack_id) or pack_id == _current:
		return
	_current = pack_id
	_save(pack_id)
	pack_changed.emit(pack_id)


func has_pack(pack_id: String) -> bool:
	return pack_id != "" and _pack(pack_id).get("id", "") == pack_id


## 资源包名称的翻译 key；未知 id 返回空串。
func name_key(pack_id: String) -> String:
	return str(_pack(pack_id).get("name_key", ""))


func is_free(pack_id: String) -> bool:
	return bool(_pack(pack_id).get("free", false))


## 对局页资源：先按当前包查找，包内缺图回退默认包的同一文件名。
func game_asset(file_name: String) -> String:
	return _game_file(BG_SUBDIR, file_name)


## 对局页 HUD 贴图：目录换成 `ui/hud/`，回退规则与 `game_asset` 相同。
func hud_asset(file_name: String) -> String:
	return _game_file(HUD_SUBDIR, file_name)


## 指定包的 HUD 贴图，不受当前选择影响；账号页预览其它包时使用。
func pack_hud_asset(pack_id: String, file_name: String) -> String:
	return _pack_file(pack_id, HUD_SUBDIR, file_name)


## 指定包的对局背景贴图（分区材质、手牌卷轴），不受当前选择影响。
func pack_bg_asset(pack_id: String, file_name: String) -> String:
	return _pack_file(pack_id, BG_SUBDIR, file_name)


## 指定包在某个子目录下的文件，缺图回退默认包；未知 id 按默认包处理。
func _pack_file(pack_id: String, subdir: String, file_name: String) -> String:
	var id := pack_id if has_pack(pack_id) else DEFAULT_PACK
	if id != DEFAULT_PACK:
		var packed := _find_in(id, subdir, file_name)
		if packed != "":
			return packed
	return _find_in(DEFAULT_PACK, subdir, file_name)


func _game_file(subdir: String, file_name: String) -> String:
	if _current != DEFAULT_PACK:
		var packed := _find_in(_current, subdir, file_name)
		if packed != "":
			return packed
	return _find_in(DEFAULT_PACK, subdir, file_name)


## 资源包缩略图：取该包的分区材质，缺图回退默认包；即账号页卡片预览。
func preview_path(pack_id: String) -> String:
	return pack_bg_asset(pack_id, "bg_game_surface.png")


func _find_in(pack_id: String, subdir: String, file_name: String) -> String:
	var base := DEFAULT_ROOT if pack_id == DEFAULT_PACK else PACK_ROOT + pack_id + "/"
	for dir in PageBackgrounds.platform_dirs():
		var path := base + dir + subdir + file_name
		if ResourceLoader.exists(path):
			return path
	return ""


func _pack(pack_id: String) -> Dictionary:
	for pack: Dictionary in PACKS:
		if str(pack.get("id", "")) == pack_id:
			return pack
	return {}


func _load_saved() -> String:
	var override := OS.get_environment(ENV_OVERRIDE)
	if has_pack(override):
		return override
	var config := ConfigFile.new()
	if config.load(SETTINGS_PATH) != OK:
		return DEFAULT_PACK
	var pack_id := str(config.get_value(SETTINGS_SECTION, SETTINGS_KEY, ""))
	return pack_id if has_pack(pack_id) else DEFAULT_PACK


func _save(pack_id: String) -> void:
	var config := ConfigFile.new()
	config.load(SETTINGS_PATH)
	config.set_value(SETTINGS_SECTION, SETTINGS_KEY, pack_id)
	var err := config.save(SETTINGS_PATH)
	if err != OK:
		push_warning("资源包选择保存失败：%s" % err)
