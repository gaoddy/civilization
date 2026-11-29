class_name CardFx
extends RefCounted
## 卡牌动效：三连升星时的金光闪烁与粒子爆发。
##
## 只做视觉，不参与布局与逻辑；动效挂到卡片内，动画结束后自行释放。
## 金光与粒子都用固定数量与固定角度，不依赖随机数。

## 金光闪烁时长（秒）。
const FLASH_DURATION := 0.28
## 粒子爆发的时长（秒）。
const BURST_DURATION := 0.55
## 粒子数量、初速与重力。
const BURST_COUNT := 14
const BURST_SPEED := 92.0
const BURST_GRAVITY := 110.0


## 从卡面中心向四周飞散的金色小点；按帧推进，结束后自动释放。
class Burst extends Control:
	var duration := BURST_DURATION
	var gravity := BURST_GRAVITY
	var sparks: Array[Dictionary] = []
	var _t := 0.0

	func _init() -> void:
		mouse_filter = Control.MOUSE_FILTER_IGNORE
		set_anchors_preset(Control.PRESET_FULL_RECT)

	func _process(delta: float) -> void:
		_t += delta
		for spark in sparks:
			var vel: Vector2 = spark["vel"]
			vel.y += gravity * delta
			spark["vel"] = vel
			spark["pos"] = (spark["pos"] as Vector2) + vel * delta
		queue_redraw()
		if _t >= duration:
			queue_free()

	func _draw() -> void:
		var k := clampf(_t / duration, 0.0, 1.0)
		var fade := 1.0 - k
		var color := UITheme.color("color-star")
		for spark in sparks:
			draw_circle(
				spark["pos"],
				float(spark["size"]) * (1.0 - k * 0.5),
				UITheme.fade(color, fade),
			)


## 在卡片上播放升星特效：一次金光闪烁 + 一束金色粒子。
## 卡片必须已在场景树内，否则直接跳过。
static func star_up(card: Control) -> void:
	if card == null or not card.is_inside_tree():
		return
	# 金光：整卡铺一层金色，快速亮起后淡出。
	var flash := ColorRect.new()
	flash.name = "StarUpFlash"
	flash.color = UITheme.color("color-star")
	flash.modulate.a = 0.0
	flash.mouse_filter = Control.MOUSE_FILTER_IGNORE
	flash.set_anchors_preset(Control.PRESET_FULL_RECT)
	card.add_child(flash)
	var tween := card.create_tween()
	tween.tween_property(flash, "modulate:a", 0.55, FLASH_DURATION * 0.4)
	tween.tween_property(flash, "modulate:a", 0.0, FLASH_DURATION * 0.6)
	tween.tween_callback(flash.queue_free)

	# 粒子：从卡面中心向四周均匀飞散。
	var burst := Burst.new()
	var center := card.size * 0.5
	for index in BURST_COUNT:
		var angle := -PI * 0.5 + (float(index) / float(BURST_COUNT)) * TAU
		var speed := BURST_SPEED * (0.6 + 0.4 * fmod(float(index) * 0.37, 1.0))
		burst.sparks.append({
			"pos": center,
			"vel": Vector2(cos(angle), sin(angle)) * speed,
			"size": 1.6 + 1.2 * fmod(float(index) * 0.53, 1.0),
		})
	card.add_child(burst)
