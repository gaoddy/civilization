class_name AccountGamePreview
extends Control
## 账号页资源包预览：按对局页结构静态合成的整页外观。
##
## 只读传入资源包的素材，不读 `GameStore`、不连服务端，所有节点忽略鼠标。
## 布局按对局页的页边距、舞台间距与 `stage_metric` 摆位；卡牌用空卡框占位，
## 让预览呈现完整分区与 HUD，而不是单张材质图。合成尺寸等于当前档位的设计画布，
## 由弹窗整体缩放显示。

## 手牌卷轴的设计画布足迹，与 `GameHandScroll.SCROLL_RECT` 一致。
const DESIGN_CANVAS_WIDTH := 1280.0
const HAND_SCROLL_RECT := Rect2(108.0, 544.0, 1164.0, 176.0)
const SEAT_COUNT := 8
const SHOP_SLOTS := 6
const BOARD_SLOTS := 7
const HAND_CARDS := 10
## 区域提示的设计稿尺寸与卡宽，与 `GameLaneBackdrop` 一致。
const REGION_DESIGN_SIZE := Vector2(928.0, 158.0)
const REGION_DESIGN_CARD_WIDTH := 112.0
## 河道的静态文案：回合数、金币剩余/上限与倒计时。
const TURN_TEXT := "3"
const GOLD_TEXT := "10/10"
const COUNTDOWN_TEXT := "01:23"
## 河道两端的内收量，与对局页保持一致。
const RIVER_INSET := 12

var _pack_id := ""
var _canvas := Vector2.ZERO
var _scale := 1.0
var _compact := false
var _center_x := 0.0
var _center_width := 0.0
var _body_top := 0.0
var _body_bottom := 0.0
var _stage_y := 0.0


func _init(pack_id: String) -> void:
	_pack_id = pack_id
	name = "PackPreviewPage"
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_canvas = Vector2(ScreenProfile.base_canvas())
	_scale = _canvas.x / DESIGN_CANVAS_WIDTH
	_compact = ScreenProfile.device_kind() == ScreenProfile.DEVICE_PHONE
	custom_minimum_size = _canvas
	size = _canvas
	clip_contents = true
	_build()


func _build() -> void:
	var side := UITheme.space("space-sm" if _compact else "space-xl")
	var top := UITheme.space("space-sm" if _compact else "space-lg")
	var bottom := UITheme.space("space-xs" if _compact else "space-md")
	var body_gap := UITheme.space("space-sm" if _compact else "space-lg")
	var center_gap := UITheme.space("space-xs" if _compact else "space-md")
	var stage_gap := UITheme.space("space-xs" if _compact else "space-sm")
	var rail_width := UITheme.stage_metric("rail-width")

	_center_x = side + rail_width + body_gap
	_center_width = _canvas.x - side * 2.0 - rail_width - body_gap
	_body_top = top
	_body_bottom = _canvas.y - bottom

	var op_height := UITheme.stage_metric("hero-card-size")
	var minion := Vector2(
		UITheme.stage_metric("minion-card-width"), UITheme.stage_metric("minion-card-height")
	)
	var river_height := UITheme.stage_metric("river-height")
	var hero_height := UITheme.stage_metric("hero-row-height")
	var hand_height := UITheme.stage_metric("card-height")
	var recruit_height := (
		op_height
		+ UITheme.stage_metric("recruit-shop-gap")
		+ int(minion.y)
		+ stage_gap
		+ river_height
		+ stage_gap
		+ int(minion.y)
	)
	# 手机档整组贴底，富余高度留在舞台顶部；桌面从页顶开始排。
	var content_height := (
		recruit_height + center_gap + hero_height + center_gap + hand_height
	)
	_stage_y = _body_bottom - content_height if _compact else _body_top

	_add_surface()
	_add_hand_scroll()
	_add_seats(side, rail_width)

	var y := _stage_y
	_add_shop_actions(Rect2(_center_x, y, _center_width, op_height))
	y += op_height + UITheme.stage_metric("recruit-shop-gap")

	var shop_rect := Rect2(_center_x, y, _center_width, minion.y)
	_add_region("shop_region.png", shop_rect, minion)
	_add_row(shop_rect, SHOP_SLOTS, minion, "PreviewShopCard")
	y += int(minion.y) + stage_gap

	_add_river(Rect2(_center_x, y, _center_width, river_height))
	y += river_height + stage_gap

	var board_rect := Rect2(_center_x, y, _center_width, minion.y)
	_add_region("board_region.png", board_rect, minion)
	_add_row(board_rect, BOARD_SLOTS, minion, "PreviewBoardCard")
	y += int(minion.y) + center_gap

	_add_hero_row(Rect2(_center_x, y, _center_width, hero_height))
	_add_hand_row(_body_bottom - hand_height)


