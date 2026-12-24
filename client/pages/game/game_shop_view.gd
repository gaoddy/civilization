class_name GameShopView
extends VBoxContainer
## 商店视图：高 236 = 操作行 84 + 间距 6 + 商店 146。
##
## 操作行以售货员为中心，左侧升级时代，右侧刷新与冻结；三个动作都是 `shop-icon-size`
## 边长的图标按钮（桌面 56、手机 48）。
## 商店面板整块是棋盘随从的出售落点；商店卡拖到手牌区购买，购买落点在手牌行。
## 本视图只提供拖拽源并发操作信号，不构造意图。

signal reroll_pressed
signal upgrade_pressed
signal freeze_pressed
signal sell_dropped(payload: Dictionary)
signal sell_hover(hovering: bool, refund: int)

## 售货员立绘资源；文件缺失时 GamePortrait 回退首字色块。
const SELLER_ART := "res://assets/common/characters/avatars/seller_ava.png"
## 不可购买提示的停留时长（秒）；新的拖拽拒绝会重新计时。
const BUY_HINT_SECONDS := 1.4

## 卡片详情登记入口，由对局页注入；独立实例化时可为 null。
var detail: DetailLayer = null

var _upgrade_button: GameIconButton
var _reroll_button: GameIconButton
var _freeze_button: GameIconButton
var _shop_panel: SellDrop
var _shop_row: MinionSlotRow
var _sell_hint: Label
var _buy_hint: Label
var _buy_hint_timer: Timer


## 舞台内小间距：iPhone 基准下再收紧一档。
func _stage_gap() -> int:
	if ScreenProfile.device_kind() == ScreenProfile.DEVICE_PHONE:
		return UITheme.space("space-xs")
	return UITheme.space("space-sm")


func _init() -> void:
	name = "ShopView"
	custom_minimum_size = Vector2(
		0, UITheme.stage_metric("hero-card-size") + _stage_gap()
			+ UITheme.stage_metric("minion-card-height")
	)
	add_theme_constant_override("separation", UITheme.space("space-none"))

	# 操作行以售货员为中间槽，永远停在横向正中；升级与刷新/冻结按内容宽度分列两侧。
	var actions := CenteredActionRow.new(UITheme.space("space-lg"))
	actions.name = "ShopActions"
	actions.custom_minimum_size = Vector2(0, UITheme.stage_metric("hero-card-size"))
	add_child(actions)

	_upgrade_button = GameIconButton.new(
		"upgrade", "Upgrade", true, GamePackArt.ICON_UPGRADE, true
	)
	_upgrade_button.name = "UpgradeButton"
	_upgrade_button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_upgrade_button.pressed.connect(func() -> void: upgrade_pressed.emit())
	actions.set_left_slot(_upgrade_button)

	var seller := GameHeroCard.new()
	seller.name = "SellerTile"
	seller.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	# 立绘已能表达身份，操作行不再附「售货员」名字条；悬停详情保持不变。
	seller.present_portrait(
		tr("ui.game.side_panel.seller"),
		tr("ui.game.side_panel.seller_glyph"),
		UITheme.playstyle_color("neutral"),
		SELLER_ART,
	)
	actions.set_center_slot(seller)

	var right := HBoxContainer.new()
	right.name = "ShopActionRight"
	right.alignment = BoxContainer.ALIGNMENT_CENTER
	# 刷新与冻结之间留出费用角标的外扩量，避免角标压到相邻按钮。
	right.add_theme_constant_override("separation", UITheme.space("space-md-plus"))
	actions.set_right_slot(right)

	_reroll_button = GameIconButton.new(
		"reroll", "Reroll", true, GamePackArt.ICON_REROLL, true
	)
	_reroll_button.name = "RerollButton"
	_reroll_button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_reroll_button.pressed.connect(func() -> void: reroll_pressed.emit())
	right.add_child(_reroll_button)

	_freeze_button = GameIconButton.new(
		"freeze", "Freeze", false, GamePackArt.ICON_FREEZE, true
	)
	_freeze_button.name = "FreezeButton"
	_freeze_button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_freeze_button.pressed.connect(func() -> void: freeze_pressed.emit())
	right.add_child(_freeze_button)

	var gap := Control.new()
	gap.name = "ShopGap"
	gap.custom_minimum_size = Vector2(0, _stage_gap())
	gap.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(gap)

	_shop_panel = SellDrop.new()
	_shop_panel.name = "ShopPanel"
	_shop_panel.sell_dropped.connect(func(payload: Dictionary) -> void: sell_dropped.emit(payload))
	_shop_panel.hover_changed.connect(func(hovering: bool, refund: int) -> void: sell_hover.emit(hovering, refund))
	add_child(_shop_panel)
	_shop_row = _shop_panel.row

	_sell_hint = UIControls.label("", UITheme.font_size("font-caption"), false)
	_sell_hint.name = "SellHint"
	_sell_hint.set_anchors_preset(Control.PRESET_TOP_RIGHT)
	_sell_hint.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	_sell_hint.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	_sell_hint.add_theme_color_override("font_color", UITheme.color("color-accent"))
	_sell_hint.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_sell_hint.visible = false
	_shop_panel.stack.add_child(_sell_hint)

	var hint_center := CenterContainer.new()
	hint_center.name = "BuyHintCenter"
	hint_center.set_anchors_preset(Control.PRESET_FULL_RECT)
	hint_center.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_shop_panel.stack.add_child(hint_center)
	_buy_hint = UIControls.pill_label("", "danger", "font-body-sm")
	_buy_hint.name = "BuyHint"
	_buy_hint.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_buy_hint.visible = false
	hint_center.add_child(_buy_hint)

	_buy_hint_timer = Timer.new()
	_buy_hint_timer.name = "BuyHintTimer"
	_buy_hint_timer.one_shot = true
	_buy_hint_timer.wait_time = BUY_HINT_SECONDS
	_buy_hint_timer.timeout.connect(func() -> void: _buy_hint.visible = false)
	add_child(_buy_hint_timer)


