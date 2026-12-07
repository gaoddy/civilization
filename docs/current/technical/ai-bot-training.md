# AI 机器人与训练

> 状态：训练栈已迁移到 Rust 编排 + Python/MLX，并按 512×4 完成全链重训。最新全链 `s9-fix-2026-12-01`：棋盘估值校准后 ECE 0.0070 过门槛，单座位构筑 1000 局胜率 0.840；2026-12-01 评测口径对齐后，八人完整对局 2000 个留出种子的平均名次 4.6975 ±0.0954，对启发式锚点名次优势 −0.2257 ±0.1090，房间服务复核同口径 2000 局逐局名次 100% 一致（旧口径的 +1.40 优势是锚点让子造成的假象，与当前数值不可比，见 §5），神经策略仍为默认关闭选项
> 代码：`server/crates/ai-core`、`server/crates/ai-model`、`server/crates/ai-train`、`server/crates/bot-ai`、`make/ai.mk`、`train/`
> 文档状态：记录已实现的训练与接入现状。文中的实测数值来自 `output/ai-runs/develop/s9-fix-2026-12-01`（2026-12-01）与历史对照 `output/ai-runs/feature-ai-train-retrain-eval/s5-*`；`output/` 是纯缓存，数值随重训变化。
> 历史命名对照：旧记录中的 C0 / BC / C1 / C2 / C3 分别对应 board-value / behavior-cloning / recruit / full-game / 房间服务复核。

本文记录已实现的 AI 训练与接入现状：Rust/Python 分工、训练阶段与门槛、命令、产物落点、线上接入与重训方式；不描述产品难度表与后续里程碑规划。

## 1. 工程结构

| 位置 | 职责 |
| --- | --- |
| `ai-core` | 观测与动作编码：`Observation`（`OBS_DIM = 560`，`SCHEMA_VERSION = 6`）、`Action`（15 种，含 `PickHero`）、`ActionFeatures`、`CardIndex`、`History`、`Encoder`；`legal_actions` 在 `rule-engine`，这里是唯一的编码口径 |
| `ai-model` | 权重格式与纯 Rust 推理：`Weights`（单个 `deploy.safetensors`，张量统一 `f32`、一维 `[len]`，metadata 记录版本与嵌入表条目数）、`ModelConfig::from_weights`（从张量形状反推结构）、`forward` / `board_value` / `forward_hero`；不依赖任何 ML 运行时 |
| `ai-train` | 数据与训练编排：`board_pairs`（棋盘对生成）、`env`（8 人完整对局）、`env_recruit`（单座位构筑局）、`env_full` + `league`（八人完整对局联盟）、`ppo`（GAE/GRPO 目标与退火调度）、`board_value` / `train_recruit` / `train_full_game`、`eval_recruit` / `eval_full`、`profile` / `bench`；采样与批次拼装在 Rust，参数更新委托 `train/` Python 包（MLX） |
| `train/` | Python 3.13 + MLX 训练包：`worker`（UDS 控制协议、共享内存批次读取、PPO/AdamW 更新）、`model`（MLX 网络、safetensors 读写、前向对照）、`board_value`、`behavior_cloning`、`ppo`、`checkpoint`、`metrics`、`report`、`versions`；只承担参数更新与离线训练、评测汇总，不参与线上推理 |
| `bot-ai` | 对局策略：现有启发式 `plan`、`Policy` trait、`HeuristicPolicy`、`NeuralPolicy`（用 `ai-model` 推理，不依赖 Python/MLX） |

网络结构（v3）：主干 512×4（`trunk.*`）、价值头（`value.*`）、候选打分头（`cand.*`，4 张嵌入 + 42 维候选特征 + 主干拼成 token）、1 层 4 头自注意力（`attn.q/k/v/o` + `attn.ln`，pre-norm + 残差、无 FFN）、两层动作头（`kind.*` 类别 logit + `group.0/.1` 组内 logit）、选英雄的独立头（`hero_head.*`），三张嵌入表（`card.emb` / `hero.emb` / `skill.emb`，宽度 32）。结构由权重形状反推，调用方不另配。

### Python 训练包（`train/`）与环境

- 版本由 `train/uv.lock` 锁定：Python `3.13`（`train/.python-version` 为 3.13.12）、MLX 0.32.5、safetensors 0.8.0、numpy 2.5.5；开发工具 ruff 0.14.0、ty 1.1.0、pytest 8.4.2。
- `make ai-python-setup` 执行 `uv sync --project train --frozen`，环境装到 `output/ai-venv/`（忽略目录，可删后重建）；`--frozen` 不允许改动锁文件。
- `make ai-python-check` 在同一个 venv 里跑 `ruff check train`、`ty check --project train train`、`pytest -q train/tests`。
- `train/configs/` 存八人完整对局扫参配置（`full-game-baseline.toml`、`full-game-ablate-on.toml`、`full-game-ablate-off.toml`）；`train/tests/` 是 Python 单测。

**当前 AI 栈**：Rust `ai-train` 负责环境步进、采样与训练编排；每轮把批次写入 `run/batch.bin` 的共享内存三缓冲（槽位 `round % 3`，固定 32 字节头部 + 定长行候选列，写新槽位前最多保留 2 个在途批次，避免复用 worker 尚未读取的槽位），通过 Unix domain socket 控制协议（`hello`/`train`/`done` 等 JSON 帧）交给 `train/` Python 包；PPO 更新与 AdamW 优化器状态由 Python/MLX 承担。推理产物仍是 `ai-model` 的 `deploy.safetensors`（推理布局，张量名不带前缀）；训练检查点是 `run/checkpoint.safetensors`（含 `model.*`/`optimizer.*`，可 `--resume` 续训），两者不混用。

动作头是层级归一化的：`kind_logit[k] − LSE(本批出现的类别) + group_logit[i] − LSE(同类候选)`，`softmax(logits)` 与「先选类别再选组内」的联合分布严格相等；训练与推理共用同一表达式（`ai-model/tests/golden` 的 Python→Rust 对照夹具，rtol 1e-4、atol 1e-5）。

选英雄的独立头是设计 D2 的实现：一批候选整批都是 `PickHero` 时走 `hero_head.*`，其余走 `cand.*`；训练与推理用同一个判据（`ai_core::features::is_hero_choice_batch`），混合批次里按决策分组打分再按原顺序拼回。旧检查点没有 `hero_head.*` 张量，选英雄时会推理失败并回退启发式，需要用当前代码重训。

## 2. 训练阶段

全链顺序：`ai-board-pairs` → `train-board-value` → `ai-teacher-demos` → `train-behavior-cloning` → `train-recruit` → `train-full-game` → `ai-eval` → `ai-report`（`make ai-all` 一次跑完）。

| 阶段 | 目标 | 门槛（初始值） |
| --- | --- | --- |
| 棋盘估值 | 棋盘强度估值 `s(board, hero)` | 留出棋盘对 Brier ≤ 0.25、ECE ≤ 0.03 |
| 行为克隆 | 用启发式教师演示做行为克隆，热启动策略并保留棋盘估值的主干与价值头 | 无独立门槛；产物作为单座位构筑的 `--board-value` 初始化 |
| 单座位构筑 | 单座位构筑（招募决策） | 对冻结棋盘分布胜率 ≥ 55%，三次评测点单调上升 |
| 八人完整对局 | 8 人完整对局（自博弈 + 联盟） | 2000 个留出种子上平均名次比启发式锚点好 ≥ 0.3，95% 置信区间不跨 0；锚点自 2026-12-01 起与线上同口径（选英雄、被拒意图带 `blocked` 重规划、每回合 200 决策上限），此前的离线数值不可与本口径直接比较 |
| 房间服务复核 | 接入房间服务后的真实对局复核 | 与八人完整对局同口径，在房间服务驱动路径上复测 |

### v2 管线（旧模型 64×2、旧观测）的实测

历史对照，保留用于说明迁移前后的量级：棋盘估值（20000 步、release）Brier 0.0614、ECE 0.0241；单座位构筑（200 局训练、32 局评测）胜率 0.19、均差 −0.59（同配置换种子在 0.09–0.41 之间跳，短训练 + 小评测集，方差大）；八人完整对局（1000 局训练、2000 个留出种子，训练采样带站位预算、解码不限流）平均名次 3.80 ±0.07，启发式锚点 4.60，名次优势 +0.80 ±0.08（95% 置信区间不跨 0），吃鸡率 5%、前四率 71%——八人完整对局门槛（优势 ≥ 0.3 且置信区间不跨 0）已过；单座位构筑门槛（55%）未过。该组数值属于旧模型 64×2、旧观测，不能与 v3 直接比较。

### v3 管线（512×4）的实测

两臂来自 2026-11-29 的 S5 实测（`make ai-all`）：特征开启臂 `s5-on`，特征整组置零臂 `s5-off`（`ABLATE_FEATURES=on`）；参数为 `SEED=0`、`GAMES=2000`、`DEMO_EPISODES=200`、`BEHAVIOR_CLONING_MAX_DEMOS_MB=3072`（当时为 JSONL 演示设的上限，二进制演示已不需要）、`EPISODES` 按当时默认（单座位构筑 200、八人完整对局 1000；特征开启臂八人完整对局实际 520，见下）、`SEEDS=2000`，评测锚点 `heuristic,weak`。棋盘估值两臂都跑 20000 步、53927 个棋盘对（留出 10786）；单座位构筑训练 200 局、评测 32 局；八人完整对局每臂 2000 个留出种子、两个锚点各 2000 局。`output/` 只是缓存，删除后除棋盘估值两臂外可按本节参数重跑复现（棋盘估值两臂记录来自不同提交，见下）。

