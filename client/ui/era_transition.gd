class_name EraTransition
extends Node
## 时代转换动画系统：全局时代切换时的 0.3 秒交叉淡入效果
##
## 使用方式：
## - 对局页面：监听 shop_level 变化，调用 transition_to_era(era_index)
## - 非对局页面：页面初始化时调用 set_era_immediate(era_index) 无动画设置

## 转换动画时长（秒）
const TRANSITION_DURATION := 0.3

## 当前激活的时代索引 (0-6)，-1 表示未初始化
var current_era: int = -1

## 动画进行中标志
var _transitioning := false

## Tween 动画实例
var _tween: Tween = null


## 立即设置时代（无动画）：用于页面初始化或非对局页面
## @param era_index 时代索引 (0-6)
func set_era_immediate(era_index: int) -> void:
	if era_index < 0 or era_index > 6:
		push_error("Invalid era_index: %d, must be 0-6" % era_index)
		return

	current_era = era_index
	_transitioning = false

	# 停止所有正在进行的动画
	if _tween != null and _tween.is_running():
		_tween.kill()

	# 通知所有需要更新时代装饰的组件
	era_changed.emit(era_index)


## 过渡到新时代（带动画）：用于对局中的时代演进
## @param era_index 目标时代索引 (0-6)
func transition_to_era(era_index: int) -> void:
	if era_index < 0 or era_index > 6:
		push_error("Invalid era_index: %d, must be 0-6" % era_index)
		return

	# 相同时代不需要转换
	if current_era == era_index:
		return

	# 正在转换中，取消当前动画
	if _transitioning and _tween != null and _tween.is_running():
		_tween.kill()

	var old_era := current_era
	current_era = era_index
	_transitioning = true

	# 创建交叉淡入动画
	_tween = create_tween()
	_tween.set_parallel(false)

	# 通知开始转换（供 UI 组件准备双层叠加）
	era_transition_start.emit(old_era, era_index)

	# 等待动画时长
	_tween.tween_interval(TRANSITION_DURATION)

	# 动画完成后通知
	_tween.tween_callback(func() -> void:
		_transitioning = false
		era_transition_complete.emit(era_index)
		era_changed.emit(era_index)
	)


## 时代变更信号：立即设置或动画完成后发出
## @param era_index 新的时代索引 (0-6)
signal era_changed(era_index: int)

## 时代转换开始信号：动画开始时发出，供 UI 组件准备双层叠加
## @param old_era 旧时代索引
## @param new_era 新时代索引
signal era_transition_start(old_era: int, new_era: int)

## 时代转换完成信号：动画结束时发出
## @param era_index 新的时代索引
signal era_transition_complete(era_index: int)


## 获取当前时代索引
func get_current_era() -> int:
	return current_era


## 是否正在转换中
func is_transitioning() -> bool:
	return _transitioning
