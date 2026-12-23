# 训练产物目录去掉 git 分支层

> 状态：已实现
> 代码：`server/crates/train-orchestrator`、`admin/admin-server`、`admin/admin-app`、`scripts/ai_run_report.py`

## 1. 背景

训练产物原布局为 `ai-runs/<卡表指纹>/<分支>/<run_id>/`，管理端按当前 git 分支过滤 run 列表，同分支只允许一个活动训练。分支名与训练目的无关，问「某次训练做了什么」要看 run_id，而目录与接口都被分支维度切碎。

## 2. 改动

- 目录布局：`ai-runs/<卡表指纹>/<run_id>/`，去掉分支层；旧 `<卡表指纹>/<分支>/<run>/` 目录不再识别，不迁移。
- run_id 留空仍由服务端生成 `run-<时间戳>`；任务名由发起人按目的填写（如 `s19-rule-shaping`），校验规则不变。
- `run-meta.json`、`RunSummary`、`ReuseOption` 移除 `branch` 字段；报告不再输出分支行。
- `GET /api/runs` 不再接受 `branch` 查询参数，列出全部卡表指纹下的 run；`GET /api/health` 的 `branch` 表示仓库当前检出分支，保留。
- 单活跃训练约束由「同分支」改为全局：任意卡表指纹下存在运行中或启动中的 run 时拒绝启动与续跑。
- 日志目录沿用仓库通用约定 `output/logs/<当前分支>/<run_id>.log`，由 `run-meta.json` 的 `log` 字段记录相对路径；读取与删除按该路径定位，旧日志回退同目录的 `ai-all-<run_id>.log`。
- 管理端复用候选 mock 去掉 `branch` 字段；`admin-server run` 提交回执只打印 run_id。

## 3. 影响

- 现有 `ai-runs/<指纹>/<分支>/<run>/` 数据不再出现在列表，也不可续跑、删除或作为复用来源；如需保留请手工将 run 目录上移一层。
- 不能再按分支并行跑多个训练，同一时间只允许一个活动 run。
- `run_id` 在同一卡表指纹下唯一；跨卡表指纹同名仍按当前卡表优先定位。

## 4. 测试

- `train-orchestrator`：单测与 `tests/api.rs`、`tests/supervisor.rs` 按新布局与全局单活跃约束更新；新增目录布局断言。
- `admin-server`：转发测试去掉 `branch` 查询参数。
- `admin-app`：复用候选测试数据同步。
- 文档：`python3 scripts/validate_docs.py`。