| 指标 | 特征开启（`s5-on`） | 特征整组置零（`s5-off`） |
| --- | --- | --- |
| 棋盘估值 Brier | 0.0580 | 0.0577 |
| 棋盘估值 ECE | 0.0571（未达 0.03） | 0.0559（未达 0.03） |
| 行为克隆准确率 | 0.5725 | 0.5801 |
| 单座位构筑 `win_rate`（32 局） | 0.281（均差 −0.375） | 0.625（均差 +0.375，过 0.55） |
| 八人完整对局平均名次 | 2.05 | 1.77 |
| 八人完整对局对启发式名次优势 | +2.80 ±0.07 | +3.12 ±0.06 |
| 八人完整对局对弱贪心名次优势 | +3.21 ±0.06 | +3.76 ±0.03 |

- **棋盘估值**：两臂 Brier 都远低于 0.25，但 ECE 分别为 0.0571 与 0.0559，均未达 0.03 门槛。
- **单座位构筑**：只有特征整组置零臂过 55%（0.625）；特征开启臂 0.281，未过门槛。评测集只有 32 局，单次结果波动大。
- **八人完整对局**：两臂都显著超过「名次优势 ≥ 0.3 且 95% 置信区间不跨 0」的门槛；特征开启臂吃鸡率 45.1%、前四率 94.1%，置零臂吃鸡率 56.5%、前四率 97.2%。
- **不可与当前默认直接比较**：S5 跑在旧的单座位构筑默认（200 局、批块 4、评测 32 局）上，评测种子 `0..32` 与训练种子重叠；当前默认是 1000 局、批块 8、评测 200 局且评测种子从 `1_000_000` 起。S5 的单座位构筑胜率既受 49/50 次更新被跳过影响，也受评测泄漏影响，只能作为迁移前后的历史量级，不能拿来和当前配置的新结果逐项对照；S5 的棋盘估值 ECE 是旧的全量 raw 口径，当前门槛看 `calibration.measure.calibrated.ece`，两者同样不能直接比。
- **特征消融结论只到方向**：整组置零臂在棋盘估值（Brier）、行为克隆（准确率）、单座位构筑（胜率）、八人完整对局（平均名次与两个锚点优势）四个阶段方向一致地更好。但只有 1 个训练 seed，且两臂并非严格同配置：`s5-on` 的八人完整对局 `episodes` 为 520，`s5-off` 为 1000；两臂棋盘估值记录来自不同代码提交（`strategy_version` 分别为 `b409e46d-seed-0` 与 `bc590bc8-seed-0`）。因此这组对照只能作为方向证据，不能当作统计上排他的特征贡献结论，也不据此改产品决策。

### s9-fix 全链重训与线上候选（2026-12-01）

`s9-fix-2026-12-01` 是「启发式 bot 流派转型卖出无门槛」修复后的验证重训（`make ai-all RUN_ID=s9-fix-2026-12-01`，代码 `c85cc0e8`、`SEED=0`）。该次运行当时的默认配置：棋盘对 2000 局、棋盘估值 20000 步；单座位构筑 1000 局、评测 200 局；八人完整对局 1000 局；评测 2000 种子 × 2 锚点。当前默认已按地基修复调整为棋盘对 8000 局、教师演示 1000 局、行为克隆 20 epoch、单座位构筑 5000 局，八人完整对局按检查点策略降到 3000 局（见 §「AI 训练地基修复」与 §「检查点策略」）。产物写入 `strategy_version = c85cc0e8-seed-0`、`weights_version = 5`、`catalog_hash = 6604841ac0dba96f`。

| 阶段 | 指标 | 结果 |
| --- | --- | --- |
| 棋盘估值 | 棋盘对（训练/留出） | 49070（39256 / 9814） |
| 棋盘估值 | Brier / raw ECE / 校准 ECE | 0.0510 / 0.0505 / **0.0070**（过 0.03） |
| 行为克隆 | 样本数 / 准确率（初始 → 终态） | 310509 / 0.0584 → 0.0709 |
| 单座位构筑 | 训练局数 / 真实更新 / 跳过更新 | 1000 / 124 / 0 |
| 单座位构筑 | 评测 200 局 `win_rate`（均差） | **0.840**（+0.700，过 0.55） |
| 八人完整对局 | 训练局数 / 进梯度决策数 | 1000 / 426855 |
| 八人完整对局 | 训练内自博弈平均名次 / 平均回报 | 4.757 / +1.027 |
| 多锚点评测 | 启发式锚点 2000 局平均名次（旧口径） | 3.277（±0.088） |
| 多锚点评测 | 对启发式名次优势（胜/负，旧口径） | **+1.398 ±0.101**（1434 / 566） |
| 多锚点评测 | 对弱贪心名次优势（胜/负，旧口径） | **+2.691 ±0.089**（1747 / 253） |
| 多锚点评测 | 吃鸡率 / 前四率（旧口径） | 0.262 / 0.717 |

- **多锚点评测四行是 2026-12-01 之前的旧口径**：当时的离线锚点在被拒意图映射失败时直接结束回合（约 10.1% 的锚点决策），等于对手让子。口径对齐后，同一份权重在 2000 个留出种子上平均名次 4.6975 ±0.0954、对启发式优势 −0.2257 ±0.1090，与房间服务复核逐局一致（见 §5）。3.277 / +1.398 / +2.691 三个数只用于说明对齐前的量级，不可与对齐后的数值直接比较；弱贪心锚点未按新口径重测。

- **棋盘估值**：Brier 0.0510 远低于 0.25；门槛按 `calibration.measure.calibrated.ece` 看，校准后 0.0070 过 0.03。raw ECE 0.0505 只用于说明温度校准前后的差距（temperature 19.50）。
- **单座位构筑**：1000 局训练、200 局冻结分布评测（`train_eval_overlap = false`），胜率 0.840 过 55%，124 次更新无一被跳过。
- **八人完整对局**：两臂门槛（名次优势 ≥ 0.3 且 95% 置信区间不跨 0）均通过；4000 局里没有截断局，学习者站位决策 0 次。
- **终局时代分布**（`era_arrivals`，按完成局的终局时代计数）：史前 103、原始 190、封建 399、古典 692、工业 614、现代 2；没有局到达 `Future`（`max_era_games = 0`）。
- **与 S5 不可直接比较**：S5 的单座位构筑只有 32 局评测且评测种子与训练种子重叠，棋盘估值 ECE 是旧 raw 口径；本节的评测种子从 `1_000_000` 起，与训练种子池不相交，配置也不同。
- **与 `a9c9171d` 之前的基线仍有差距**：旧基线（`d3877f9f`）为 heuristic +2.99、weak_greedy +3.40、前四 96.4%、吃鸡 48.7%；本次修复只覆盖流派转型卖出这一根因，其余卖出、买牌与英雄技能优先序是否还有负面影响需另开缺陷记录，不据此调默认策略。

站位候选的数量偏置（本版本已定口径）：贪心解码下策略把大半决策花在 `Rearrange` 上（旧诊断：16 局 10900 次决策里 9029 次站位，298 个回合里 244 个打满 `DECISIONS_PER_TURN`）。站位候选是「把某个随从移到某个位置」的全排列，同一类别里的候选数远多于其他动作，在这么多候选里取 argmax 会偏向这一类。本版本按实测把处理方式定死：

- **解码侧不能加限流**。给 AI 候选加「每座位每回合最多 2 次站位」后，同一份旧八人完整对局权重在 200 个留出种子上从 4.01 掉到 4.57；按这个口径重训 1000 局仍只有 7.78（200 种子，锚点 4.03）。动作分布显示限流后策略改去刷 `Freeze`——59976 次决策里 23054 次是冻结商店（38%），把商店冻死。「站位用完之后的候选集合」在训练里很少被访问，策略在那片状态上没有学到的偏好；按类别打分再取候选（类别取最大 logit 或类别均值）也压不住。
- **训练采样侧加预算有效**。只在单座位构筑/八人完整对局的 rollout 候选里过滤站位（`ai_core::MAX_REARRANGE_PER_TURN = 2`）：1000 局训练后解码不限流，2000 个留出种子平均名次 3.80 ±0.07、名次优势 +0.80 ±0.08，对照（训练侧也不限流）3.96 ±0.08、+0.62 ±0.09。
- **预算取值对照**（同棋盘估值/单座位构筑、同训练种子，各 1000 局，2000 个留出种子，解码不限流）：2 次 → 3.80 ±0.07 / +0.80 ±0.08；3 次 → 4.02 ±0.07 / +0.55 ±0.08；4 次 → 4.07 ±0.07 / +0.49 ±0.08。预算加大后回到不限流对照（3.96）附近，与「每多一次站位，rollout 里就多一批无效决策」一致。每个预算只有一个训练种子，名次差在 0.2 量级、训练种子间的波动没有测，所以默认取 2 是按这组对照定的，不是统计上排他。
- **解码侧站位占比高本身不伤害强度**：不限流的对照在 84.6% 的决策是站位时仍有 3.96，与改动前 3.95 一致。站位循环的代价是每次决策一次前向的算力，不是名次；`STEP_COST = 0.0005` 仍保留作为训练侧的时间成本，与训练采样的站位预算并存。

原文档记录的「继续加训练时长不能提升贪心强度」在这一口径下不再成立：站位预算只作用于训练采样后，1000 局预算下贪心名次是 3.80，好于不限流的 3.96 和改动前的 3.95。

