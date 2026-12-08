extends Node
## 时代配色系统测试

var _failures := 0


func _ready() -> void:
	test_era_colors_dictionary_exists()
	test_prehistoric_colors()
	test_all_eras_have_required_keys()
	test_get_era_color()

	if _failures > 0:
		print("FAILED: %d test(s) failed" % _failures)
		get_tree().quit(1)
		return
	print("test_era_colors PASS")
	get_tree().quit(0)


func test_era_colors_dictionary_exists() -> void:
	_check(UITheme.ERA_COLORS.size() == 7, "Should have 7 era colors")


func test_prehistoric_colors() -> void:
	var prehistoric: Variant = UITheme.ERA_COLORS[0]
	_check(prehistoric.main == Color("#8B4513"), "Prehistoric main color")
	_check(prehistoric.accent == Color("#D2691E"), "Prehistoric accent color")
	_check(prehistoric.glow == Color("#FFF8DC"), "Prehistoric glow color")


func test_all_eras_have_required_keys() -> void:
	for era in range(7):
		var colors: Variant = UITheme.ERA_COLORS[era]
		_check(colors.has("main"), "Era %d should have main color" % era)
		_check(colors.has("accent"), "Era %d should have accent color" % era)
		_check(colors.has("glow"), "Era %d should have glow color" % era)


func test_get_era_color() -> void:
	var prehistoric_main: Variant = UITheme.get_era_color(0, "main")
	_check(prehistoric_main == Color("#8B4513"), "get_era_color(0, main)")

	var future_glow: Variant = UITheme.get_era_color(6, "glow")
	_check(future_glow == Color("#00FFFF"), "get_era_color(6, glow)")


func _check(condition: bool, message: String) -> void:
	if not condition:
		print("FAIL: %s" % message)
		_failures += 1
