# 训练阶段内进度与日志优化

> 状态：已实现
> 代码：`server/crates/ai-train`、`train/`、`admin/admin-server`、`admin/admin-app`

详情页阶段卡片在阶段运行中展示该阶段自己的进度，训练日志改为统一的进度行与阶段边界行，客户端日志面板逐行着色。

## 1. 阶段进度

- 训练子命令统一打印 `进度[阶段标签]：已完成/总数 单位（说明）`，说明可省略；标签：棋盘对、棋盘估值、教师演示、行为克隆、单座位构筑、八人完整对局、评测（最终评测与快照评选共用）。
- 棋盘对在采样开始、配对完成与观测写入每 10% 打点；棋盘估值每 `log_every` 步与早停打点；行为克隆每轮打点；单座位构筑每次更新打点并附均回报、每次评测附胜率与均差；八人完整对局每次更新打点；评测沿用每 10% 或每 200 局并在开始打印 0 进度。
- Python 阶段（`train/board_value.py`、`train/behavior_cloning.py`）打印均带 `flush=True`，重定向到日志文件时立即落盘。
- `admin-server` 详情接口为运行中阶段计算 `StageProgress { done, total, unit, detail }` 写入 `stages[].progress`（不落盘）：教师演示按已生成的 `demos-*.bin` 分片计数；其余阶段解析日志尾部最后一条对应标签的进度行。
- `admin-app` 阶段卡片在运行中显示「进度」数值行与进度条，无进度数据时不显示。

## 2. 日志输出

- `admin-server` 在阶段开始与结束时向 run 日志追加 `=== 阶段 中文名（key）开始/结束 时间 ===` 边界行；启动失败也写一条。
- `admin-app` 日志面板只渲染最近 200 行（接口仍取 500 行尾部供复制）；阶段边界行主色、含错误/失败/panic/`Error:` 的行危险色、`进度[` 行正文色、其余弱化，逐行可拖选；「复制」复制完整日志尾部。

## 3. 验证

- `cargo test -p ai-train --features ai-train/train --lib progress::tests`、`cargo check -p ai-train --features ai-train/train --all-targets`。
- `cargo test -p admin-server`（含 `parse_progress_line`、日志进度解析与教师演示分片进度单测）。
- `python3 -m py_compile train/board_value.py train/behavior_cloning.py`。
- `admin-app` 单测受本机 Rattune API 前移影响未通过编译，改动按既有组件用法实现。
