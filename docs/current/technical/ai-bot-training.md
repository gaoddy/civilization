# AI 机器人与训练

> 状态：训练管线已实现（C0/C1/C2 训练与评测入口、神经策略接入）；C2 门槛已过（v2 管线、训练侧站位预算 2 次、2000 个留出种子上名次优势 +0.80 ±0.08；v3 管线重训中），C1 门槛未过、C3 待跑
> 代码：`server/crates/ai-core`、`server/crates/ai-model`、`server/crates/ai-train`、`server/crates/bot-ai`、`make/ai.mk`

本文记录已实现的 AI 训练与接入现状：crate 职责、训练阶段与门槛、命令、产物落点、线上接入与重训方式；不描述产品难度表与后续里程碑规划。

## 1. 工程结构

| crate | 职责 |
| --- | --- |
| `ai-core` | 观测与动作编码：`Observation`（`OBS_DIM = 560`，`SCHEMA_VERSION = 6`）、`Action`（15 种，含 `PickHero`）、`ActionFeatures`、`CardIndex`、`History`、`Encoder`；`legal_actions` 在 `rule-engine`，这里是唯一的编码口径 |
| `ai-model` | 权重格式与纯 Rust 推理：`Weights`（单个 `deploy.safetensors`，张量统一 `f32`、一维 `[len]`，metadata 记录版本与嵌入表条目数）、`ModelConfig::from_weights`（从张量形状反推结构）、`forward` / `board_value` / `forward_hero`；不依赖任何 ML 运行时 |
| `ai-train` | 数据与训练：`data_c0`（棋盘对生成）、`env`（8 人完整对局）、`env_recruit`（C1 单座位局）、`env_full` + `league`（C2 联盟）、`ppo`（`TrainModel` 与 PPO 更新）、`train_c0` / `train_c1` / `train_c2`、`eval_c1` / `eval_full`；`candle` 依赖只在 `train` feature 后 |
| `bot-ai` | 对局策略：现有启发式 `plan`、`Policy` trait、`HeuristicPolicy`、`NeuralPolicy`（用 `ai-model` 推理，不引入 `candle`） |

网络结构（v3）：主干 256×3（`trunk.*`）、价值头（`value.*`）、候选打分头（`cand.*`，4 张嵌入 + 42 维候选特征 + 主干拼成 token）、1 层 4 头自注意力（`attn.q/k/v/o` + `attn.ln`，pre-norm + 残差、无 FFN）、两层动作头（`kind.*` 类别 logit + `group.0/.1` 组内 logit）、选英雄的独立头（`hero_head.*`），三张嵌入表（`card.emb` / `hero.emb` / `skill.emb`，宽度 32）。结构由权重形状反推，调用方不另配。

动作头是层级归一化的：`kind_logit[k] − LSE(本批出现的类别) + group_logit[i] − LSE(同类候选)`，`softmax(logits)` 与「先选类别再选组内」的联合分布严格相等；训练与推理共用同一表达式（`candle` 侧对照测试阈值 1e-5）。

选英雄的独立头是设计 D2 的实现：一批候选整批都是 `PickHero` 时走 `hero_head.*`，其余走 `cand.*`；训练与推理用同一个判据（`ai_core::features::is_hero_choice_batch`），混合批次里按决策分组打分再按原顺序拼回。旧检查点没有 `hero_head.*` 张量，选英雄时会推理失败并回退启发式，需要用当前代码重训。

## 2. 训练阶段

| 阶段 | 目标 | 门槛（初始值） |
| --- | --- | --- |
| C0 | 棋盘强度估值 `s(board, hero)` | 留出棋盘对 Brier ≤ 0.25、ECE ≤ 0.03 |
| C1 | 单座位构筑（招募决策） | 对冻结棋盘分布胜率 ≥ 55%，三次评测点单调上升 |
| C2 | 8 人完整对局（自博弈 + 联盟） | 2000 个留出种子上平均名次比启发式锚点好 ≥ 0.3，95% 置信区间不跨 0 |
| C3 | 接入房间服务后的真实对局复核 | 与 C2 同口径，在房间服务驱动路径上复测 |