候选特征归一化：位置类（打牌插入点、站位目标）按最大合法下标 6 归一化（`BOARD_POSITION_DIVISOR`），发现/进化选项按「实际候选数 − 1」归一化；最大合法取值恒为 1.0。观测里的新字段同口径：技能剩余次数按 `uses_per_turn` 上限 2 归一（`MAX_USES_PER_TURN`），关键词层数按 3 归一（`KEYWORD_LAYER_DIVISOR`），目标待选候选数按候选上限 23（7 棋盘 + 10 手牌 + 6 商店）归一（`MAX_TARGET_CANDIDATES`）。

动作空间不变量：`legal_actions` 只枚举真正推进状态的动作——冻结只枚举会改变冻结标记的槽位（已经冻结的不再冻结），解冻完全不进候选，目标待选有候选时不枚举「放弃目标」。解冻与放弃目标都只是客户端的「撤销误点」，意图层照旧接受（客户端重复点击不报错），但 AI 要冻结子集直接逐槽冻结、要指定目标直接选目标即可。只过滤空操作不够：冻结某槽再解冻同槽、不带目标出牌再放弃目标，每一步都真的改变状态，策略照样能在两个状态之间无限切换（实测八人完整对局训练里整回合都在轮换解冻、后期又在「出牌 → 放弃目标」之间打转），所以这类可逆动作整体退出候选。`ai-train` 的 `DECISIONS_PER_TURN = 40` 只是兜底上限：正常回合十几次决策就结束，打满即强制结束招募。

单座位构筑与八人完整对局的动作空间有一处口径差：`env_recruit`（单座位构筑环境）直接使用 `legal_actions`，不含「声明需目标、但当前目标池为空」的落空出牌；`Env`（八人完整对局与教师演示）在 `legal_actions` 之后由 `append_fizzling_effect_plays` 补上这类引擎确实接受的动作。该差异在两臂中一致地存在（两臂的单座位构筑都走 `env_recruit`），不影响两臂之间的比较。

时间成本：站位（`Rearrange`）、刷新这类零成本可逆动作仍然留在候选里——它们是真实战略动作，不能删。代价是策略会在一个回合里反复挪位置，实测八人完整对局每回合 40 次决策里八成是 `Rearrange`，训练数据被无效动作淹没。因此学习者的每个非 `End` 决策扣 `STEP_COST = 0.0005`（`train_full_game::decision_reward`，单座位构筑/八人完整对局两个采样循环同口径）：正常回合十几次决策、打转回合四十次，一局约差 0.2 回报，相当于一到两个名次档，小到不会改变「买牌优于不买」这类真实偏好。这是训练侧的奖励，推理侧不需要任何配套机制。

权重数值门槛：`Weights::save` 与 `Weights::load` 都拒绝非有限值。训练发散得到的 NaN 权重不会被落盘、也不会被当成模型加载——推理侧的 ReLU 会把 NaN 吃成 0，让无效权重给出一个看似正常的评测分数。训练中途还有一道更早的拦截：每个决策校验观测、logit 与价值，每次更新校验全部权重，报错带上局号、座位、回合或更新序号；同时按更新打印名次、策略损失、价值损失、熵与 clip 比例，避免整轮训练静默跑完才发现坏权重。PPO 侧另有一个数值前提：掩码 log-softmax 必须先减最大值再算 logsumexp，否则 logit 超过 f32 指数上界（约 88.7）时 `exp` 溢出成 inf，反传得到 NaN。

`make ai-eval` 的评测口径对应八人完整对局门槛：每局 1 个学习者座位 + 7 个锚点座位（默认启发式机器人），贪心策略、座位轮换；报告平均名次、锚点平均名次、按局配对的名次优势 `anchor_mean − mean_placement` 及其 95% 置信区间、名次分布直方图 `placement_distribution`（1-8 名频次，2026-12-04 新增），以及学习者的决策总数 `decisions` 与其中站位决策数 `rearrange_decisions`（观察站位循环用）。名次分布比平均名次更细致地展示策略表现：前排集中度、是否稳定吃鸡或垫底等。`ai-all` 默认评测 `heuristic,weak` 两个锚点（`AI_ALL_ANCHOR`，可用 `ANCHOR` 覆盖）；单独 `make ai-eval` 不传 `--anchor`，只跑启发式锚点。评测种子从 `EVAL_SEED_BASE = 1_000_000` 起，与训练种子池（`FullGameConfig::seeds`，默认 `0..100_000`）不相交，避免在训练过的种子上评测。单局超过 `max_steps_per_game` 视为截断：跳过该局、计入报告的 `truncated`，全部截断时报错而不是返回空报告。八人完整对局训练同理：`FullGameConfig::max_steps_per_episode` 截断的对局只计入 `truncated_episodes`，不进入 `mean_placement` 与 `mean_return`。评测按种子并行：结果与线程数、调度顺序无关（R23）。每个检查点还写出逐种子名次 `placements`（按 `EvalConfig::seeds` 顺序逐一给出，被截断的种子为 `null`）、终局时代直方图 `era_arrivals`（按完成局的终局时代计数，不是累计到达数）与达到最高时代的局数 `max_era_games`；`max_era_mean_turn` 在没有局到达 `Future` 时为 0，用 `max_era_games` 区分「没有局到达」与「均值恰为 0」。同一次评测的多个检查点共享种子与座位轮换，只要种子集合与顺序相同、`primary_anchor` 相同，就能按位置直接算平均名次的配对差；`null` 只保留占位，不做插补。

### 训练算法要点（v3 管线）

- **观测输入归一化**（`SCHEMA_VERSION = 6`）：卡/英雄/技能索引按 `(index + 1) / divisor` 写出（分母 512 / 64 / 512），缺失为 0；玩法掩码改成 13 位 one-hot（框头 8 → 20 维）。此前索引按原始整数写出（玩法掩码最高 8191），主干第一层被几千量级输入打爆，策略开局就退化成单一动作类别。
- **PPO**：GAE 优势 + 整批归一化、策略裁剪 0.2、价值裁剪 0.2（原始与裁剪后平方误差取大）、学习率余弦退火、熵系数从 0.01 线性退火到 0；AdamW 状态跨更新保留，学习率每次按调度重设。退火分母是**名义**计划步数 `episodes / batch_episodes × epochs`；批次超过 worker 容量被切块时实际优化步更多，学习率与熵会提前到达下限并在余下训练里保持（`planned_optimizer_steps` 注释），跨 run 对比需知道两边都走名义日程。Python 侧每轮把整批决策按「有效候选数」分桶做一次批量前向（桶内不 padding），替代逐决策调用 MLX；批量层级归一遇到空类别时用有限掩码值，避免 `logsumexp` 反向产生 NaN。
- **势函数塑形**：每个受控座位的训练奖励再加 `γΦ(s') − Φ(s)`，`Φ` 取棋盘估值价值头的棋盘读数；终局塑形恒 0。只进训练奖励，不改评测口径。开关是 `--shaping learned|rule`（`SHAPING`，默认 `learned`）。
- **全座位采样**：同一局里由当前策略控制的座位（学习者 + 联盟抽到 `Current` 的其余座位）全部入 batch，平均每局约 4 个座位。每局的每条座位轨迹独立算 GAE 优势与 λ-回报，再并进本轮批次（`Batch::objective` 携带优势与价值目标，跨局拼接），整轮批次统一归一化后一次 `train_step`；单座位构筑局另成一批，同样每轮重置，不跨更新累积。
- **混训按批配比**：`train-full-game` 每批按 `recruit_mix` 选一种环境，整批同一环境（`MixSampler::pick()` 每批调用一次），一次逻辑更新只提交一批；单座位构筑批靠整批 8 局达到 `min_update_decisions`，逐局混入会让两类批次都不足阈值而被整批丢弃。退火分母按 `episodes / batch_episodes × epochs` 计。
- **单座位构筑混训奖励同尺度**：单座位构筑局每回合奖励是 `σ(己方估值) − σ(对手估值)`（胜率差，落在 `[-1, 1]`），不再直接相减两个胜负 logit。后者逐回合累加是几十到几百量级，与八人完整对局的 `[0, 1]` 名次奖励共用一个 critic 时价值损失被单座位构筑主导（实测 261 → 2822）。
- **PFSP 联盟**：当前策略固定 50%，其余按「对每个对手的历史胜率」高斯加权（σ = 0.25、下限 5%）从「快照池（容量 32）+ 锚点集合」中抽样；胜率按快照写入时的稳定 id 记账，淘汰时同步清理；空对手池回落到当前策略。
- **GRPO 开关**（`--objective grpo`）：组 = 同一开局里由当前策略控制的座位轨迹，优势取 `(回报 − 组均值) / 组标准差`，价值目标改用蒙特卡洛回报；组内只有一条轨迹时退回 GAE（单独归一化后并入同批）。默认仍是 `ppo`。
- **训练种子池** `0..100_000`，与评测种子（从 `1_000_000` 起）不相交。`train-recruit` 默认 5000 局、每块 8 局，评测 200 局；开训前校验 `seed..seed+episodes` 与评测种子无交集，重叠直接报错。
- **单座位构筑累计更新**：同一份策略快照内按块采样，累计到 `min_update_decisions`（默认 512）才提交一次；提交后重取快照。剩余局数不足两块时折入尾轮，避免尾批只剩几局。manifest 记录 `rounds`、`updates`、`skipped_updates`、`trained_decisions`，修复前 S5 的 50 次提交里 49 次被 worker 跳过。

### AI 训练地基修复（2026-12-05）

针对「棋盘估值过拟合、行为克隆接近随机、RL 预算不足」三处地基问题：

