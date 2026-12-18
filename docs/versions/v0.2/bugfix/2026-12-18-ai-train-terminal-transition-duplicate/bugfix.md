# 完整对局末决策被重复记录为两条 transition

状态：已修复待验证

## 现象与复现

- 八人完整对局训练中，对局由其他座位结束时，受控座位的最后一条决策在采样时已以 `done=false` 写入 batch，收尾阶段又用同一 obs/action/logp/value 追加一条带名次奖励、`done=true` 的 transition。
- 稳定出现在受控座位不是最后行动者的对局（`env.is_done()` 收尾分支）。

## 影响范围

- 八人完整对局训练轨迹的决策条数与 GAE 优势/回报；不改变推理与评测。

## 根因

- 所在层：`server/crates/ai-train/src/train_full_game.rs` 的 `SeatTrace` 与收尾分支。
- 机制：收尾逻辑保存了最后一份采样样本 `last_sample`，对局结束时调用 `record` 再写一条新 transition，使同一决策在轨迹中出现两次；GAE 把末尾动作当成连续两步，名次奖励只落在重复的那条上。

## 修复方案

- `SeatTrace` 记录最后一条决策在 batch 中的下标 `last_index`，收尾时由 `finalize_terminal_trace` 就地追加名次奖励并置 `done=true`，不追加新样本；重复收尾幂等。
- 删除 `last_sample` 重复记录路径。

## 验证方式

- `train_full_game::tests::finalizing_terminal_trace_rewrites_last_transition_in_place`：收尾后 batch 长度不变、末条 reward 增加名次奖励、仅一条 done，重复收尾不再叠加。
- `train_full_game::tests::every_learner_episode_ends_with_one_terminal_transition`。
- `make ai-test`。