**v2 管线（旧模型 64×2、旧观测）的实测**（`output/` 为缓存，数值随重训变化；v3 管线重训完成后在此补新数值）：C0（20000 步、release）Brier 0.0614、ECE 0.0241；C1（200 局训练、32 局评测）胜率 0.19、均差 −0.59（同配置换种子在 0.09–0.41 之间跳，短训练 + 小评测集，方差大）；C2（1000 局训练、2000 个留出种子，训练采样带站位预算、解码不限流）平均名次 3.80 ±0.07，启发式锚点 4.60，名次优势 +0.80 ±0.08（95% 置信区间不跨 0），吃鸡率 5%、前四率 71%——C2 门槛（优势 ≥ 0.3 且置信区间不跨 0）已过。C1 门槛（55%）未过。

站位候选的数量偏置（本版本已定口径）：贪心解码下策略把大半决策花在 `Rearrange` 上（旧诊断：16 局 10900 次决策里 9029 次站位，298 个回合里 244 个打满 `DECISIONS_PER_TURN`）。站位候选是「把某个随从移到某个位置」的全排列，同一类别里的候选数远多于其他动作，在这么多候选里取 argmax 会偏向这一类。本版本按实测把处理方式定死：

- **解码侧不能加限流**。给 AI 候选加「每座位每回合最多 2 次站位」后，同一份旧 C2 权重在 200 个留出种子上从 4.01 掉到 4.57；按这个口径重训 1000 局仍只有 7.78（200 种子，锚点 4.03）。动作分布显示限流后策略改去刷 `Freeze`——59976 次决策里 23054 次是冻结商店（38%），把商店冻死。「站位用完之后的候选集合」在训练里很少被访问，策略在那片状态上没有学到的偏好；按类别打分再取候选（类别取最大 logit 或类别均值）也压不住。
- **训练采样侧加预算有效**。只在 C1/C2 的 rollout 候选里过滤站位（`ai_core::MAX_REARRANGE_PER_TURN = 2`）：1000 局训练后解码不限流，2000 个留出种子平均名次 3.80 ±0.07、名次优势 +0.80 ±0.08，对照（训练侧也不限流）3.96 ±0.08、+0.62 ±0.09。
- **预算取值对照**（同 C0/C1、同训练种子，各 1000 局，2000 个留出种子，解码不限流）：2 次 → 3.80 ±0.07 / +0.80 ±0.08；3 次 → 4.02 ±0.07 / +0.55 ±0.08；4 次 → 4.07 ±0.07 / +0.49 ±0.08。预算加大后回到不限流对照（3.96）附近，与「每多一次站位，rollout 里就多一批无效决策」一致。每个预算只有一个训练种子，名次差在 0.2 量级、训练种子间的波动没有测，所以默认取 2 是按这组对照定的，不是统计上排他。
- **解码侧站位占比高本身不伤害强度**：不限流的对照在 84.6% 的决策是站位时仍有 3.96，与改动前 3.95 一致。站位循环的代价是每次决策一次前向的算力，不是名次；`STEP_COST = 0.0005` 仍保留作为训练侧的时间成本，与训练采样的站位预算并存。

原文档记录的「继续加训练时长不能提升贪心强度」在这一口径下不再成立：站位预算只作用于训练采样后，1000 局预算下贪心名次是 3.80，好于不限流的 3.96 和改动前的 3.95。

候选特征归一化：位置类（打牌插入点、站位目标）按最大合法下标 6 归一化（`BOARD_POSITION_DIVISOR`），发现/进化选项按「实际候选数 − 1」归一化；最大合法取值恒为 1.0。观测里的新字段同口径：技能剩余次数按 `uses_per_turn` 上限 2 归一（`MAX_USES_PER_TURN`），关键词层数按 3 归一（`KEYWORD_LAYER_DIVISOR`），目标待选候选数按候选上限 23（7 棋盘 + 10 手牌 + 6 商店）归一（`MAX_TARGET_CANDIDATES`）。

