# 训练基座共享与策略分支实验

> 状态：已实施（T01–T13 代码与文档完成；R4/R5 真实对照实验待跑）
> 代码：`server/crates/train-orchestrator`、`server/crates/ai-train`、`admin/admin-app`、`admin/admin-server`、`make/ai.mk`

## 1. 背景

训练全链分基座与分支两段：基座产出（棋盘对、棋盘估值、教师演示、行为克隆、单座位构筑）每次 run 重跑；策略实验只改 `full-game` 阶段的 shaping、seat_strategies、kl_coef、objective、奖励口径与局数。

2026-12-24 实测两个 run：board-pairs 0.5–0.9 min、board-value 0.9–1.4 min、teacher-demos 6.3–7.2 min、behavior-cloning 139.6–167.5 min、recruit 37.2–129.8 min、full-game 70.5–80.2 min、snapshot-eval 18.6–97.5 min、eval 16.5–193.8 min。基座里只有行为克隆贵，分支里评测最贵。

当前 `RunParams.reuse` 只能引用旧 run 目录，删源 run 会让分支续跑报错；全局同一时间只允许一个活动 run；`eval-progress.json` 只在单 run 内跳过已评检查点，不跨 run。

## 2. 目录与基座

训练产物根目录由 `ai-runs/` 改名为 `train-data/`，布局如下：

```text
train-data/<catalog_hash>/
├── base/
│   ├── base-meta.json
│   ├── stages/<key>.json
│   ├── board-value/            # pairs.jsonl、obs.bin、pairs-batches/、pairs-progress.json、deploy、manifest、board-value.json
│   ├── demos-0.bin … demos-N.bin
│   ├── behavior-cloning/
│   └── recruit/
├── <run_id>/
│   ├── run-meta.json
│   ├── stages/
│   └── full-game/ … report.md
├── eval-cache/<key>.json
├── experiments/<group_id>.json
└── guides/build-guide.json
```

- 一个 catalog_hash 一个基座 `base/`，不设 base-id；分支隐式共享本指纹基座，`run-meta.json` 不存基座引用。
- 基座构成固定全量六个阶段（board-pairs、board-value、teacher-demos、behavior-cloning、bc-gate、recruit），参数取默认预设并记在 `base-meta.json`（catalog_hash、创建时间、来源、基座参数、产物哈希）。
- 基座只读不可变；改基座生成参数等同基座失效，走重建。重建前把旧 `base/` 改名为 `base.old-<YYYYMMDD-HHMMSS>/` 保留，`--no-archive` 可跳过；只在没有运行中/未完成 run 时允许重建。
- 建基座是显式操作（管理页「构建基座」或 `make base-build`），分支启动时若本指纹无 `base/base-meta.json` 报错。
- `base-build --from-run <run_id>` 可从已完成 run 提升基座：基座阶段产物硬链接（失败回退复制），校验产物齐全与 catalog_hash，来源参数与默认不同需显式确认并记 `source`。
- 基座目录镜像 run 的子目录布局，`reuse` 仍是底层解析机制；未执行的基座阶段默认从 `train-data/<hash>/base/` 取，校验 `base-meta.json` 的 catalog_hash 与产物哈希。
- 保留名 `base`、`eval-cache`、`experiments`、`guides`：`list_run_ids` 跳过，`validate_run_id` 禁止用作 run_id。
- 分支 run 只写 `full-game/`、`snapshot-eval`、`eval`、`report` 等分支产物；不进基座的有 `full-game/`、评测、报告、非 recruit 的 checkpoint、训练日志。
- `eval-cache/<key>.json` 为跨 run 评测缓存，纯缓存可随时清空，key 含权重内容哈希、种子集、锚点、解码、seat_strategies 与评测格式版本。
- `experiments/<group_id>.json` 存实验组：`schema`、`group_id`（`exp-<时间戳>`）、`created_at`、`catalog_hash`、`base_fingerprint`、`common`、`arms`（每臂 `run_id`、`label`、`overrides`、`status`、`advantage`、`ci`、`mean_placement`、`best_snapshot`）、`eval` 统一口径；`run-meta.json` 可选记 `experiment_group`。

## 3. 阶段与参数改动

- **默认参数（R1、O1）**：内置默认势函数去掉 `learned`，改为 `enhanced,rule`（管理页默认预设保持 `rule,enhanced,guide`）；行为克隆默认轮数 10 → 8。
- **阶段折叠（M2、M4）**：`bc-gate` 折进行为克隆收尾，`report` 折进评测收尾，不再作为独立阶段。
- **评测分级（M3、P3）**：`snapshot-eval` 与 `eval` 合并为两级评测——全快照 100 种子 `heuristic` 粗筛 → 前 k=2 跑 300 种子 → best 跑 2000 种子 × `heuristic,weak` 验收；评测结果按 key 跨 run 缓存。
- **fan-out（P2）**：提交一份组配置（CLI JSON 或管理页每组一行一臂的表单），每臂只写覆盖参数，公共参数继承；启动前全臂一次性校验，任一无效应整体拒绝；按提交顺序串行入队，单臂失败不回滚也不阻塞后续臂，记 `failed` 继续下一臂，组结束后可对失败臂单独重跑；顺序不支持中途调整。
- **R4 实验**：对照默认全链与跳过 recruit 从行为克隆权重起跑（可加调高 `recruit_mix` 臂），按 R4 验证口径判定能否把 recruit 改为可选。
- **R5 实验**：对照默认全链与跳过行为克隆从棋盘估值初始化（`kl_coef` 归零，无参考权重），按 R5 验证口径判定；通过则 `teacher-demos` 随之一并移除。
- 验证口径：同评测种子集（`1_000_000` 起）、同锚点、同解码、同 `seat_strategies`、同训练种子配对；先 300 种子 `heuristic` 粗筛，不劣于基线再跑 2000 × `heuristic,weak`；判据为配对差值 95% 置信区间不显著为负；训练健康诊断不塌缩；每臂至少 2 个训练种子。

