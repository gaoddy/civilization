class_name GameEraFlash
extends ColorRect
## 时代转换全屏闪光层：升级时铺一层时代主色，快速亮起后淡出。
##
## 由对局页在首次时代转换时惰性创建并挂到最上层；本身不拦截输入。

## 闪光峰值透明度与进出时长，与 0.3 秒时代转换同步。
const PEAK_ALPHA := 0.28
const FADE_IN_SECONDS := 0.12
const FADE_OUT_SECONDS := 0.18


func _init() -> void:
    name = "EraFlash"
    mouse_filter = Control.MOUSE_FILTER_IGNORE
    set_anchors_preset(Control.PRESET_FULL_RECT)
    modulate.a = 0.0


## 播放一次时代闪光；调用方负责在播放前把本层移到页面最上层。
func flash(era_index: int) -> void:
    color = UITheme.get_era_color(era_index, "main")
    modulate.a = 0.0
    var tween := create_tween()
    tween.tween_property(self, "modulate:a", PEAK_ALPHA, FADE_IN_SECONDS)
    tween.tween_property(self, "modulate:a", 0.0, FADE_OUT_SECONDS)