func _add_surface() -> void:
	var texture := UIArt.texture(Appearance.preview_path(_pack_id))
	if texture == null:
		var fallback := ColorRect.new()
		fallback.name = "PreviewSurface"
		fallback.color = UITheme.color("color-surface")
		fallback.size = _canvas
		fallback.mouse_filter = Control.MOUSE_FILTER_IGNORE
		add_child(fallback)
		return
	var surface := TextureRect.new()
	surface.name = "PreviewSurface"
	surface.texture = texture
	surface.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	surface.stretch_mode = TextureRect.STRETCH_SCALE
	surface.size = _canvas
	surface.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(surface)


## 卷轴中心对齐手牌组件中心，允许超出内容框；缺图时跳过。
func _add_hand_scroll() -> void:
	var texture := UIArt.texture(Appearance.pack_bg_asset(_pack_id, "bg_hand_scroll.png"))
	if texture == null:
		return
	var rect := Rect2(HAND_SCROLL_RECT.position * _scale, HAND_SCROLL_RECT.size * _scale)
	rect.position.x = _center_x + (_center_width - rect.size.x) * 0.5
	var scroll := TextureRect.new()
	scroll.name = "PreviewHandScroll"
	scroll.texture = texture
	scroll.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	scroll.stretch_mode = TextureRect.STRETCH_SCALE
	scroll.position = rect.position
	scroll.size = rect.size
	scroll.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(scroll)


## 左栏 8 席：边长取栏内宽与可用高度的较小值，整列垂直居中。
func _add_seats(side: int, rail_width: int) -> void:
	var padding := float(UITheme.space("space-lg"))
	var inner_width := float(rail_width) - padding * 2.0
	var gap := UITheme.stage_metric("seat-row-gap")
	var available := _body_bottom - _body_top
	var by_height := floori(
		(available - float(gap * (SEAT_COUNT - 1))) / float(SEAT_COUNT)
	)
	var seat_side := mini(int(inner_width), by_height)
	var total := seat_side * SEAT_COUNT + gap * (SEAT_COUNT - 1)
	var x := side + padding + (inner_width - float(seat_side)) * 0.5
	var y := _body_top + (available - float(total)) * 0.5
	for index in SEAT_COUNT:
		var seat := _seat(index, seat_side)
		seat.position = Vector2(x, y + index * (seat_side + gap))
		add_child(seat)


func _seat(index: int, side: int) -> Control:
	var root := Control.new()
	root.name = "PreviewSeat_%d" % index
	root.custom_minimum_size = Vector2(side, side)
	root.size = Vector2(side, side)
	root.mouse_filter = Control.MOUSE_FILTER_IGNORE

	var frame := Panel.new()
	frame.name = "SeatFrame"
	frame.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	frame.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var box := StyleBoxFlat.new()
	var is_self := index == 0
	box.bg_color = (
		UITheme.alpha("color-accent", 0.12) if is_self else UITheme.color("color-surface")
	)
	box.border_color = (
		UITheme.color("color-accent-strong") if is_self else UITheme.color("color-border-strong")
	)
	box.set_border_width_all(3)
	box.set_corner_radius_all(UITheme.radius("radius-md"))
	frame.add_theme_stylebox_override("panel", box)
	root.add_child(frame)

	var inner := maxi(side - 6, 1)
	var avatar := Avatar.create("", inner, UITheme.color("color-transparent"))
	avatar.position = Vector2(3, 3)
	avatar.size = Vector2(inner, inner)
	avatar.custom_minimum_size = Vector2.ZERO
	root.add_child(avatar)

	var hp_height := UITheme.stage_metric("seat-hp-bar-height")
	var hp := HpBar.create(30, 30, inner - 4, maxi(hp_height / 2, 1), hp_height)
	hp.position = Vector2(5, side - hp_height - 5)
	root.add_child(hp)
	return root


