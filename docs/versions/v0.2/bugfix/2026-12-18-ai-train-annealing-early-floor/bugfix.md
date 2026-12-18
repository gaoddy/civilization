# 完整对局退火按名义优化步计算，学习率提前到下限后长期漂移

状态：已修复待验证

## 现象与复现

- run-20261217-154646 八人完整对局训练后期策略退化：快照 00768 优势 +1.81，01128 降到 −0.96，final 01500 降到 −3.06。
- `full-game/run/metrics.jsonl` 显示计划 752 个名义优化步，实际提交 326 块 × 4 = 1280 步；学习率在 `round=196`（约 60% 训练进度）就落到 floor `3e-5`，之后约 40% 训练以固定学习率继续更新。

## 影响范围

- 八人完整对局训练（`train-full-game`）的学习率与熵退火曲线；不改变采样、奖励或权重格式。

## 根因

- 所在层：`server/crates/ai-train/src/train_full_game.rs` 的退火进度与 `server/crates/ai-train/src/ppo.rs` 的 `annealing_progress`。
- 机制：退火分母按「`episodes / batch_episodes × epochs`」的名义优化步数计算，但单批决策数超过 worker 容量 `BATCH_DECISIONS = 4500` 时会被切块成多个优化步提交，实际优化器步数远大于名义计划。进度用优化器步数 / 名义计划，于是提前触顶到 1.0 并截断，之后的训练全部停在 lr floor。

## 修复方案

- 退火进度改为按已完成局数 / 总计划局数（`annealing_progress(episodes_done, total_episodes)`），批次切块与跳过更新都不影响它；续训时 `episodes` 从进度记录恢复，与不中断路径一致。
- 删除 `run/plan.json` 退火计划与相关解析、profile 白名单条目；文档同步更新。

## 验证方式

- `ppo::tests::annealing_progress_uses_episode_budget`、`ppo::tests::annealing_resume_matches_uninterrupted_by_episodes`。
- `train_full_game::tests::resume_keeps_annealing_progress_by_episodes`：4 局分段续训，首个批次 1/4、续训 3/4、末批 1.0 的 LR 与余弦公式一致。
- `make ai-test`、`make ai-check`。
