extends Node
## 本机会话令牌：开发渠道登录成功后持久化，下次启动直接续登。
##
## 只保存服务端签发的续登令牌，不保存手机号与验证码；Steam 渠道仍按 Steam 票据登录，
## 不读写这里。令牌失效、顶号或会话重置时由调用方清空。

const DEFAULT_PATH := "user://session.cfg"
const SECTION := "session"
const KEY_TOKEN := "token"
## 测试用独立文件，避免读写玩家本机的真实登录态。
const ENV_FILE := "CIVILIZATION_SESSION_FILE"
## 预览与线框图禁用持久化，保证产物不依赖本机登录态。
const ENV_DISABLED := "CIVILIZATION_SESSION_DISABLED"


## 已保存的令牌；没有或当前上下文禁用时返回空串。
func saved_token() -> String:
	if _disabled():
		return ""
	var config := ConfigFile.new()
	if config.load(_path()) != OK:
		return ""
	return str(config.get_value(SECTION, KEY_TOKEN, "")).strip_edges()


func save_token(token: String) -> void:
	if _disabled():
		return
	var value := token.strip_edges()
	if value == "":
		return
	var config := ConfigFile.new()
	config.load(_path())
	config.set_value(SECTION, KEY_TOKEN, value)
	var err := config.save(_path())
	if err != OK:
		push_warning("登录令牌保存失败：%s" % err)


func clear_token() -> void:
	if _disabled():
		return
	var config := ConfigFile.new()
	if config.load(_path()) != OK or not config.has_section(SECTION):
		return
	config.erase_section(SECTION)
	var err := config.save(_path())
	if err != OK:
		push_warning("登录令牌清除失败：%s" % err)


func _path() -> String:
	var override := OS.get_environment(ENV_FILE).strip_edges()
	return override if override != "" else DEFAULT_PATH


func _disabled() -> bool:
	return OS.get_environment(ENV_DISABLED).strip_edges() == "1"
