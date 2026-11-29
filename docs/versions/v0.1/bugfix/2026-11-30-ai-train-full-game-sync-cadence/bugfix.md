# 八人完整对局同步节拍卡死，采样权重冻结

状态：已修复待验证

## 现象与复现

- `make train-full-game` 跑完前 2 次更新后，日志持续打印 `更新跳过：局 N（决策数不足或梯度非有限）`；之后不再出现新的 `更新 N`。
- 稳定复现：`EPISODES=1000`、默认 `batch_episodes=8`，在第二轮之后即卡住；训练本身的 worker 仍在推进，但采样用的 `trainer.weights()` 不再刷新。
- 影响环境：v0.1 训练栈，`train` feature。

## 影响范围

- 八人完整对局阶段：从第 3 轮起后续所有 episode 都用同一份旧策略采样，整段训练的策略新鲜度失效；产物权重与报告不能代表 1000 局的训练结果。
- 单座位构筑使用独立的 `rounds` 计数，不受影响。
- 不涉及线上推理、权重格式与产品规则。

## 根因

- 所在层：Rust `ai-train` 的八人完整对局训练循环（`train_full_game.rs`）。
- 位置：同步节拍 `let should_sync = (updates + batch_count).is_multiple_of(sync_every) || ... || updates == 0;`。
- 机制：`updates` 只在 `count > 0` 的成功更新分支自增，`count == 0` 的迭代直接 `continue`。第一批提交后 `updates == 0` 触发同步并变为 1；按每轮 2 个批次计算，第二次 `(1 + 2) % 3 == 0` 再同步并变为 2；此后 `(2 + 2) % 3 == 1` 恒为 1，`updates == 0` 也不再成立，同步条件永远为假。`drain_pending` 不再被调用，`trainer.weights()` 冻结在第二次更新后的权重。
- 证据：真实运行日志中 `更新 1`、`更新 2` 后连续 19 次 `更新跳过`，而 `full-game/run/metrics.jsonl` 中 worker 仍在持续更新（round 继续增长、skipped_updates 全为 0）。

## 修复方案

- 新增累计提交计数 `submitted`，每次 `submit_async` 后自增；同步节拍改为 `sync_due(submitted, 3) || episodes >= cfg.episodes`。
- 不同步的迭代直接 `continue`，不再把「本轮只提交」误报为「决策数不足或梯度非有限」。
- 同步节拍抽成 `sync_due` 并加回归用例：每轮 2 批时每 3 批稳定同步一次。
- 不改变训练算法、批次构造与退火逻辑。

## 验证方式

- 回归用例 `train_full_game::tests::sync_due_advances_with_submitted_batches`：累计提交 18 批应同步 3 次。
- `make ai-test`：Rust `ai-train` 全量测试通过。
- `make ai-check`：格式与 clippy 通过。
- 端到端：`make train-full-game EPISODES=80` 输出 `更新 1/2/3/4`（局 24/48/72/80），修复前只到 `更新 2`。