动作空间不变量：`legal_actions` 只枚举真正推进状态的动作——冻结只枚举会改变冻结标记的槽位（已经冻结的不再冻结），解冻完全不进候选，目标待选有候选时不枚举「放弃目标」。解冻与放弃目标都只是客户端的「撤销误点」，意图层照旧接受（客户端重复点击不报错），但 AI 要冻结子集直接逐槽冻结、要指定目标直接选目标即可。只过滤空操作不够：冻结某槽再解冻同槽、不带目标出牌再放弃目标，每一步都真的改变状态，策略照样能在两个状态之间无限切换（实测 C2 训练里整回合都在轮换解冻、后期又在「出牌 → 放弃目标」之间打转），所以这类可逆动作整体退出候选。`ai-train` 的 `DECISIONS_PER_TURN = 40` 只是兜底上限：正常回合十几次决策就结束，打满即强制结束招募。

时间成本：站位（`Rearrange`）、刷新这类零成本可逆动作仍然留在候选里——它们是真实战略动作，不能删。代价是策略会在一个回合里反复挪位置，实测 C2 每回合 40 次决策里八成是 `Rearrange`，训练数据被无效动作淹没。因此学习者的每个非 `End` 决策扣 `STEP_COST = 0.0005`（`train_c2::decision_reward`，C1/C2 两个采样循环同口径）：正常回合十几次决策、打转回合四十次，一局约差 0.2 回报，相当于一到两个名次档，小到不会改变「买牌优于不买」这类真实偏好。这是训练侧的奖励，推理侧不需要任何配套机制。

权重数值门槛：`Weights::save` 与 `Weights::load` 都拒绝非有限值。训练发散得到的 NaN 权重不会被落盘、也不会被当成模型加载——推理侧的 ReLU 会把 NaN 吃成 0，让无效权重给出一个看似正常的评测分数。训练中途还有一道更早的拦截：每个决策校验观测、logit 与价值，每次更新校验全部权重，报错带上局号、座位、回合或更新序号；同时按更新打印名次、策略损失、价值损失、熵与 clip 比例，避免整轮训练静默跑完才发现坏权重。PPO 侧另有一个数值前提：掩码 log-softmax 必须先减最大值再算 logsumexp，否则 logit 超过 f32 指数上界（约 88.7）时 `exp` 溢出成 inf，反传得到 NaN。

`make ai-eval` 的评测口径对应 C2 门槛：每局 1 个学习者座位 + 7 个锚点座位（默认启发式机器人），贪心策略、座位轮换；报告平均名次、锚点平均名次、按局配对的名次优势 `anchor_mean − mean_placement` 及其 95% 置信区间，以及学习者的决策总数 `decisions` 与其中站位决策数 `rearrange_decisions`（观察站位循环用）。评测种子从 `EVAL_SEED_BASE = 1_000_000` 起，与训练种子池（`C2Config::seeds`，默认 `0..100_000`）不相交，避免在训练过的种子上评测。单局超过 `max_steps_per_game` 视为截断：跳过该局、计入报告的 `truncated`，全部截断时报错而不是返回空报告。C2 训练同理：`C2Config::max_steps_per_episode` 截断的对局只计入 `truncated_episodes`，不进入 `mean_placement` 与 `mean_return`。

### 训练算法要点（v3 管线）