推进顺序：

1. 默认参数（R1、O1），阶段折叠（M2、M4）。
2. `ai-runs` → `train-data` 改名，基座目录与基座构建（首次从 `run-20261223-164041` 提升）。
3. 评测分级与跨 run 缓存（M3、P3）。
4. fan-out 编排与实验组记录（P2）。
5. R4 实验，再 R5 实验。

## 4. 非目标

- M1、M5（pairs+demos 合并、relations 三合一）：基座只建一次，收益不足，不做。
- O7 / R7（weak 锚点减负/移除）：验收口径不动。
- P4（full-game 基于上一轮 full-game warm start）：延后。
- O3（full-game 短局数早停数值）、O6（BC 吞吐优化）：待 profile 或实验后另定。
- 不改验收门槛：启发式优势 ≥ +0.3 且 95% 置信区间不跨 0。

## 5. 影响

- 训练产物根目录、`make` 目标与脚本路径随改名变化；现有 `ai-runs/` 需手工迁移或丢弃。
- 分支 run 启动依赖本指纹基座存在；旧 run 的续跑在基座重建后不再保证。
- 默认行为克隆 8 轮、内置默认势函数去掉 `learned` 会改变新启动训练的默认产物。
- 新增 `base-build`、fan-out 组配置与 `experiments/` 记录，管理页与新接口需同步。

## 6. 验证

- `cargo test -p train-orchestrator`、`cargo test -p ai-train --features train`。
- `make admin-check`、`make ai-python-check`。
- `python3 scripts/validate_docs.py`。
- 人工：`make base-build` 冒烟、短链评测分级与 fan-out 组校验、R4/R5 实验报告按口径判定。

## 7. 实施记录（2026-12-24）

- **T01–T02**：内置默认势函数 `enhanced,rule`（`ai-train` 与编排器一致），管理页默认预设保持 `rule,enhanced,guide`；行为克隆默认 8 轮（编排器、管理页、`make/ai.mk`、`train/behavior_cloning.py`）；`bc-gate` 折进行为克隆收尾（`stages/behavior-cloning.json` 的 `gate`），`report` 在最终评测收尾生成。
- **T03–T06**：产物根目录 `train-data/`；保留名 `base`、`eval-cache`、`experiments`、`guides`；基座目录布局与 `base-meta.json`（产物指纹 = 排序后的产物相对路径与文件大小的 FNV-1a）；未勾选且被依赖的基座阶段隐式从 `base/` 取；`base-build`（CLI/make/API，`--from-run` 硬链接提升、重建归档、未完成 run 拒绝）；管理页基座卡片（状态、参数、指纹、归档、删除）。
- **T07–T08**：阶段合并为 7 个（`eval` 内含粗筛 → 复筛 → 验收三段，`eval.json` 的 `tiers` 记录两级结果）；`RunParams` 新增 `eval_coarse_seeds=100`、`eval_screen_seeds=300`、`eval_top_k=2` 取代 `snapshot_eval_seeds`；跨 run 缓存 `eval-cache/<key>.json`（权重内容哈希 + 种子集 + 锚点 + 解码 + seat_strategies + 格式版本，含逐局明细回放）。
- **T09–T10**：`POST /api/experiments` 全臂校验后按提交顺序串行启动子 run，单臂失败记 `failed` 继续；`experiments/<group_id>.json` 与 `run-meta.json` 的 `experiment_group`；`POST /api/experiments/{id}/retry` 只重跑失败臂；管理页「启动实验组」表单与按优势降序的对比表（标注验收门槛）。
- **T11–T12（代码）**：`RunParams` 新增 `full_game_init`（`recruit` 默认 / `behavior-cloning` / `board-value`）与 `recruit_mix`（默认 0.3）；无行为克隆时门槛直接选棋盘估值初始化；`kl_coef=0` 时不传参考权重。R4/R5 真实对照实验尚未运行，结论待定。
- **基座构成偏差**：因 `bc-gate` 折进行为克隆收尾，基座实际为 5 个阶段（`board-pairs`、`board-value`、`teacher-demos`、`behavior-cloning`、`recruit`），非原方案的 6 个。

## 8. 后续待办（不随本分支完成）

- R4 对照实验（基线 vs 跳过 recruit 变体，`full_game_init=behavior-cloning`，可加调高 `recruit_mix` 臂）与「recruit 保留还是改为可选」结论。
- R5 对照实验（基线 vs 跳过行为克隆、可选跳过 BC+recruit）与「BC 保留还是改为可选（含 R6 教师演示）」结论。
- 上述实验均按技术口径：每臂 ≥2 训练种子，先 300 种子粗筛，不劣于基线再 2000 × `heuristic,weak` 验收；需真实基座与多小时训练，完成后再回写本文档与 `docs/current/technical/ai-bot-training.md`。