- **棋盘估值数据与正则**：`ai-board-pairs` 默认 2000 → 8000 局；步数上限保持 20,000，按 20% 分层 held-out 每 500 步评估、patience 5 早停；新增 `weight_decay = 0.001`（AdamW）。
- **行为克隆数据与训练**：教师演示 `ai-all` 默认 200 → 1000 局；训练 3 → 20 epoch、batch 256 → 512，20% 决策划作验证集，每 2 epoch 评估、patience 5 早停；新增 kind 准确率与随机基线，`ai-all` 未达标时跳过 BC、从棋盘估值初始化。
- **RL 预算**：单座位构筑 1000 → 5000 局，八人完整对局 1000 → 8000 局。
- 效果在 `s11-2026-12-05` 全链重训中复核（2000 种子 × 2 锚点、同口径）：棋盘估值 held-out 收敛并早停于 step 500（Brier 0.0273、raw ECE 0.0045）；行为克隆按 `ai-all` 的判定过线（top1 0.5014 ≥ 3× 随机基线 0.0184，kind 0.5539 未到 70%）；单座位构筑 mean_return 2.43、200 局胜率 0.785；八人完整对局 advantage **+0.539 ±0.097**，满足 §「2. 训练阶段」门槛表的「≥ 0.3 且 95% 置信区间不跨 0」。
- 同口径参照：口径对齐后的 `s9-fix-2026-12-01` 权重为 −0.226 ±0.109，s11 最佳中途快照（约 24% 进度）为 +0.831。此前本节写的「八人完整对局 advantage ≥ 2.0」没有同口径数据支撑，已按正式门槛取代；提高目标值需要先有对应的训练手段与实测依据。

### 检查点策略（2026-12-07）

S11 全链（`s11-2026-12-05`，2000 种子 × 启发式锚点、同口径）显示八人完整对局的强度不在终点最高：每 20 次更新写一次快照，全程优势在 0.43–0.83 震荡，最佳出现在约 24% 进度处（快照 00080，优势 0.831、平均名次 3.773），最终检查点只有 0.539 / 4.028。据此做了两处调整：

- **缩短默认局数**：八人完整对局默认 8000 → 3000 局（`make train-full-game` 与 `ai-all` 的 `FULL_GAME_EPISODES` 缺省）。8000 局的后半程没有带来收益，反而把最终检查点带离最佳区间。单项覆盖仍用 `FULL_GAME_EPISODES` / `EPISODES`。
- **按评测挑最佳快照**：`ai-all` 在最终评测之后新增一步，对 `full-game/snapshots/` 下的中途快照跑 `SNAPSHOT_EVAL_SEEDS`（默认 300）种子的启发式锚点评测，并把最优的一份复制到 `full-game/best/deploy.safetensors`；没有快照时跳过。手动挑选用 `ai-train eval --dir <快照目录> --copy-best-to <目标路径>`，`eval.json` 的 `best` 字段同时记录来源检查点。

代价与边界：快照评选只按启发式单锚点、300 种子做粗略排序，不替代最终 2000 种子 × 2 锚点的验收评测；`full-game/deploy.safetensors` 仍是训练终点，最佳快照单独落在 `full-game/best/`。

### 棋盘估值训练配置（2026-12-04 修复）

- **数据集规模**：默认 8000 局（`ai-train board-pairs --games`），产生约 160K 对（每局平均 20 对），替代旧默认 2000 局 / 39K 对。旧配置在 20K 步 × batch 512 下严重过拟合（训练 loss 2.5e-9）。新数据集每 epoch 约 313 步（160K / 512），20,000 步约 64 个 epoch，配合早停与 weight decay 避免过拟合。
- **训练步数上限**：20,000（`train/board_value.py` `DEFAULT_STEPS` 与 Rust `BoardValueConfig::steps` 一致），实际步数由早停机制决定。
- **早停机制**：直接在 20% 分层 held-out 上评估，每 500 步计算一次 held-out loss；连续 5 次评估改善小于 1e-4（min_delta）时触发早停，恢复最佳权重并停止训练。`board-value.json` 记录 `early_stopped`、`best_step` 与 `final_held_out_loss`。未触发早停时同样恢复最佳步。`--eval-interval`、`--patience`、`--weight-decay` 只用于直接调用 `train.board_value` 模块；`make train-board-value` 走 Rust 入口，使用 `BoardValueConfig` 的固定默认值，不接受这些覆盖。
- **weight decay**：Rust `BoardValueConfig::weight_decay` 默认 0.001，显式传给 Python；Python 用 `AdamW` 的解耦 weight decay（`weight_decay=0` 时与 Adam 等价）。
- **学习率对齐**：Rust `BoardValueConfig::default()` lr 从 0.001 改为 0.0003，与 Python `DEFAULT_LR` 一致（commit b60af64a 已修复 Python 侧，本次同步 Rust 侧）。
- **训练/推理一致性修复**：
  - `train/board_value.py` `value_batch()` 添加 LayerNorm 应用（`Linear → LayerNorm → ReLU`），与 Rust 推理路径 `ai-model/src/forward.rs` trunk 一致。
  - `TRAINED_PREFIXES` 包含 `trunk_norm.*`，使 LayerNorm 参数参与训练（旧版本作为冻结常量）。
  - `ai-train/src/weights_init.rs` LayerNorm 初始化改为标准值 weight=1.0 / bias=0.0（旧版本用随机初始化）。
- **BC 数据不变**：行为克隆数据量（26,614 样本）本次未调整，留待后续专项任务。

修复前 s9 结果：棋盘对 49,070（训练 39,256 / 留出 9,814）、20,000 步、Brier 0.0510 / 校准 ECE 0.0070。修复后预期：150K 对、早停机制触发在实际收敛点、训练/推理数值一致性提升、LayerNorm 参数有效训练。

### 棋盘估值温度校准（仅报告）

- `held-out` 按奇偶下标确定性切成拟合/测量两半；在拟合半上最小化 NLL 得到 `p = sigmoid(diff / T)` 的温度 `T`，在测量半上同时算 raw（`T=1`）与 calibrated 的 Brier/ECE。
- `manifest.json` 顶层 `brier`/`ece` 仍是全部 held-out、`T=1` 的旧口径，便于与历史记录对照；门槛看 `calibration.measure.calibrated.ece`（`calibration.gate = 0.03`）。温度只用于概率报告，不改推理排序、不改单座位构筑 `value_reward`。
- 样本不足、diff 全零或拟合到边界时回退 `T=1` 并在 `calibration.status` / `clamped` 标明。

### 棋盘自注意力对照（未并入，2026-12-04）

- 问题：棋盘估值主干是逐步 MLP，棋盘槽位之间没有显式交互。课程表设计把「棋盘槽位加一层自注意力（pre-norm + 残差，与候选注意力同风格）」作为对照臂 B，与现有 MLP 臂 M 比留出对照排序准确率。
- 判据：臂 B 留出准确率比臂 M 高 ≥ 0.03，且新机制卡子集不更差；任一不满足则不合入。
- 数据：control-pairs 200 局（seed 21），训练 1896 对、留出 485 对（按基准棋盘分组切分），5000 步，3 个种子。
- 结果：留出准确率均值臂 M 0.7246（0.7435/0.7229/0.7073），臂 B 0.7069（0.7028/0.7108/0.7070），B − M = −0.0177，未达 +0.03。新机制卡子集 M 0.8878 / B 0.8844，换牌 0.8948 / 0.8829，换站位 0.5647 / 0.5415。
- 结论：不改 `ai-model`，不升 `WEIGHTS_VERSION`，保持 MLP 主干。站位对照两臂都接近随机（约 0.55），瓶颈更可能在标签噪声（8 个对手，分辨率 0.125）而非结构；小改动类别改用 256 个对手、阈值 16/256 后，站位真实战斗胜率差仍小于 16/256，已按约定不进估值，由搜索里的战斗模拟直接打分。后续若再评估注意力，先提高标签分辨率。

### 特征消融

- `--ablate-features on`（make 变量 `ABLATE_FEATURES=on`）把新增的观测/候选特征整组置零：shop/hand/board 槽位的 `copies`、`triple_ready`、`aura_core`、`value`、`playstyle_match`，观测级 `opponent_era_pressure`、`opponent_board_pressure`，以及候选里两个效果价值位。向量维度不变，规则引擎、奖励与状态推进都不受影响；关闭时路径与未引入消融逐位一致。
- 消融只改变「喂给网络」的输入，但势函数塑形要按实现区分：`LearnedShaping` 与网络输入同口径，读消融观测；`RuleShaping` 直接累加 `Slot::value`，而该字段正是消融面，因此它始终读未消融观测（`uses_unablated_observation() == true`），否则规则型势在消融下恒为 0。
- 消融开关贯穿 `ai-board-pairs`、`ai-teacher-demos`、`train-recruit`、`train-full-game` 与 `ai-eval`；`ai-profile` 不支持消融，传入 `ABLATE_FEATURES` 会在起 Python 环境前直接失败。

### 训练栈与吞吐