- **观测输入归一化**（`SCHEMA_VERSION = 6`）：卡/英雄/技能索引按 `(index + 1) / divisor` 写出（分母 512 / 64 / 512），缺失为 0；玩法掩码改成 13 位 one-hot（框头 8 → 20 维）。此前索引按原始整数写出（玩法掩码最高 8191），主干第一层被几千量级输入打爆，策略开局就退化成单一动作类别。
- **PPO**：GAE 优势 + 整批归一化、策略裁剪 0.2、价值裁剪 0.2（原始与裁剪后平方误差取大）、学习率余弦退火（最后一个更新降到 `lr × 0.1`）、熵系数从 0.01 线性退火到 0；AdamW 状态跨更新保留，学习率每次按调度重设。
- **势函数塑形**：每个受控座位的训练奖励再加 `γΦ(s') − Φ(s)`，`Φ` 取 C0 价值头的棋盘读数；终局塑形恒 0。只进训练奖励，不改评测口径。
- **全座位采样**：同一局里由当前策略控制的座位（学习者 + 联盟抽到 `Current` 的其余座位）全部入 batch，平均每局约 4 个座位。每局的每条座位轨迹独立算 GAE 优势与 λ-回报，再并进本轮批次（`Batch::objective` 携带优势与价值目标，跨局拼接），整轮批次统一归一化后一次 `train_step`；C1 局另成一批，同样每轮重置，不跨更新累积。
- **C1 混训奖励同尺度**：C1 局每回合奖励是 `σ(己方估值) − σ(对手估值)`（胜率差，落在 `[-1, 1]`），不再直接相减两个胜负 logit。后者逐回合累加是几十到几百量级，与 C2 的 `[0, 1]` 名次奖励共用一个 critic 时价值损失被 C1 主导（实测 261 → 2822）。
- **PFSP 联盟**：当前策略固定 50%，其余按「对每个对手的历史胜率」高斯加权（σ = 0.25、下限 5%）从「快照池（容量 32）+ 锚点集合」中抽样；胜率按快照写入时的稳定 id 记账，淘汰时同步清理；空对手池回落到当前策略。
- **GRPO 开关**（`--objective grpo`）：组 = 同一开局里由当前策略控制的座位轨迹，优势取 `(回报 − 组均值) / 组标准差`，价值目标改用蒙特卡洛回报；组内只有一条轨迹时退回 GAE（单独归一化后并入同批）。默认仍是 `ppo`。
- **训练种子池** `0..100_000`，与评测种子（从 `1_000_000` 起）不相交。

### 训练设备与吞吐（v3 管线）

