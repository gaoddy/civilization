# 单座位构筑训练第三轮崩溃（Python worker 拒绝 slot 2）

状态：已修复待验证

## 现象与复现

- `make ai-all` 在单座位构筑阶段报 `训练失败：控制通道读写失败：Broken pipe (os error 32)`，随即退出；日志里看不到 Python 侧 traceback。
- 稳定复现：用行为克隆权重做 `RECRUIT_INIT` 跑 `make train-recruit`，第 0、1 轮更新成功，第 2 轮开始后 worker 退出。
- 影响环境：v0.1 训练栈，`train` feature，Apple Silicon + MLX。

## 影响范围

- 三缓冲改造后所有走 Python worker 的训练阶段（单座位构筑、八人完整对局）都会在第 3 轮失败；前两轮产物已落盘但训练无法完成。
- 不涉及线上推理、权重格式、观测布局与产品规则。

## 根因

- 所在层：Rust ⇄ Python 训练控制协议的跨语言契约。
- 位置：`train/worker.py` 的 `read_batch` 槽位校验；由 `perf/ai-train-pipeline` 的三缓冲改造（提交 `f6b55b7f`）引入。
- 机制：Rust `Trainer` 把批次写入 `TripleBuffer`，`train` 消息的 `slot = round % 3`；Python 侧仍保留双缓冲时期的 `if slot not in (0, 1)` 硬编码，第 3 轮收到 `slot = 2` 即抛 `ValueError`。worker 的 `except` 先尝试回 `error` 帧再退出，但 Rust 此时正在写下一轮请求，先撞上 `Broken pipe`，`BridgeError::Io` 分支不附带已捕获的 stderr，因此外层只看到 Broken pipe。
- 证据：用 `AI_TRAIN_PYTHON` 注入记录 stderr 的包装器后复现，worker 输出 `ValueError: 批次 slot 必须是 0 或 1,实际为 2`；Rust 侧 `TripleBuffer` 与 `trainer.rs` 的 `slot: (self.round % 3) as u8` 与之直接冲突。原 Python 用例 `test_read_batch_rejects_slot_out_of_range` 固化了 0/1 假设，未覆盖 slot 2。

## 修复方案

- `read_batch` 只校验 `slot` 非负，槽位上限交给已有的文件长度检查（`len(mapping) < base + slot_len`）；不再写死缓冲数量，Rust 改槽位数时不会重复漂移。
- 同步把布局钉扎与文档中的「双缓冲 455_832_072 字节」更新为「三缓冲 683_748_108 字节」，并修正 `worker.py` 与训练文档的缓冲描述。
- 不改变训练算法、协议字段、权重格式与产品行为。

## 验证方式

- 失败用例 `train/tests/test_protocol.py::test_read_batch_reads_third_slot`：修复前报 `slot 必须是 0 或 1`，修复后通过；`test_read_batch_rejects_slot_out_of_range` 改为 3 槽文件下 `slot = 3` 越界拒绝。
- `make ai-python-check`：ruff / mypy / pytest 全通过。
- `make ai-test`：Rust `ai-train` 测试全通过（含更新后的三缓冲钉扎）。
- 端到端：`make train-recruit EPISODES=32 RECRUIT_EVAL_SEEDS=8`（4 轮，覆盖 slot 0/1/2）完整跑完并输出「32 局，3 次更新」。
