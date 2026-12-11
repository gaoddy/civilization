# launchd 投递的全链训练二次运行并覆盖产物

状态：已修复待验证

## 现象与复现

- S14 全链（RUN_ID `s14-2026-12-11`）2026-12-11 17:57:51 以退出码 0 完成，`report.md` 已写出；同一秒日志又出现一行 `[stage] ai-all 开始 17:57:51`，同 RUN_ID 从「棋盘对」重新开跑。
- 二次运行删除了 `chain.done`，覆盖了 `board-value/`（brier 0.02961 → 0.02978）与 `demos-*.bin`，并准备覆盖 `behavior-cloning/`；此时 `report.md` 的数字已与磁盘产物不一致。
- `launchctl print gui/501/civ-ai-s14-2026-12-11` 显示 `runs = 2`。
- 最小复现：`launchctl submit -l civ-test-submit -- /bin/bash -c 'date >> <日志>'`，12 秒后 `runs = 2`、日志两行；`state = spawn scheduled` 表示还会继续重启。同样的命令改用 plist + `launchctl bootstrap`（`RunAtLoad=true`、`KeepAlive=false`）时 `runs = 1`、`state = not running`。

## 影响范围

- 所有用 `launchctl submit` 投递的长任务：全链、分阶段训练。
- 触发条件是作业正常结束；由于 submit 作业会被无限重启，任何一次成功或失败的投递都会进入二次运行，覆盖同 RUN_ID 的产物与完成标记。
- 不涉及训练代码、权重格式与线上推理；`make ai-chain`（tmux）不受影响。

## 根因

- 所在层：训练长链的投递方式与入口脚本（`scripts/ai_chain.sh`）缺少重复启动保护。
- 位置：投递侧使用 `launchctl submit`，入口脚本无条件执行 `rm -f chain.done chain.failed` 后开跑。
- 机制：`launchctl submit` 提交的是 launchd 的按需作业，退出后由 launchd 重新拉起（实测 `runs` 持续增长），因此「一次性投递」在 submit 上不成立；入口脚本既不检查已有完成标记，也不做并发互斥，于是二次运行直接从头覆盖产物。错误假设是「submit 与 plist 一样只运行一次」。

## 修复方案

- 新增 `scripts/ai_chain_launch.sh` 与 `make ai-chain-launch` / `ai-chain-launch-stop`：生成 LaunchAgent plist（`RunAtLoad=true`、`KeepAlive=false`、`WorkingDirectory` 与 `HOME`/`PATH` 显式给出）后 `launchctl bootstrap gui/<uid>`，作业标签 `civ-ai-<分支>-<RUN_ID>`，plist 落 `output/launchd/`；停止走 `launchctl bootout`。
- `scripts/ai_chain.sh` 增加启动保护：`chain.done`/`chain.failed` 存在时以退出码 78 拒绝启动（`FORCE=1` 才重跑）；同一 RUN_ID 以 `output/logs/<分支>/ai-all-<RUN_ID>.lock` 互斥，锁内有存活 pid 时以退出码 75 拒绝。
- `scripts/ai_chain_status.sh` 同时识别 launchd 作业；文档与 `AGENTS.md` 说明两种投递方式与 `launchctl submit` 的坑。

## 验证方式

- 失败用例（修复前）：`launchctl submit` 的临时作业 12 秒内 `runs = 2`、日志两行。
- 修复后同一场景：`make ai-chain-launch RUN_ID=launchd-t1 GOAL=ai-chain-status`，作业 `runs = 1`、`state = not running`，`chain.done` 写出，日志只有一对 `[stage]` 开始/结束。
- 完成标记保护：对已完成 RUN_ID 再次投递，作业以退出码 78 结束，不产生新的 `[stage]`，`chain.done` 未被删除。
- 并发保护：手工放置带存活 pid 的运行锁后执行 `ai_chain.sh`，退出码 75。
- `bash -n` 两个脚本、`make -n ai-chain-launch`、`python3 scripts/validate_docs.py`。