- **训练设备与精度**：由 `train/` Python/MLX worker 决定；Rust 侧没有设备或精度开关，`AI_FEATURES` 默认为 `train`。
- **并行采样**：一批里的每局由 `std::thread::scope` 分给 `min(可用核数, 本批局数)` 个 worker（`SAMPLE_THREADS` / `--sample-threads` 可固定）。联盟抽样与座位对手解析固定在主线程按局序完成，worker 只读计划、各自持有环境与采样模型；每局随机流为 `seed ^ episode_index`，合并按局序进行，因此结果与线程数、调度顺序无关（单测 `parallel_sampling_is_thread_count_invariant` 对比 1/4 线程的权重逐位一致）。
- **分段耗时**：`make ai-profile` 固定 20 次更新、默认每轮 2 局（`AI_PROFILE_BATCH`），只计时不写模型；它采集 Rust 侧 encode / candidates / forward / apply / batch / submit 与 Python 侧 forward / backward / optimizer 分段，日志写到 `output/logs/<分支>/ai_profile.log`。
- **微基准**：`make ai-bench` 在 release 下用固定夹具（真实卡表开局的座位 0 观测、前 7 个合法候选、小模型）输出一行 JSON：`encode_us`（`Encoder::encode` 平均耗时）、`forward_us`（完整 `forward_scored`）、`forward_reuse_us`（候选 token 构造与 `cand.0` 投影复用缓冲）、`candidates`（候选数）；结果同时 tee 到 `output/logs/<分支>/ai_bench.log`。

## 3. 命令

```bash
# 环境与检查
make ai-python-setup     # 按 train/uv.lock 安装 Python 环境到 output/ai-venv
make ai-python-check     # ruff + ty + pytest（同一 venv）
make ai-test             # ai-core / ai-model / ai-train 测试（开启 train feature）
make ai-check            # Rust format + clippy（开启 train feature，警告即错误）

# 数据、演示与分阶段训练
make ai-board-pairs             # 生成棋盘对（重训前先跑一次）
make train-board-value            # 训练估值网络并校准
make ai-teacher-demos            # 启发式教师演示，供行为克隆使用
make train-behavior-cloning               # 行为克隆热启动（读取同一 RUN_ID 的 board-value/ 与 demos.bin，产物作单座位构筑的 --board-value）
make train-recruit            # 单座位构筑（RESUME=1 续训 / CLEAN=1 重跑）
make train-full-game            # 8 人自博弈混训（EPISODES 可调，RESUME/CLEAN 同上）
make ai-eval             # 固定种子评测检查点并挑最佳
make room-review         # 房间服务复核：GameTask 真实驱动路径上 1 学习者 + 7 启发式，报告写 output/logs/<分支>/room_review.json

# 全链、扫描与分析
make ai-all              # 全链：棋盘对 → 棋盘估值 → 教师演示 → 行为克隆 → 单座位构筑 → 八人完整对局 → 多锚点评测 → 报告
make ai-sweep            # 串行跑 train/configs/*.toml，汇总到 sweep 目录的 summary.tsv
make ai-curves RUN=<run-id|metrics.jsonl|运行目录>  # 由 metrics.jsonl 生成 SVG 曲线
make ai-profile          # 固定 20 次更新的分段计时（不写模型）
make ai-bench            # release 微基准，stdout 一行 JSON
make ai-report RUN_ID=<id> # 汇总同一 RUN_ID 的各阶段产物到 report.md
```

`ai-all` 的教师演示局数用 `DEMO_EPISODES`（默认 1000，映射为 `ai-teacher-demos` 的 `EPISODES`）；单独 `make ai-teacher-demos` 读 `EPISODES`，默认 1000。教师演示按 `DEMO_SHARD_EPISODES`（默认 250 局）分片写成 `demos-<序号>.bin`，行为克隆读取同一次 run 的全部分片。格式 v2 为不压缩的列式布局：`obs`、候选累计偏移、`chosen`、候选特征与五个索引数组分块存放，Python 侧用 `mmap` + `np.frombuffer` 零拷贝读取，不再逐条建对象。分片原因：每条决策约 12.5 KB，1000 局落盘约 15.3 GiB；250 局一片约 3.8 GiB，低于 `train/demos_bin.py` 的 16 GiB 硬上限与 `train.behavior_cloning` 的 8 GiB 单文件默认上限。`teacher-demos --episode-offset` 让分片按局号续接，分片拼接与整段生成逐行一致。v1 文件（逐条记录 + zlib）直接拒绝，旧 `demos.bin` 需重跑 `make ai-teacher-demos` 重新生成。

行为克隆默认 20 epoch、batch 512，并从演示里划 20% 作验证集，每 2 epoch 在验证集上评估 top-1 准确率，连续 5 次无改善则恢复最佳权重并停止。`behavior-cloning.json` 记录 `kind_accuracy`、`top1_accuracy`、`random_baseline` 与早停信息；`ai-all` 在 BC 后检查 `kind_accuracy ≥ 0.70` 或 `top1_accuracy ≥ 3 × random_baseline`，两项都不满足时跳过 BC，单座位构筑直接从棋盘估值权重初始化，避免随机动作头污染策略。

参数：

| 变量 | 默认 | 作用 |
| --- | --- | --- |
| `AI_MODELS` | `../output/models`（相对 `server/`） | 分阶段训练产物根目录 |
| `RUN_ID` | 空（用时间戳） | `ai-all` 本次 run 的子目录名；产物落在 `output/ai-runs/<分支>/<RUN_ID>/` |
| `SEED` | `0` | 各阶段随机种子（棋盘估值/单座位构筑/八人完整对局共用） |
| `GAMES` | `8000` | `ai-board-pairs` 生成的棋盘对数 |
| `DEMO_EPISODES` | `1000` | `ai-all` 的教师演示局数（内部映射为 `ai-teacher-demos` 的 `EPISODES`）；单独 `make ai-teacher-demos` 用 `EPISODES`，默认 1000 |
| `DEMO_SHARD_EPISODES` | `250` | 教师演示单片局数；按 8 GiB 单文件上限留余量，1000 局生成 4 片 |
| `BEHAVIOR_CLONING_EPOCHS` | `20` | `train-behavior-cloning` 训练轮数（验证集早停可提前结束） |
| `BEHAVIOR_CLONING_MAX_DEMOS_MB` | 空（沿用 Python 缺省 8192） | `train-behavior-cloning` 透传 `--max-demos-mb`；单片演示超过上限直接拒绝（`train.behavior_cloning` 的 `DEFAULT_MAX_DEMOS_BYTES = 8 GiB`） |
| `EPISODES` | 单座位构筑 `5000` / 八人完整对局 `3000` | 本次会话对局数；`RECRUIT_EPISODES` / `FULL_GAME_EPISODES` 可分别覆盖（续训时按原始计划退火，见 §6） |
| `RECRUIT_EPISODES` | 空（用 `EPISODES` 或 `5000`） | 只覆盖单座位构筑局数 |
| `FULL_GAME_EPISODES` | 空（用 `EPISODES` 或 `3000`） | 只覆盖八人完整对局局数 |
| `SNAPSHOT_EVAL_SEEDS` | `300` | `ai-all` 评测中途快照、挑选最佳检查点的种子数 |
| `BATCH_EPISODES` | 单座位构筑 `8` / 八人完整对局 `8` | 每次 PPO 更新采集的局数（`--batch-episodes`）；八人完整对局整批同一环境，单座位构筑会把多块累计到 `min_update_decisions` 再提交 |
| `RECRUIT_EVAL_SEEDS` | `200` | `train-recruit` 的评测局数，种子从 `1_000_000` 起 |
| `SAMPLE_THREADS` | 空（自动） | 并行采样线程数（`--sample-threads`）；空时取可用核数与本批局数的较小值 |
| `AI_FEATURES` | `train` | 训练相关 cargo feature |
| `ABLATE_FEATURES` | 空（关） | `on` 时把新增特征整组置零；贯穿 data/demos/单座位构筑/八人完整对局/eval |
| `SHAPING` | `learned` | 八人完整对局 `--shaping`：`learned` / `rule` |
| `MAX_REARRANGE` | `2` | 八人完整对局训练采样的站位预算（`ai_core::MAX_REARRANGE_PER_TURN`），只作用于训练 rollout |
| `HEURISTIC_SEATS` | `0` | 八人完整对局把 N 个非学习者座位固定为启发式机器人（`--heuristic-seats`）；实验项，默认关闭 |
| `RESUME` | 空 | 单座位构筑/八人完整对局从 `run/checkpoint.safetensors` 续训（`--resume`） |
| `CLEAN` | 空 | 单座位构筑/八人完整对局跑前删除 `run/` 运行目录后重跑；与 `RESUME` 不要同时使用 |
| `SEEDS` | `2000` | `ai-eval` 的固定种子数 |
| `RUN` | 空 | `ai-eval --run <dir>` 或 `ai-curves` 的运行目录 / metrics 路径 |
| `DIR` | 空 | `ai-eval --dir` 直接指定阶段目录 |
| `ANCHOR` | 空 | 评测锚点列表（逗号分隔，如 `heuristic,weak`）；空时只跑启发式 |
| `AI_ALL_ANCHOR` | `heuristic,weak` | `ai-all` 注入的多锚点；`ANCHOR` 优先 |
| `OBJECTIVE` | `ppo` | `train-full-game --objective`：`ppo` / `grpo` |
| `DECODE` | `greedy` | `ai-eval --decode`：`greedy` / `rerank` / `puct` |
| `TOP_K` | `2` | `ai-eval` 重排的解码预算（`rerank` 时生效） |
| `SIMS` | `64` | `ai-eval` 的模拟次数（`puct` 时生效） |
| `END_TURN_PENALTY` | `0` | `ai-eval` 结束回合的固定罚项 |
| `SWEEP` | 空 | 显式指定 `ai-sweep` 的配置列表；空时跑 `train/configs/*.toml`（排除 `*-ablate-on/off.toml`） |
| `SWEEP_SEED` | 空 | `ai-sweep` 各配置统一种子 |
| `AI_PROFILE_BATCH` | `2` | `ai-profile` 每轮局数 |
| `ITERS` | `10000` | `ai-bench` 每项迭代次数 |
| `MODEL_DIR` | `output/models/full-game` | `room-review` 的权重目录（默认即服务缺省 `BOT_MODEL_DIR`） |
| `SEEDS`（`room-review`） | `200` | `room-review` 的对局数（与 `ai-eval` 的 2000 区分） |
| `SEED_BASE` | `1_000_000` | `room-review` 的起始种子，与 `ai-eval` 同基址以便按位置配对 |
| `THREADS` | `0`（可用核数） | `room-review` 并行线程数（`REVIEW_THREADS`） |
| `ANCHORS` | `full` | `room-review` 锚点口径：`full` 线上真实强度（被拒后重规划）/ `offline` 复现 2026-12-01 之前的离线锚点口径（意图不在候选内即结束回合），仅用于对比历史数值 |
| `DECODE` | `off` | `room-review` 学习者解码：`off` 贪心（历史基线）/ `rerank` / `puct`，对应房间服务 `BOT_SEARCH`；参数 `TOP_K`（2）、`SIMS`（64）、`END_TURN_PENALTY`（0） |
| `DETERMINISM_SEEDS` | `5` | `room-review` 重跑校验确定性的前若干种子 |

