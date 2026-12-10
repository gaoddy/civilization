class_name GameSeatItem
extends SelectableBox
## 座位栏玩家 item：方形头像、贴底血条与黄铜倒角外框。
##
## 一个 item 只展示一个座位的状态（英雄头像、生命、存活、本人），行序由
## `GamePlayersRail` 决定；item 不读取视图、不发送意图，也不承担名次动画。
##
## 外框复用 `FrameMaterial` 的黄铜倒角，与技能按钮、右上角工具组同一语言：
## 本席金色、其他座位钢色；悬停只提亮倒角，不改变内容与命中区。

## 倒角外框占行边长的宽度：内容区按同宽内缩，头像铺满内容区。
const FRAME_WIDTH := 3


## 座位对应的玩家 id。
var player_id := ""

var _seat: Control
var _dimmed := false


func _init() -> void:
	name = "SeatItem"
	custom_minimum_size = Vector2.ZERO
	mouse_filter = Control.MOUSE_FILTER_STOP


## 建立外框与内容容器；每个实例只调用一次，之后用 `refresh()` 更新座位状态。
func setup(id: String) -> void:
	player_id = id
	name = "SeatRow_%s" % id
	set_meta("player_id", id)
	configure(_frame_style(_is_self()), SelectableBox.Outline.INLINE, false)
	FrameMaterial.apply(self, FrameMaterial.Style.BEVEL, {"tint": _brass_tint(_is_self())})
	# 只读可触达：悬停时在倒角框内侧再提亮一圈，不参与可选态呼吸。
	GameSelectableRim.attach(self, {"radius": UITheme.radius("radius-md")})
	_seat = content()
	mouse_entered.connect(set_hovered.bind(true))
	mouse_exited.connect(set_hovered.bind(false))


## 刷新一个座位的展示内容：头像、贴底血条与淘汰压暗；`side` 为行边长。
func refresh(player: Dictionary, side: int, hp_cap: int) -> void:
	var inner := avatar_side(side)
	var hero_id := CardText.optional_text(player.get("heroCardId"))
	UIControls.clear(_seat)

	var seat := Control.new()
	seat.name = "SeatAvatar"
	seat.mouse_filter = Control.MOUSE_FILTER_IGNORE
	seat.size = Vector2(inner, inner)
	_seat.add_child(seat)

	var avatar := Avatar.create(hero_id, inner, UITheme.color("color-transparent"))
	avatar.mouse_filter = Control.MOUSE_FILTER_IGNORE
	avatar.custom_minimum_size = Vector2.ZERO
	avatar.position = Vector2.ZERO
	avatar.size = Vector2(inner, inner)
	seat.add_child(avatar)
	_ignore_mouse(avatar)

	# 血条叠在头像底部内侧：左右与底部各留 `space-2xs`，圆角取高度一半成胶囊。
	var hp_height := UITheme.stage_metric("seat-hp-bar-height")
	var hp_inset := UITheme.space("space-2xs")
	var hp := HpBar.create(
		int(player.get("hp", 0)),
		hp_cap,
		inner - hp_inset * 2,
		int(hp_height * 0.5),
	)
	hp.name = "SeatHpBar"
	hp.position = Vector2(hp_inset, inner - hp_height - hp_inset)
	seat.add_child(hp)

	_apply_dim(not bool(player.get("alive", true)))


## 头像边长：行边长减两侧倒角框宽。
func avatar_side(side: int) -> int:
	return maxi(side - FRAME_WIDTH * 2, 1)


## 悬停只提亮倒角：内容、尺寸与命中区都不变，避免悬停时座位行跳动。
func set_hovered(is_hovered: bool) -> void:
	var tint := _brass_tint(_is_self())
	FrameMaterial.apply(
		self,
		FrameMaterial.Style.BEVEL,
		{"tint": tint.lightened(0.18) if is_hovered else tint},
	)


## 座位行底板：底色承担本人强调，描边交给倒角材质，内容内缩同框宽。
func _frame_style(is_self: bool) -> StyleBoxFlat:
	var box := StyleBoxFlat.new()
	box.bg_color = UITheme.alpha("color-accent", 0.12) if is_self else UITheme.color("color-surface")
	box.border_color = UITheme.color("color-transparent")
	box.set_border_width_all(FRAME_WIDTH)
	box.set_corner_radius_all(UITheme.radius("radius-md"))
	box.set_content_margin_all(FRAME_WIDTH)
	return box


## 黄铜染色：本席取强调金，其他座位取可交互描边的钢色，两者同屏可分。
func _brass_tint(is_self: bool) -> Color:
	return (
		UITheme.color("color-accent") if is_self else UITheme.color("color-border-strong")
	)


func _is_self() -> bool:
	return player_id == GameStore.player_id


## 淘汰压暗只作用在 item 自身；存活时恢复，避免重连后一直压暗。
func _apply_dim(dimmed: bool) -> void:
	if dimmed == _dimmed:
		return
	_dimmed = dimmed
	modulate = (
		UITheme.alpha("color-white", UITheme.opacity("opacity-dim"))
		if dimmed
		else UITheme.color("color-white")
	)


## 行内控件全部忽略鼠标，保证整行任意位置都能接收悬停。
func _ignore_mouse(node: Node) -> void:
	if node is Control:
		node.mouse_filter = Control.MOUSE_FILTER_IGNORE
	for child in node.get_children():
		_ignore_mouse(child)