- **设备选择**：`AI_TRAIN_DEVICE` 决定训练与优化器所在设备。`metal` / `gpu` 要求编译时启用 `metal` feature，未启用直接报错，不静默降级；`cpu` 或不设置时用 CPU。`make ai-test` / `train-*` 在 macOS 上编译 `train,metal`，并传 `AI_TRAIN_DEVICE=cpu`（`AI_DEVICE=metal` 可切换）。默认保持 CPU：小/中批次 Metal 更快，但大批次会因中间缓冲暴涨而不可用（见下），且默认链路不依赖 GPU。权重初始化按名字用确定性 RNG 生成，并显式写到 `VarMap` 所在设备。
- **训练精度**：`AI_TRAIN_DTYPE` 取 `f32`（默认）/ `f16` / `bf16`，非 f32 只支持 Metal——CPU 上 f16 算子虽可执行但明显更慢（rows=20480 实测手工 norm 3.5→41.3ms、softmax 4.4→11.9ms），且取标量前必须先转 f32；`TrainModel::new_on` 对 CPU + 非 f32 直接报错。精度泛化覆盖主干、候选注意力、类别头与组内 LSE：输入观测与嵌入掩码在边界转成模型精度，掩码负数按精度取 `-1e30`（f32/bf16）或 `-1e4`（f16），组内 LSE 的防 log(0) 极小数取 `1e-2`；log 概率、熵、价值与 PPO 目标统一在 f32 上算（张量小，精度优先），反传穿过这条 cast 回到模型精度。标量不能从 f16 张量直接 `to_scalar::<f32>()`，取标量前先转 f32。f16 下权重、梯度与 Adam 动量都是 f16，尚无 loss scaling，属于测量用开关，不作为默认训练设置。
- **采样模型固定在 CPU**：Metal 后端要求 `candle` 的 `layer-norm`/`sigmoid` 由基础算子拼出来，逐决策推理还会让每次小算子都走一遍 GPU 调度。因此 rollout 改用独立的 CPU `TrainModel`（`TrainModel::new_on(Device::Cpu, DType::F32, ...)`），每轮更新后同步一次权重；权重格式与推理侧不变。
- **批量前向**：训练前向不再逐决策启动小算子。决策按「选英雄 / 普通招募」两种模式分组，再按 `len × max_c ≤ 4096` 的行预算切块；块内候选补齐到同一 `max_c`，自注意力、类别头与组内 LSE 都是整块张量运算。补齐位置用有限大负数 `-1e30` 掩码（避免 −inf 参与减法产生 NaN），无效位输出收敛为有限值 0。组内 LSE 用 `[len, C, 16]` one-hot 掩码替代 `[len, C, C]`，同时避开 Metal 上 1D `scatter_add` 的单线程路径。
- **并行采样**：一批里的每局由 `std::thread::scope` 分给 `min(可用核数, 本批局数)` 个 worker（`SAMPLE_THREADS` / `--sample-threads` 可固定）。联盟抽样与座位对手解析固定在主线程按局序完成，worker 只读计划、各自持有环境与 CPU 采样模型；每局随机流为 `seed ^ episode_index`，合并按局序进行，因此结果与线程数、调度顺序无关（单测 `parallel_sampling_is_thread_count_invariant` 对比 1/4 线程的权重逐位一致）。
- **吞吐实测**（M1 Max，release，4 epoch，batch 为决策数，每决策约 45 个候选；基准桩验证后已删除）：

  | batch | CPU f32 | Metal f32 | Metal f16 |
  | --- | --- | --- | --- |
  | 500 | 4.5s | 1.4s | 2.6s |
  | 2000 | 16.7s | 5.4s | 5.3s |
  | 4000 | 34.8s | 13.2s | 13.2s |
  | 8000 | 82.5s | 中间缓冲涨到约 52GB，卡在命令缓冲创建，15 分钟不返回 | — |

  - Metal 在小/中批次比 CPU 快 2.5–3 倍；8000 档的退化来自单张图的规模，不是块数——4000 决策拆成 4 步与一步的总耗时相差不到 5%；
  - f16 与 f32 端到端持平：微算子层面 f16 更快（embed 13.8→2.2ms、softmax 14.6→6.7ms、matmul 5.7→4.8ms、手工 norm 20.0→17.7ms），但训练时间由反向与图规模主导，且 log 概率/熵/价值仍按 f32 计算；
  - 上一版文档记录的 Metal 数字（2000 → 22.2s、8000 → 317.3s）与本次同档位测量不一致，疑为未预热与候选数分布不同；以本次含预热、同口径的测量为准，「Metal f32 一律慢于 CPU」的结论作废；
  - 逐决策采样（CPU candle）约 0.95ms/次，纯 Rust `ai_model` 约 5.1ms/次，因此 rollout 用 CPU candle 模型。
