extends Control
## 可选外圈三态对比：在对局页实景上把商店卡分别置为可选、目标与目标命中。
##
## 入口：`make ui-preview SETUP=res://tests/previews/selectable_rim_lab.gd FIXTURE=game`
## 手机档位：加 `DEVICE=phone`。只改外圈状态，不改页面布局与卡牌数据。

const PAGE_SCENE := "res://pages/game/game.tscn"

var _page: Control = null


static func build(opts: Dictionary = {}) -> Node:
	var root := Control.new()
	root.name = "SelectableRimLab"
	root.set_anchors_preset(Control.PRESET_FULL_RECT)
	var packed := load(PAGE_SCENE) as PackedScene
	if packed != null:
		var page := packed.instantiate() as Control
		page.name = "PreviewPage"
		root.add_child(page)
	var lab := new()
	lab.name = "SelectableRimLabController"
	root.add_child(lab)
	root.tree_entered.connect(func() -> void: lab._start(), CONNECT_ONE_SHOT)
	return root


func _start() -> void:
	set_anchors_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_page = get_parent().get_node_or_null("PreviewPage") as Control
	_show_hint()
	# `tree_entered` 早于本节点拿到 `get_tree()`，状态等进入场景树后再套。
	_apply_states.call_deferred()


func _apply_states() -> void:
	await get_tree().process_frame
	await get_tree().process_frame
	if _page == null:
		return
	var cards: Array[Control] = []
	for node in _page.find_children("ShopSlot*", "", true, false):
		var card := node as Control
		if card != null and card.get("rim") is SelectableRim:
			cards.append(card)
	if cards.is_empty():
		print("SELECTABLE_RIM_LAB shops=0")
		return
	# 第一张保持页面给出的可选态，第二张置目标态，第三张起置目标命中态。
	for index in cards.size():
		var rim := cards[index].get("rim") as SelectableRim
		rim.set_available(true)
		if index >= 1:
			rim.set_target(true)
			rim.set_target_hovered(index >= 2)
	print("SELECTABLE_RIM_LAB shops=%d target=%d" % [cards.size(), cards.size() - 1])


func _show_hint() -> void:
	var label := UIControls.label(
		"左：可选（外圈呼吸） · 中：目标（四角角标） · 右：目标命中（放大提亮）",
		UITheme.font_size("font-body"),
		true,
	)
	label.name = "SelectableRimHint"
	label.set_anchors_preset(Control.PRESET_TOP_WIDE)
	label.offset_top = UITheme.space("space-lg")
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(label)
