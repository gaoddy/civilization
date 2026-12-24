class_name UIDrag
extends RefCounted
## 拖拽预览构造：让指针停在起手时的卡片位置，而不是 Godot 默认的预览左上角贴指针。


## Viewport 在拖拽中每帧把预览控件的位置设成指针位置，直接偏移预览会被覆盖；
## 这里用包裹层承载被拖卡片，并按起手点 `at_position` 反向偏移。
static func preview(card: Control, at_position: Vector2, context: Node = null) -> Control:
	# 拖拽预览不参与交互：去掉源卡的可选外圈层，避免副本带着失效外圈进入拖拽状态。
	strip_rim(card)
	# duplicate() 的副本与源卡共享 ShaderMaterial 等材质资源；副本进树执行 `_ready`
	# 同步材质参数会串改源卡，预览必须在接入前持有自己的材质副本。
	_isolate_materials(card)
	var holder := Control.new()
	holder.name = "DragPreview"
	holder.mouse_filter = Control.MOUSE_FILTER_IGNORE
	# 预览卡本身不在树上，缩放要从发起拖拽的节点取。
	var scale := UILayout.root_scale(context if context != null else card)
	holder.scale = Vector2(scale, scale)
	card.mouse_filter = Control.MOUSE_FILTER_IGNORE
	# 起手点是内容框局部单位；包裹层按同一比例缩放，子节点偏移不能再除缩放。
	card.position = -at_position
	holder.add_child(card)
	return holder


## 预览副本去掉可选外圈层：副本里的外圈没有宿主引用，拖拽中不应保留。
static func strip_rim(card: Control) -> void:
	if card == null:
		return
	var holder := card.get_node_or_null(SelectableRim.HOLDER_NAME)
	if holder == null:
		return
	card.remove_child(holder)
	holder.queue_free()


## 预览副本的材质与源卡隔离：逐个复制子树里已挂载的材质。
static func _isolate_materials(node: Node) -> void:
	if node is CanvasItem:
		var item := node as CanvasItem
		if item.material != null:
			item.material = item.material.duplicate()
	for child in node.get_children():
		_isolate_materials(child)
