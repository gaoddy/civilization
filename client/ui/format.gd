class_name UIFormat
extends RefCounted
## 界面格式化：把协议里的字符串转成可计算的本地值。


## RFC3339 时间转 Unix 秒（保留小数秒）；共享给需要按 `phaseDeadline` 反推进度的视图。
##
## `Time.get_unix_time_from_datetime_string` 只认整秒，小数部分必须自己加回去，
## 否则带毫秒的截止时间会整体前移最多 1 秒。
static func unix_from_rfc3339(value: String) -> float:
    var text := value
    if text.ends_with("Z"):
        text = text.substr(0, text.length() - 1)
    var fraction := 0.0
    var dot := text.find(".")
    if dot >= 0:
        var digits := text.substr(dot + 1)
        text = text.substr(0, dot)
        if digits.is_valid_float():
            fraction = ("0." + digits).to_float()
    return Time.get_unix_time_from_datetime_string(text) + fraction
