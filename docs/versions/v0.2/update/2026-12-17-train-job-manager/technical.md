# 训练任务执行管理

> 状态：已实现
> 需求：[训练任务执行管理](../../../../../requirements/train-job-manager.md)（`R-ENG-SRV-077`）
> 代码：`server/crates/train-orchestrator`、`admin/admin-server`、`make/admin.mk`

在训练编排 crate 内新增独立常驻进程「执行管理者」（`train-orchestrator serve`），独占全部训练编排与训练 REST 接口；`admin-server` 只保留卡牌、卡面与自身健康接口，训练路由全部转发给执行管理者；命令行与管理平台都作为执行管理者的客户端。

## 1. 改动边界

- 新增：执行管理者进程（`train-orchestrator serve`）、执行管理者客户端（自动拉起 + HTTP 转发）、启动恢复（attach / 自动续跑）。
- 迁移：`admin-server` 的训练 REST 处理函数与路由整体移入编排 crate，`admin-server` 改为转发。
- 不变：run 目录结构、`run-meta.json` 与 `stages/*.json` 格式、阶段表与阶段命令、日志与报告格式、管理端页面、鉴权令牌、`admin-server` 对外接口路径与响应格式。
- 不做：开机自启（launchd）、跨机器执行管理者、多执行管理者。

## 2. 分层落点

### 2.1 `train-orchestrator` 新增模块

| 模块 | 职责 |
| --- | --- |
| `supervisor.rs` | `serve` 入口：`flock` 单实例锁、写 `output/admin/supervisor.json`、启动恢复、起 axum 服务；令牌读写与端点读写辅助 |
| `api.rs` | 训练 REST 路由与处理函数（从 `admin/admin-server/src/api.rs` 迁入，路径与响应不变） |
| `client.rs` | 执行管理者定位与自动拉起、最小 HTTP/1.1 客户端（基于 `tokio::net::TcpStream`，不引新 crate）；`ensure_running`、`forward`、`submit_run`、`resume_run` |

- 编排核心（`orchestrator.rs`、`stages.rs`、`run_dir.rs`、`process.rs`、`report.rs`、`stats.rs`）保持在编排 crate，行为不变；新增恢复入口 `orchestrator::recover(hub)` 与进程挂接监控。
- `tokio` 增加 `net`、`io-util` feature（HTTP 客户端与监听用，已依赖同版本 tokio）；不新增第三方 crate。

### 2.2 `admin/admin-server`

- 删除训练路由处理函数与训练状态推进；保留 `GET /api/health`、`/api/cards*`、`/api/skills*` 与认证中间件。
- 新增转发路由：路径为 `/api/runs`、`/api/runs/{id}`、`/api/runs/{id}/...`、`/api/reuse-options` 的请求，统一 `client.ensure_running` 后转发到执行管理者，原样返回状态码、`Content-Type` 与响应体；传输失败映射为 `HubError::Internal` / `SpawnFailed`。
- 令牌：转发时使用执行管理者端点文件里的令牌（与调用方给 `admin-server` 的令牌解耦，`--token` 显式指定时也能工作）；`admin-server` 的认证中间件不变。
- `admin-server run --config` 改为与命令行一致：提交给执行管理者后立即返回。

### 2.3 命令行

```bash
train-orchestrator serve [--bind 127.0.0.1:8791] [--token <令牌>] [--repo-root <仓库根>]
train-orchestrator run --config <参数 JSON> [--repo-root <仓库根>]       # 提交后立即返回
train-orchestrator resume --run-id <RUN_ID> [--mode ...] [--repo-root <仓库根>]  # 提交后立即返回
```

- `run` / `resume` 通过 `client::ensure_running` 连接执行管理者，再调用对应 REST；不再在命令行进程内等待终态。
- 默认端口 `127.0.0.1:8791`（可用 `SUPERVISOR_BIND` 或 `--bind` 覆盖）；非回环监听必须显式给 `--token` 或 `ADMIN_TOKEN`。默认令牌沿用 `output/admin/token`。
- `make/admin.mk`：`admin-build` 同时构建 `train-orchestrator`；`make supervisor-run` 前台启动执行管理者；`train-orchestrator-run` 保持提交后返回。

## 3. 执行管理者接口与契约

- 监听回环 HTTP，路由与 `admin-server` 现有训练接口完全一致，全部要求 `Authorization: Bearer <token>`、写操作要求 `Content-Type: application/json`，错误体仍为 `{"error", "message"}`。
- 端点文件 `output/admin/supervisor.json`（0600）：`{"schema", "bind", "port", "token", "pid", "started_at"}`。
- 单实例锁 `output/admin/supervisor.lock`（`flock`），第二个 `serve` 立即失败退出；不占用 `admin-server` 的 `server.lock` 与 `endpoint.json`。
- 执行管理者日志写 `output/logs/admin/supervisor.log`；run 日志仍写 `output/logs/<分支>/<run_id>.log`。

