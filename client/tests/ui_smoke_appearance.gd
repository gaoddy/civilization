extends Node
## 资源包夹具：清单、切换持久化、对局页解析与缺图回退。
##
## 会临时改写 `user://settings.cfg`，结束后恢复原内容；不改其他页面背景的解析。

const SETTINGS_PATH := "user://settings.cfg"

var _failures := 0
var _original_settings := ""
var _had_settings := false


func _ready() -> void:
	_had_settings = FileAccess.file_exists(SETTINGS_PATH)
	_original_settings = _read_settings()
	var original_device := ScreenProfile.device_kind()
	_check_manifest()
	_check_default_resolution()
	_check_pack_resolution()
	_check_persistence()
	_check_page_backgrounds()
	ScreenProfile.set_device_for_test(original_device)
	_restore_settings()
	if _failures > 0:
		get_tree().quit(1)
		return
	print("UI_SMOKE_OK")
	get_tree().quit(0)


## 清单：默认包与中国风包都在，名称 key 与免费标记齐全，未知 id 不认。
func _check_manifest() -> void:
	_check(Appearance.has_pack("default"), "默认资源包应在清单中")
	_check(Appearance.has_pack("china_ink"), "水墨资源包应在清单中")
	_check(Appearance.has_pack("china_palace"), "宫阙资源包应在清单中")
	_check(not Appearance.has_pack("nope"), "未知资源包不应在清单中")
	_check(Appearance.name_key("default") != "", "默认包应有名称 key")
	_check(Appearance.name_key("china_ink") != "", "水墨包应有名称 key")
	_check(Appearance.name_key("china_palace") != "", "宫阙包应有名称 key")
	_check(Appearance.is_free("china_ink"), "水墨包应为免费包")
	_check(Appearance.is_free("china_palace"), "宫阙包应为免费包")


## 默认包：三档设备都落到现有平台目录，文件名不变。
func _check_default_resolution() -> void:
	Appearance.select("default")
	for kind: String in ["desktop", "tablet", "phone"]:
		ScreenProfile.set_device_for_test(kind)
		_check(
			Appearance.game_asset("bg_game.png") == _expected("bg_game.png"),
			"%s 档位默认包氛围图应落在平台目录" % kind,
		)
		_check(
			Appearance.game_asset("bg_game_surface.png") == _expected("bg_game_surface.png"),
			"%s 档位默认包分区材质应落在平台目录" % kind,
		)


## 非默认包：三端资源存在时解析到包内目录；缺图回退默认包。
func _check_pack_resolution() -> void:
	for pack_id: String in ["china_ink", "china_palace"]:
		Appearance.select(pack_id)
		for kind: String in ["desktop", "tablet", "phone"]:
			ScreenProfile.set_device_for_test(kind)
			var dir := _dir_for(kind)
			var packed := "res://assets/packs/%s/%s/ui/bg/bg_game_surface.png" % [pack_id, dir]
			_check(ResourceLoader.exists(packed), "%s 包 %s 档位分区材质应存在" % [pack_id, kind])
			_check(
				Appearance.game_asset("bg_game_surface.png") == packed,
				"%s 包 %s 档位应解析到包内分区材质" % [pack_id, kind],
			)
			var packed_bg := "res://assets/packs/%s/%s/ui/bg/bg_game.png" % [pack_id, dir]
			_check(ResourceLoader.exists(packed_bg), "%s 包 %s 档位氛围图应存在" % [pack_id, kind])
		_check(Appearance.preview_path(pack_id) != "", "%s 包缩略图应可解析" % pack_id)
	# 包内没有的文件仍回退默认包，不返回空串。
	Appearance.select("default")
	_check(
		Appearance.game_asset("bg_missing.png") == "",
		"默认包也没有的文件应返回空串",
	)


## 切换持久化：写入 settings.cfg；未知 id 忽略；可切回默认包。
func _check_persistence() -> void:
	Appearance.select("china_ink")
	var config := ConfigFile.new()
	_check(config.load(SETTINGS_PATH) == OK, "settings.cfg 应可读取")
	_check(
		str(config.get_value("appearance", "board_pack", "")) == "china_ink",
		"选择应写入 settings.cfg",
	)
	Appearance.select("nope")
	_check(Appearance.current() == "china_ink", "未知包不应改变当前选择")
	Appearance.select("default")
	_check(Appearance.current() == "default", "应可切回默认包")


## 页面背景：对局页走资源包解析，其余页面固定读平台目录。
func _check_page_backgrounds() -> void:
	Appearance.select("default")
	for kind: String in ["desktop", "tablet", "phone"]:
		ScreenProfile.set_device_for_test(kind)
		_check(PageBackgrounds.ambient("game") != "", "%s 档位对局页应有氛围图" % kind)
		_check(PageBackgrounds.surface("game") != "", "%s 档位对局页应有分区材质" % kind)
		_check(
			PageBackgrounds.ambient("lobby") == _expected("bg_lobby.png"),
			"%s 档位大厅背景不应受资源包影响" % kind,
		)


## 当前档位下默认包的目标路径；phone 与 tablet 的回退在资源齐全时不会触发。
func _expected(file_name: String) -> String:
	return "res://assets/%s/ui/bg/%s" % [_dir_for(ScreenProfile.device_kind()), file_name]


## 设备档位到资源目录：phone 取 phone/，tablet 取 pad/，其余取 desktop/。
func _dir_for(kind: String) -> String:
	match kind:
		ScreenProfile.DEVICE_PHONE:
			return "phone"
		ScreenProfile.DEVICE_TABLET:
			return "pad"
		_:
			return "desktop"


func _read_settings() -> String:
	var file := FileAccess.open(SETTINGS_PATH, FileAccess.READ)
	if file == null:
		return ""
	return file.get_as_text()


## 恢复测试前的 settings.cfg：原本不存在时删除，避免留下测试值。
func _restore_settings() -> void:
	if not _had_settings:
		DirAccess.remove_absolute(ProjectSettings.globalize_path(SETTINGS_PATH))
		return
	var file := FileAccess.open(SETTINGS_PATH, FileAccess.WRITE)
	if file == null:
		return
	file.store_string(_original_settings)


func _check(ok: bool, label: String) -> void:
	if not ok:
		push_error("APPEARANCE_SMOKE_FAIL: " + label)
		_failures += 1
