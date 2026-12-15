# 训练产物按卡表指纹分层

> 状态：已实现
> 代码：`admin/admin-server`、`train/behavior_cloning.py`

训练产物目录在仓库根 `ai-runs/` 下按卡表指纹分层，复用来源必须属于同一卡表指纹；旧 `output/ai-runs/` 目录不再识别。

## 1. 目录与元信息

- 布局：`ai-runs/<卡表指纹>/<分支>/<run_id>/`；`ai-runs/` 已加入 `.gitignore`。
- 卡表指纹与服务端 `ai_core::catalog_hash` 同口径（卡牌、英雄、技能 id 的 FNV-1a），由 `admin-server` 内嵌当前 `server/data/current/{cards,heroes,skills}.json` 计算。
- 新建 run 在 `run-meta.json` 记录 `catalog_hash`，`RunSummary` 返回 `catalog_hash`。
- 列表与按 run_id 定位只扫描 16 位十六进制卡表指纹目录；现有 run 的 `params.reuse` 语义不变。
- 续跑要求 run 的 `catalog_hash` 与当前卡表一致，否则返回参数错误；同一分支的活动 run 检查跨所有卡表指纹。

## 2. 复用来源校验

`resolve_reuse` 校验两类条件，任一不满足返回参数错误并指明阶段：

1. **路径层**：规范路径必须位于 `ai-runs/<当前卡表指纹>/` 下；来源 run 有 `run-meta.json` 时再核对其 `catalog_hash`。
2. **产物指纹**：读取来源产物的 `catalog_hash` 与当前卡表比对——棋盘对 `pairs.jsonl` 第一行头部、棋盘估值/单座位构筑/完整对局 `manifest.json`、教师演示 `demos-*.bin` 元数据、行为克隆 `behavior-cloning.json`（Python 侧新增写出该字段）。

`GET /api/runs/{id}/reuse-sources` 对卡表指纹不同的来源 run 将六个阶段全部标为 `available: false`；客户端仍可手填路径，但启动时由 `resolve_reuse` 拒绝。

## 3. 测试

- `admin-server` 单测：跨卡表指纹目录拒绝、产物指纹不一致拒绝、不同卡表来源 run 候选全部不可用、复用解析与下游参数指向旧 run。
- `admin-server` 集成测试：完整链路产物落在 `ai-runs/<卡表指纹>/<分支>/<run>/`，不同卡表指纹复用来源在启动前被拒绝。
- `train/tests/test_behavior_cloning.py`：行为克隆汇总写出 `catalog_hash`。
- 命令：`make admin-check`、`make ai-python-check`。
