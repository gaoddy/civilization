extends Node
## 资源包夹具：清单、切换持久化、对局页解析与缺图回退。
##
## 会临时改写 `user://settings.cfg`，结束后恢复原内容；不改其他页面背景的解析。

const SETTINGS_PATH := "user://settings.cfg"
const PACK_IDS := ["china_ink", "china_palace", "greece_marble"]
## HUD 贴图放在包的 `common/ui/hud/`，三端共用同一组文件。
const HUD_FILES := [
	"river_band.png",
	"turn_plate.png",
	"gold_plate.png",
	"countdown_plate.png",
	"frame.png",
	"coin_icon.png",
	"icon_upgrade.png",
	"icon_reroll.png",
	"icon_freeze.png",
	"aim_arrow.png",
	"aim_target_frame.png",
	"digits.png",
	"digits.fnt",
	"shop_region.png",
	"board_region.png",
	"aim_marks.json",
]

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
	_check_hud_resolution()
	_check_aim_style()
	_check_persistence()
	_check_page_backgrounds()
	_check_preview_composition()
	ScreenProfile.set_device_for_test(original_device)
	_restore_settings()
	if _failures > 0:
		get_tree().quit(1)
		return
	print("UI_SMOKE_OK")
	get_tree().quit(0)


## 清单：默认包与三个风格包都在，名称 key 与免费标记齐全，未知 id 不认。
func _check_manifest() -> void:
	_check(Appearance.has_pack("default"), "默认资源包应在清单中")
	for pack_id: String in PACK_IDS:
		_check(Appearance.has_pack(pack_id), "%s 资源包应在清单中" % pack_id)
		_check(Appearance.name_key(pack_id) != "", "%s 包应有名称 key" % pack_id)
		_check(Appearance.is_free(pack_id), "%s 包应为免费包" % pack_id)
	_check(not Appearance.has_pack("nope"), "未知资源包不应在清单中")
	_check(Appearance.name_key("default") != "", "默认包应有名称 key")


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
		_check(
			Appearance.game_asset("bg_hand_scroll.png")
			== "res://assets/common/ui/bg/bg_hand_scroll.png",
			"%s 档位默认包手牌卷轴应落在 common 目录" % kind,
		)


## 非默认包：三端资源存在时解析到包内目录；缺图回退默认包。
func _check_pack_resolution() -> void:
	for pack_id: String in PACK_IDS:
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
			var scroll := "res://assets/packs/%s/common/ui/bg/bg_hand_scroll.png" % pack_id
			_check(ResourceLoader.exists(scroll), "%s 包手牌卷轴应存在" % pack_id)
			_check(
				Appearance.game_asset("bg_hand_scroll.png") == scroll,
				"%s 包 %s 档位应解析到包内手牌卷轴" % [pack_id, kind],
			)
			_check(
				Appearance.pack_bg_asset(pack_id, "bg_game_surface.png") == packed,
				"%s 包按 id 应解析到分区材质" % pack_id,
			)
			_check(
				Appearance.pack_bg_asset(pack_id, "bg_hand_scroll.png") == scroll,
				"%s 包按 id 应解析到手牌卷轴" % pack_id,
			)
		_check(Appearance.preview_path(pack_id) != "", "%s 包缩略图应可解析" % pack_id)
	# 包内没有的文件仍回退默认包，不返回空串。
	Appearance.select("default")
	_check(
		Appearance.game_asset("bg_missing.png") == "",
		"默认包也没有的文件应返回空串",
	)
	_check(
		Appearance.pack_bg_asset("nope", "bg_game_surface.png") == Appearance.preview_path("default"),
		"未知包按 id 取图应回退默认包",
	)


## HUD 贴图：默认包落 `assets/common/ui/hud/`，风格包落包内 `common/ui/hud/`，三档一致。
func _check_hud_resolution() -> void:
	Appearance.select("default")
	for kind: String in ["desktop", "tablet", "phone"]:
		ScreenProfile.set_device_for_test(kind)
		for file_name: String in HUD_FILES:
			var expected := "res://assets/common/ui/hud/%s" % file_name
			_check(ResourceLoader.exists(expected), "默认包 %s 应存在" % file_name)
			_check(
				Appearance.hud_asset(file_name) == expected,
				"%s 档位默认包 HUD 应落 common 目录：%s" % [kind, file_name],
			)
	for pack_id: String in PACK_IDS:
		Appearance.select(pack_id)
		for kind: String in ["desktop", "tablet", "phone"]:
			ScreenProfile.set_device_for_test(kind)
			for file_name: String in HUD_FILES:
				var expected := "res://assets/packs/%s/common/ui/hud/%s" % [pack_id, file_name]
				_check(ResourceLoader.exists(expected), "%s 包 %s 应存在" % [pack_id, file_name])
				_check(
					Appearance.hud_asset(file_name) == expected,
					"%s 包 %s 档位应解析到包内 HUD：%s" % [pack_id, kind, file_name],
				)
		var fnt := FileAccess.get_file_as_string(
			Appearance.pack_hud_asset(pack_id, "digits.fnt")
		)
		_check(
			fnt.contains("size=163") and fnt.contains("lineHeight=163"),
			"%s 包数字字号应归一为 163" % pack_id,
		)
	Appearance.select("default")
	_check(Appearance.hud_asset("hud_missing.png") == "", "默认包也没有的 HUD 应返回空串")