## 商店车道控件：页面级车道背景按它的矩形取位。
func shop_lane() -> Control:
	return _shop_panel


func _notification(what: int) -> void:
	if what == NOTIFICATION_DRAG_BEGIN:
		var payload: Variant = get_viewport().gui_get_drag_data()
		if payload is Dictionary and payload.has("shopSlot"):
			_begin_shop_drag(int(payload.get("shopSlot", -1)))
	elif what == NOTIFICATION_DRAG_END:
		_end_shop_drag()


## 起手与棋盘卡一致：隐藏被拖商店卡，并在原位放同尺寸透明占位，保持槽位布局。
func _begin_shop_drag(slot: int) -> void:
	var card := _shop_card_at(slot)
	if card == null:
		return
	_shop_row.begin_drag_preview(card, "ShopDragSpacer")


## 结束预览（落点或取消）：移除占位并恢复原商店卡。
func _end_shop_drag() -> void:
	_shop_row.end_drag_preview()


func _shop_card_at(slot: int) -> ShopCard:
	for child in _shop_row.get_children():
		var card := child as ShopCard
		if card != null and int(card.payload.get("shopSlot", -1)) == slot:
			return card
	return null


func refresh(state: GameUiState) -> void:
	if detail != null and is_instance_valid(detail):
		var seller := find_child("SellerTile", true, false)
		if seller != null:
			detail.track(seller, {"detail_kind": "seller"})
	_refresh_actions(state)
	_refresh_shop(state)
	_shop_panel.enabled = state.can_play
	if not _shop_panel.enabled:
		_sell_hint.visible = false
	_buy_hint.visible = false
	_buy_hint_timer.stop()


## 出售悬停提示由页面回调转入：松手返还金额来自拖拽数据。
func set_sell_hint(hovering: bool, refund: int) -> void:
	_sell_hint.text = tr("ui.game.recruit.sell_hint") % refund
	_sell_hint.visible = hovering


