extends Node
## EraTransition 时代转换动画测试

var _failures := 0
var _era_transition: EraTransition

func _ready() -> void:
	_era_transition = EraTransition.new()
	add_child(_era_transition)

	test_set_era_immediate()
	test_transition_to_era()
	test_invalid_era_index()
	test_signal_emission()

	if _failures > 0:
		print("test_era_transition FAIL: %d failures" % _failures)
		get_tree().quit(1)
	else:
		print("test_era_transition PASS")
		get_tree().quit(0)


func test_set_era_immediate() -> void:
	_era_transition.set_era_immediate(3)

	if _era_transition.get_current_era() != 3:
		print("FAIL: set_era_immediate - current_era mismatch")
		_failures += 1

	if _era_transition.is_transitioning():
		print("FAIL: set_era_immediate - should not be transitioning")
		_failures += 1


func test_transition_to_era() -> void:
	_era_transition.set_era_immediate(1)
	_era_transition.transition_to_era(4)

	if _era_transition.get_current_era() != 4:
		print("FAIL: transition_to_era - current_era not updated")
		_failures += 1

	if not _era_transition.is_transitioning():
		print("FAIL: transition_to_era - should be transitioning")
		_failures += 1


func test_invalid_era_index() -> void:
	var old_era := _era_transition.get_current_era()

	# 测试无效索引（应推送错误但不崩溃）
	_era_transition.set_era_immediate(-1)
	_era_transition.set_era_immediate(7)
	_era_transition.transition_to_era(-1)
	_era_transition.transition_to_era(100)

	# 时代不应改变
	if _era_transition.get_current_era() != old_era:
		print("FAIL: invalid_era_index - era should not change")
		_failures += 1


func test_signal_emission() -> void:
	var signal_received := false
	var received_era := -1

	_era_transition.era_changed.connect(func(era: int) -> void:
		signal_received = true
		received_era = era
	)

	_era_transition.set_era_immediate(5)

	await get_tree().process_frame

	if not signal_received:
		print("FAIL: signal_emission - era_changed signal not emitted")
		_failures += 1

	if received_era != 5:
		print("FAIL: signal_emission - wrong era in signal")
		_failures += 1
