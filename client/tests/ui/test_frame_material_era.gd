extends Node
## FrameMaterial 时代装饰集成测试

var _failures := 0

func _ready() -> void:
	test_set_era_decoration_valid_range()
	test_set_era_decoration_invalid_range()
	test_era_decoration_without_material()

	if _failures > 0:
		print("test_frame_material_era FAIL: %d failures" % _failures)
		get_tree().quit(1)
	else:
		print("test_frame_material_era PASS")
		get_tree().quit(0)


func test_set_era_decoration_valid_range() -> void:
	var panel := Panel.new()
	add_child(panel)
	panel.size = Vector2(200, 100)

	# 先应用 FrameMaterial
	FrameMaterial.apply(panel, FrameMaterial.Style.BEVEL)

	# 设置时代装饰
	for era in range(7):
		FrameMaterial.set_era_decoration(panel, era, 0.5)
		var overlay := panel.get_node_or_null("FrameMaterialOverlay")
		if overlay == null:
			print("FAIL: set_era_decoration valid range - overlay not found for era %d" % era)
			_failures += 1
			continue

		if not overlay.has_meta("era_index"):
			print("FAIL: set_era_decoration valid range - era_index meta missing for era %d" % era)
			_failures += 1
		elif overlay.get_meta("era_index") != era:
			print("FAIL: set_era_decoration valid range - era_index mismatch for era %d" % era)
			_failures += 1

		if not overlay.has_meta("glow_strength"):
			print("FAIL: set_era_decoration valid range - glow_strength meta missing for era %d" % era)
			_failures += 1
		elif not is_equal_approx(overlay.get_meta("glow_strength"), 0.5):
			print("FAIL: set_era_decoration valid range - glow_strength mismatch for era %d" % era)
			_failures += 1

	panel.queue_free()


func test_set_era_decoration_invalid_range() -> void:
	var panel := Panel.new()
	add_child(panel)
	panel.size = Vector2(200, 100)

	FrameMaterial.apply(panel, FrameMaterial.Style.BEVEL)

	# 测试无效时代索引（应推送错误但不崩溃）
	FrameMaterial.set_era_decoration(panel, -1)
	FrameMaterial.set_era_decoration(panel, 7)
	FrameMaterial.set_era_decoration(panel, 100)

	panel.queue_free()


func test_era_decoration_without_material() -> void:
	var panel := Panel.new()
	add_child(panel)
	panel.size = Vector2(200, 100)

	# 未应用 FrameMaterial 时调用（应推送警告但不崩溃）
	FrameMaterial.set_era_decoration(panel, 3)

	panel.queue_free()