- **反传组成**（4000 决策、每决策 45 候选，按真实形状逐组件建图，前向 + 反传减去纯前向，3 次取最小；单位秒/epoch）：

  | 组件 | Metal 前向 | Metal 反传 | CPU 前向 | CPU 反传 |
  | --- | --- | --- | --- | --- |
  | 候选自注意力（含手工 norm） | 0.36 | 0.71 | 0.82 | 2.54 |
  | 嵌入查表 + index_select + cat | 0.07 | 0.37 | 0.05 | 0.02 |
  | 候选 MLP（424→256） | 0.04 | 0.18 | 0.08 | 0.41 |
  | 组头（256→256→1） | 0.08 | 0.10 | 0.09 | 0.38 |
  | 主干 / 价值 / 类别头 / 组内 LSE | ≈0.01 | ≈0.01 | ≈0.01 | ≈0.01 |

  - 反传预算由候选自注意力主导（Metal 测到部分的 52%，CPU 74%）；块数、块行预算不是主要矛盾（此前 16384 行预算无变化），候选数 `C` 才是注意力成本的线性因子；
  - Metal 上嵌入查表反向异常贵（0.37s，占测到反传的 27%），CPU 只有 0.02s——差异来自 Metal 的 scatter_add 退化路径；四路嵌入（card/hero/skill/target）合并为单表一次查表是明确的优化点，估计可省 Metal 约 0.28s/epoch；
  - 组内 LSE 的 `[len, C, 16]` one-hot 中间量反传实测 ≈0，不是瓶颈；把 log 概率/熵改回 f16 收益可忽略；
  - 真实 `train_step` 分阶段计时（4000 决策、每决策 45 候选、4 epoch）：Metal 前向稳定在 0.31s/epoch，损失计算与 AdamW 更新合计不到 0.02s；反传从第 1 轮 1.74s 涨到第 4 轮 2.77s。CPU 前向 1.6–1.8s/epoch、反传 4.6–6.5s，优化器同样可忽略；
  - 因此组件合计与实测反传的缺口不是优化器或损失路径，而是 Metal 反传随 epoch 次数增长的内存/缓冲累积（同一进程内逐轮变慢），也是大批次时缓冲区涨到数十 GB 的先兆。

- **可复现性变化**：采样改到独立的 CPU 模型、每局独立随机流并并行执行后，同一 seed 的浮点轨迹与旧实现不再逐位一致；同设备、同线程数下仍然可复现（并行度不影响结果）。

## 3. 命令

```bash
make ai-data             # 生成 C0 棋盘对（重训前先跑一次）
make train-c0            # 训练估值网络并校准
make train-c1            # 用 C0 权重初始化，训练单座位构筑
make train-c2            # 8 人自博弈混训（release；EPISODES 可调）
make ai-eval             # 固定种子评测检查点并挑最佳（SEEDS、RUN 可调）
make ai-test             # ai-core / ai-model / ai-train 测试（开启 train feature）
make ai-check            # format + clippy（开启 train feature，警告即错误）
```

参数：

| 变量 | 默认 | 作用 |
| --- | --- | --- |
| `AI_MODELS` | `../output/models`（相对 `server/`） | 训练产物根目录 |
| `SEED` | `0` | 各阶段随机种子（C0/C1/C2 共用） |
| `GAMES` | `2000` | `ai-data` 生成的棋盘对数 |
| `EPISODES` | `1000` | C2 总对局数 |
| `BATCH_EPISODES` | C1 `4` / C2 `8` | 每次 PPO 更新采集的局数（`--batch-episodes`） |
| `SAMPLE_THREADS` | 空（自动） | 并行采样线程数（`--sample-threads`）；空时取可用核数与本批局数的较小值 |
| `AI_DEVICE` | `cpu` | 训练设备 `AI_TRAIN_DEVICE`：`cpu` / `metal`（`metal` 需 Darwin 构建） |
| `AI_FEATURES` | Darwin `train,metal`，其余 `train` | 训练相关 cargo feature |
| `AI_DTYPE` | `f32` | 训练精度 `AI_TRAIN_DTYPE`：`f32` / `f16` / `bf16`（f16/bf16 只支持 `AI_DEVICE=metal`） |
| `MAX_REARRANGE` | `2` | C2 训练采样的站位预算（`ai_core::MAX_REARRANGE_PER_TURN`），只作用于训练 rollout |
| `SEEDS` | `2000` | `ai-eval` 的固定种子数 |
| `RUN` | 空 | `ai-eval --run <dir>`，把评测指向某个检查点目录 |
| `OBJECTIVE` | `ppo` | `train-c2 --objective`：`ppo` / `grpo` |
| `DECODE` | `greedy` | `ai-eval --decode`：`greedy` / `rerank` / `puct` |
| `TOP_K` | `2` | `ai-eval` 重排的解码预算（`rerank` 时生效） |
| `SIMS` | `64` | `ai-eval` 的模拟次数（`puct` 时生效） |
| `END_TURN_PENALTY` | `0` | `ai-eval` 结束回合的固定罚项 |

