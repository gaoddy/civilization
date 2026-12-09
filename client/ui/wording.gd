class_name UIWording
extends RefCounted
## 界面文案：枚举展示、错误码文案与错误详情。
##
## 只做翻译查找与回退，不构造控件；缺键时按调用方约定回退到内部 id 或空串。

## 按枚举组与英文 id 取展示文案；缺键回退为 id。
static func enum_text(group: String, id: String) -> String:
	var key := "enum.%s.%s" % [group, id]
	var text := TranslationServer.translate(key)
	return id if text == key else text


## 段位 id 的展示名；缺键回退为 id。
static func tier_text(id: String) -> String:
	var key := "ui.tier." + id
	var text := TranslationServer.translate(key)
	return id if text == key else text


## 按完整文本 id 取文案；缺键返回空串，避免内部 id 泄露到界面。
static func translated_or_empty(key: String) -> String:
	var text := TranslationServer.translate(key)
	return "" if text == key else text


## 错误码对应的展示文案；缺键回退为错误码。
static func error_text(code: String) -> String:
	var key := "error.%s" % code
	var text := TranslationServer.translate(key)
	return code if text == key else text


## 带上下文的错误文案：优先 `error.<code>.<context>`，缺键回落到通用文案。
## 上下文只用来区分同一错误码在不同操作下的玩家用语，不参与规则判断。
static func error_text_for(code: String, context := "") -> String:
	if context != "":
		var key := "error.%s.%s" % [code, context]
		var text := TranslationServer.translate(key)
		if text != key:
			return text
	return error_text(code)


## 按完整文本 id 取错误详情；空 id 或缺键返回空串，params 非空时按 % 格式化。
static func error_text_by_id(id: String, params: Array = []) -> String:
	if id == "":
		return ""
	var text := TranslationServer.translate(id)
	if text == id:
		return ""
	if not params.is_empty():
		text = text % params
	return text


## 无障碍名：可见文案与补充详情按行拼接，任一侧为空或与另一侧相同时只保留一次。
## 客户端不使用原生 tooltip，补充说明统一进 `accessibility_name`，由读屏与键盘用户获取。
static func accessible_text(label: String, detail: String) -> String:
	if label == "":
		return detail
	if detail == "" or detail == label:
		return label
	return label + "\n" + detail


## 错误提示的详情文案：优先用服务端给出的 messageId 与参数，缺失时回退错误码文案。
static func error_detail(code: String) -> String:
	var raw_params: Variant = GameStore.last_error.get("messageParams", [])
	var params: Array = raw_params if raw_params is Array else []
	var detail := error_text_by_id(
		str(GameStore.last_error.get("messageId", "")),
		params,
	)
	return detail if detail != "" else error_text(code)
