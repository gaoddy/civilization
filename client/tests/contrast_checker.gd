class_name ContrastChecker
## WCAG 对比度计算工具：验证前景色与背景色的对比度是否满足可访问性标准

## 计算两种颜色的对比度比率（WCAG 2.1 标准）
static func check_contrast(fg: Color, bg: Color) -> float:
	var l1: Variant = _relative_luminance(fg)
	var l2: Variant = _relative_luminance(bg)
	var lighter: Variant = max(l1, l2)
	var darker: Variant = min(l1, l2)
	return (lighter + 0.05) / (darker + 0.05)


## 是否满足 WCAG AA 标准（≥ 4.5:1）
static func meets_wcag_aa(fg: Color, bg: Color) -> bool:
	return check_contrast(fg, bg) >= 4.5


## 计算相对亮度（WCAG 定义）
static func _relative_luminance(c: Color) -> float:
	var r: Variant = _linearize(c.r)
	var g: Variant = _linearize(c.g)
	var b: Variant = _linearize(c.b)
	return 0.2126 * r + 0.7152 * g + 0.0722 * b


## 线性化 RGB 通道值
static func _linearize(channel: float) -> float:
	if channel <= 0.03928:
		return channel / 12.92
	else:
		return pow((channel + 0.055) / 1.055, 2.4)
