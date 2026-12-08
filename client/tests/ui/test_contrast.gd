extends Node
## WCAG 对比度验证测试

var _failures := 0

const DARK_BG = Color("#070a0f")
const LIGHT_TEXT = Color("#f5f5f5")


func _ready() -> void:
	test_light_text_on_dark_bg_meets_wcag()
	test_all_era_main_colors_darken_properly()

	if _failures > 0:
		print("FAILED: %d test(s) failed" % _failures)
		get_tree().quit(1)
		return
	print("test_contrast PASS")
	get_tree().quit(0)


func test_light_text_on_dark_bg_meets_wcag() -> void:
	var ratio: Variant = ContrastChecker.check_contrast(LIGHT_TEXT, DARK_BG)
	_check(ratio >= 4.5, "Light text on dark bg should meet WCAG AA (ratio: %.2f)" % ratio)
	_check(ContrastChecker.meets_wcag_aa(LIGHT_TEXT, DARK_BG), "meets_wcag_aa should return true")


func test_all_era_main_colors_darken_properly() -> void:
	for era in range(7):
		var main_color: Variant = UITheme.ERA_COLORS[era].main
		var darkened: Variant = main_color.darkened(0.80)  # 15-20% 明度
		var ratio: Variant = ContrastChecker.check_contrast(LIGHT_TEXT, darkened)
		_check(ratio >= 4.5, "Era %d darkened main + light text should meet WCAG AA (ratio: %.2f)" % [era, ratio])


func _check(condition: bool, message: String) -> void:
	if not condition:
		print("FAIL: %s" % message)
		_failures += 1
