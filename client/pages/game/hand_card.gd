class_name HandCard
extends PanelContainer
## 手牌卡：拖拽是唯一出牌方式，点击不产生任何意图。
##
## 页面把「现在能不能拖」汇总成 [`HandCard.drag_allowed`]（阶段、视图新鲜度、
## 倒计时、连接、待选与 `playable`），本控件只负责在被允许时交出拖拽数据。
## 拖拽数据同时带上页面视图版本 `epoch`：落点方按它判断这次拖拽是否已过期。
## 本卡同时也是商店卡拖入手牌区的落点：接受可购买的商店卡数据并转发给手牌行。

## {epoch, handIndex, instanceId, cardId, cardKind: "minion"|"effect", requiresTarget, targets}
## `targets` 为服务端下发的合法目标 `{zone, id}`，只有需要目标的效果牌非空。
var payload: Dictionary = {}

var drag_allowed := false:
	set(value):
		drag_allowed = value
		_sync_rim()

## 可选外圈；挂载时把面板内容向内收出空隙，外圈层铺满整个卡片容器。
var rim: SelectableRim = null


## 挂可选外圈并把面板内容向内收出空隙；同一实例只执行一次。
func install_rim(opts: Dictionary = {}) -> SelectableRim:
	if rim != null:
		return rim
	# 卡容器不画背景与描边：背景与边框只属于卡面本身，外层空隙全部留给可选外圈。
	add_theme_stylebox_override("panel", UITheme.panel_style("bare"))
	rim = GameSelectableRim.attach_panel(self, opts)
	_sync_rim()
	return rim


## 拖拽真正开始时同步发出，供手牌槽在复制预览之前复位悬停缩放。
signal drag_started

## 需要目标的牌拖到本卡（本人手牌候选）上松手时发出。
signal target_dropped(data: Dictionary, target: Dictionary)

## 商店卡拖到本卡上松手时发出，由手牌行统一上抛给页面。
signal shop_dropped(payload: Dictionary)


func _ready() -> void:
	if not has_theme_stylebox_override("panel"):
		# 未挂外圈的实例同样保持透明；拖拽预览副本沿用复制来的内缩样式。
		add_theme_stylebox_override("panel", UITheme.panel_style("bare"))


func _get_drag_data(at_position: Vector2) -> Variant:
	if not drag_allowed or payload.is_empty():
		return null
	# 预览会复制当前的 scale/pivot，必须先复位悬停再复制。
	# `at_position` 是悬停放大后的局部坐标，先换算到画布再按复位后的卡片取起手点。
	var grabbed := get_global_transform_with_canvas() * at_position
	drag_started.emit()
	# 起手后卡片进入拖拽态，不再显示可选外圈呼吸；拖拽结束由 `_notification` 恢复。
	if rim != null:
		rim.set_available(false)
	var grab := get_global_transform_with_canvas().affine_inverse() * grabbed
	# 需要目标的效果牌由瞄准层画弧线：不再生成跟手卡牌，原卡保留作为弧线起点。
	if _aims_at_target():
		return payload.duplicate()
	var preview := duplicate() as Control
	preview.modulate = UITheme.alpha("color-white", UITheme.opacity("preview-dim"))
	preview.custom_minimum_size = custom_minimum_size
	set_drag_preview(UIDrag.preview(preview, grab, self))
	# 预览卡已经跟手，原槽位不再留一张同样的卡。
	visible = false
	return payload.duplicate()


## 需要目标且服务端下发了候选的效果牌：拖拽只显示瞄准弧线。
func _aims_at_target() -> bool:
	return (
		str(payload.get("cardKind", "")) == "effect"
		and bool(payload.get("requiresTarget", false))
		and not Array(payload.get("targets", [])).is_empty()
	)


## 拖拽结束（落点或取消）恢复原卡：预览层由引擎释放，手牌回到原槽位。
func _notification(what: int) -> void:
	if what == NOTIFICATION_DRAG_END:
		visible = true
		_sync_rim()


func _can_drop_data(_at_position: Vector2, data: Variant) -> bool:
	return not _accepted_target(data).is_empty() or HandDrop.accepts_shop(data)


func _drop_data(_at_position: Vector2, data: Variant) -> void:
	var target := _accepted_target(data)
	if not target.is_empty():
		target_dropped.emit(data as Dictionary, target)
		return
	if HandDrop.accepts_shop(data):
		shop_dropped.emit((data as Dictionary).duplicate())


## 本卡作为手牌目标候选时返回拖拽数据里的该候选；否则返回空字典。
##
## 只接受「需要目标的效果牌」；拖到自己身上（实例编号相同）一律拒绝。
func _accepted_target(data: Variant) -> Dictionary:
	if not (data is Dictionary):
		return {}
	var dragged: Dictionary = data
	if not dragged.has("handIndex") or str(dragged.get("cardKind", "")) != "effect":
		return {}
	if not bool(dragged.get("requiresTarget", false)):
		return {}
	var own_id := str(payload.get("instanceId", ""))
	if own_id == "" or own_id == str(dragged.get("instanceId", "")):
		return {}
	for candidate: Variant in dragged.get("targets", []):
		if not (candidate is Dictionary):
			continue
		if str(candidate.get("zone", "")) == "hand" and str(candidate.get("id", "")) == own_id:
			return candidate
	return {}


## 可选态跟随「现在能不能拖」，与拖拽起手同一判定。
func _sync_rim() -> void:
	if rim != null:
		rim.set_available(drag_allowed)
