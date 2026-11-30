# 完整对局混训单批决策数不足，recruit 数据从未进梯度

状态：已修复待验证

## 现象与复现

- S7 八人完整对局训练（`EPISODES=1000`、`recruit_mix=0.3`、`batch_episodes=8`）结束后，`full-game/run/metrics.jsonl` 共 260 条提交记录，其中 128 条真实更新、132 条 `skipped_updates=1`，跳过率 50.8%。
- 控制台按同步窗口统计：约 63 个窗口、42 次 `更新 N`、21 次 `更新跳过：局 N（决策数不足或梯度非有限）`。
- 被跳过的提交集中在单座位构筑（recruit）批：一轮 8 局里约 2–3 局抽到 recruit，单独并成一批后决策数低于 `min_batch=512`，整批丢弃且不累计；八人完整对局批自身超过 worker 容量被切块，仍能训练。
- 控制台打印的 `entropy` 约 0.6，而 `metrics.jsonl` 同时段为 1.41：聚合把跳过结果的 null 指标当成 0 计入平均，日志熵被稀释。
- 稳定复现：`make train-full-game EPISODES=80` 在任何 `recruit_mix > 0` 的配置下都会出现跳过；`recruit_mix=0` 时不出现。
- 影响环境：v0.1 训练栈，`train` feature。

## 影响范围

- 八人完整对局阶段：recruit 混训数据从未进入梯度，`recruit_mix` 事实上失效；同时约一半提交的算力落在被丢弃的批次上。
- `transitions` 在异步模式下恒为 0（跳过项不贡献决策数），日志与 manifest 显示「0 条决策进梯度」。
- 评测与线上推理不受影响；不涉及权重格式与产品规则。

## 根因

- 所在层：Rust `ai-train` 的八人完整对局训练循环（`train_full_game.rs`）与 bridge 指标聚合。
- 机制一（逐局混入、分两批提交）：`mix.pick()` 在 `for offset in 0..wanted` 的每局内部调用，一轮 8 局随机混入 recruit 局；随后按环境拆成「八人完整对局批」与「单座位构筑批」各自提交。八人完整对局一局数百条决策，切块后超过 512；单座位构筑一局只有 100–200 条决策，2–3 局并成的小批低于 `min_batch=512`，`Trainer` 直接跳过，且单座位构筑批不跨更新累计，于是 recruit 样本永远不会被消费。
- 机制二（null 当 0）：`RoundResult.metrics` 在跳过时四项数值为 null，求和/平均路径没有排除 `skipped` 结果，把 null 的熵、策略损失等按 0 计入均值。
- 证据：S7 `metrics.jsonl` 260 条中 132 条 `skipped_updates=1`；对应提交的 `decision_count` 当时未落盘，跳过批的规模由 `min_batch=512` 阈值与单座位构筑逐局 100–200 决策的已知量级推断。控制台与文件熵分别为 0.6 与 1.41。

## 修复方案

- `mix.pick()` 移到 `for offset` 循环之外，每批调用一次，整批 8 局使用同一环境：recruit 批由 8 局并成，实测 1007–1076 条决策，超过阈值；八人完整对局批仍按容量切块。
- `planned_optimizer_steps(total_updates, epochs)` 去掉 `recruit_mix` 参数：一次逻辑更新只提交一批，退火分母按「逻辑更新 × epochs」换算（名义日程；切块导致实际步数更多，见函数注释）。
- 新增 `average_trained(&[RoundResult])`：只平均 `!metrics.skipped` 的结果，全部跳过返回 `None`；`Metrics` 新增 `skipped` 与 `decisions`，`from_json` 读取 `skipped` 与 `decision_count`。
- 同步分支改为 `if let Some(metrics) = average_trained(&results)`，`transitions` 累加真实训练的决策数；控制台指标不再被 null 稀释。
- `train/metrics.py` 的 `UPDATE_FIELDS` 与 `update_row` 增加 `decision_count`（跳过时为 null），供事后核对每批实际训练量。
- 不改变 PPO 算法、批次构造与联盟逻辑。

## 验证方式

- 回归用例 `train_full_game::tests::average_trained_ignores_skipped_results`：混合/全跳过两种输入下只平均真实更新，全跳过返回 `None`。
- 回归用例 `train_full_game::tests::planned_steps_counts_one_submission_per_batch` 与 `tests/full_game_train.rs::planned_optimizer_steps_counts_epochs`：退火分母不再按 `recruit_mix` 打折。
- `make ai-test`：Rust `ai-train` 全量测试通过；`make ai-python-check`：136 项通过。
- `make ai-check`：格式与 clippy 通过。
- 端到端：`make train-full-game EPISODES=80 PAIRS=… BOARD_VALUE=… CLEAN=1` 输出 `更新 1/2/3/4`（局 24/48/72/80），`metrics.jsonl` 全部 `skipped_updates=0`，`decision_count` 最小 1007，`transitions=55252`（修复前恒 0）。
- 端到端：`EPISODES=200` 输出 9 次更新（局 24…200），176599 条决策进梯度；55 条提交中 54 条真实更新，唯一跳过是完整对局批按容量切块后的 <512 余块，不是 recruit 混编。控制台熵 2.26–2.34 与文件逐行 2.27–2.38 同量级，不再出现 null 稀释。

## 关联

- 方案：`.superpowers/plans/2026-11-30-ai-training-improvement-roadmap.md`（Phase A：A1–A4）
- 细化计划：`.superpowers/plans/2026-11-30-ai-train-full-game-mix-metrics.md`（Task 1–4）
