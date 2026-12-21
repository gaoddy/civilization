# 构筑指引势函数与保守经济动作类别下限

> 状态：已实现，待小规模探针与全链训练验证
> 代码：`train/{build_guide,ppo,metrics}.py`、`server/crates/ai-train/src/{build_guide,shaping,train_full_game,main,lib}.rs`、`server/crates/train-orchestrator/src/{model,stages}.rs`、`make/ai.mk`

## 1. 背景

`run-20261221-102244` 用全 16 类动作反 KL（系数 1.0）保住了经济动作，但 full-game PPO 全程 `rank_advantage` 为负、熵停在 1.65，评测优势掉到 −1.33；而上一版无 KL 的训练优势 +2.30、经济动作归零。问题在于：KL 只能让动作类别“不死”，无法告诉策略什么时候用经济动作有用；同时全类别分布对齐把策略锁在行为克隆的类别分布上，梯度被正则主导。

「最强棋盘组合」已带随从等级（星级），是构筑路线的时间轴：目标阵容里高星核心决定何时需要升时代，核心随从决定买/留/卖/刷新的方向。把它加工成构筑指引并作为势函数奖励，可以让经济动作通过后续棋盘匹配度获得正收益信号。

## 2. 改动

### 2.1 构筑指引挖掘

- 新增 `python -m train.build_guide`（`train/build_guide.py`）：读取 `train-games.jsonl` / `eval-games.jsonl`，取未截断对局中名次 ≤ top_n 的终局棋盘，按随从 `card_id` 集合做频繁项集挖掘（最少支持度 `min_support`、最多 `max_core` 张、按平均名次升序 / 支持度降序排序并做 Jaccard 去重）。
- 输出 `build-guide.json`：`schema`、`catalog_hash`（与 Rust 同口径）、`min_support`、`max_core`、`top_n`、`boards`、`placement_counts`、`cores`；每条 core 的随从带 `card_id` 与卡表 `level`（星级），并给出 `support`、`mean_placement`、`win_rate`、`mean_power`。
- 新增 `make ai-build-guide INPUTS="..." OUT=...` 入口。

### 2.2 构筑指引势函数

- 新增 `ai-train` 模块 `build_guide.rs`：加载 JSON 并校验 `schema`、当前卡表指纹与卡牌存在性，把 `card_id` 映射成观测索引；核心组合记录随从等级与最高等级。
- 势函数 `Φ_guide = max_core(覆盖率 × 时代就绪度)`：覆盖率为棋盘已有核心随从比例，时代就绪度 `min(1, 当前时代 / 核心最高等级)`；至少命中一张核心随从才计分，落在 `[0, 1]`。
- `--shaping` 新增 `guide` 取值；`FullGameConfig` 新增 `build_guide: Option<PathBuf>` 与 `--build-guide <路径>`；势函数列表含 `guide` 时必须配置构筑指引，否则启动前报错。`GuideShaping` 读未消融观测。
- 编排器 `RunParams` 新增 `build_guide: Option<String>`，`full-game` 阶段校验文件存在后透传 `--build-guide`；`Shaping` 枚举新增 `guide`；`make train-full-game` 支持 `BUILD_GUIDE`。

### 2.3 保守经济动作类别下限（替代全 16 类反 KL）

```
floor = min(q_kind, max(0.005, 0.05 * q_kind))
R = mean_i Σ_{k∈{Sell,Reroll,Upgrade}} (q_{i,k} + 0.005) * relu(log(floor_{i,k} / p_{i,k}))
L = L_ppo + 0.5 * L_value - c_entropy * H + kl_coef * R
```

- 百分比与绝对下限封顶在参考概率 `q_kind` 上，保证参考与当前一致时惩罚为 0；只在 `p_kind < floor` 时生效，高于下限梯度为 0。
- 只约束出售 / 刷新 / 升时代，不限制买牌、出牌、结束回合与同类候选排序。
- 编排器 `RunParams.kl_coef` 默认改为 `0.03`，只在 `full-game` 阶段传行为克隆参考；`recruit` 保持无下限。
- `update()` 返回与 `metrics.jsonl` 新增 `kind_floor` 字段，记录每轮下限惩罚值。

## 3. 影响

- 训练奖励新增可选 `guide` 势函数；不配置 `build_guide` / `guide` 时行为与改动前一致（默认势函数列表仍为 `enhanced,rule,learned`）。
- 构筑指引 JSON 是训练输入产物，不改变线上推理与评测口径。
- 编排器旧 run 没有 `build_guide` 字段时按未配置处理；`kl_coef` 缺省值改为 `0.03`。
- 全链训练启用方式：先 `make ai-build-guide` 生成指引，再在运行参数中传 `build_guide` 并把 `shaping` 设为包含 `guide` 的列表（如 `["enhanced","rule","guide"]`）。

## 4. 测试

- Python：`train/tests/test_build_guide.py`（等级、频次、名次过滤、支持度与截断过滤）、`train/tests/test_ppo.py`（同参考惩罚为 0、不同参考为正且只改变损失标量、非经济类别不计入）、`train/tests/test_metrics.py` 覆盖 `kind_floor` 字段；`ruff`、`ty`、`pytest -q train/tests`（190 条）通过。
- Rust：`ai-train` 的 `build_guide`（加载 / 指纹校验 / 覆盖与时代就绪）、`shaping`（guide 解析与集合构造）、`train_full_game` 相关测试；`train-orchestrator`（59 + 12 + 7 条，含构筑指引参数透传与缺失拒绝）；`clippy`（已有无关 lint 豁免）与 `cargo fmt --check` 通过。
- 未运行全链训练；先用探针对比「仅下限 / 仅指引 / 两者同时」后再决定正式参数。