## 商店操作行：售货员居中，升级在左，刷新与冻结在右；图标铺包内底牌与边框。
func _add_shop_actions(rect: Rect2) -> void:
	var icon_side := UITheme.stage_metric("shop-icon-size")
	var seller_side := UITheme.stage_metric("hero-card-size")
	var center := rect.position.x + rect.size.x * 0.5
	var seller_left := center - float(seller_side) * 0.5
	var seller := GameHeroCard.new()
	seller.name = "PreviewSeller"
	seller.present_portrait(
		tr("ui.game.side_panel.seller"),
		tr("ui.game.side_panel.seller_glyph"),
		UITheme.playstyle_color("neutral"),
		GameShopView.SELLER_ART,
	)
	seller.position = Vector2(seller_left, rect.position.y)
	seller.size = Vector2(seller_side, seller_side)
	seller.custom_minimum_size = Vector2(seller_side, seller_side)
	seller.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(seller)

	var gap := float(UITheme.space("space-lg"))
	var icon_y := rect.position.y + (rect.size.y - float(icon_side)) * 0.5
	_add_pack_icon(
		GamePackArt.ICON_UPGRADE,
		"PreviewUpgradeIcon",
		Vector2(seller_left - gap - icon_side, icon_y),
		icon_side,
		"4",
	)
	var right_x := seller_left + float(seller_side) + gap
	_add_pack_icon(
		GamePackArt.ICON_REROLL,
		"PreviewRerollIcon",
		Vector2(right_x, icon_y),
		icon_side,
		"1",
	)
	_add_pack_icon(
		GamePackArt.ICON_FREEZE,
		"PreviewFreezeIcon",
		Vector2(right_x + icon_side + UITheme.space("space-md-plus"), icon_y),
		icon_side,
		"",
	)


func _add_pack_icon(
	asset_name: String, node_name: String, at: Vector2, side: int, cost_text: String
) -> void:
	var root := Control.new()
	root.name = node_name
	root.position = at
	root.size = Vector2(side, side)
	root.mouse_filter = Control.MOUSE_FILTER_IGNORE

	var frame := GamePackArt.texture_for(_pack_id, GamePackArt.FRAME)
	if frame != null:
		var border := TextureRect.new()
		border.name = "PackFrame"
		border.texture = frame
		border.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		border.stretch_mode = TextureRect.STRETCH_SCALE
		border.size = Vector2(side, side)
		border.mouse_filter = Control.MOUSE_FILTER_IGNORE
		root.add_child(border)

	var icon := GamePackArt.texture_for(_pack_id, asset_name)
	if icon != null:
		var inset := roundi(float(side) * 0.25)
		var art := TextureRect.new()
		art.name = "PackIcon"
		art.texture = icon
		art.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		art.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		art.position = Vector2(inset, inset)
		art.size = Vector2(side - inset * 2, side - inset * 2)
		art.mouse_filter = Control.MOUSE_FILTER_IGNORE
		root.add_child(art)

	if cost_text != "":
		var badge := CornerBadge.cost(
			cost_text,
			UITheme.font_size("font-micro"),
			node_name + "CostValue",
			node_name + "CostBadge",
		)
		var badge_side := badge.custom_minimum_size.x
		badge.position = Vector2((side - badge_side) * 0.5, -badge_side * 0.5)
		root.add_child(badge)
	add_child(root)


