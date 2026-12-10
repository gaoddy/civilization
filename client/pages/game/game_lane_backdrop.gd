class_name GameLaneBackdrop
extends Control
## 对局页车道背景：商店与棋盘的区域提示图固定挂在页面容器上，不随招募/战斗视图切换消失。
##
## 两张图按顶（商店）/底（棋盘）车道常驻：招募阶段对商店面板与棋盘面板，
## 战斗阶段对双方随从行容器（顶行与商店行布局重合、底行与棋盘行重合）。
## 只画视觉，不参与布局与输入；图按当前资源包解析，缺图时对应车道不显示。

const SHOP_ASSET := "shop_region.png"
const BOARD_ASSET := "board_region.png"
## 与随从卡面板/卡行同源的设计尺寸与卡宽基准。
const DESIGN_SIZE := Vector2(928, 158)
const DESIGN_CARD_WIDTH := 112.0

var shop_plate: TextureRect
var board_plate: TextureRect


func _init() -> void:
	name = "GameLaneBackdrop"
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	shop_plate = _new_plate("ShopLanePlate")
	board_plate = _new_plate("BoardLanePlate")


func _new_plate(node_name: String) -> TextureRect:
	var plate := TextureRect.new()
	plate.name = node_name
	plate.mouse_filter = Control.MOUSE_FILTER_IGNORE
	plate.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	plate.stretch_mode = TextureRect.STRETCH_SCALE
	plate.visible = false
	add_child(plate)
	return plate


## 按当前资源包同步两张图；缺图时对应车道整层不显示，已有贴图保持不变。
func sync_textures() -> void:
	_apply(shop_plate, GamePackArt.texture(SHOP_ASSET))
	_apply(board_plate, GamePackArt.texture(BOARD_ASSET))


func _apply(plate: TextureRect, texture: Texture2D) -> void:
	plate.texture = texture
	plate.visible = texture != null


## 以页面容器本地坐标给出两条车道矩形；图按卡宽缩放并居中对齐车道。
func place(shop_rect: Rect2, board_rect: Rect2) -> void:
	_place(shop_plate, shop_rect)
	_place(board_plate, board_rect)


func _place(plate: TextureRect, lane: Rect2) -> void:
	if not plate.visible:
		return
	var scale := UITheme.stage_metric("minion-card-width") / DESIGN_CARD_WIDTH
	var plate_size := (DESIGN_SIZE * scale).round()
	plate.size = plate_size
	plate.position = (lane.get_center() - plate_size * 0.5).round()