## 角标参数：四包都能解析，缺字段回退默认，越界值夹紧，三种模式权重不同且可复现。
func _check_aim_style() -> void:
	var defaults := AimMarkStyle.parse({})
	_check(str(defaults["mode"]) == AimMarkStyle.MODE_STATIC, "缺省角标参数应为静态模式")
	_check(
		is_equal_approx(float(defaults["alpha_min"]), 0.62),
		"缺省角标透明度应保持接入前的 0.62",
	)
	_check(
		str(AimMarkStyle.parse({"mode": "nope"})["mode"]) == AimMarkStyle.MODE_STATIC,
		"未知角标模式应回退静态",
	)
	_check(
		str(AimMarkStyle.parse("bad")["mode"]) == AimMarkStyle.MODE_STATIC,
		"非字典角标数据应回退静态",
	)
	var clamped := AimMarkStyle.parse({"period": -5.0, "alpha_min": 3.0, "alpha_max": -1.0})
	_check(float(clamped["period"]) >= 0.2, "角标周期应夹到有效区间")
	_check(
		float(clamped["alpha_min"]) <= float(clamped["alpha_max"]),
		"角标透明度下限不应高于上限",
	)
	for pack_id: String in ["default"] + PACK_IDS:
		var style := AimMarkStyle.for_pack(pack_id)
		_check(AimMarkStyle.MODES.has(str(style["mode"])), "%s 包角标模式应合法" % pack_id)
		for mode: String in AimMarkStyle.MODES:
			style["mode"] = mode
			var weights := AimMarkStyle.weights(style, 0.37)
			_check(
				weights.size() == AimMarkStyle.CORNER_COUNT,
				"%s 包 %s 应输出四角权重" % [pack_id, mode],
			)
			for weight: float in weights:
				_check(
					weight >= 0.0 and weight <= 1.0,
					"%s 包 %s 权重应在 0..1" % [pack_id, mode],
				)
	var sample := AimMarkStyle.parse({"mode": "breath"})
	var breath := AimMarkStyle.weights(sample, 0.23)
	sample["mode"] = AimMarkStyle.MODE_SEQUENCE
	var sequence := AimMarkStyle.weights(sample, 0.23)
	sample["mode"] = AimMarkStyle.MODE_SWEEP
	var sweep := AimMarkStyle.weights(sample, 0.23)
	_check(breath != sequence and sequence != sweep, "三种角标模式应产生不同权重")
	_check(
		AimMarkStyle.weights(AimMarkStyle.parse({"mode": "sequence"}), 0.5)
		== AimMarkStyle.weights(AimMarkStyle.parse({"mode": "sequence"}), 0.5),
		"同一时刻的角标权重应可复现",
	)


## 切换持久化：写入 settings.cfg；未知 id 忽略；可切回默认包。
func _check_persistence() -> void:
	Appearance.select("greece_marble")
	var config := ConfigFile.new()
	_check(config.load(SETTINGS_PATH) == OK, "settings.cfg 应可读取")
	_check(
		str(config.get_value("appearance", "board_pack", "")) == "greece_marble",
		"选择应写入 settings.cfg",
	)
	Appearance.select("nope")
	_check(Appearance.current() == "greece_marble", "未知包不应改变当前选择")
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


## 对局页预览：四个包都能按自身素材合成，结构完整。
func _check_preview_composition() -> void:
	for pack_id: String in [Appearance.DEFAULT_PACK] + PACK_IDS:
		var page := AccountGamePreview.new(pack_id)
		var surface := page.find_child("PreviewSurface", true, false) as TextureRect
		_check(surface != null and surface.texture != null, "%s 包预览应有分区材质" % pack_id)
		if surface != null and surface.texture != null:
			_check(
				surface.texture.resource_path == Appearance.preview_path(pack_id),
				"%s 包预览分区材质应按包取图" % pack_id,
			)
		_check(
			page.find_children("PreviewSeat_*", "", true, false).size() == 8,
			"%s 包预览应有 8 个座位框" % pack_id,
		)
		var river := page.find_child("PreviewRiver", true, false)
		_check(river != null, "%s 包预览应有河道" % pack_id)
		var scroll := page.find_child("PreviewHandScroll", true, false)
		_check(scroll != null, "%s 包预览应有手牌卷轴" % pack_id)
		page.free()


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