func _add_row(rect: Rect2, count: int, card: Vector2, name_prefix: String) -> void:
	var gap := float(UITheme.space("space-md"))
	var total := count * card.x + (count - 1) * gap
	var x := rect.position.x + (rect.size.x - total) * 0.5
	for index in count:
		var node := _placeholder_card(card)
		node.name = "%s_%d" % [name_prefix, index]
		node.position = Vector2(x + index * (card.x + gap), rect.position.y)
		add_child(node)


## 贴底手牌：按 `card-width - hand-card-overlap` 步进交叠，最后一张补齐整卡宽。
func _add_hand_row(y: float) -> void:
	var card := Vector2(
		UITheme.stage_metric("card-width"), UITheme.stage_metric("card-height")
	)
	var step := card.x - float(UITheme.stage_metric("hand-card-overlap"))
	var total := step * (HAND_CARDS - 1) + card.x
	var x := _center_x + (_center_width - total) * 0.5
	for index in HAND_CARDS:
		var node := _placeholder_card(card)
		node.name = "PreviewHandCard_%d" % index
		node.position = Vector2(x + index * step, y)
		add_child(node)


## 空卡框占位：只表达卡位与卡形，不画具体牌面。
func _placeholder_card(card: Vector2) -> Control:
	var node := Panel.new()
	node.custom_minimum_size = card
	node.size = card
	node.mouse_filter = Control.MOUSE_FILTER_IGNORE
	node.add_theme_stylebox_override("panel", UITheme.panel_style("raised-flush"))
	node.add_child(CardFrame.create())
	return node


## 商店 / 棋盘区域提示：按卡宽等比缩放并居中在整行。
func _add_region(asset_name: String, rect: Rect2, card: Vector2) -> void:
	var texture := GamePackArt.texture_for(_pack_id, asset_name)
	if texture == null:
		return
	var scale := card.x / REGION_DESIGN_CARD_WIDTH
	var region_size := (REGION_DESIGN_SIZE * scale).round()
	var node := TextureRect.new()
	node.name = "PreviewRegion"
	node.texture = texture
	node.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	node.stretch_mode = TextureRect.STRETCH_SCALE
	node.position = (rect.position + (rect.size - region_size) * 0.5).round()
	node.size = region_size
	node.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(node)


## 河道：整条包内水面，最左回合、中央金币、右端倒计时三块包内底板。
func _add_river(rect: Rect2) -> void:
	var band := GamePackArt.texture_for(_pack_id, GamePackArt.RIVER_BAND)
	if band != null:
		var river := TextureRect.new()
		river.name = "PreviewRiver"
		river.texture = band
		river.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		river.stretch_mode = TextureRect.STRETCH_SCALE
		river.position = rect.position
		river.size = rect.size
		river.mouse_filter = Control.MOUSE_FILTER_IGNORE
		add_child(river)

	var edge_width := float(UITheme.stage_metric("river-status-width"))
	_add_plate(
		GamePackArt.TURN_PLATE,
		Rect2(rect.position + Vector2(RIVER_INSET, 0), Vector2(edge_width, rect.size.y)),
		TURN_TEXT,
		"PreviewTurn",
		UITheme.font_size("font-body"),
	)
	var gold_size := Vector2(
		UITheme.stage_metric("river-gold-width"), UITheme.stage_metric("river-gold-height")
	)
	_add_gold(
		Rect2(
			Vector2(
				rect.position.x + (rect.size.x - gold_size.x) * 0.5,
				rect.position.y + (rect.size.y - gold_size.y) * 0.5,
			),
			gold_size,
		)
	)
	_add_plate(
		GamePackArt.COUNTDOWN_PLATE,
		Rect2(
			Vector2(rect.end.x - RIVER_INSET - edge_width, rect.position.y),
			Vector2(edge_width, rect.size.y),
		),
		COUNTDOWN_TEXT,
		"PreviewCountdown",
		UITheme.font_size("font-body"),
	)


