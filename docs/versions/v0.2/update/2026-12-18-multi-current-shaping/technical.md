# 多 current 座位与按座位势函数

> 状态：已实现
> 代码：`server/crates/ai-train/src/{shaping,train_full_game,eval_full,main}.rs`、`server/crates/train-orchestrator/src/{model,stages}.rs`、`admin/admin-app/src/pages/train/`、`make/ai.mk`

八人完整对局训练默认只开 1 个 `current` 座位，整桌受控座位共用同一个势函数；评测默认 1 个学习者座位 + 7 个锚点座位。本需求把训练默认改为 3 个 `current` 座位各用一个势函数，评测默认改为 3 个学习者座位，并在训练产物里记录各策略与各势函数的实际覆盖。

纯技术改动，不改变产品规则。

## 1. 训练默认座位安排

- `--shaping` 接受逗号分隔的势函数列表（`learned` / `rule` / `enhanced`，可重复），不再只接受单个值；单值写法保持有效。
- 内置默认列表为 `enhanced,rule,learned`：列表长度 N 即默认 `current` 座位数 N，其余座位沿用现有默认——`heuristic_seats` 个未配置的非学习者座位固定启发式，剩余走联盟 PFSP。默认 N=3 时为 3 `current` + 1 `heuristic` + 4 `league`。
- N 个 `current` 座位按局轮换：第 `e` 局取座位 `(e + k) mod 8`（`k` 为势函数在列表里的下标），保留位置公平；每个座位固定用列表里对应的那一个势函数。
- `FullGamePlan` 增加按座位的势函数下标；`SampleWorker` 按配置预建各势函数，受控座位按自己的势函数算 `γΦ(s') − Φ(s)`。终局塑形、GAE、批次合并与 PPO 口径不变。
- 显式 `--seat-strategy` 仍然优先且语义不变：有配置时未配置座位保持既有安排（1 个轮换 `current` + 启发式 + 联盟），势函数列表长度不改变默认 `current` 座位数；配置里为 `current` 的座位按座位号升序依次取列表里的势函数，超过列表长度时循环取。
- 显式配置下本局没有受控座位时仍然报错。

## 2. 评测默认座位安排

- `seat_strategies` 为空时，默认由「轮换 1 个学习者座位 + 7 个本轮锚点」改为「3 个轮换学习者座位 + 5 个本轮锚点座位」，学习者座位数与训练默认势函数列表长度一致。
- 学习者座位按 `(种子下标 + 偏移) mod learner_seats` 轮换，8 局里每个座位当 3 次学习者。
- `--seat-strategy` 显式配置优先，语义不变；`--learner-seats` 仍是轮换范围，默认 8。
- 新增 `--learners K`（`1..=learner_seats`，缺省取训练默认势函数个数与 `--learner-seats` 的较小值，即 `--learner-seats` ≥ 3 时为 3，否则随轮换范围）：每局学习者座位数。保留它是为了能复现历史的「1 学习者 + 7 锚点」口径做对照。
- 价值头诊断固定每局 1 个学习者座位，保持「逐步 `V(s)` 对最终名次」的配对口径。
- `mean_placement` 为该局学习者座位名次均值，`anchor_mean` 为同桌非学习者座位名次均值；顶层仍取强启发式锚点那一轮。座位数变化后数值口径与历史 eval 不可直接比较，`eval.json` 记录生效的座位安排。
- `make room-review` 的房间复核同步改为 3 个神经策略座位 + 5 个启发式座位，名次优势按实际座位数计算；`REVIEW_LEARNERS=1` 复现旧口径。

## 3. 生效范围

- `make train-full-game` 不再默认传 `--shaping`，交给 `ai-train` 内置默认；显式 `SHAPING=` 照传。
- 编排器 `RunParams.shaping` 改为势函数列表：缺省为内置默认三项，阶段命令把非空列表拼成 `--shaping a,b,c`；旧的单字符串 `run-meta.json` 仍可读。
- 管理页启动表单的势函数芯片改为多选，默认三项全选；请求体 `shaping` 改为数组，详情页展示列表。

## 4. 覆盖统计

- `manifest.json` 的 `shaping` 写生效列表，并新增 `coverage`：各座位策略与各势函数的「座位局数」计数，以及受控座位局数。
- 训练结束打印一行覆盖统计。

## 5. 测试

- 单测：势函数列表解析与单值兼容；默认安排下 N 局内三种势函数与 `current`/`heuristic`/`league` 都出现；显式 `seat-strategy` 优先；并行采样与线程数无关；评测默认 3 学习者与显式覆盖；编排器旧 `run-meta.json` 兼容；管理页请求体。
- 命令：`make ai-check`、`cargo test -p ai-train --features ai-train/train`、`cargo test -p train-orchestrator`、`make admin-check`。
- 命令：`make ai-check`、`cargo test -p ai-train --features ai-train/train`、`cargo test -p train-orchestrator`、`make admin-check` 均已通过。
- 本次只做单测与编译验证，不跑训练；`learned` 混入后是否拖垮整体需另行小规模验证，评测与房间复核的新口径也需重新定标。

## 6. 影响

- 训练每局受控座位从「轮换学习者 + 联盟抽到当前策略」变为「固定 3 个 `current` + 联盟抽到当前策略」，`league` 座位从 6 个减到 4 个。
- 评测与房间复核的 `mean_placement`、`advantage` 口径变化，历史数值不再直接可比，验收门槛需重新定标；用 `--learners 1` 可复现旧口径。