阶段顺序固定：棋盘估值产出的 `pairs.jsonl` 与 `deploy.safetensors` 是行为克隆 / 单座位构筑的输入，行为克隆的 `deploy.safetensors` 作为单座位构筑的 `--board-value`，单座位构筑的 `deploy.safetensors` 是八人完整对局的演员初始化；八人完整对局缺单座位构筑权重时允许从随机初始化开始（冒烟用）。

训练代码全部在 `train` feature 后，`cargo test --workspace` 与 `make lint` 默认不编译它们；`make check` 并行跑各验收目标，但 `test` 与 `ai-test` 由 `test-with-train` 串行执行（两者用不同 feature 构建同一个 `ai-train` 测试二进制，并行会互相覆盖），`make check-core` 不跑 AI 专项检查（基础门禁保持轻量）。

## 4. 产物

`output/` 是纯缓存，可整体删除；真源是卡表与训练代码，重跑命令即可重建。

分阶段入口使用 `AI_MODELS`（默认 `output/models`）：

```
output/models/board-value/pairs.jsonl        # 棋盘对数据（含 catalog_hash）
output/models/board-value/deploy.safetensors # 棋盘估值网络
output/models/recruit/deploy.safetensors # 单座位构筑策略
output/models/full-game/deploy.safetensors # 八人完整对局策略
output/models/demos.bin             # 启发式教师演示（二进制 v2 列式）
output/models/<阶段>/manifest.json # schema、weights_version、catalog_hash、结构参数、seed、配置与训练指标
output/models/recruit/eval.json          # 单座位构筑冻结分布评测（胜率、均差）
output/models/recruit/run/checkpoint.safetensors # 单座位构筑训练检查点（含 model.*/optimizer.*，可 --resume 续训）
output/models/full-game/run/checkpoint.safetensors # 八人完整对局训练检查点（同上；run/ 另有 batch.bin、weights.safetensors、metrics.jsonl）
output/models/full-game/run/plan.json      # 八人完整对局首次运行的全局退火计划（续训读取，换计划需新起运行或删掉）
output/models/full-game/snapshots/<更新次数>/deploy.safetensors # train-full-game 的联盟快照（--checkpoint-every，默认每 20 次更新）
output/models/full-game/eval.json          # ai-eval 的检查点对比与最佳路径
```

`ai-eval` 按目录里的 `deploy.safetensors` 评测：`eval --dir <run>/full-game` 只评测最终部署权重；要比较 `train-full-game` 写出的联盟快照，传 `DIR=<run>/full-game/snapshots`。

全链入口使用 `AI_RUN`，落在 `output/ai-runs/<当前分支>/<RUN_ID 或时间戳>/`：

```
output/ai-runs/<分支>/<run>/board-value/              # pairs.jsonl、deploy.safetensors、manifest.json
output/ai-runs/<分支>/<run>/demos-*.bin     # 教师演示分片（二进制 v2 列式）
output/ai-runs/<分支>/<run>/behavior-cloning/              # deploy.safetensors、behavior-cloning.json
output/ai-runs/<分支>/<run>/recruit/              # deploy.safetensors、manifest.json、eval.json、run/
output/ai-runs/<分支>/<run>/full-game/              # deploy.safetensors、manifest.json、eval.json、run/、snapshots/
output/ai-runs/<分支>/<run>/report.md        # ai-report 汇总
output/ai-runs/<分支>/sweep-<时间戳>/        # ai-sweep：各配置子目录 + summary.tsv
output/ai-curves/<分支>/                     # ai-curves 生成的 SVG
output/ai-profile/                           # ai-profile 的临时运行目录（每次先清）
output/ai-venv/                              # ai-python-setup 安装的 Python 环境
```

`train-behavior-cloning` 无论单独调用还是经 `ai-all` 调用，都写 `AI_RUN` 下的 `behavior-cloning/`，并读取同一次 run 的 `board-value/` 与 `demos-*.bin`；单独跑行为克隆前需要先准备同一个 run 目录。

分支名中的 `/` 换成 `-`。`deploy.safetensors` 含 `hero_head.*`（选英雄独立头）与 `cand.*`（通用候选头）两套动作打分参数。`manifest.json` 的 `catalog_hash` 是卡表指纹（`ai_core::catalog_hash`）：`NeuralPolicy::load` 读到它时与当前卡表比对，不一致直接拒绝加载（回退启发式），避免旧权重的嵌入查错。

日志与其它缓存：`ai-profile` 写 `output/logs/<分支>/ai_profile.log`，`ai-bench` 写 `output/logs/<分支>/ai_bench.log`，`make room-review` 写 `output/logs/<分支>/room_review.json`（逐种子名次、决策数、延迟分位与确定性校验）。

## 5. 线上接入与回退

房间服务的机器人策略由环境变量选择：

| 变量 | 默认 | 取值 |
| --- | --- | --- |
| `BOT_POLICY` | `heuristic` | `heuristic` / `neural` |
| `BOT_MODEL_DIR` | `output/models/full-game` | 含 `deploy.safetensors` 的目录 |
| `BOT_SEARCH` | `rerank`（`BOT_POLICY=neural` 时） | `off` / `rerank` / `puct` |
| `BOT_SEARCH_TOP_K` | `2` | 重排的候选预算 |
| `BOT_SEARCH_SIMS` | `64` | `puct` 的模拟次数 |
| `BOT_SEARCH_END_TURN_PENALTY` | `0` | 结束回合的固定罚项 |

部署侧的启用方式：`server/Dockerfile` 把 `output/models/full-game` 打进镜像 `/models/full-game`（构建参数 `BOT_MODEL_DIR` 可改源目录；`.dockerignore` 只放行该目录），`deploy/helm/values.dev.yaml` 的 `bot.policy=neural` / `bot.modelDir=/models/full-game` 渲染为 `BOT_POLICY` / `BOT_MODEL_DIR`。`values.prod.yaml` 未设置 `bot`，生产保持启发式缺省；权重随镜像发布，不改 `BOT_POLICY` 的部署不会读取它。

本次接入（`s9-fix-2026-12-01`）的落点是服务缺省目录 `output/models/full-game`：

```bash
mkdir -p output/models/full-game
cp output/ai-runs/develop/s9-fix-2026-12-01/full-game/{deploy.safetensors,manifest.json} \
   output/models/full-game/
make room-review MODEL_DIR=$PWD/output/models/full-game SEEDS=2000   # 加载校验 + 复核
BOT_POLICY=neural BOT_MODEL_DIR=output/models/full-game make dev-bots # 本地联调
```

`output/` 是纯缓存：复制进 `output/models/` 不构成可追溯的交付，重跑训练或重新拷贝即可恢复；可追溯的信息是 manifest 里的 `weights_version = 5`、`catalog_hash = 6604841ac0dba96f` 与 run 目录名。`NeuralPolicy::load` 会校验 `catalog_hash`，不一致直接拒绝并回退启发式。本次接入后默认策略仍是启发式：`BOT_POLICY` 缺省 `heuristic`，神经策略只作为显式选项。

回退边界：`BOT_POLICY=heuristic`（默认值）始终可用，不依赖 Python 环境、MLX、`output/ai-venv` 或任何训练产物；线上推理只由纯 Rust 的 `ai-model` 读取 `deploy.safetensors`，不需要启动 `train/`。

回退规则：

1. `BOT_POLICY=neural` 加载失败（目录缺失、权重缺失、嵌入表条目数或张量形状与卡表不符、`catalog_hash` 与当前卡表不一致）→ 记录日志，回退启发式；
2. 神经策略拒绝决策（非招募阶段、推理失败、候选为空）→ 该次调用回退启发式；
3. 启发式也返回 `None`（座位已出局）→ 该机器人本回合停手。

`NeuralPolicy::plan` 是纯函数：同一状态与权重给出同一意图；全部随机性来自状态与对局种子，不读时钟。每次决策按完整合法动作重新打分，被拒绝的意图在下一次调用中自然被跳过。

权重按（目录，卡表指纹）进程级共享加载（`NeuralPolicy::load_shared`）：同一份权重只读一次，所有 `GameTask` 复用同一实例；缓存不失效，替换权重文件后需要重启进程。

`Observation` 已覆盖 spec §5.1 的全部字段：框头（座位、回合、阶段、英雄、玩法掩码、血量、金币、时代）、商店/手牌/棋盘槽位、其余 7 人与本人亲自见过的最近棋盘、商店可购买性（引擎 affordance 口径）、棋盘关键词 16 位 multi-hot 与 `breed`/`assemble`/`armor` 层数、英雄与随从主动技能的剩余次数与可用性、发现候选卡索引与目标待选候选数、本回合对手座位。

