class_name GamePlayersRail
extends PanelContainer
## 左栏座位列：按服务端名次升序（第 1 名在最上），每个座位是 `GameSeatItem`，
## 头像铺满框内、血条叠在头像底部内侧；悬停显示该座位的详情，
## 详情里同时给出身份与对战记录，不再有点击展开的战报浮层。
##
## 只读 `GameUiState.view`，不持有页面门控与意图。8 席固定一屏放下，不使用滚动容器；
## 座位行按栏内实际高度手动排布，不参与左栏最小尺寸，避免行高反过来撑大页面。
##
## 行按 `playerId` 复用：名次变化时不解散整列，而是把需要换位的相邻两行成对补间交换，
## 一趟里不相邻的对同时交换、相邻的对下一趟再换，读起来是一对对座位互换；
## 生命、托管、阶段等其它刷新只更新行内容，不触发任何位移。
## 相邻两两交换按奇偶趟推进（奇偶排序），能把任意名次变化拆成有限趟的相邻互换。

## 相邻一对座位交换的补间时长；一整趟内各对同时播放。
const SWAP_SECONDS := 0.16

## 行边长下限：再小也放不下倒角框与头像。
const MIN_ROW_SIDE := 24

## 上一趟奇偶排序的趟数上限：8 席最多 8 趟，超出视为状态异常并直接落位。
const MAX_PASSES := 16

## 上一次刷新传入的快照：左栏尺寸变化时按它原地重建。
var _last_state: GameUiState

## 同页面的详情层，由页面注入；悬停座位行时登记。
var detail: DetailLayer = null

var _rail: Control
## 最近一次构行使用的行边长；左栏尺寸变化后据此判断是否需要重排。
var _last_side := 0
## 按 `playerId` 复用的座位行。
var _rows := {}
## 当前视觉顺序（`playerId` 列表），与 `_target_order` 的差异由两两交换逐步消掉。
var _order: Array = []
## 本次刷新的目标顺序。
var _target_order: Array = []
## 是否正在播放重排；播放期间的新刷新只更新内容，不打断正在进行的交换。
var _animating := false
## 当前重排的趟驱动：一趟内所有互换同时补间，间隔结束后接下一趟。
var _reorder_tween: Tween = null
## 连续空趟计数：两趟都没有可交换的对即视为已收敛。
var _empty_passes := 0
## 本轮的趟数；超过上限直接落位，防止异常视图让交换链停不下来。
var _pass_count := 0
## 无座位时的空态提示；有座位时移除。
var _empty_hint: Control = null


func _init() -> void:
	name = "PlayersPanel"
	# 面板本身不铺底板：座位栏围框由背景底图提供，面板只负责把座位行按内容区内缩 12px，
	# 让围框两侧石柱落在内边距里、不被行覆盖。
	add_theme_stylebox_override("panel", UITheme.panel_style("transparent"))
	custom_minimum_size = Vector2(UITheme.stage_metric("rail-width"), 0)
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", UITheme.space("space-sm"))
	add_child(box)

	# 普通 Control 承载座位行：行按边长手动排布并垂直居中，行高不进入最小尺寸，
	# 左栏高度因此只由布局分配决定（8 席不滚动，也不把行高拉伸到均分高度）。
	_rail = Control.new()
	_rail.name = "PlayersRail"
	_rail.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_rail.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_rail.mouse_filter = Control.MOUSE_FILTER_IGNORE
	# 尺寸变化后按新的可用空间重算边长；监听左栏自身，避免旧边长撑住布局。
	_rail.resized.connect(_on_rail_resized)
	box.add_child(_rail)


## `animate` 为假时行直接落到目标位置：首次构建、窗口尺寸变化与实验台初始化不播放补间。
func refresh(state: GameUiState, animate := true) -> void:
	_last_state = state
	var players: Array = _sorted_players(state.view)
	if players.is_empty():
		_cancel_reorder()
		_last_side = 0
		_order.clear()
		_target_order.clear()
		_clear_rows()
		_show_empty_hint()
		return
	_hide_empty_hint()
	var side := _seat_side(players.size())
	var side_changed := side != _last_side
	_last_side = side
	var ids: Array = []
	for player: Variant in players:
		var player_id := str(player.get("playerId", ""))
		ids.append(player_id)
		var row := _ensure_row(player_id)
		row.refresh(player, side, state.hp_cap)
		_track_detail(row, player, state)
	_prune_rows(ids)
	# 节点顺序立即跟随新名次：行序是结构事实，位移补间只负责视觉过渡。
	_sync_child_order(ids)

	if not animate or side_changed or _order.is_empty() or not _same_members(ids):
		_cancel_reorder()
		_settle_order(ids)
		_layout_now(side)
		return
	if _animating:
		# 播放中只跟随目标：顺序又变就按新目标重开，否则交换动画自己会走到位。
		if ids != _target_order:
			_target_order = ids.duplicate()
			_start_reorder(side)
		return
	_target_order = ids.duplicate()
	if ids == _order:
		_layout_now(side)
		return
	_start_reorder(side)