### 3.1 客户端 `ensure_running(repo_root)`

1. 读 `supervisor.json`；PID 存活且 `GET /api/health` 200 → 使用。
2. 否则拉起 `<repo_root>/server/target/release/train-orchestrator serve --repo-root <root>`：`setsid()` 独立会话、`stdin` 空、`stdout/stderr` 追加到 `supervisor.log`、`kill_on_drop(false)`；二进制缺失时报 `spawn_failed` 并提示先执行 `make admin-build`。
3. 最多等 5 秒（50 × 100ms）轮询端点文件与健康检查；并发启动时以先取得 `flock` 的实例为准。超时返回 `spawn_failed`。

## 4. 启动恢复

执行管理者在开始对外服务前同步执行恢复（`orchestrator::recover`），对全部（卡表指纹、分支）目录逐一检查：

- **筛选**：有 `run-meta.json`、`meta.catalog_hash` 等于当前卡表指纹、存在第一个非 `done/skipped` 阶段，且所有阶段中不存在 `Failed` 或 `Cancelled`。已失败、已停止、已完成、跨卡表指纹的 run 不动。
- **进程仍在**：`meta.pid` 存活时挂接监控任务：加入本进程 active 集合；每 200ms 探活，直到进程退出；读取当前 `Running` 阶段——已被标 `Cancelled` 则收尾退出；否则校验产物，产物齐全置 `Done`，缺失置 `Failed`（退出码未知写 `None`，备注「进程已退出，重启后接续监控」），并写阶段结束边界行；成功则从下一阶段继续 `run_chain`。
- **进程已退出**：按阶段内续跑处理——本阶段保留目录并加 `--resume`，其后阶段照常清理；若该阶段没有可续进度（`stages::resume_ready` 失败），回落为「重跑本阶段」，写日志边界行 `=== 自动恢复：run <id> 阶段 <名>（key）继续/重跑 ===`，保证链条继续走到终点。
- 同一分支已有活动 run 时（异常残留），跳过该 run 并写日志，不互相阻断。
- 恢复完成后才进入 `axum::serve`。

停止语义不变：`stop` 仍先把运行中阶段标 `Cancelled` 再对进程组 `SIGTERM`→10 秒→`SIGKILL`；执行管理者自身退出不向训练子进程发信号（子进程独立会话），下次启动按上述流程接续。

## 5. 数据与兼容

- 不新增或修改 `run-meta.json`、`stages/*.json`、`ai-runs/` 目录与 `output/admin/endpoint.json`/`token` 格式；旧 run 原样可读、可续跑。
- 新增文件仅 `output/admin/supervisor.json` 与 `output/admin/supervisor.lock`（均为缓存目录，可删）。
- `admin-server` 对外接口与响应体不变，管理端客户端无需改动。
- 过渡期：`admin-server` 直接操作训练进程的代码路径全部删除，不存在两套入口。

## 6. 可观测性与测试

- 执行管理者启动、恢复动作、自动拉起、转发失败写 stdout/stderr → `output/logs/admin/supervisor.log`；恢复动作同时写对应 run 日志边界行。
- 单测：
  - 编排 crate：`api` 路由（迁移现有训练接口测试）、`client` 端点解析与转发、`recover` 分支（进程存活挂接、进程退出续跑、无进度回落重跑、`Failed`/`Cancelled`/跨卡表跳过）、单实例锁拒绝。
  - `admin-server`：认证与卡牌路由不变，训练路径转发到测试内起的执行管理者。
- 端到端（`admin-server` 集成测试，继续用 `admin-fake-train` 替身）：
  - 管理端/命令行提交后关闭 `admin-server` 与命令行进程，训练由执行管理者推进到 `Completed`。
  - 终止执行管理者后训练子进程继续；重启执行管理者，运行中 run 自动阶段内续跑至完成。
  - 执行管理者未运行时提交训练，自动拉起并成功创建 run。
- 手动验收：`make admin-build`、`make admin-server-run`、`make admin-app-run`，用「快速诊断」参数启动后分别验证上述场景。

## 7. 文档回写

- `docs/current/technical/ai-bot-training.md`：§6 命令与参数、§训练管理、§9 重训流程改为执行管理者模型。
- `docs/current/technical/tools/admin-platform.md`：服务端与执行管理者分工、端口、自动拉起。
- `AGENTS.md`：命令与验证一节补充 `supervisor` 入口与构建说明。
