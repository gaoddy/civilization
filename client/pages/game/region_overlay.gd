class_name RegionOverlay
extends TextureRect
## 商店/棋盘区域覆盖层：928×158 设计稿，按当前随从卡宽缩放并居中在面板内容栈。
##
## 只画区域提示，不参与布局与输入：挂在 `MinionSlotPanel.stack` 的第 0 个子节点，
## 卡行与商店提示仍压在它上面；上下各 6px 露边落在面板外的舞台间隙里。
## 当前资源包缺图时 `GamePackArt.texture` 回退默认包，再缺图则不创建。

const DESIGN_SIZE := Vector2(928, 158)
## 设计稿卡宽；缩放比例取当前 `minion-card-width` 与它的比值。
const DESIGN_CARD_WIDTH := 112.0

var _host: Control = null


## `host` 为面板内容栈；无图时不挂载，返回 false。
func setup(host: Control, asset_name: String) -> bool:
	var loaded := GamePackArt.texture(asset_name)
	if loaded == null:
		free()
		return false
	texture = loaded
	_host = host
	name = "RegionOverlay"
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	stretch_mode = TextureRect.STRETCH_SCALE
	host.add_child(self)
	host.move_child(self, 0)
	host.resized.connect(_layout)
	_layout()
	return true


func _ready() -> void:
	if _host != null:
		_layout()


func _layout() -> void:
	if _host == null or not is_instance_valid(_host):
		return
	var scale := UITheme.stage_metric("minion-card-width") / DESIGN_CARD_WIDTH
	var overlay_size := (DESIGN_SIZE * scale).round()
	custom_minimum_size = overlay_size
	size = overlay_size
	position = ((_host.size - overlay_size) * 0.5).round()
