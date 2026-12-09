class_name PageBackgrounds
extends RefCounted
## 页面背景图：按设备分组从 client/assets/<平台>/ui/bg/ 取图。
##
## 氛围图整窗 cover，只提供氛围；内容区图是 16:9 分区材质，必须与控件矩形对齐。
## 对局页只取分区材质，不画分区线；其余页面仍以图内结构对齐。
## 对局页的取图先经 `Appearance.game_asset()`，按当前资源包解析并回退默认包；
## 其余页面固定读默认目录。
## 设备目录：phone 取 phone/，iPad（tablet）取 pad/，桌面取 desktop/；
## 氛围图全落空回退 common/bg_main.png，框架图全落空返回空串由调用方回退语义面板。
## phone 未单独出图的页面回退 pad 的同名图，保持手机档位复用 1280×720 构图的行为。

const PAGES := [
	"login", "lobby", "room", "game", "result",
	"gallery", "leaderboard", "profile", "account",
]
const BACKGROUND_ROOT := "res://assets/%s/ui/bg/"
const FALLBACK_BG := "res://assets/common/ui/bg/bg_main.png"


static func ambient(page: String) -> String:
	var path := _resolve(page, "bg_%s.png" % page)
	return path if path != "" else FALLBACK_BG


static func surface(page: String) -> String:
	return _resolve(page, "bg_%s_surface.png" % page)


static func _resolve(page: String, file_name: String) -> String:
	if page == "game":
		return Appearance.game_asset(file_name)
	return _find(file_name)


static func _find(file_name: String) -> String:
	for dir in platform_dirs():
		var path := (BACKGROUND_ROOT % dir) + file_name
		if ResourceLoader.exists(path):
			return path
	return ""


## 设备档位到资源目录的回退顺序；对局页资源包按同一顺序在包内查找。
static func platform_dirs() -> PackedStringArray:
	match ScreenProfile.device_kind():
		ScreenProfile.DEVICE_PHONE:
			return PackedStringArray(["phone", "pad", "common"])
		ScreenProfile.DEVICE_TABLET:
			return PackedStringArray(["pad", "common"])
		_:
			return PackedStringArray(["desktop", "common"])
