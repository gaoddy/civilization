# 解码候选未接入站位防护，贪心反复站位

状态：已修复（本地测试通过）

## 现象与复现

- 现象：R4 对照实验首臂 `exp-r4-recruit-a1-baseline-s0` 的 `eval` 阶段，粗筛 5 个检查点 × 100 种子用了 7 小时 51 分（上一轮 run 的 300 种子 × 5 个检查点只用约 20 分钟/检查点）；`deploy` 检查点 100 局共 880381 条学习决策，其中站位决策 761554 条（86%），平均每局 8804 条决策，而同一模型在训练对局的决策仅约 780 条/局，上一轮权重在评测中约 200～660 条/局。
- 复现：对 `exp-r4-recruit-a1-baseline-s0/full-game/deploy.safetensors` 跑单局评测（`--seeds 1`，`--seat-strategy` 0–2 current、3 heuristic、4–7 league，`--anchor heuristic`），学习者在每个招募回合持续选择站位，直到 200 次/回合看门狗回退启发式；同一评测命令对上一轮 `run-20261223-164041` 的 best 权重开局即正常（810 条决策/局、0 次站位）。
- 触发条件：训练采样按 `MAX_REARRANGE_PER_TURN = 5` 与结果棋盘去重过滤站位后训练出的策略，在未加同样过滤的评测循环中贪心解码。
- 影响范围：训练编排的评测阶段（`eval_full` 全链分级评测）、`eval.rs` 单座位构筑评测，以及线上 `bot-ai` 神经解码（房间服务 `GameTask::drive_bots`，贪心与搜索共用候选收集）；同一根因，两处一并修复。

## 根因

- 所在层：`server/crates/ai-train/src/eval_full.rs`（`eval_game` 主循环）与 `eval.rs`（`eval_one_game`）的解码候选构造；线上在 `server/crates/bot-ai/src/candidates.rs`（`collect`）与 `server/crates/room-service/src/game.rs`（`drive_bots`）的解码候选与回合驱动。
- 机制：`prepare_candidates`（站位预算 `rearrange_within_limit` + 按结果棋盘行为键 `RearrangeGate` 去重）此前只存在于 `train_full_game.rs`，训练采样（完整对局与单座位构筑）都经过它；评测两处直接调用 `env.action_candidates`，把「原地换过去再换回来」「连续挪回已访问棋盘」等无进展站位都留在候选里。贪心策略在训练中从未见过已访问站位（训练候选已去重并限 5 次/回合），在评测中却可以持续选中站位，形成每个回合做满看门狗 200 次决策的空转；这是 `legal.rs` 已修过的冻结/解冻可逆动作同类缺陷在站位上的复现。
- 证据：修复前新增回归用例 `eval_full::tests::greedy_rearrange_policy_stays_within_turn_budget` 输出站位决策 1391 条（2 局 × 6 回合，超过 5 次/回合上限），耗时 12.86s；修复后同用例 0.80s 通过。

## 修复方案

- 修复层次：候选文件 `rearrange.rs`（共享的候选防护），不在评测循环里加兜底判断。
- 把 `prepare_candidates` 从 `train_full_game.rs` 移到 `rearrange.rs`，训练采样（`train_full_game`、`train_recruit`）与评测（`eval_full`、`eval`）统一调用；评测按训练默认口径传 `MAX_REARRANGE_PER_TURN` 与去重开启。
- `eval_full`：按座位维护本回合已用站位次数与 `RearrangeGate`，回合变化时重置；候选经 `prepare_candidates` 过滤后再打分/选择，执行站位后记录次数与结果棋盘键。`eval.rs` 单座位构筑评测同样接入。`EVAL_CACHE_FORMAT_VERSION` 递增到 2，修复前算出的评测缓存自动失效。
- 线上：把共享防护迁到 `ai-core::rearrange`（`RearrangeGate`、`RearrangeGuard`、`filter_actions`、`prepare_candidates`），`ai-train::rearrange` 只做重导出；`bot-ai` 候选收集接受 `Option<&RearrangeGuard>`，贪心与搜索解码都先按回合预算与结果棋盘去重过滤；`DecisionContext` 增加 `rearrange` 字段，由房间服务 `GameTask::drive_bots` 按座位、按回合维护（回合变化重置，站位成功执行后记录结果键），并存入 `bot_rearrange`，不写入 `GameState`、不影响确定性重放。未传上下文的离线模拟保持原口径。
- 兼容：无，当前处于开发阶段。
- 文档：`docs/current/technical/ai-bot-training.md` 更新评测侧站位防护说明；`ai-core` 的 `MAX_REARRANGE_PER_TURN` 注释同步（此前「评测解码不要加」的结论基于旧策略，早于训练结果棋盘去重）。

## 验证方式

- 失败用例：`cargo test -p ai-train --features train --lib eval_full::tests::greedy_rearrange_policy_stays_within_turn_budget`，修复前失败（站位决策 1391 超出上限），修复后通过。
- 回归点：`cargo test -p ai-train --features train --lib rearrange`、`eval_full`、`eval` 模块用例；`cargo test -p ai-core --lib rearrange` 12 项；`cargo test -p bot-ai --lib`（含 `collect_filters_rearrange_with_guard`，覆盖线上候选的原地站位、同批去重、已访问与预算用尽过滤）。
- 真实验证：用修复后二进制对 a1 `deploy.safetensors` 重跑 100 种子粗筛（同座位策略、同锚点）：100 局 9 分 56 秒（修复前 60 分钟），学习决策 123838 条（1238 条/局，修复前 8804 条/局），站位 13066 条占 10.5%（修复前 86%），平均名次 4.14（修复前 4.22），优势 +2.87 ±0.38（修复前 +2.22 ±0.48）。随后重启 R4/R5。
