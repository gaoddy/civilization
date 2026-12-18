# 训练报告诊断漏报数值膨胀、跳过更新误报与英雄统计混合角色

状态：已修复待验证

## 现象与复现

- run-20261217-154646 的 `report.md` 诊断表：`数值异常 | 通过 | 全座位最大攻击 275966`，但 `train-games.jsonl` 最大攻击已达 1,453,202；`训练健康 | 注意 | 跳过更新 6`；英雄名次表把学习方与联盟/启发式座位混在一起，看起来像英雄分配不均。

## 影响范围

- `train-orchestrator` 生成的 `report.md` 诊断与英雄名次展示；不改变管理端接口字段与报告结构化数据。

## 根因

- 所在层：`server/crates/train-orchestrator/src/report.rs` 的 `write_diagnostics` 与 `write_markdown`。
- 机制：
  - 数值异常只扫描 `eval-games.jsonl`，且检查写在有 eval 学习方数据的分支内，无 eval 明细时直接跳过；训练明细从未被扫描。
  - 训练健康只要 `skipped_updates > 0` 就判「注意」，但跳过更新是批次不足 `min_update_decisions` 的正常路径。
  - 英雄名次直接聚合全部座位，没有按 `seat.role` 拆分统计。

## 修复方案

- 数值异常移出 eval 分支，同时扫描 `train-games.jsonl` 与 `eval-games.jsonl`，最大攻击阈值保持 1,000,000，详情同时列出训练/评测最大值。
- 训练健康只在 `nan > 0` 判失败、`truncation_rate > 0` 判注意；跳过更新仅在详情中显示。
- `report.md` 英雄名次按角色（学习方/启发式/联盟/锚点）拆成独立小节与表格。

## 验证方式

- `report::tests::diagnostics_scan_train_attack_and_ignore_skipped_updates`。
- `report::tests::markdown_splits_hero_stats_by_role`。
- `cargo test -p train-orchestrator --lib`。
