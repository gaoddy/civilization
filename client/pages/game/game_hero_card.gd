class_name GameHeroCard
extends AvatarFrame
## 英雄卡：方形头像铺满整卡，右下角只叠当前生命。
##
## 卡只承载身份与当前生命，不显示名字、时代与攻击力；名字只出现在无障碍名与悬停详情，
## 生命取服务端视图的当前值。无头像素材时回退玩法色封面与名字首字。
## 头像、圆角描边与遮罩由 `AvatarFrame` 提供，生命牌挂在内容叠层。

var hero_id := ""
var hp := 0
var hp_cap := 0

var _hp_plate: StatPlate


func _init() -> void:
	super()
	name = "HeroCard"
	var side := UITheme.stage_metric("hero-card-size")
	custom_minimum_size = Vector2(side, side)
	mouse_filter = Control.MOUSE_FILTER_STOP
	# 头像与生命牌向内收出可选外圈的空隙；悬停详情仍由页面登记。
	set_gutter(float(UITheme.stage_metric("selectable-gutter")))
	GameSelectableRim.attach(self, {"radius": UITheme.radius("radius-md")})

	_build_hp_plate()
	refresh("", 0, 0)


func refresh(hero_id: String, hp: int, hp_cap: int) -> void:
	self.hero_id = hero_id
	self.hp = hp
	self.hp_cap = hp_cap
	var entry := CardDB.hero(hero_id)
	var playstyle := CardDB.primary_playstyle(entry) if hero_id != "" else ""
	var cover_color := (
		UITheme.playstyle_cover(playstyle)
		if playstyle != ""
		else UITheme.color("color-surface-sunken")
	)
	var border_color := (
		UITheme.playstyle_color(playstyle)
		if playstyle != ""
		else UITheme.color("color-border-strong")
	)
	configure(cover_color, border_color)
	set_art(CardDB.art_path(hero_id, "avatar") if hero_id != "" else "")
	set_glyph(
		CardText.initial(hero_id) if hero_id != "" else "?",
		UITheme.alpha("color-text", GLYPH_ALPHA),
	)
	_hp_plate.set_text(str(hp))
	_hp_plate.visible = hero_id != "" and hp_cap > 0
	accessibility_name = CardDB.display_name(hero_id) if hero_id != "" else ""


## 非英雄头像：售货员等复用英雄卡的尺寸、圆角、描边与首字回退，隐藏生命牌。
## 不调用 `refresh()`，避免封面退回 `color-surface-sunken`；描边取色与
## `GamePortrait.setup()` 保持一致。
func present_portrait(display_name: String, glyph: String, tint: Color, art_path := "") -> void:
	hero_id = ""
	hp = 0
	hp_cap = 0
	var glyph_color := tint.lightened(0.5)
	glyph_color.a = GLYPH_ALPHA
	configure(tint.darkened(0.55), tint)
	set_art(art_path)
	set_glyph(glyph, glyph_color)
	_hp_plate.visible = false
	accessibility_name = display_name


## 演出克隆：按当前英雄与生命重建一张同状态卡。
##
## `AvatarFrame` 在 `_init()` 里建子节点，`duplicate()` 会在副本上再跑一遍 `_init()`，
## 默认子层叠在复制层之上，头像与描边会被盖住；英雄卡克隆一律走重建。
func replica() -> GameHeroCard:
	var copy := GameHeroCard.new()
	copy.refresh(hero_id, hp, hp_cap)
	return copy


## 生命牌贴右下角，与英雄行 84 高无关；只显示当前值，上限由悬停详情给出。
## 牌面复用卡面血量底牌 `StatPlate.HEALTH`：红血滴、白字，尺寸取卡面同档。
func _build_hp_plate() -> void:
	var margin := MarginContainer.new()
	margin.name = "HeroHpMargin"
	margin.mouse_filter = Control.MOUSE_FILTER_IGNORE
	margin.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	var inset := UITheme.space("space-2xs")
	margin.add_theme_constant_override("margin_left", inset)
	margin.add_theme_constant_override("margin_top", inset)
	margin.add_theme_constant_override("margin_right", inset)
	margin.add_theme_constant_override("margin_bottom", inset)
	content().add_child(margin)

	var column := VBoxContainer.new()
	column.name = "HeroHpColumn"
	column.mouse_filter = Control.MOUSE_FILTER_IGNORE
	column.alignment = BoxContainer.ALIGNMENT_END
	margin.add_child(column)

	var row := HBoxContainer.new()
	row.name = "HeroHpRow"
	row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	row.alignment = BoxContainer.ALIGNMENT_END
	column.add_child(row)

	# 与卡面底牌同档：桌面 font-title 16 → 20，手机 font-body 14 → 18。
	var compact := ScreenProfile.device_kind() == ScreenProfile.DEVICE_PHONE
	var font := UITheme.font_size("font-body" if compact else "font-title")
	_hp_plate = StatPlate.create(StatPlate.HEALTH, "", font, "HeroHp")
	_hp_plate.name = "HeroHpPlate"
	_hp_plate.mouse_filter = Control.MOUSE_FILTER_IGNORE
	row.add_child(_hp_plate)