阶段顺序固定：C0 产出的 `pairs.jsonl` 与 `deploy.safetensors` 是 C1 的输入，C1 的 `deploy.safetensors` 是 C2 的演员初始化；C2 缺 C1 权重时允许从随机初始化开始（冒烟用）。

训练代码全部在 `train` feature 后，`cargo test --workspace` 与 `make lint` 默认不编译它们；`make check` 额外并行跑 `ai-test` 与 `ai-check`，`make check-core` 不跑（基础门禁保持轻量）。

## 4. 产物

```
output/models/c0/pairs.jsonl        # 棋盘对数据（含 catalog_hash）
output/models/c0/deploy.safetensors # C0 估值网络
output/models/c1/deploy.safetensors # C1 策略
output/models/c2/deploy.safetensors # C2 策略
output/models/<phase>/manifest.json # schema、weights_version、catalog_hash、结构参数、seed、配置与训练指标
output/models/c1/eval.json          # C1 冻结分布评测（胜率、均差）
output/models/c2/snapshots/<更新次数>/deploy.safetensors # train-c2 的周期检查点（--checkpoint-every，默认每 20 次更新）
output/models/c2/eval.json          # ai-eval 的检查点对比与最佳路径
```

`output/` 是纯缓存，可整体删除；真源是卡表与训练代码，重跑命令即可重建。`deploy.safetensors` 含 `hero_head.*`（选英雄独立头）与 `cand.*`（通用候选头）两套动作打分参数。`manifest.json` 的 `catalog_hash` 是卡表指纹（`ai_core::catalog_hash`）：`NeuralPolicy::load` 读到它时与当前卡表比对，不一致直接拒绝加载（回退启发式），避免旧权重的嵌入查错。

## 5. 线上接入与回退

房间服务的机器人策略由环境变量选择：

| 变量 | 默认 | 取值 |
| --- | --- | --- |
| `BOT_POLICY` | `heuristic` | `heuristic` / `neural` |
| `BOT_MODEL_DIR` | `output/models/c2` | 含 `deploy.safetensors` 的目录 |
| `BOT_SEARCH` | `rerank`（`BOT_POLICY=neural` 时） | `off` / `rerank` / `puct` |
| `BOT_SEARCH_TOP_K` | `2` | 重排的候选预算 |
| `BOT_SEARCH_SIMS` | `64` | `puct` 的模拟次数 |
| `BOT_SEARCH_END_TURN_PENALTY` | `0` | 结束回合的固定罚项 |

回退规则：

1. `BOT_POLICY=neural` 加载失败（目录缺失、权重缺失、嵌入表条目数或张量形状与卡表不符、`catalog_hash` 与当前卡表不一致）→ 记录日志，回退启发式；
2. 神经策略拒绝决策（非招募阶段、推理失败、候选为空）→ 该次调用回退启发式；
3. 启发式也返回 `None`（座位已出局）→ 该机器人本回合停手。

`NeuralPolicy::plan` 是纯函数：同一状态与权重给出同一意图；全部随机性来自状态与对局种子，不读时钟。每次决策按完整合法动作重新打分，被拒绝的意图在下一次调用中自然被跳过。

权重按（目录，卡表指纹）进程级共享加载（`NeuralPolicy::load_shared`）：同一份权重只读一次，所有 `GameTask` 复用同一实例；缓存不失效，替换权重文件后需要重启进程。

`Observation` 已覆盖 spec §5.1 的全部字段：框头（座位、回合、阶段、英雄、玩法掩码、血量、金币、时代）、商店/手牌/棋盘槽位、其余 7 人与本人亲自见过的最近棋盘、商店可购买性（引擎 affordance 口径）、棋盘关键词 16 位 multi-hot 与 `breed`/`assemble`/`armor` 层数、英雄与随从主动技能的剩余次数与可用性、发现候选卡索引与目标待选候选数、本回合对手座位。