## 建立或取回一个座位行；行一旦建立就按 `playerId` 常驻，只在视图里彻底消失时移除。
func _ensure_row(player_id: String) -> GameSeatItem:
	var row := _rows.get(player_id) as GameSeatItem
	if row != null:
		return row
	row = GameSeatItem.new()
	row.setup(player_id)
	_rows[player_id] = row
	_rail.add_child(row)
	return row


## 节点顺序按目标名次重排；位移补间期间行的位置与节点顺序无关，各自独立。
func _sync_child_order(ids: Array) -> void:
	for index in ids.size():
		var row := _rows.get(ids[index]) as GameSeatItem
		if row == null:
			continue
		if row.get_index() != index:
			_rail.move_child(row, index)


## 两组成员一致才算「同一批玩家」：有玩家被替换时不做交换动画，直接落位。
func _same_members(ids: Array) -> bool:
	if ids.size() != _order.size():
		return false
	for player_id: Variant in ids:
		if not _order.has(player_id):
			return false
	return true


func _settle_order(ids: Array) -> void:
	_order = ids.duplicate()
	_target_order = ids.duplicate()


## 立即按当前顺序落位；正在播放的补间全部终止。
func _layout_now(side: int) -> void:
	for index in _order.size():
		var row := _rows.get(_order[index]) as GameSeatItem
		if row == null:
			continue
		row.size = Vector2(side, side)
		_stop_row_tween(row)
		row.position = _slot(index, side)


## 第 `index` 个座位槽的位置：整组上下、左右居中，槽距 = 行边长 + 行距。
func _slot(index: int, side: int) -> Vector2:
	var gap := UITheme.stage_metric("seat-row-gap")
	var count := _order.size()
	var total := count * side + maxi(count - 1, 0) * gap
	var top := maxi(int((_rail.size.y - float(total)) * 0.5), 0)
	var left := maxi(int((_rail.size.x - float(side)) * 0.5), 0)
	return Vector2(left, top + index * (side + gap))


func _start_reorder(side: int) -> void:
	_cancel_reorder()
	_animating = true
	_empty_passes = 0
	_pass_count = 0
	_advance_pass(side, 0)


## 奇偶排序驱动的相邻两两交换：一趟里只交换互不相邻的对，相邻的对留到下一趟。
## 趟与趟之间用 Tween 的回调衔接，节点释放时 Tween 随节点一起结束，不留悬挂协程。
func _advance_pass(side: int, parity: int) -> void:
	if not is_inside_tree():
		return
	if _order == _target_order or _pass_count >= MAX_PASSES:
		_finish_reorder(side)
		return
	var pairs := _swap_pairs(parity)
	if pairs.is_empty():
		_empty_passes += 1
		if _empty_passes >= 2:
			_finish_reorder(side)
			return
		# 空趟不占动画时间，直接换另一组起点继续找可交换的对。
		_advance_pass(side, 1 - parity)
		return
	_empty_passes = 0
	_pass_count += 1
	_begin_swap_pass(pairs, side)
	var tween := create_tween()
	tween.tween_interval(SWAP_SECONDS)
	tween.tween_callback(_apply_pass.bind(pairs, side, 1 - parity))
	_reorder_tween = tween


## 一趟补间结束：把这一趟的交换写回视觉顺序，再按另一组起点推进。
func _apply_pass(pairs: Array, side: int, next_parity: int) -> void:
	for pair: Variant in pairs:
		var index := int(pair)
		if index + 1 >= _order.size():
			continue
		var swap: Variant = _order[index]
		_order[index] = _order[index + 1]
		_order[index + 1] = swap
	_advance_pass(side, next_parity)


func _finish_reorder(side: int) -> void:
	_animating = false
	_reorder_tween = null
	_layout_now(side)


## 本趟可同时交换的相邻对：`parity` 决定从第 0 还是第 1 个槽开始取对。
func _swap_pairs(parity: int) -> Array:
	var pairs: Array = []
	var index := parity
	while index + 1 < _order.size():
		var first := str(_order[index])
		var second := str(_order[index + 1])
		if _target_index(first) > _target_index(second):
			pairs.append(index)
		index += 2
	return pairs


## 播放一趟交换：每对的两行同时补间到对方槽位。
func _begin_swap_pass(pairs: Array, side: int) -> void:
	for pair: Variant in pairs:
		var index := int(pair)
		var first := _rows.get(_order[index]) as GameSeatItem
		var second := _rows.get(_order[index + 1]) as GameSeatItem
		if first == null or second == null:
			continue
		first.size = Vector2(side, side)
		second.size = Vector2(side, side)
		_tween_swap(first, _slot(index + 1, side))
		_tween_swap(second, _slot(index, side))


func _tween_swap(row: Control, target: Vector2) -> void:
	_stop_row_tween(row)
	var tween := create_tween()
	tween.set_ease(Tween.EASE_IN_OUT).set_trans(Tween.TRANS_CUBIC)
	tween.tween_property(row, "position", target, SWAP_SECONDS)
	row.set_meta("seat_tween", tween)