观测布局变化会改 `OBS_DIM`（`observation_layout_is_stable` 的金样本基准），必须同时递增 `ai_core::SCHEMA_VERSION` 与 `ai_model::WEIGHTS_VERSION` 并重训；旧权重因版本不匹配被拒绝加载。当前版本：`OBS_DIM = 560`、`SCHEMA_VERSION = 6`、`WEIGHTS_VERSION = 5`。

`History` 的语义修正只改 56 维的取值，不改维度与权重格式，因此加载端不会拒绝旧检查点；`output/models` 下的旧八人完整对局权重与新口径不再对应，必须重训后才能作为线上神经策略使用。

**`History` 已在房间服务侧重建**：观测里有「本人亲自对战过的对手最近一次棋盘」（`History`，56 维），槽位是对手座位。原先只有训练环境记录它，房间服务始终传全 `-1`，这 56 维在线上是训练分布外的常数。现在 `GameTask` 按座位维护 `History`，在每次真实配对结算前（`enter_combat`，与训练环境同一位置）把双方战前棋盘写进对方的槽位；幽灵战没有实体棋盘，跳过。`drive_bots` 每次决策通过 `bot_ai::DecisionContext` 把该座位的 `History` 与本回合已用站位次数传给策略，`NeuralPolicy` 用它编码观测。同时修正了训练环境的两处键位错误：原先把对手棋盘写进观察者自己的槽位，且 8 个座位共用一份 `History`；现在是按观察者分份、槽位是对手座位（`Env::history(seat)`）。

**接入口径已对齐（2026-12-01）**：先补齐房间服务侧与训练/评测的学习器差异，再把离线评测补齐到线上口径。

房间服务侧：

1. **选英雄**：`bot_ai::Policy` 新增 `pick_hero`（默认 `None`，沿用候选第一张）；`NeuralPolicy::pick_hero` 用 `hero_head` 给候选英雄打分取 argmax；`GameTask` 在 `set_policy` / `apply_env_policy` 后对机器人座位重选英雄（策略返回 `None` 或候选外英雄时保留原选择，真人座位不动）。
2. **候选动作**：`bot-ai` 新增共享候选收集器（`legal_actions` 之后补 `ai_core::append_fizzling_effect_plays`），贪心与搜索解码共用；该段实现从 `ai-train::Env` 上移到 `ai-core`，训练与线上逐项同口径。

离线评测侧（`ai_train::eval_full`）：

1. **选英雄**：学习者与锚点都先按各自策略选出英雄，再一次性 `start_with_heroes` 开局，与房间服务「暂存 picks、开局一并下发」一致；权重锚点用自己的 `hero_head` 打分，启发式/弱贪心沿用候选第一张（线上 `pick_hero` 的默认值）。
2. **锚点重试**：启发式与弱贪心锚点改用共享的 `bot_ai::choose_on_candidates`，意图映射不进候选时加入 `blocked` 重选（最多 64 次），不再直接结束回合。
3. **决策上限**：每回合上限由 40 提到 200，到限回退启发式，与房间复核的 200 次看门狗一致。用 `ab-a` 权重、同一 50 种子对比两档上限：逐种子名次 50/50 相同、学习者决策数相同（9887），说明这批正常对局里没有回合落到 40–199 次决策，上限改动不影响结果。

已知差异：非规划类引擎拒绝时，离线评测仍让整批失败，未按设计稿「记录日志并跳过该座位」处理。原因是评测循环没有相位计时器，跳过座位等于该局变残局、会污染名次统计；引擎拒绝本身也说明候选与规则不一致，应让测试台失败暴露。本轮 2000 局两侧引擎拒绝均为 0 次。

`s9-fix-2026-12-01` 口径对齐后复测 2000 局（同权重、同种子集 `1_000_000..1_001_999`、学习者座位按局轮换、贪心解码）：

| 运行 | 平均名次 | 名次优势 | 前四率 | 吃鸡率 | 学习者决策数 |
| --- | --- | --- | --- | --- | --- |
| `make ai-eval`（离线，对齐后） | 4.6975 ±0.0954 | −0.2257 ±0.1090 | 0.457 | 0.0935 | 268113 |
| `make room-review`（默认，线上锚点） | 4.6975 ±0.0954 | −0.2257 | 0.457 | 0.0935 | 266113 |

逐局配对：2000/2000 局名次完全相同（一致率 100%）；此前 49 局选英雄时序差异已随离线侧对齐消失。两侧截断 0、5 个种子重跑终局排名一致；神经单元返回 `None`（回退启发式）、引擎规划拒绝与决策上限触发均为 0。离线每局学习者决策约 134 次，房间复核约 133 次。

**口径变更（2026-12-01 之后）：离线数值与旧记录不可直接比较。** 旧口径的 `ai-eval` 锚点要求 `bot_ai::plan` 的意图完整映射到候选动作，映射失败就退回 `End`；探针实测约 10.1% 的锚点决策（952/9419）因此提前结束回合，等于离线对手系统性让子。旧口径下的 3.277 平均名次与 +1.40 名次优势都建立在让子之上，会**高估**神经策略相对线上启发式机器人的强度；对齐后同一权重的真实成绩是 4.6975、优势 −0.2257，即当前权重在线上口径下仍低于启发式锚点平均。`room-review` 的 `ANCHORS=offline` 保留为复现旧口径的开关（默认 `full` 是线上真实强度），历史表格中的 3.277 / +1.40 / +2.69 只作为对齐前的量级保留。

**解码复核（2026-12-01）**：`room-review` 增加 `DECODE` 开关后，在同一 2000 种子、线上锚点下对比房间服务实际使用的两种解码：

| 解码 | 平均名次 | 名次优势 | 前四率 | 吃鸡率 | 学习者决策数 |
| --- | --- | --- | --- | --- | --- |
| 贪心（`DECODE=off`） | 4.6975 ±0.0954 | −0.2257 | 0.457 | 0.0935 | 266113 |
| `rerank(top_k=2)`（`BOT_SEARCH` 缺省） | **5.6715 ±0.0909** | −1.3389 | 0.2765 | 0.043 | 185249 |

重排比贪心差约 1 个名次，决策数少约 30%：价值头重排倾向于提前结束回合，线上表现就是「不买、不升、草草结束回合」。`search.rs` 记的「top_k=2 收益为正（500 种子 3.57 vs 贪心 3.75）」是 2026-12-01 之前旧口径下的结论（锚点让子，见上），在线上真实锚点下不成立——弱锚点让「少做事」的代价被低估。

因此：

- 神经策略下不要使用 `rerank` 缺省值，至少显式设 `BOT_SEARCH=off`；结束回合罚项已复核（见下），不能修复这个差距。
- 线上口径下神经策略整体仍不优于启发式：贪心 −0.23，重排 −1.34。

**结束回合罚项复核（2026-12-01）**：500 种子、线上锚点、`DECODE=rerank`，只调 `BOT_SEARCH_END_TURN_PENALTY`（价值头输出是 0/1 对抗胜率，罚项按概率量纲取）：

| 配置 | 平均名次 | 前四率 | 吃鸡率 | 学习者决策数 |
| --- | --- | --- | --- | --- |
| 贪心（对照） | 4.748 ±0.190 | 0.452 | 0.092 | 66,062 |
| rerank，罚项 0.05 | 5.720 | 0.260 | 0.052 | 46,777 |
| rerank，罚项 0.10 | 5.728 | 0.264 | 0.050 | 47,447 |
| rerank，罚项 0.20 | 5.638 | 0.292 | 0.044 | 48,974 |
| rerank，罚项 0.50 | 5.520 | 0.328 | 0.050 | 56,365 |

罚项方向对但斜率很小（每 0.1 约 0.04 名次），要追平贪心需要加到 2 左右，等于「禁止结束回合」，不再是正常参数。原因是价值头对回合中状态（花掉金币、剩余选择变少）系统性看低——行动后估值比行动前低 0.5 以上，这不是靠固定罚项能抵消的。修复方向是价值头标定（回合中状态的训练样本与目标），标定前不要用 `rerank`。

dev 现状：2026-12-01 决策为暂不改配置，dev 仍按 `rerank` 缺省运行，因此 dev 上的机器人强度低于启发式；在价值头标定前，不要把 dev 的对局强度当作难度基准。

因此神经策略仍保持非默认（`BOT_POLICY` 缺省 `heuristic`）。

每回合决策上限：离线评测与房间复核都已用 200 次上限（2026-12-01 对齐；两侧到限都回退启发式）。生产 `GameTask::drive_bots` 本身没有该上限，200 次看门狗只存在于 `room_review` 测试与离线评测。本轮 2000 局两侧均 0 次触发，每局学习者决策离线约 134 次、房间复核约 133 次。

**启发式对手 A/B 实验（2026-12-01）**：训练联赛默认只含当前策略、快照与锚点权重。实验验证「把固定座位替换为启发式机器人」能否让学习器更接近线上强度：两组同起点（`s9-fix-2026-12-01` 的棋盘估值与单座位构筑权重）、同 350 局、同 seed，仅 B 组把 2 个非学习者座位固定为启发式（`HEURISTIC_SEATS=2`），各用 `ai-eval` 500 种子（对齐后口径）评测：

