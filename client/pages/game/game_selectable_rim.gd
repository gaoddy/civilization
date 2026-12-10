class_name GameSelectableRim
extends RefCounted
## 对局页可选外圈的取色与角标参数：把资源包线色、目标框贴图与按包角标参数一次配好。
##
## 页面与页面内组件只调本入口，不各自拼 `GamePackArt` 与 `AimMarkStyle`；
## 视觉行为与状态由共享层 `SelectableRim` 承担。


## 挂到卡片/面板：同时把面板内容按 `gutter` 内缩。
static func attach_panel(host: Control, opts: Dictionary = {}) -> SelectableRim:
	return SelectableRim.attach_panel(host, _merged(opts))


## 挂到按钮等自由布局控件：内容内缩由调用方自己完成。
static func attach(host: Control, opts: Dictionary = {}) -> SelectableRim:
	return SelectableRim.attach(host, _merged(opts))


static func _merged(opts: Dictionary) -> Dictionary:
	var merged := {
		"color": GamePackArt.aim_line_color(),
		"mark_texture": GamePackArt.texture(GamePackArt.AIM_TARGET_FRAME),
		"mark_style": AimMarkStyle.for_pack(),
	}
	merged.merge(opts, true)
	return merged
