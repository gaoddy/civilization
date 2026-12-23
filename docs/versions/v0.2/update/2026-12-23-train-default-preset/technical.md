# 训练默认预设调整为短程完整对局与构筑指引势函数

> 状态：已实现
> 代码：`admin/admin-app/src/pages/train/data.rs`、`server/crates/train-orchestrator/src/model.rs`、`make/ai.mk`、`train/behavior_cloning.py`

## 1. 背景

2026-12-22/23 在 `run-20261221-210532`（3000 局、`kl_coef 0.03`、`shaping=enhanced,rule,guide`）基础上做短程 full-game 复用验证（复用棋盘对、棋盘估值、教师演示、行为克隆与 recruit）：

| run | 局数 / 更新次数 | 最佳快照 | 最终评测优势 | 终点快照 | 金币利用率 |
| --- | --- | --- | --- | --- | --- |
| `tune-kl003-20261222` | 600 / 25 | 168 局 +1.78 | +2.03 ±0.22 | +1.65 | 0.99 |
| `tune-kl003-1200-20261223` | 1200 / 50 | 312 局 +1.99 | +2.17 ±0.18 | +0.11 | 0.93 |
| `tune-kl010-20261222` | 600 / 25 | 168 局 +1.72 | +1.74 ±0.23 | +0.59 | 0.86 |
| `tune-kl030-20261222` | 600 / 28 | 312 局 +1.66 | +1.70 ±0.22 | +0.45 | 0.88 |
| `run-20261221-210532` | 3000 / 125 | 2256 局 +0.26 | +0.38 ±0.12 | −0.30 | 0.53 |

结论：强度退化随 PPO 更新次数累积，最佳检查点总在 168–312 局；600 局性价比较好，1200 局最佳优势只高 0.14（在评测误差内）但终点明显退化；提高 `kl_coef` 没有收益且加重末期退化。原有 3000 局默认与 20 轮行为克隆默认不再合理。

## 2. 改动

- 编排器 `RunParams` 默认 `behavior_cloning_epochs` 20 → 10、`full_game_episodes` 3000 → 600；`kl_coef` 保持 0.03；内置势函数默认仍为 `enhanced,rule,learned`（API/命令行不强制要求构筑指引）。
- 管理页「默认」预设与表单初值：行为克隆轮数 10、完整对局 600，势函数默认选中 `rule`、`enhanced`、`guide`，构筑指引路径预填 `output/ai-guides/build-guide.json`；参数占位与说明文案同步；「快速诊断」预设数值不变。
- `make train-full-game` 默认 `EPISODES` 3000 → 600；`make train-behavior-cloning` 默认轮数 20 → 10；`train.behavior_cloning` 的 `DEFAULT_EPOCHS` 20 → 10。
- 文档同步 `docs/current/technical/ai-bot-training.md`（默认规模、检查点策略、势函数默认选中、参数表、默认预设、快速诊断边界）。

## 3. 影响

- 新启动训练默认 600 局完整对局与 10 轮行为克隆，完整训练耗时明显缩短；管理页默认预设要求先 `make ai-build-guide` 生成构筑指引，否则完整对局阶段启动前报错。
- 现有 run 的 `run-meta.json` 与产物不受影响；API/CLI 调用不显式传 `shaping` 时仍默认 `enhanced,rule,learned`。
- 快速诊断预设数值不变；沿用表单当前势函数选择，默认带构筑指引型时需先有指引文件或取消该势函数。

## 4. 测试

- `admin-app`：`form_body_has_defaults`、`form_body_sends_selected_shapings`、`form_body_sends_guide_shaping_and_path`、`default_preset_restores_tuned_defaults` 与 `smoke_preset_minimizes_params`。
- `train-orchestrator`：`model.rs` / `stages.rs` 单测；`train`：`test_behavior_cloning.py` 默认轮数断言；`make ai-python-check`。
- 文档：`python3 scripts/validate_docs.py`。
