# 执行管理者重启后实验组剩余臂停摆

状态：已修复（本地测试通过）

## 现象与复现

- 现象：R4 实验组 `exp-r4-recruit` 运行中旧 supervisor 被外部清理，新 supervisor 自动恢复只接上了当前臂 `baseline-s1`；该臂 4000 局最终评测正常结束（2026-12-26 02:47），但实验组状态一直停在 `running`，后续 `no-recruit-s0` 等 4 臂不再启动，R5 watcher 也一直等待。
- 触发条件：实验组运行期间 supervisor 进程退出并重启。

## 根因

- 所在层：`server/crates/train-orchestrator/src/orchestrator.rs` 的 `recover()`。
- 机制：`recover()` 只扫描并恢复单个未完成 run，实验组的串行驱动 `drive_experiment` 是 `start_experiment` 时 `tokio::spawn` 的后台任务，随旧进程消失后不会重新创建；当前臂结束后没有驱动继续下一臂，也没有代码把组状态收尾。

## 修复方案

- `recover()` 增加 `recover_experiment_groups`：扫描状态为 `running` 的实验组。
  - 全部臂已是终态（`completed` / `failed`）：只把组状态写为 `completed`。
  - 仍有未完成臂：重新 `claim_experiment` 并后台执行 `resume_experiment`，按原顺序处理未完成臂；已有 run 目录的臂交给 `recover_run` 接续或补跑并等其完成收尾，没有 run 目录的臂按公共参数 + 臂覆盖调用 `start_with_group` 重新提交，完成后写回臂结果，全部结束后把组状态写为 `completed`。
- 回归用例 `orchestrator::tests::recover_finalizes_experiment_with_terminal_arms`：`running` 组内臂均终态时恢复后组状态为 `completed` 且不占用实验组席位。

## 验证方式

- `cargo test -p train-orchestrator` 通过（含新增用例）。
- 用真实 R4 状态重启 supervisor 验证：自动恢复日志出现实验组恢复记录，运行中的 `no-recruit-s0` 进程被接续监控，完成后自动进入下一臂。