func _refresh_actions(state: GameUiState) -> void:
	var aff: Dictionary = state.self_state.get("affordances", {})
	var blocked := state.stale or state.expired or state.target_pending

	var upgrade_cost: Variant = state.self_state.get("upgradeCost")
	_upgrade_button.set_cost(-1 if upgrade_cost == null else int(upgrade_cost))
	_upgrade_button.disabled = blocked or not bool(aff.get("canUpgradeEra", false))
	var upgrade_text := (
		tr("ui.game.side_panel.era_max")
		if upgrade_cost == null
		else tr("ui.game.side_panel.upgrade_cost") % int(upgrade_cost)
	)
	var upgrade_reason: Variant = aff.get("upgradeDisabledReason")
	if upgrade_reason != null:
		upgrade_text += "\n" + UIWording.error_text(str(upgrade_reason))
	_upgrade_button.accessibility_name = upgrade_text

	_reroll_button.set_cost(int(state.self_state.get("rerollCost", 0)))
	_reroll_button.disabled = blocked or not bool(aff.get("canReroll", false))
	_reroll_button.accessibility_name = tr("ui.game.side_panel.reroll_cost") % int(
		state.self_state.get("rerollCost", 0)
	)

	_freeze_button.disabled = (
		blocked
		or state.self_eliminated()
		or state.phase != Protocol.PHASE_RECRUIT
		or state.recruited
	)
	# 冻结标记跨回合保留，但解冻权只在冻结的当回合有效，按钮态跟随 `canUnfreeze`。
	var can_unfreeze := bool(aff.get("canUnfreeze", false))
	_freeze_button.set_active(can_unfreeze)
	_freeze_button.accessibility_name = tr(
		"ui.game.side_panel.unfreeze" if can_unfreeze else "ui.game.side_panel.freeze"
	)


func _refresh_shop(state: GameUiState) -> void:
	# 拖拽途中重建会整块换掉槽位：清空时一并取消旧占位与旧卡。
	_shop_row.clear_slots()
	var aff: Dictionary = state.self_state.get("affordances", {})
	var rendered := 0
	for slot: Variant in state.self_state.get("shop", []):
		var index := int(slot.get("index", 0))
		var card_id := CardText.optional_text(slot.get("cardId"))
		if card_id == "":
			continue
		var slot_aff := _find_by_index(aff.get("shopSlots", []), index)
		var buyable := not state.stale and not state.expired and bool(slot_aff.get("buyable", false))
		var entry := CardDB.card(card_id)
		var panel := ShopCard.new()
		panel.name = "ShopSlot%d" % index
		panel.install_rim()
		panel.custom_minimum_size = Vector2(UITheme.stage_metric("minion-card-width"), UITheme.stage_metric("minion-card-height"))
		panel.payload = {
			"epoch": state.epoch,
			"shopSlot": index,
			"instanceId": str(slot.get("instanceId", "")),
			"cardId": card_id,
			"buyable": buyable,
			"disabledReason": slot_aff.get("disabledReason"),
		}
		panel.set_meta("target_zone", "shop")
		panel.set_meta("target_id", str(slot.get("instanceId", "")))
		panel.drag_allowed = state.can_drag(buyable)
		panel.drag_denied.connect(_on_drag_denied.bind(panel))
		panel.add_child(ShopCardFace.build(card_id, entry, bool(slot.get("frozen", false))))
		if detail != null and is_instance_valid(detail):
			detail.track(panel, {
				"detail_kind": "shop",
				"cardId": card_id,
				"disabledReason": slot_aff.get("disabledReason"),
			})
		_shop_row.add_child(panel)
		rendered += 1
	# 流式卡行按单卡计算最小宽度；显式给出整行宽度才能保持单行居中。
	_shop_row.set_capacity(rendered)


func _find_by_index(items: Array, index: int) -> Dictionary:
	for item: Variant in items:
		if int(item.get("index", -1)) == index:
			return item
	return {}


## 不可购买的商店卡被尝试拖拽：只反馈原因，不交出拖拽数据，也不改变卡片外观。
func _on_drag_denied(card: ShopCard) -> void:
	Sfx.play_cue(Sfx.CUE_DRAG_DENIED)
	var reason: Variant = card.payload.get("disabledReason")
	if reason == null or str(reason) == "":
		return
	_buy_hint.text = UIWording.error_text(str(reason))
	_buy_hint.visible = true
	_buy_hint_timer.start()