观测布局变化会改 `OBS_DIM`（`observation_layout_is_stable` 的金样本基准），必须同时递增 `ai_core::SCHEMA_VERSION` 与 `ai_model::WEIGHTS_VERSION` 并重训；旧权重因版本不匹配被拒绝加载。当前版本：`OBS_DIM = 560`、`SCHEMA_VERSION = 6`、`WEIGHTS_VERSION = 5`。

`History` 的语义修正（见下）只改这 56 维的取值，不改维度与权重格式，因此加载端不会拒绝旧检查点；`output/models` 下的旧 C2 权重与新口径不再对应，必须重训后才能作为线上神经策略使用。

**`History` 已在房间服务侧重建**：观测里有「本人亲自对战过的对手最近一次棋盘」（`History`，56 维），槽位是对手座位。原先只有训练环境记录它，房间服务始终传全 `-1`，这 56 维在线上是训练分布外的常数。现在 `GameTask` 按座位维护 `History`，在每次真实配对结算前（`enter_combat`，与训练环境同一位置）把双方战前棋盘写进对方的槽位；幽灵战没有实体棋盘，跳过。`drive_bots` 每次决策通过 `bot_ai::DecisionContext` 把该座位的 `History` 与本回合已用站位次数传给策略，`NeuralPolicy` 用它编码观测。同时修正了训练环境的两处键位错误：原先把对手棋盘写进观察者自己的槽位，且 8 个座位共用一份 `History`；现在是按观察者分份、槽位是对手座位（`Env::history(seat)`）。

C3（接入房间服务后的真实对局复核）仍未实跑：本分支只有单元测试覆盖「配对按槽位写入」「上下文传到策略」两条路径，真实房间里的策略表现需要按 C3 口径复测。在 C3 完成前，神经策略仍只作为非默认选项，默认仍是启发式。

延迟实测（10 核机器、release、v3 结构 256×3/嵌入 32，开局满合法动作，1000 次；测量时另有两个训练任务并行占 CPU，属偏保守值）：贪心 p50 4.40 ms、p99 14.65 ms；重排（`top_k = 2`）p50 4.82 ms、p99 12.47 ms。门禁在 release 下断言两种解码的 p99 < 20 ms（`server/crates/room-service/tests/neural_bot.rs`），debug 构建只打印。

## 6. 重训

1. 卡表或规则变化后按 `make ai-data` → C0 → C1 → C2 顺序重跑；`catalog_hash` 变化即说明旧权重与旧棋盘对都不再对应。`train-c2` 每 `--checkpoint-every`（默认 20）次更新把权重写到 `output/models/c2/snapshots/`，崩溃后可从最近检查点继续评测或作为续训初始化；检查点只含权重，不含优化器状态，因此不是逐位可复现的断点续训。
2. 权重格式或观测布局变化时递增 `ai-model::WEIGHTS_VERSION`（观测布局同时递增 `ai_core::SCHEMA_VERSION`），加载端按版本拒绝；`OBS_DIM` 改变后 `output/models` 下的旧权重全部作废，必须按 C0 → C1 → C2 重训。
3. 训练可复现：初始化种子化（`seed_weights`），同一 seed 与步数得到同一份权重。
4. 检查点选择只看固定种子集上的评测指标（平均名次），不看训练损失或训练内胜率。
5. 选英雄独立头启用后，C1/C2 的旧权重需要重训（缺 `hero_head.*`）；C1/C2 的全局分布对手来自 `distribution_boards`，按「玩法 + 随从集合（卡、金色、当前攻血）」去重，只在英雄或实例编号上不同的棋盘算同一份对手。
6. `History` 语义修正把 `SCHEMA_VERSION` 升到 3：观测维度与权重格式都没变，加载端不会拒绝旧检查点，实测同一份旧 C2 权重按新口径评测 4.01（改动前 4.00），差别在噪声内。但旧权重是从「对手棋盘写进自己槽位 + 8 座位共用一份」的数据里学出来的，与线上新口径不完全对应，上线神经策略前应按本分支代码重跑 C2（本版本已按新口径重跑，见第 2 节实测）。
