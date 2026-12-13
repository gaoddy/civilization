# 训练续跑模式

> 状态：已实现
> 代码：`admin/admin-server`、`admin/admin-app`、`server/crates/ai-train`

管理平台新增续跑模式：创建训练时选择默认模式，手动续跑时可为本次覆盖。「阶段内续训」只在单座位构筑与八人完整对局生效，保留阶段目录并从检查点继续，只补剩余局数。

## 1. 模式

| 取值 | 名称 | 行为 |
| --- | --- | --- |
| `restart-stage` | 重跑本阶段 | 与现状一致：清空该阶段目录，从阶段起点重跑 |
| `continue-stage` | 阶段内续训 | 保留该阶段目录，给该阶段命令加 `--resume`；其后阶段照常清理 |

- 模式存 `run-meta.json` 的 `params.resume_mode`，旧 run 缺少该字段时按 `restart-stage` 处理。
- 手动续跑传的 `mode` 只用于本次，不写回 `run-meta.json`。
- 严格校验：停在单座位构筑、八人完整对局以外的阶段，或缺 `run/checkpoint.safetensors`、`run/progress.json` 时，续跑返回 `invalid_params` 并提示改用「重跑本阶段」，不做静默降级。

## 2. 编排

- `RunParams` 增加 `resume_mode`；`POST /api/runs` 直接校验并落盘。
- `POST /api/runs/{id}/resume` 请求体增加可选 `mode`；缺省用 run 的默认模式。响应增加 `mode`，`message` 写明本次模式。
- `orchestrator` 新增 `decide_resume`：计算起点、是否保留起始阶段目录与清理范围；续训时 `clean_from = start + 1`。
- `run_chain` 只对起始阶段传 `resume = true`，`stages::stage_action` 据此追加 `--resume`；其后的阶段仍按正常重跑。

## 3. 训练进度

- `ai-train` 新增 `progress.rs`：每次采样前把 `episodes_done`、`updates` 原子写入 `run/progress.json`；全新运行在 `Trainer::start` 成功后清掉旧文件。
- `train-full-game` 与 `train-recruit` 在 `--resume` 时先读进度：
  - 没有进度文件或已完成局数超过总预算时直接报错；
  - 从 `episodes_done` 继续，循环上限仍是配置的总局数，因此只补剩余局数；
  - 局序与种子流从已跑位置继续，不重放前面的局；
  - 快照与更新编号从已完成的 `updates` 继续，不覆盖已有快照。
- 八人完整对局的退火仍按 `run/plan.json` 的原始全局计划推进，不变。
- 中断窗口最多重跑最后一批（每批采样前才落进度），`train-games.jsonl` 可能出现该批的重复行。
- manifest 的 `episodes` 是总预算；`mean_placement`、`mean_return` 与 `train-games.jsonl` 只覆盖本次续训跑的局，不跨会话累计。

## 4. 约束

- 只有 `recruit` 与 `full-game` 有可恢复的检查点；其他阶段没有 `--resume`。
- 续训恢复模型、优化器与退火步数，但联盟快照池只在内存中：恢复后联赛从锚点重新累积，与不中断训练不完全等价。
- 检查点按 worker 轮次每 20 轮写一次；中断发生在前 20 轮内没有检查点，只能重跑本阶段。

## 5. 客户端

- 启动表单增加「续跑模式」芯片，默认「重跑本阶段」，随启动请求发送。
- 详情页「断点续跑」拆成「重跑本阶段」与「从检查点续训」两个按钮，分别发送对应 `mode`；详情信息区展示 run 的默认续跑模式。

## 6. 测试

- `admin-server`：`decide_resume` 的起点、清理范围、严格校验与默认模式；`stage_action` 的 `--resume` 拼装；`resume_mode` 反序列化。
- `ai-train`：`progress.rs` 原子读写与损坏文件报错；续训缺少进度报错；续训只补剩余局数并保留原始退火计划。
- 命令：`make admin-check`、`make ai-check`。
