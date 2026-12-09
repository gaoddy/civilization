class_name EraGlyph
extends CornerBadge
## 时代象形角标：深底、时代色铜边与顶部受光由 `CornerBadge` 承担，这里只画象形。
##
## 象形按时代合金色提亮，不参与悬停与点击。

static func create(era_value: String, side: int) -> EraGlyph:
	var node := EraGlyph.new()
	node.name = "EraGlyph"
	node._setup_badge(CornerBadge.Kind.ERA, 0, "", float(side))
	node.era_id = era_value
	node.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return node


## 图标收进底盘里侧，按时代合金色提亮。
func _draw_content() -> void:
	var tint := FrameMaterial.tint_for_era(era_id)
	var inset := size * 0.16
	Icons.draw_era(
		self,
		era_id,
		Rect2(inset, size - inset * 2.0),
		tint.lightened(0.35),
		1.8,
	)
