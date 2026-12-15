# 训练产物按阶段复用

> 状态：已实现
> 代码：`admin/admin-server`、`admin/admin-app`

管理平台启动训练时可按阶段勾选复用已有 run 的产物：复用的阶段直接标记跳过，下游阶段参数引用旧 run 路径，不复制文件；其余阶段照常执行。

## 1. 复用范围与语义

| 阶段 key | `reuse` 字段 | 复用产物 | 下游引用 |
| --- | --- | --- | --- |
| `board-pairs` | `board_pairs` | `board-value/pairs.jsonl` + `obs.bin` | 棋盘估值、单座位构筑、完整对局的 `--pairs` |
| `board-value` | `board_value` | `board-value/`（`deploy.safetensors`、`board-value.json`） | 行为克隆 `--init`、单座位构筑 `--board-value`、完整对局 `--board-value` |
| `teacher-demos` | `teacher_demos` | `demos-*.bin` | 行为克隆 `--demos` |
| `behavior-cloning` | `behavior_cloning` | `behavior-cloning/`（`deploy.safetensors`、`behavior-cloning.json`） | 行为克隆门槛按该汇总判定，`--init` 指向其权重 |
| `recruit` | `recruit` | `recruit/`（`deploy.safetensors`、`eval.json`） | 完整对局 `--recruit` |
| `full-game` | `full_game` | `full-game/`（`deploy.safetensors`、`manifest.json`、`snapshots/`） | 快照评选与最终评测的检查点；训练指标与训练明细读旧 run |

- 路径直接引用旧 run，不复制到新 run 目录；旧 run 被删除后，复用它的 run 续跑前会因路径校验失败而报错。
- 复用阶段在 run 启动时记为 `skipped`，`note` 写「复用已有产物：<解析后路径>」；续跑重算阶段状态时保持 `skipped`，不会改为待执行。
- 阶段之间没有强制联动：只复用任一上游阶段，其余未勾选阶段照常执行。

## 2. 来源路径解析

- `RunParams` 增加 `reuse` 对象，字段为 `board_pairs`、`board_value`、`teacher_demos`、`behavior_cloning`、`recruit`、`full_game`；空字符串或缺失表示不复用。旧 `run-meta.json` 缺 `reuse` 按全部不复用处理。
- 每个字段可填「run 目录」或该阶段的产物路径（如 `pairs.jsonl`、`deploy.safetensors`、含 `demos-*.bin` 的目录）；相对路径按仓库根解析，支持 `~/`。服务端解析后校验必需文件存在且非空，缺失返回 `invalid_params` 并指明阶段与文件。复用来源还必须位于当前卡表指纹目录 `ai-runs/<当前卡表指纹>/` 下且产物 `catalog_hash` 一致，见[训练产物按卡表指纹分层](../2026-12-15-train-catalog-fingerprint/technical.md)。
- 服务端启动与续跑前都做路径解析校验，不做静默降级。
- 行为克隆复用时，门槛读取旧 run 的 `behavior-cloning.json`，按既有的 kind/top1 规则选择行为克隆权重或棋盘估值权重作为单座位构筑的初始化。

## 3. 下游阶段与产物

- 棋盘估值、行为克隆、单座位构筑、完整对局训练的输出目录仍写新 run 自身目录；只有输入参数与检查点读取指向旧 run。
- 复用完整对局时，新 run 的 `full-game` 与 `full-game/snapshots` 目录在评测前创建：快照评选检查点取旧 run 的快照与训练终点，`eval.json`、`best/deploy.safetensors`、评测明细写新 run；报告的训练指标与训练明细（`metrics.jsonl`、`train-games.jsonl`）读旧 run，评测数据读新 run。
- 报告与详情时间线的阶段备注展示复用说明。

## 4. 接口

- `POST /api/runs` 的请求体接受 `reuse` 对象；其余参数不变。
- 新增 `GET /api/runs/{id}/reuse-sources`：返回该 run 六个可复用阶段的产物路径与可用状态，供启动表单选择已有 run 时自动带出路径；旧 run（无 `run-meta.json`）返回 `404`。

```json
{
  "run_id": "run-1",
  "branch": "develop",
  "stages": [
    {"stage": "board-pairs", "name": "棋盘对", "path": "…/board-pairs.jsonl 路径", "available": true}
  ]
}
```

- 路径取该 run 自身复用解析后的实际来源；没有复用且标准产物缺失时返回标准路径并 `available: false`。

## 5. 客户端

- 启动表单新增「复用已有训练成果（引用旧 run 产物，不复制）」：来源 run 芯片列出全部已有 run 与「不共用」；选中 run 后异步拉取 `reuse-sources`，为六个阶段填入路径并只勾选可用阶段，提示带出的阶段数。
- 每个阶段一行：芯片切换「复用 / 重新生成」，路径文本框可手改；提交时只发送启用且路径非空的字段。
- 详情页阶段时间线增加「备注」列。

## 6. 测试

- `admin-server`：复用路径解析与缺失校验、阶段参数指向旧 run 路径、行为克隆门槛复用、完整对局复用下的快照评选/最终评测参数与报告读取、`reuse-sources` 接口与无 token 鉴权、复用 run 集成链路（跳过阶段、下游完成、续跑保持跳过）。
- `admin-app`：表单序列化只带启用且非空路径、复用来源应用与清空。
- 命令：`make admin-check`、`make admin-build`。