| 组 | 配置 | 评测平均名次 | 名次优势 | 前四 / 吃鸡 | 进梯度决策 | 训练内平均名次 |
| --- | --- | --- | --- | --- | --- | --- |
| A | 350 局联赛自博弈 | 3.298 ±0.165 | +1.3737 ±0.1886 | 0.740 / 0.212 | 173194 | 4.52 |
| B | 350 局，2 个启发式座位 | 4.928 ±0.172 | −0.4891 ±0.196 | 0.404 / 0.056 | 122800 | 4.81 |

- B 训练内启发式座位累计平均名次 3.96、学习者对启发式座位胜率 0.41：线上启发式机器人仍强于当前学习器。
- B 相对 A 的名次优势差为 **−1.86**，远低于「≥ +0.10」的继续门槛：350 局预算下，2/8 座位不产生学习者样本，进梯度决策少约 29%，学到的策略反而更弱。判定为**不进入放大阶段**，训练联赛保持现状。
- 附带发现：A 组只用 350 局，评测 3.298，明显好于 `s9-fix` 部署权重同口径的 4.6975；两组起点与管线相同、仅局数不同，提示 `s9-fix` 的八人完整对局阶段可能在长训练中相对起点退化。后续重训应把「完整对局训练是否劣于其中间/起点检查点」纳入观测。A 组权重未替换 `output/models/full-game`。

延迟门禁：release 下 `server/crates/room-service/tests/neural_bot.rs` 断言贪心与重排（`top_k = 2`）两种解码的 p99 < 20 ms，debug 构建只打印不设门禁。该测试夹具用零权重、256×3 主干，延迟只与网络结构有关，守住的是决策路径的量级上限。512×4 的真实成本按房间复核实测（release、10 线程并行、含编码与贪心解码）：每次决策 p50 54.1 ms、p99 100.2 ms、max 233 ms（线上锚点口径 p99 106.6 ms）；单个学习者座位一局约 133 次决策，8 个座位全部走神经策略时的单房间算力需要单独评估。

## 6. 重训

1. 卡表或规则变化后按 `make ai-board-pairs` → 棋盘估值 → 教师演示 → 行为克隆 → 单座位构筑 → 八人完整对局顺序重跑，或直接 `make ai-all RUN_ID=<id>`；`catalog_hash` 变化即说明旧权重与旧棋盘对都不再对应。单座位构筑/八人完整对局的运行目录（默认 `output/models/<阶段>/run`）保存 `checkpoint.safetensors`，内含 `model.*` 与 `optimizer.*`（AdamW 状态与更新次数），用 `make train-recruit / make train-full-game RESUME=1` 续训。单座位构筑每轮用配置里的固定 LR/熵，没有退火计划；八人完整对局首次运行把全局退火计划写入 `run/plan.json`，续训沿用该原始计划按 `step / 原始总计划` 重算 LR/熵，不会把本次会话计划再加到起点上；要换计划（例如改 `EPISODES`）需显式新起运行目录或删除 `plan.json`。重跑同一目录用 `make train-recruit / make train-full-game CLEAN=1` 先删 `run/`。`train-full-game` 另有 `--checkpoint-every`（默认 20）控制的联盟快照写到 `output/models/full-game/snapshots/`，只含推理权重，用于评测或联盟池恢复，不是断点续训。
2. Python worker 与 Rust 的续训语义：`run/checkpoint.safetensors` 的 metadata `step` 是训练轮次、`optimizer.step` 是 AdamW 更新次数；`ready` 会把两者回报给 Rust，Rust 用 `optimizer_step` 初始化 LR/熵退火进度，续训不会从 0 重启。round 必须严格递增；发现检查点时 worker 优先恢复，但只有 Rust 显式传 `--resume` 才允许已有检查点的运行目录继续。
3. 权重格式或观测布局变化时递增 `ai-model::WEIGHTS_VERSION`（观测布局同时递增 `ai_core::SCHEMA_VERSION`），加载端按版本拒绝；`OBS_DIM` 改变后 `output/models` 下的旧权重全部作废，必须按棋盘估值 → 行为克隆 → 单座位构筑 → 八人完整对局重训。
4. 训练可复现：Rust 侧采样与步进在相同 seed、相同线程数下逐位一致（`parallel_sampling_is_thread_count_invariant` 对比 1/4 线程的采样轨迹逐位相等）；MLX 权重不承诺逐位一致，只承诺评测指标在容差内可复现。
5. 检查点选择只看固定种子集上的评测指标（平均名次），不看训练损失或训练内胜率。
6. 选英雄独立头启用后，单座位构筑/八人完整对局的旧权重需要重训（缺 `hero_head.*`）；单座位构筑/八人完整对局的全局分布对手来自 `distribution_boards`，按「玩法 + 随从集合（卡、金色、当前攻血）」去重，只在英雄或实例编号上不同的棋盘算同一份对手。
7. `History` 语义修正把 `SCHEMA_VERSION` 升到 3：观测维度与权重格式都没变，加载端不会拒绝旧检查点，实测同一份旧八人完整对局权重按新口径评测 4.01（改动前 4.00），差别在噪声内。但旧权重是从「对手棋盘写进自己槽位 + 8 座位共用一份」的数据里学出来的，与线上新口径不完全对应，上线神经策略前应按当前代码重跑八人完整对局。当前 v3 权重已按新口径重训（见 §2 实测）。
8. 跨 run 热启动：`train-full-game` 的 `--board-value` / `--recruit` 只按目录里的 `deploy.safetensors` + `manifest.json` 加载（`Weights::load` 校验 `weights_version` 与 `catalog_hash`），因此可以把上一轮的部署权重当下一轮起点，省掉重新训练棋盘估值与单座位构筑。棋盘对 `--pairs` 仍是必填，卡表未变时可直接复用上一轮的 `pairs.jsonl`；卡表变了则必须重新 `make ai-board-pairs`（`catalog_hash` 不一致会拒绝加载旧权重）。

   ```bash
   # 新 run 目录只放本轮产物；起点用已接入的 output/models/full-game
   make train-full-game AI_MODELS=$PWD/output/ai-runs/develop/<新 run> \
       PAIRS=$PWD/output/ai-runs/develop/s9-fix-2026-12-01/board-value/pairs.jsonl \
       BOARD_VALUE=$PWD/output/models/full-game \
       RECRUIT=$PWD/output/models/full-game
   make ai-eval DIR=$PWD/output/ai-runs/develop/<新 run>/full-game SEEDS=2000 ANCHOR=heuristic,weak
   make room-review MODEL_DIR=$PWD/output/ai-runs/develop/<新 run>/full-game SEEDS=2000
   ```

   验收对照基线：`s9-fix-2026-12-01` 在 2026-12-01 对齐后的口径下（2000 种子、线上锚点、贪心解码）平均名次 4.6975 ±0.0954，对启发式优势 −0.2257 ±0.1090；房间复核同种子集逐局 100% 一致，见 §5。旧口径的 3.277 / +1.40 不可与当前数值比较。新 run 只有在同口径（同种子集、同锚点、同解码）上不劣于基线时才值得替换 `output/models/full-game`。

### 进击内容变更（2026-12-03，暂不重训）

2026-12-03 的进击需求（`docs/requirements/attack-trigger.md`，R-SYS-RULE-061）给 19 张随从追加 `OnAttack` 技能，并新增 9 个技能与对应模板（合并后技能总数 533）；卡牌数量不变。Q001 定夺为**本次不重训**，部署策略保持启发式；下次重训按以下调整执行。

- **旧权重不可用**：`s9-fix-2026-12-01` 的 `catalog_hash = 6604841ac0dba96f` 来自旧卡表。`catalog_hash` 覆盖技能 id，新增 9 个技能后必然变化；`skill.emb` 条目数也随技能数变为 533。`NeuralPolicy::load` 的 `catalog_hash` 校验与 `Weights` 的嵌入条目数校验都会拒绝旧权重，显式 `BOT_POLICY=neural` 会回退启发式。不要继续把旧 `output/models/*` 当作可部署的神经策略。
- **训练数据全部重建**：进击改变战斗结算，旧棋盘对、教师演示与行为克隆样本不再对应新规则。重训必须从 `make ai-board-pairs` 起跑，旧的 `pairs.jsonl` 不得复用；推荐直接 `make ai-all RUN_ID=<id>` 全链重跑。
- **不能跨 run 热启动**：上一轮产物里的 `--pairs`、`--board-value`、`--recruit` 都绑定旧卡表，`catalog_hash` 不一致会被拒绝；新 run 的棋盘估值、行为克隆、单座位构筑与八人完整对局都要重新训练。旧运行目录里的 `run/checkpoint.safetensors` 同样不要用 `RESUME=1` 续训，先 `CLEAN=1`。
- **训练代码与配置不改**：观测布局没有变化（`OBS_DIM = 560`、`SCHEMA_VERSION = 6`、`WEIGHTS_VERSION = 5`），不需要升版本；`ai-train` / `train/` 的管线、损失、门槛与默认局数全部沿用。需要调整的只是数据与权重重建。
- **评测基线要重测**：`s9-fix` 的 4.6975 ±0.0954、对启发式 −0.2257 ±0.1090 等数值属于旧卡表与旧战斗规则，不能作为新 run 的同口径对照。新 run 完成后先在当前代码与当前卡表上重测启发式锚点基线，再按 §6 第 8 条的「同种子集、同锚点、同解码」比较。`sim` 确定性基线（`seed-1`、`seed 7/11`）与 `ai-core` 编码金样本已随本次内容重定，跨版本的哈希不可直接比较。
- **默认策略无回归**：`BOT_POLICY` 缺省仍是 `heuristic`，服务端不会因为旧权重被拒而改变默认行为；只有显式启用神经策略时才受影响。
