extends "res://tests/smoke_case.gd"
## 卡牌内容下载失败冒烟：超时阈值、失败自动重试的退避与复位、缓存兜底文案区分。

const CardDbScript = preload("res://autoload/card_db.gd")
const VALID_CONTENT := (
	'{"version":"content-smoke","cards":[],"heroes":[],"skills":[],'
	+ '"taxonomy":{"nodes":[],"playstyles":[]},"avatars":[]}'
)


func _ready() -> void:
	_expect(
		CardDbScript.REQUEST_TIMEOUT_SECONDS >= 20.0,
		"内容请求超时不应再用 8 秒总时长"
	)
	_expect(
		CardDbScript.retry_delay_seconds(0) == 2.0
			and CardDbScript.retry_delay_seconds(1) == 4.0
			and CardDbScript.retry_delay_seconds(10) == 30.0,
		"重试延迟应按指数增长并封顶 30 秒"
	)
	await _check_stale_failure_schedules_retry()
	await _check_success_resets_retry()
	await _check_no_cache_failure_message()
	_finish()


## 已有内容时刷新失败：保留缓存、标记陈旧并启动自动重试。
func _check_stale_failure_schedules_retry() -> void:
	var probe: Node = await _new_probe()
	probe.call(
		"_on_request_completed",
		HTTPRequest.RESULT_TIMEOUT, 0, PackedStringArray(), PackedByteArray()
	)
	_expect(bool(probe.call("is_loaded")), "有缓存时刷新失败仍应保持内容可用")
	_expect(bool(probe.call("is_stale")), "刷新失败应标记为缓存陈旧")
	_expect(
		str(probe.call("last_error")) == "connect_failed:13",
		"超时应记录为 connect_failed:13"
	)
	var timer: Timer = probe.get("_retry_timer")
	_expect(timer != null and not timer.is_stopped(), "失败后应启动自动重试定时器")
	_expect(
		timer != null and is_equal_approx(timer.wait_time, CardDbScript.retry_delay_seconds(0)),
		"首次重试延迟应为退避基数"
	)
	_expect(int(probe.get("_retry_attempt")) == 1, "失败一次后重试计数应为 1")
	await _free_probe(probe)


## 收到新内容后状态复位：陈旧标记清除、重试计数归零、定时器停止。
func _check_success_resets_retry() -> void:
	var probe: Node = await _new_probe()
	probe.call(
		"_on_request_completed",
		HTTPRequest.RESULT_TIMEOUT, 0, PackedStringArray(), PackedByteArray()
	)
	_expect(bool(probe.call("_apply", VALID_CONTENT)), "合法内容应能成功应用")
	_expect(bool(probe.call("is_loaded")), "内容到达后应处于可用状态")
	_expect(not bool(probe.call("is_stale")), "内容到达后不应再标记陈旧")
	_expect(str(probe.call("last_error")) == "", "内容到达后应清除错误")
	var timer: Timer = probe.get("_retry_timer")
	_expect(timer != null and timer.is_stopped(), "成功应用后应停止自动重试定时器")
	_expect(int(probe.get("_retry_attempt")) == 0, "成功应用后重试计数应归零")
	await _free_probe(probe)


## 没有任何可用数据时失败：判为不可用且不标记陈旧。
func _check_no_cache_failure_message() -> void:
	var probe: Node = await _new_probe()
	probe.set("_state", CardDbScript.State.LOADING)
	probe.call(
		"_on_request_completed",
		HTTPRequest.RESULT_TIMEOUT, 0, PackedStringArray(), PackedByteArray()
	)
	_expect(bool(probe.call("has_failed")), "无缓存且失败应判为内容不可用")
	_expect(not bool(probe.call("is_stale")), "无缓存失败不应标记为陈旧")
	await _free_probe(probe)


## 独立探针：冒烟环境带 CIVILIZATION_CONTENT_DIR，_ready 走本地目录不建 HTTP；
## 这里补建 HTTP 与重试定时器，直接注入请求结果验证失败路径。
func _new_probe() -> Node:
	var probe: Node = CardDbScript.new()
	add_child(probe)
	probe.call("_setup_http")
	await get_tree().process_frame
	return probe


func _free_probe(probe: Node) -> void:
	probe.queue_free()
	await get_tree().process_frame