func _add_gold(rect: Rect2) -> void:
	var texture := GamePackArt.texture_for(_pack_id, GamePackArt.GOLD_PLATE)
	var content := (
		GamePackArt.plate_content_rect_for(
			_pack_id, GamePackArt.GOLD_PLATE, Rect2(Vector2.ZERO, rect.size)
		)
		if texture != null
		else Rect2(Vector2.ZERO, rect.size)
	)
	if texture != null:
		var plate := PackPlate.new()
		plate.name = "PreviewGoldPlate"
		plate.texture = texture
		plate.position = rect.position
		plate.size = rect.size
		add_child(plate)
	var coin_side := roundi(content.size.y * 0.9)
	var text_rect := Rect2(
		rect.position + content.position,
		Vector2(maxf(content.size.x - float(coin_side) - 2.0, 1.0), content.size.y)
	)
	_add_plate_text(
		GamePackArt.GOLD_PLATE, text_rect, GOLD_TEXT, "PreviewGoldLabel",
		UITheme.font_size("font-body-sm")
	)
	var coin_path := Appearance.pack_hud_asset(_pack_id, GamePackArt.COIN_ICON)
	var coin := UIArt.texture(coin_path)
	if coin != null:
		var icon := TextureRect.new()
		icon.name = "PreviewGoldCoin"
		icon.texture = coin
		icon.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		icon.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		icon.size = Vector2(coin_side, coin_side)
		icon.position = rect.position + Vector2(
			content.end.x - coin_side, (rect.size.y - coin_side) * 0.5
		)
		icon.mouse_filter = Control.MOUSE_FILTER_IGNORE
		add_child(icon)


func _add_plate(
	asset_name: String,
	rect: Rect2,
	text: String,
	node_prefix: String,
	font_size: int
) -> void:
	var texture := GamePackArt.texture_for(_pack_id, asset_name)
	if texture == null:
		_add_plate_text("", rect, text, node_prefix + "Label", font_size)
		return
	var plate := PackPlate.new()
	plate.name = node_prefix + "Plate"
	plate.texture = texture
	plate.position = rect.position
	plate.size = rect.size
	add_child(plate)
	var content := GamePackArt.plate_content_rect_for(
		_pack_id, asset_name, Rect2(Vector2.ZERO, rect.size)
	)
	_add_plate_text(
		asset_name,
		Rect2(rect.position + content.position, content.size),
		text,
		node_prefix + "Label",
		font_size,
	)


## `plate_asset` 为空表示没有底板，文字按主题弱化色直接放置。
func _add_plate_text(
	plate_asset: String, text_rect: Rect2, text: String, node_name: String, font_size: int
) -> void:
	var label := UIControls.label(text, font_size, false)
	label.name = node_name
	label.position = text_rect.position
	label.size = text_rect.size
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	label.add_theme_color_override(
		"font_color",
		(
			GamePackArt.plate_text_color_for(_pack_id)
			if plate_asset != ""
			else UITheme.color("color-text-dim")
		)
	)
	var font := GamePackArt.font_at(
		Appearance.pack_hud_asset(_pack_id, GamePackArt.DIGITS_FONT)
	)
	if font != null:
		label.add_theme_font_override("font", font)
	add_child(label)


## 英雄行：英雄卡居中，右侧两个主动技能与一个被动技能占位。
func _add_hero_row(rect: Rect2) -> void:
	var hero_side := UITheme.stage_metric("hero-card-size")
	var center := rect.position.x + rect.size.x * 0.5
	var hero := GameHeroCard.new()
	hero.name = "PreviewHero"
	hero.present_portrait("", "?", UITheme.color("color-border-strong"))
	hero.position = Vector2(center - float(hero_side) * 0.5, rect.position.y)
	hero.size = Vector2(hero_side, hero_side)
	hero.custom_minimum_size = Vector2(hero_side, hero_side)
	hero.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(hero)

	var icon := UITheme.stage_metric("shop-icon-size")
	var x := center + float(hero_side) * 0.5 + UITheme.space("space-md")
	var y := rect.position.y + (rect.size.y - float(icon)) * 0.5
	for index in 3:
		_add_pack_icon(
			"",
			"PreviewSkill_%d" % index,
			Vector2(x + index * (icon + UITheme.space("space-xs")), y),
			icon,
			"",
		)
