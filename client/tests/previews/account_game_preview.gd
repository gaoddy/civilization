extends RefCounted
## 账号页资源包预览：单独装载对局页静态合成，供 `make ui-preview` /
## `make ui-preview-check SETUP=res://tests/previews/account_game_preview.gd` 使用。
##
## 预览页只读资源包素材，不注入对局夹具，也不依赖服务端。

static func build(_opts: Dictionary) -> Node:
	return AccountGamePreview.new("china_ink")
