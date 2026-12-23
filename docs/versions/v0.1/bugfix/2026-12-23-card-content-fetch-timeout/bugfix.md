# 卡牌内容下载 8 秒超时且失败后不自动重试

状态：已修复待验证

## 现象与复现

- 客户端启动时控制台报 `WARNING: 卡牌内容不可用：connect_failed:13`，堆栈落在 `CardDB._fail`（`client/autoload/card_db.gd`）。
- `connect_failed:13` 的 `13` 是 Godot `HTTPRequest.RESULT_TIMEOUT`：请求总时长达到 8 秒即被中止。
- 环境：桌面端以 `make client-run ENV=dev` 连接开发服 `wss://civilization.satori.host/ws`，网络较慢时稳定出现。
- 证据：dev 的 nginx 访问日志显示 21:58:42 与 21:58:50 两条来自 Godot 的 `GET /content` 均返回 200，但响应体只传出 179991 / 163607 字节（完整 555215 字节），正好在 8 秒到点时被截断。

## 影响范围

- 客户端卡牌展示内容（`GET /content`）的拉取与缓存刷新；不影响规则结算与协议。
- 有本地缓存时界面仍用旧缓存展示，但内容停在旧版本且不会自愈；无缓存时图鉴显示加载失败，只能手动重试。
- 告警文案不区分「无数据」与「有缓存但刷新失败」，有缓存时也提示内容不可用，误导排查。

## 根因

- 所在层：`client/autoload/card_db.gd` 的内容请求超时与失败处理。
- `REQUEST_TIMEOUT_SECONDS := 8.0` 是整个请求（连接 + 传输）的总时长；展示内容约 555 KB，跨网络较慢时 8 秒内传不完，`HTTPRequest` 直接以 `RESULT_TIMEOUT` 中止。
- `_fail` 只更新状态并发出信号，没有自动重试；唯一的自动补拉挂在 Net 连接成功信号上，只触发一次，失败后不会再试。
- `_fail` 固定输出「卡牌内容不可用」，没有区分 `_stale`（已有缓存）场景。

## 修复方案

- 客户端 `client/autoload/card_db.gd`：
  - 请求超时 `REQUEST_TIMEOUT_SECONDS` 由 8 秒调为 20 秒。
  - 新增一次性 `Timer` 与指数退避重试：失败后按 `retry_delay_seconds`（2、4、8、16、30 秒封顶）自动重新请求；成功应用内容或收到 `304` 后停止定时器并清零计数；手动 `fetch()` 取消待触发重试并立即重新请求。
  - `_fail` 按 `_stale` 区分日志：有缓存时提示「卡牌内容刷新失败，继续使用缓存」，无数据时仍提示「卡牌内容不可用」。
- 客户端 `client/pages/gallery/gallery.gd`：`_on_content_failed` 同步按 `CardDB.is_stale()` 区分图鉴告警文案。
- 不改接口、协议与多端展示结构。

## 验证方式

- 失败用例（修复前失败、修复后通过）：新增 `client/tests/ui_smoke_content.gd`，覆盖超时阈值、退避函数、失败后启动重试定时器与计数、成功应用后复位、无缓存失败判为不可用。修复前 `make client-smoke SMOKE=content` 因 `retry_delay_seconds` 不存在解析失败；修复后输出 `UI_SMOKE_OK`、退出 0，日志同时出现两种告警文案。
- 回归：`make client-smoke SMOKE=gallery,cache` 退出 0；`make client-check TESTS=test_client_boundary,test_client_style,test_i18n` 退出 0。
