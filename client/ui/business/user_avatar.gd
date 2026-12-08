class_name UserAvatar
extends AvatarFrame
## 玩家头像块：按头像 id 取本地素材，空 id 或素材缺失时回退默认徽记。
##
## 玩家头像与英雄头像分属两套资源：这里只显示 `ua_<id>.png`，不显示名字首字，
## 默认头像始终可加载。尺寸由调用方 `custom_minimum_size` 决定。

const DIR := "res://assets/common/characters/user_avatars/"
const DEFAULT_ID := "default"

## 缩小后的头像纹理缓存；键为 `id@size`，供按钮图标等非 AvatarFrame 位置使用。
static var _scaled: Dictionary = {}


## `border_color` 为 `null` 时取常规描边色；选中态由调用方传金色。
static func create(avatar_id: String, size := 48, border_color: Variant = null) -> UserAvatar:
	var node := UserAvatar.new()
	node.name = "UserAvatar"
	node.custom_minimum_size = Vector2(size, size)
	var ring: Color = UITheme.color("color-border-strong")
	if border_color is Color:
		ring = border_color
	node.configure(UITheme.color("color-surface-raised"), ring)
	node.set_glyph("", UITheme.color("color-text-muted"))
	node.set_art(path_for(avatar_id))
	return node


## 头像素材路径；空 id 或文件缺失时回退默认头像。
static func path_for(avatar_id: String) -> String:
	var id := avatar_id if avatar_id != "" else DEFAULT_ID
	var path := DIR + "ua_" + id + ".png"
	if ResourceLoader.exists(path):
		return path
	return DIR + "ua_" + DEFAULT_ID + ".png"


## 指定像素尺寸的头像纹理；用于按钮图标等固定小尺寸位置。
static func texture_for(avatar_id: String, size: int) -> Texture2D:
	var key := "%s@%d" % [avatar_id, size]
	var cached: Variant = _scaled.get(key)
	if cached is Texture2D:
		return cached
	var texture := UIArt.texture(path_for(avatar_id))
	if texture == null or size <= 0:
		return texture
	var image := texture.get_image()
	if image == null or image.is_empty():
		return texture
	image.resize(size, size, Image.INTERPOLATE_LANCZOS)
	var scaled := ImageTexture.create_from_image(image)
	_scaled[key] = scaled
	return scaled
