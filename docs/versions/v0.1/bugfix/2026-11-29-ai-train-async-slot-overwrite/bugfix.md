# 异步训练槽位被覆盖（worker 读到未来轮次）

状态：已修复待验证

## 现象与复现

- `make train-recruit` 训练到约 28 轮后报 `训练失败：控制通道读写失败：Broken pipe (os error 32)`；单座位构筑与八人完整对局都可能触发。
- 用 `AI_TRAIN_PYTHON` 注入 stderr 捕获包装器后，worker 的 traceback 为 `ValueError: 批次 round 不符：文件为 31,train 消息为 28`。
- 稳定复现：同一份棋盘对与行为克隆权重、`SEED=0`、`EPISODES=1000`，Rust 侧连续异步提交到第 28 轮左右。

## 影响范围

- 所有走 `Trainer::submit_async` 的阶段：单座位构筑、八人完整对局。采样领先 worker 3 轮以上时，`round % 3` 槽位被新批次覆盖，worker 要么读到错误轮次直接退出，要么（若校验放宽）用错数据训练。
- 不涉及线上推理、权重格式与产品规则。

## 根因

- 所在层：Rust `ai-train` 的异步训练流水线（三缓冲槽位生命周期）。
- 位置：`Trainer::submit_async`（`server/crates/ai-train/src/trainer.rs`）与调用方的 `sync_every = 3`。
- 机制：三缓冲只有 3 个槽位，写 `round` 的槽位前必须保证 `round - 3` 已被 worker 消费。`submit_async` 只发请求不等待，调用方每 3 轮才同步一次且只等一个完成，因此在途请求可以达到 4 个；第 4 个写入时复用了 3 轮前的槽位，worker 随后读到的是更新轮次的数据。Python 的 `round` 校验因此报错退出，Rust 侧先撞上 `Broken pipe`，`BridgeError::Io` 分支不附带 stderr，外层只能看到 Broken pipe。
- 证据：`trainer.rs` 的复现用例在修复前第 3 次提交后即在途 4 轮；worker traceback 显示 `slot = 1` 的文件轮次为 31、请求为 28。

## 修复方案

- `Trainer::submit_async` 在写每个槽位前等待在途请求降到 2：新增 `wait_for_slot_capacity`，在途达到 3 时消费一个 `done`，保证写 `round` 时 `round - 3` 已完成。
- 等待期间消费的完成结果存入 `Trainer::completed`，`drain_pending` 一并返回，指标不丢。
- `Worker` 暴露只读 `pending_count`，供容量判断与测试使用。
- 同步路径 `Trainer::submit` 本身阻塞等待完成，不在本次改动范围。

## 验证方式

- 失败用例 `trainer::tests::submit_async_keeps_pending_within_three_slots`：修复前第 3 次提交后在途 4 轮失败，修复后连续 5 次提交在途不超过 3 并通过。
- `make ai-test`：Rust `ai-train` 全量测试通过。
- `make ai-check`：格式与 clippy 通过。
- 端到端：`make train-recruit EPISODES=64 RECRUIT_EVAL_SEEDS=8` 完整跑完（7 次更新），此前同配置会在异步提交后读错槽位。
