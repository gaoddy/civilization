class_name PillButton
extends Button
## 胶囊按钮：全局共用的圆角药丸按钮，单行文本，视觉取值来自 `UITheme.pill_button_style`。
##
## 只发出继承的 `pressed` 信号，不构造业务意图；变体决定底色与文字色。

const VARIANTS := ["neutral", "primary", "danger"]

var variant := "neutral"


## 高度统一取 `UITheme.pill_button_height()`，不在调用方传值；需要改尺寸时改共享层。
func _init(text_value := "", variant_value := "neutral") -> void:
	variant = variant_value if VARIANTS.has(variant_value) else "neutral"
	text = text_value
	focus_mode = Control.FOCUS_ALL
	custom_minimum_size = Vector2(0, UITheme.pill_button_height())
	add_theme_font_size_override("font_size", UITheme.font_size("font-body-sm"))
	_apply_styles()


## 切换变体；未知变体回落到 neutral。
func set_variant(value: String) -> void:
	variant = value if VARIANTS.has(value) else "neutral"
	_apply_styles()


func _apply_styles() -> void:
	for state: Variant in ["normal", "hover", "pressed", "hover_pressed", "focus", "disabled"]:
		add_theme_stylebox_override(state, UITheme.pill_button_style(variant, state))
	var text_color := (
		UITheme.color("color-bg")
		if variant == "primary"
		else UITheme.color("color-text")
	)
	for state: Variant in ["font_color", "font_hover_color", "font_pressed_color", "font_focus_color"]:
		add_theme_color_override(state, text_color)
	add_theme_color_override("font_disabled_color", UITheme.color("color-text-muted"))
	# 材质与 `styled_button` 一致：可操作表面带引导流光。
	FrameMaterial.apply(self, FrameMaterial.Style.BEVEL, {"guide": true})
