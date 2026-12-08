class_name SkillIcons
extends RefCounted
## 英雄技能位图图标：技能 id 映射到 `res://assets/common/ui/skill-icons/<id>.png`。
##
## 有图时整块方形铺满调用方矩形；缺图、空 id 或加载失败时返回 false，由调用方回退
## `Icons` 的通用图标。纹理按路径缓存，缺图也缓存，避免每帧重复查资源。


const DIR := "res://assets/common/ui/skill-icons/"
const EXT := ".png"

static var _cache: Dictionary = {}


## 技能 id 对应的资源路径；空 id 或含路径分隔符时返回空串。
static func path_for(skill_id: String) -> String:
	if skill_id == "" or skill_id.contains("/") or skill_id.contains("\\"):
		return ""
	return DIR + skill_id + EXT


## 技能位图；无图或加载失败时返回 null。
static func texture(skill_id: String) -> Texture2D:
	var path := path_for(skill_id)
	if path == "":
		return null
	if _cache.has(path):
		return _cache[path] as Texture2D
	var loaded := UIArt.texture(path)
	_cache[path] = loaded
	return loaded


## 是否有可用位图，供调用方决定是否留出图标位。
static func has_icon(skill_id: String) -> bool:
	return texture(skill_id) != null


## 在 `rect` 内铺满技能位图；返回是否绘制。
static func draw(canvas: CanvasItem, skill_id: String, rect: Rect2) -> bool:
	var loaded := texture(skill_id)
	if loaded == null:
		return false
	canvas.draw_texture_rect(loaded, rect, false)
	return true