## 取消正在进行的重排：杀掉趟驱动，并把行按当前视觉顺序就地落位。
func _cancel_reorder() -> void:
	if _reorder_tween != null and _reorder_tween.is_valid():
		_reorder_tween.kill()
	_reorder_tween = null
	if _animating:
		_animating = false
		_layout_now(_last_side)


## 终止该行正在播放的补间；没有补间时是空操作。
func _stop_row_tween(row: Control) -> void:
	if not row.has_meta("seat_tween"):
		return
	var previous: Variant = row.get_meta("seat_tween")
	if previous is Tween and (previous as Tween).is_valid():
		(previous as Tween).kill()
	row.remove_meta("seat_tween")


## 该玩家在目标顺序里的槽位；目标里查不到时垫底。
func _target_index(player_id: String) -> int:
	var index := _target_order.find(player_id)
	return index if index >= 0 else _target_order.size()


## 按服务端下发的 `rank` 升序排列，第 1 名在最上；名次相同或缺失时按座位号，
## 无名次的座位排在所有有名次之后。客户端只使用服务端名次排显示顺序，不推导名次。
func _sorted_players(view: Dictionary) -> Array:
	var players: Array = view.get("players", []).duplicate()
	players.sort_custom(
		func(a: Variant, b: Variant) -> Variant:
			var rank_a := _rank_value(a)
			var rank_b := _rank_value(b)
			if rank_a != rank_b:
				return rank_a < rank_b
			return int(a.get("seat", 0)) < int(b.get("seat", 0))
	)
	return players


## 排序用的名次值；`rank` 缺失时用哨兵值垫底。
static func _rank_value(player: Dictionary) -> int:
	var rank: Variant = player.get("rank")
	return int(rank) if rank != null else 1 << 20


## 座位行边长：栏内宽与「人均可用高度」的较小值；行就是头像的方形外框。
## 布局尚未完成（左栏尺寸为 0）时退回 `avatar-rail` 令牌。
func _seat_side(count: int) -> int:
	var fallback := UITheme.stage_metric("avatar-rail")
	if count <= 0 or _rail == null:
		return fallback
	if _rail.size.x <= 0.0 or _rail.size.y <= 0.0:
		return fallback
	# 栏内实际高度即可用高度：座位行手动排布，不再把自身高度撑进最小尺寸。
	var basis := int(_rail.size.y)
	var gap := UITheme.stage_metric("seat-row-gap")
	var by_height := int(floor((basis - float(gap * (count - 1))) / float(count)))
	var by_width := int(floor(_rail.size.x))
	return maxi(mini(by_height, by_width), MIN_ROW_SIDE)


## 左栏尺寸变化后按新的可用空间重算边长；边长没变就不重排。
func _on_rail_resized() -> void:
	if _last_state == null:
		return
	var count := int(_last_state.view.get("players", []).size())
	if count == 0:
		return
	if _seat_side(count) == _last_side:
		return
	call_deferred("_rebuild")


func _rebuild() -> void:
	if _last_state == null or not is_inside_tree():
		return
	refresh(_last_state, false)


## 移除不在本次视图里的行；详情层在下次登记时自行裁掉已释放条目。
func _prune_rows(ids: Array) -> void:
	for player_id: Variant in _rows.keys():
		if ids.has(player_id):
			continue
		var row := _rows[player_id] as GameSeatItem
		_rows.erase(player_id)
		if is_instance_valid(row):
			_rail.remove_child(row)
			row.queue_free()


## 整列清空：玩家列表为空或页面复用前重建。
func _clear_rows() -> void:
	for player_id: Variant in _rows.keys():
		var row := _rows[player_id] as GameSeatItem
		if is_instance_valid(row):
			_stop_row_tween(row)
			_rail.remove_child(row)
			row.queue_free()
	_rows.clear()


func _show_empty_hint() -> void:
	if _empty_hint != null:
		if is_instance_valid(_empty_hint):
			return
		_empty_hint = null
	_empty_hint = UIControls.empty_hint(tr("ui.game.rail.empty"))
	_rail.add_child(_empty_hint)


func _hide_empty_hint() -> void:
	if _empty_hint == null:
		return
	if is_instance_valid(_empty_hint):
		_rail.remove_child(_empty_hint)
		_empty_hint.queue_free()
	_empty_hint = null


## 座位详情需要整份视图：对战记录按 `participantIds` 过滤时要查玩家名。
func _track_detail(row: PanelContainer, player: Dictionary, state: GameUiState) -> void:
	if detail == null or not is_instance_valid(detail):
		return
	detail.track(row, {
		"detail_kind": "seat",
		"player": player,
		"hpCap": state.hp_cap,
		"view": state.view,
	})


## 预览入口：用调用方给出的 GameUiState 构建左栏，避免为预览复制页面的状态装配。
static func preview(opts: Dictionary = {}) -> Node:
	var rail := GamePlayersRail.new()
	var state: GameUiState = opts.get("state")
	if state != null:
		rail.refresh(state)
	return rail
