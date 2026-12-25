# AI 机器人与训练

> 状态：训练栈为 Rust 编排 + Python/MLX 更新，线上推理只用纯 Rust 的 `ai-model`。2026-12-24 起产物根目录为 `train-data/`，共享基座 `base/`，阶段合并为 7 个，评测分级并跨 run 缓存，支持 fan-out 实验组。最新全链 `s11-2026-12-05` 在 2000 种子 × 2 锚点下八人完整对局对启发式优势 +0.539 ±0.097（门槛 ≥ 0.3 且置信区间不跨 0）。神经策略仍是非默认选项。
> 代码：`server/crates/ai-core`、`server/crates/ai-model`、`server/crates/ai-train`、`server/crates/bot-ai`、`make/ai.mk`、`train/`
> 数值来源：历史 run `output/train-data/develop/s11-2026-12-05/`（2026-12-06 完成；旧 `output/ai-runs/` 已改名 `output/train-data/`）。`output/` 是纯缓存，数值随重训变化。

本文只描述当前实现与操作方式：管线、门槛、命令、产物、接入、重训与已知限制。历史实验与已否决方案见 §10 的一句话结论，详细数据在 git 历史中。

## 1. 现状速览

| 项 | 现状 |
| --- | --- |
| 线上默认策略 | 启发式（`BOT_POLICY` 缺省 `heuristic`），不依赖训练产物 |
| 神经策略 | 显式 `BOT_POLICY=neural` 才启用；需要与新卡表匹配的 `deploy.safetensors` |
| `output/models/full-game` | 仍是 `s9-fix-2026-12-01` 的权重（`weights_version = 5`、旧 `catalog_hash`），与当前卡表不一致会被拒绝加载，实际回退启发式；s11 产物尚未接入 |
| 最新全链 | `s11-2026-12-05`：棋盘估值早停于 step 500，行为克隆以 top1 过门槛，单座位构筑胜率 0.785，八人完整对局 8000 局、评测优势 +0.539 ±0.097 |
| 训练默认规模 | 棋盘对 8000 局、教师演示 1000 局、行为克隆 8 epoch、单座位构筑 5000 局、八人完整对局 600 局、评测粗筛 100 种子 → 复筛前 2 个 300 种子 → 验收 2000 种子 × 2 锚点；内置默认势函数 `enhanced,rule`（管理页默认预设 `rule,enhanced,guide`） |
| 已知短板 | 行为克隆 kind 准确率 0.55 未到 70%；完整对局强度在训练早期最高；搜索解码（rerank）明显劣于贪心 |

s11 各阶段实测：

| 阶段 | 指标 | 结果 |
| --- | --- | --- |
| 棋盘估值 | Brier / raw ECE（早停 step） | 0.0273 / 0.0045（step 500） |
| 行为克隆 | 演示条数 / top1 / kind（随机基线） | 1,316,364 / 0.5014 / 0.5539（0.0184） |
| 单座位构筑 | 更新次数 / mean_return / 200 局胜率 | 624 / 2.43 / 0.785 |
| 八人完整对局 | 训练局数 / 进梯度决策 / 训练内平均名次 | 8000 / 3,254,491 / 4.418 |
| 多锚点评测 | 启发式优势 / 平均名次；弱贪心优势 | +0.539 ±0.097 / 4.028；+3.233 |
| 最佳中途快照 | 优势 / 平均名次（约 24% 进度） | +0.831 / 3.773 |

## 2. 训练管线

全链共 7 个阶段：`board-pairs` → `board-value` → `teacher-demos` → `behavior-cloning` → `recruit` → `full-game` → `eval`，由训练编排 crate `server/crates/train-orchestrator` 按阶段表直接驱动；管理平台服务端与命令行 `train-orchestrator` 共用这套编排。行为克隆门槛折进行为克隆收尾（`stages/behavior-cloning.json` 的 `gate`），报告在最终评测收尾生成；`eval` 内含粗筛、复筛与最终验收三段。

前 5 个阶段（`board-pairs` 到 `recruit`）是同一卡表指纹共享的只读基座 `train-data/<catalog_hash>/base/`，显式用 `make base-build`（或管理页「构建基座」）构建，`base/base-meta.json` 记录参数、来源与各阶段产物指纹；分支 run 未勾选的基座阶段默认从 `base/` 取并校验指纹，缺基座时启动前报错。重建时旧基座归档为 `base.old-<YYYYMMDD-HHMMSS>/`，存在未完成 run 时拒绝重建。

| 阶段 | 目标 | 门槛 |
| --- | --- | --- |
| 棋盘估值 | 棋盘强度估值 `s(board, hero)` | 留出棋盘对 Brier ≤ 0.25、校准后 ECE ≤ 0.03 |
| 行为克隆 | 用启发式教师演示热启动策略，保留棋盘估值的主干与价值头 | 无独立门槛；`kind ≥ 70%` 或 `top1 ≥ 3 × 随机基线`，都不满足时跳过、从棋盘估值初始化 |
| 单座位构筑 | 招募决策策略 | 对冻结棋盘分布胜率 ≥ 55% |
| 八人完整对局 | 8 人自博弈 + 联盟 | 2000 留出种子上平均名次比启发式锚点好 ≥ 0.3，95% 置信区间不跨 0 |
| 房间服务复核 | 在 `GameTask` 真实驱动路径上复测 | 与八人完整对局同口径 |

**棋盘估值**：`ai-board-pairs` 默认 8000 局（每局平均 20 对，约 160K 对）。棋盘对与教师演示的英雄按局种子从启用英雄里抽取 8 个不重复分配，覆盖全部启用英雄（`sim::assign_heroes` 固定前 8 个只作模拟器确定性基线）。棋盘对按采样回合（5/10/15/20）分桶、桶内洗牌后同回合两两配对，观测写入样本真实 `turn`；标签只比较同回合棋盘，不被回合差主导。配对前先把样本归一到持久化形态（卡、金色与当前攻血），标签、观测与续跑还原同一口径。训练步数上限 20,000，按 20% 分层 held-out 每 500 步评估、patience 5 早停，AdamW `weight_decay = 0.001`，lr 0.0003。`board-value.json` 记录 `early_stopped`、`best_step` 与 `final_held_out_loss`。温度校准只用于概率报告：held-out 按奇偶下标切成拟合/测量两半，拟合半求温度 `T`，门槛看 `calibration.measure.calibrated.ece`（`calibration.gate = 0.03`），`manifest.json` 顶层的 `brier`/`ece` 是 `T = 1` 的原始口径。

**行为克隆**：教师演示按 `DEMO_SHARD_EPISODES`（默认 250 局）分片写 `demos-<n>.bin`，格式 v2 为不压缩列式布局（`obs`、候选累计偏移、`chosen`、候选特征与五个索引数组分块存），Python 用 `mmap` 零拷贝读取。每条决策约 12.5 KB，1000 局约 15.3 GiB，单片约 3.8 GiB。默认 8 epoch、batch 512，20% 决策作验证集，每 2 epoch 评估、patience 5 早停。`behavior-cloning.json` 记录 `kind_accuracy`、`top1_accuracy`、`random_baseline` 与早停信息。

**单座位构筑**：默认 5000 局、每块 8 局，评测 200 局（种子从 `1_000_000` 起）。同一份策略快照内按块累计到 `min_update_decisions`（默认 512）才提交一次；manifest 记录 `rounds`、`updates`、`skipped_updates`、`trained_decisions`。

对手池 `--distribution` 默认 2000：从 pairs 两侧取去重棋盘，按采样回合（5/10/15/20）分桶洗牌后轮转抽取，各回合比例接近均匀；每局对手由该局 RNG 抽样，不再按 `episode_index % len` 轮换。英雄取启用英雄列表，默认每 `heroes.len()` 局为一轮，轮内每个英雄恰好出现一次、轮间按 seed 洗牌，训练次数只差 0/1；`--hero-mode random` 回到每局独立抽样，仅作对照；构筑混训同样只从启用英雄里抽样。

按英雄统计：训练按英雄记局数写 manifest 的 `hero_counts` 与 `hero_episodes_per_hero`；评测按学习座位英雄拆分写 `eval_holdout.by_hero` / `eval_train.by_hero`（每英雄 `games`、`win_rate`、`mean_margin`），用于发现长尾英雄与采样偏斜。

`--holdout-ratio`（默认 0.20）按确定性洗牌切出 holdout 棋盘，训练只用 train 池；评测同时报 `eval_holdout`、`eval_train` 与 `gap`，holdout 不足 200 个棋盘时直接报错。`--no-split` 回到单池。

`--snapshot-every` / `--eval-every` 按局数保存 `run/snapshots/<局数>/` 并在 holdout 上评测，结果写该目录 `eval.json` 与 manifest 的 `eval_curve`；训练终点也会补一个评测点，最优快照复制为 `recruit/deploy.safetensors`，manifest 记 `best_episodes` 与 `final_holdout_win_rate`。一次 4000 局训练即可给出 1000/2000/4000 的曲线。

奖励默认用真实战斗胜负（`--reward-mode combat`）：构筑结束后直接模拟战斗，胜 +1、负 −1。`--combat-samples K` 对同一棋盘模拟 K 场取平均降方差（默认 1）；`--reward-shape margin` 把奖励改为 `0.8×胜负 + 0.2×存活差/7`（默认 `binary`）。`--reward-mode value` 用棋盘估值价值头输出的胜负概率差，策略会利用估值偏差，真实胜率随更新次数下降——674 卡表 2000 局、249 次更新后从起点 0.66 掉到 0.10，同一配置改用战斗胜负为 0.72，因此只保留作对照。

`--self-play-boards <路径>` 把 `self-play-boards` 子命令生成的棋盘混入对手池：该子命令用指定权重跑完整对局，按 5/10/15/20 回合采样各座位棋盘写 JSONL，让对手分布随当前策略变化。

`--resume` 让各阶段从已有进度/检查点续跑：`board-pairs` 复用已完成批次、`train-board-value` 与 `train-behavior-cloning` 从 `checkpoint.safetensors` 与 `progress.json` 续训、`train-recruit`/`train-full-game` 补剩余局数、`eval` 跳过 `eval-progress.json` 里已完成的检查点；没有进度记录时报错，不静默从头开始。

`--config <路径>` 用 JSON 文件给出上述实验参数（`distribution`、`holdout_ratio`、`snapshot_every`、`eval_every`、`combat_samples`、`reward_shape`、`lr`、`entropy` 等），命令行显式参数优先；生效配置写入 manifest 的 `config`。`scripts/ai_compare_runs.py` 读取多个 run 的 manifest 与曲线，输出对比表。

棋盘对数据 schema 升到 4：观测写入样本真实 `turn`，配对按采样回合分桶且只在同回合内两两配对；旧 pairs 文件会被拒绝，需重跑 `make ai-board-pairs` 与棋盘估值阶段。

**八人完整对局**：默认 600 局，每批 8 局，混入 `recruit_mix` 比例的单座位构筑批。训练采样温度 `sample_temperature`（默认 1.0）可按 `softmax(logits / T)` 缩放 logits；采样、PPO 的 log-prob 与 worker 的 `logp_new`/熵共用同一温度，重要性采样不失真。2026-12-14 的 200 局对照显示 T=0.5 会把训练分布也推向「每回合结束」的退化模式（评测 heuristic 优势 −2.29 → −3.51），所以默认保持 1.0，温度只作实验开关。退化发生在「买牌」动作上：同一权重采样时每局买 14.9 张、argmax 只买 2.2 张（`ends` 计数显示 argmax 每回合都直接结束）。根因是奖励信号不足以让策略的模式学会买牌，不是单纯的解码口径问题。

快照与检查点按**局数**记账：默认每总局数 1/4 写一份联盟快照到 `full-game/snapshots/<局数>/`，检查点跟随同一间隔；`--snapshot-every` / `--checkpoint-every` 可显式覆盖。旧实现按更新次数记账，200 局的短链只有 9 次更新，`snapshot_every=20` 永远命中不了，导致没有中途快照可选。

**检查点策略**：强度在训练早期最高，PPO 更新累积会让策略持续退化。2026-12-22/23 短程验证（`kl_coef=0.03`、`shaping=enhanced,rule,guide`，复用前序阶段与 recruit）对比：600 局（约 25 次更新）最佳快照 168 局评测优势 +2.03、终点 +1.65；1200 局（约 50 次更新）最佳 312 局 +2.17、终点降到 +0.11；3000 局（约 125 次更新）最佳仅 +0.38、终点 −0.30，且经济动作与金币利用率诊断失败；`kl_coef` 提到 0.1/0.3 时最佳快照与 0.03 持平、终点退化更重（+0.59/+0.45）。因此默认局数从 3000 降到 600，行为克隆默认轮数从 20 降到 10；评测分三级：全部中途快照与训练终点先用 `eval_coarse_seeds`（默认 100）种子 `heuristic` 粗筛，取平均名次前 `eval_top_k`（默认 2）个用 `eval_screen_seeds`（默认 300）种子复筛，最优复制到 `full-game/best/deploy.safetensors`，再用 best 跑 `seeds`（默认 2000）× `anchors` 验收；三级结果写进 `full-game/eval.json`（顶层为最终验收，`tiers` 记录粗筛与复筛）。每个检查点评测结果按权重内容哈希、种子、锚点、解码、座位策略与格式版本写入 `train-data/<hash>/eval-cache/<key>.json` 跨 run 复用（纯缓存，可删除）。部署同样使用 `full-game/best/deploy.safetensors`。

## 3. 观测、动作与模型

`OBS_DIM = 567`、`SCHEMA_VERSION = 7`、`WEIGHTS_VERSION = 7`。`NeuralPolicy::load` 校验 `weights_version` 与 `catalog_hash`，不匹配直接拒绝并回退启发式。观测布局变化必须同时递增 `SCHEMA_VERSION` 与 `WEIGHTS_VERSION` 并重训。

观测内容：框头（座位、回合、阶段、英雄、玩法掩码、血量、金币、时代）、商店/手牌/棋盘槽位、其余 7 人与本人见过的最近棋盘（`History`，按观察者分份、槽位是对手座位）、商店可购买性（引擎 affordance 口径）、棋盘关键词 17 位 multi-hot 与 `breed`/`assemble`/`armor` 层数、英雄与随从主动技能剩余次数与可用性、发现候选卡索引与目标待选候选数、本回合对手座位。

输入归一化：卡/英雄/技能索引按 `(index + 1) / divisor` 写出（分母 512 / 64 / 512），缺失为 0；玩法掩码为 13 位 one-hot；位置类候选按最大合法下标 6 归一化，发现/进化按「实际候选数 − 1」归一化；技能剩余次数上限 2、关键词层数 3、目标待选上限 23。

动作空间：15 种动作（含 `PickHero`）。`legal_actions` 只枚举推进状态的动作——解冻与「放弃目标」不进候选，冻结只枚举会改变冻结标记的槽位（可逆空操作会让策略在两个状态间无限切换）。`ai-train` 的 `DECISIONS_PER_TURN = 40` 是训练兜底上限，评测与房间复核用 200 次上限并到限回退启发式。

动作头层级归一化：`kind_logit[k] − LSE(本批出现的类别) + group_logit[i] − LSE(同类候选)`，与「先选类别再选组内」的联合分布严格相等，训练与推理共用（Python→Rust 对照夹具 rtol 1e-4、atol 1e-5）。整批评分英雄时走独立 `hero_head.*`，其余走 `cand.*`。

网络结构（v3）：主干 512×4（`trunk.*`）、价值头（`value.*`）、候选打分头（`cand.*`：4 张嵌入 + 42 维候选特征 + 主干拼成 token）、1 层 4 头自注意力（pre-norm + 残差、无 FFN）、两层动作头（`kind.*` + `group.0/.1`）、独立 `hero_head.*`，三张嵌入表（`card.emb` / `hero.emb` / `skill.emb`，宽度 32）。结构由权重形状反推，调用方不另配。

数值与成本约束：

- 站位（`Rearrange`）、刷新这类零成本可逆动作保留在候选里（真实战略动作），训练采样侧（构筑与完整对局同口径）与离线评测（`eval_full`、`eval`）共用同一道防护：每回合最多 `MAX_REARRANGE_PER_TURN = 5` 次站位，并按结果棋盘行为键去掉同批重复与已访问结果（`ai_core::rearrange::prepare_candidates`），避免贪心解码在「换过去再换回来」的无进展站位之间空转；线上 `bot-ai` 神经解码（贪心与搜索）同样经 `RearrangeGuard` 过滤候选，由房间服务按座位、按回合维护已用次数与已访问结果棋盘（`GameTask::drive_bots`）。
- 学习者每个非 `End` 决策扣 `STEP_COST = 0.0005`（构筑与完整对局同口径），只进训练奖励，推理侧无配套。
- `Weights::save` / `Weights::load` 拒绝非有限值；训练中逐决策校验观测、logit 与价值，逐更新校验权重；掩码 log-softmax 先减最大值再算 logsumexp，避免 f32 溢出。
- 权重按（目录，卡表指纹）进程级共享加载，替换权重文件需重启进程。

## 4. 训练算法要点

- **PPO**：GAE 优势 + 整批归一化、策略裁剪 0.2、价值裁剪 0.2、学习率余弦退火、熵系数 0.01 → 0 线性退火；AdamW 状态跨更新保留。退火进度按已完成局数 / 总计划局数（`episodes / 总计划局数`）计算，不按优化器步数：单批决策超过 worker 容量时会被切块成多个优化步，按名义步数做分母会让学习率在训练后段提前到下限并长期停住。
- **每座位策略配置**：`FullGameConfig.seat_strategies: SeatStrategyConfig`（CLI `--seat-strategy <座位>=<策略[,策略...]>` 可重复，编排器参数 `run-meta.json` 的 `params.seat_strategies`）按座位覆盖完整对局策略；一个座位可写单个固定策略，也可写多个候选按（局种子、局序号、座位）确定性抽取。支持 `current`（当前策略，入 batch）、`league`（联盟 PFSP 抽样）、`heuristic`、`weak_greedy`、`random`。编排器 `RunParams` 默认显式配置 8 个座位（`0=current`..`2=current`、`3=heuristic`、`4=league`..`7=league`），管理页默认预设提交同一组值。配置覆盖全部 8 个座位，显式配置优先：可以把多个座位配成 `current` 让同一局多个座位同时学习，也可以把某座位配成非当前策略使其轮到默认 `current` 座位时也不学习；本局没有任何座位受当前策略控制时报错。未配置的座位保持默认安排：`shaping` 列表长度 N 个 `current` 座位按局轮换（第 `e` 局第 `k` 个是座位 `(e + k) mod 8`），`heuristic_seats` 个未配置的非 `current` 座位固定启发式，其余座位走联盟 PFSP。逐局统计与明细 `learner` 角色取主学习者：默认 `current` 座位里编号最小的受控座位。逐局明细的座位角色按本局策略记：`current` 座位记 `learner`，`heuristic` / `weak_greedy` / `random` / `league` 各记同名角色（`league` 座位抽到当前策略时仍记 `league`）。轮次统计里学习方取本局全部受控座位、对手取其余座位，`rank_advantage` 与 `opponent_rank_spread` 按此口径计算。
- **评测按座位策略**：`eval` 子命令沿用同一 `--seat-strategy`（最终评测与快照评选阶段由编排器透传 `params.seat_strategies`）：`current` 为被评测权重（可有多个座位同局为学习者），`heuristic`/`weak_greedy`/`random` 为对应对手，`league` 50% 抽当前权重、其余均匀取联盟锚点池（无权重锚点时回落当前权重），未配置任何座位策略时默认每局 3 个学习者座位 + 5 个本轮锚点座位（`--learners K` 调整，`1` 复现历史的 1 学习者 + 7 锚点口径）；有按座位配置时未配置座位保持「1 个轮换学习者 + 本轮锚点」，`--learners` 不生效；某局没有学习者座位时报错。报告里 `placements` 为该局所有学习者座位名次均值（`f32`），`win_rate`/`top4_rate`/`placement_distribution` 按各学习者座位各自名次计数；明细中学习者座位角色为 `learner`，其余按实际策略记角色。
- **全座位采样**：同一局里由当前策略控制的座位（学习者 + 联盟抽到 `Current` 的座位）全部入 batch；每条座位轨迹独立算 GAE 与 λ-回报后并入本轮批次，整批统一归一化后一次 `train_step`。
- **混训**：每批按 `recruit_mix` 选一种环境，整批同一环境。单座位构筑局每回合奖励是 `σ(己方估值) − σ(对手估值)`（落在 `[-1, 1]`），与八人完整对局的 `[0, 1]` 名次奖励同尺度。
- **PFSP 联盟**：当前策略固定 50%，其余按对每个对手的历史胜率高斯加权（σ = 0.25、下限 5%），从快照池（容量 32）与锚点集合抽样；胜率按快照 id 记账，淘汰时清理。
- **经济动作类别下限（行为先验）**：八人完整对局 PPO 可选在损失里加经济动作类别（出售 / 刷新 / 升时代）的保守铰链式下限惩罚：每个决策上取参考策略类别概率 `q_kind`，下限 `floor = min(q_kind, max(0.005, 0.05 * q_kind))`（参考有概率时至少保留 0.5% 绝对概率或 5% 参考概率，但不超过参考自身概率）；当前类别边际概率 `p_kind < floor` 时按 `(q_kind + 0.005) * log(floor / p_kind)` 计惩罚，高于下限时该项为 0；只约束这三类，不限制买牌、出牌、结束回合与同类候选排序。参考权重路径由 `--reference-weights` 给出，训练入口写到 `run_dir/reference.safetensors`，握手 `Hello.kl_coef` 非零时 Python worker 加载它；`kl_coef = 0` 关闭。编排器 `RunParams.kl_coef` 默认 `0.03`，只对 `full-game` 阶段传行为克隆阶段 `deploy.safetensors` 作参考；`recruit` 不传，避免单座位战斗奖励下强制经济动作。`manifest.json` 的 `kl_coef` 记录生效值，`metrics.jsonl` 的 `kind_floor` 记录每轮下限惩罚值。
- **势函数塑形**：每个受控座位的训练奖励加 `γΦ(s') − Φ(s)`，终局塑形恒 0。`--shaping` 接受逗号分隔的势函数列表（`learned|rule|enhanced|guide`，可重复），列表长度即默认 `current` 座位数，每个 `current` 座位固定用一个；内置默认 `enhanced,rule,learned`（3 个 `current` 座位）。没有按座位配置时每个默认 `current` 座位固定用第 `k` 个势函数，8 局里每个座位把每个势函数各用一遍；有显式 `--seat-strategy` 时未配置座位保持既有安排（1 个轮换 `current`），势函数列表不改变默认座位数。显式配置里为 `current` 的座位按座位号升序先取，默认 `current` 座位按轮换偏移取，联盟抽到当前策略的座位按座位号升序取，超过个数时循环。`enhanced`（增强规则型）：`Φ = 0.50·棋盘均值 + 0.15·手牌正价值均值 + 0.15·可购商店正价值均值 + 0.10·时代商店等级期望 − 0.10·闲置金币`，时代商店等级期望 = `config.shop_weights[era]` 对星级 1..=7 的加权平均 `/ 7`（升时代不重抽当前商店也会抬高该势，给「花金币换未来更高星级商店」一个即时正向势差），闲置金币 = `(gold/10) × (1 − clamp(手牌+商店, 0, 1))`，用于奖励刷新找效果牌与消耗闲置金币。`rule` 为棋盘槽价值均值，仅作对照；`learned` 取价值头读数再过 `tanh`，只用于消融对照（S14 消融里学习型 20 次更新内崩坏，优势 +0.41 后掉到 −3，规则型同期 +1.49）。`guide`（构筑指引型，`Φ ∈ [0, 1]`）读取 `--build-guide <路径>` 指定的构筑指引 JSON：对每条核心组合计算棋盘已有核心随从覆盖率 × 时代就绪度 `min(1, 当前时代 / 核心最高等级)`，取各核心最大值，至少命中一张核心随从才计分；随从等级来自卡表 `level`，用来体现「先升时代解锁高星核心」的进度。构筑指引由 `python -m train.build_guide`（或 `make ai-build-guide`）从逐局明细挖掘：统计未截断对局名次 ≤ top_n 的终局棋盘，按卡牌集合做频繁项集挖掘（最少支持度、最多 4–6 张、按平均名次与支持度排序并做 Jaccard 去重），输出带 `catalog_hash`、每条核心随从 `card_id` + `level`、支持度、平均名次与吃鸡率的 JSON；训练加载时校验卡表指纹与随从牌存在性。编排器 `RunParams.build_guide` 为仓库根相对或绝对路径，只在 `full-game` 阶段透传，`shaping` 含 `guide` 且未配置构筑指引时拒绝。各口径的 `Φ` 都落在 `[-1, 1]`，与终局名次奖励 `[0, 1]` 同量级。管理页启动表单的「势函数（shaping）」为多选芯片（四项可选，管理页默认预设选中 `rule`、`enhanced`、`guide`，并预填「构筑指引路径」`output/ai-guides/build-guide.json`；后端 `RunParams` 内置默认仍为 `enhanced,rule,learned`，不强制要求构筑指引），选「构筑指引型」时在同一阶段卡片填写「构筑指引路径」，提交为 `params.build_guide`），保存于 `run-meta.json` 的 `params.shaping`（数组；旧 run 的单个字符串仍可读）。训练产物 `manifest.json` 的 `shaping` 写生效列表，`coverage` 记录各策略与各势函数的座位局数与受控座位局数，训练结束时打印一行覆盖统计。`make train-full-game` 不传 `SHAPING` 时不带 `--shaping`，交给内置默认。
- **GRPO 开关**：`--objective grpo` 用同一开局里当前策略控制的座位轨迹成组，优势取 `(回报 − 组均值) / 组标准差`，价值目标改蒙特卡洛回报；组内只有一条轨迹时退回 GAE。默认 `ppo`。
- **并行采样确定性**：一批内每局由 `std::thread::scope` 分给 `min(可用核数, 本批局数)` 个 worker；联盟抽样与对手解析固定在主线程；每局随机流为 `seed ^ episode_index`，合并按局序。结果与线程数、调度顺序无关（`parallel_sampling_is_thread_count_invariant` 对比 1/4 线程逐位一致）。
- **数据与评测阶段并行**：棋盘对生成（`board_pairs`）、教师演示导出（`teacher`）与单座位构筑评测（`eval_recruit`）同样按样本分片（`% threads`）并行，各片自建环境、主线程按样本序合并，结果与线程数无关（`generate_pairs_is_thread_count_invariant`、`export_is_thread_count_invariant`、`eval_recruit_is_thread_count_invariant` 各对比 1/N 线程逐字段/逐字节一致）。
- **训练种子池** `0..100_000`，与评测种子（`1_000_000` 起）不相交；开训前校验，重叠直接报错。

## 5. 评测口径

`make ai-eval` 的口径即验收口径（编排队列的最终评测只评 `full-game/best/deploy.safetensors`，best 缺失时回落到训练终点）：默认每局 3 个学习者座位 + 5 个锚点座位（`--learner-seats` 小于 3 时学习者座位数随轮换范围取较小值）、贪心解码、学习者座位按种子下标轮换（可用 `--seat-strategy` 按座位覆盖，或 `--learners 1` 复现历史的 1 学习者 + 7 锚点口径）。座位数变化后 `mean_placement`、`anchor_mean` 与 `advantage` 的口径随之变化，历史 eval 数值不再直接可比；报告平均名次、锚点平均名次、按局配对的名次优势（`anchor_mean − mean_placement`）及 95% 置信区间、`placement_distribution`、`decisions` 与 `rearrange_decisions`，每个检查点另写逐种子 `placements`、`era_arrivals` 与 `max_era_games`。单局超过 `max_steps_per_game` 记为截断，跳过并计数。评测的候选在打分前经过与训练相同的站位防护（每回合 `MAX_REARRANGE_PER_TURN` 次 + 结果棋盘去重），否则训练从未见过的重复站位会让贪心解码每回合撞到 200 次决策看门狗；线上解码接入同一份防护。

- 锚点自 2026-12-01 起与线上同口径：选英雄、被拒意图带 `blocked` 重规划、每回合 200 决策上限。旧口径（映射失败直接结束回合）会让锚点约 10% 的决策提前回合结束，高估神经策略；旧数值不可与当前口径比较。`room-review ANCHORS=offline` 仅为复现旧口径保留。
- 评测结果与线程数、调度顺序无关；同一次评测的多个检查点共享种子与座位轮换，可按位置配对比较。
- **搜索解码不可用**：线上真实锚点下 `rerank(top_k=2)` 比贪心差约 1 个名次（4.6975 → 5.6715），决策数少约 30%，表现为「不买、不升、草草结束回合」；结束回合罚项斜率太小，要到 2 左右才能追平，等于禁止结束回合。原因是价值头系统性看低行动后的状态。价值头标定前，神经策略显式使用 `BOT_SEARCH=off`；room-service 的 `BOT_SEARCH` 未设置时也默认 `off`，重排只在显式设置时启用。run-20261214-160606 复核：同一检查点 greedy −2.29 ±0.34、rerank −3.20 ±0.39，rerank 仍更差。
- **对照解码**：`ai-train eval --compare-decode rerank` 会在主解码之外再跑一套解码，结果写进 `eval.json` 的 `alternate`（不写逐局明细），用于上线前比较 greedy 与 rerank；默认不跑，评测耗时不变。可选 `greedy|sample|rerank|puct`。
- **采样解码**：`ai-train eval --decode sample --sample-temperature F`（`F` 默认 `1.0`）按 `softmax(logits / F)` 采样而不是 argmax，用于观察训练分布里的尾部动作（如刷新/出售/升时代）在评测中的表现；`--compare-decode sample` 可作 `alternate` 对照。选英雄阶段仍走贪心，保证两种解码同一英雄开局、按局配对可比；采样随机流由局种子派生，同种子同配置逐字段可复现。验收口径仍默认贪心，`eval.json` 的 `decode.sample_temperature` 记录本次温度（非采样解码为 `null`）。
- **房间复核一致性**：`make room-review` 与离线评测同种子集逐局名次一致（历史 2000 局 100%），按线上真实锚点运行；s11 尚未做房间复核。

## 6. 命令与参数

```bash
# 环境与检查
make ai-python-setup     # 按 train/uv.lock 安装 Python 环境到 output/ai-venv
make ai-python-check     # ruff + ty + pytest
make ai-build-guide INPUTS="train-data/<指纹>/<run>/full-game/train-games.jsonl train-data/<指纹>/<run>/full-game/eval-games.jsonl" OUT=output/ai-guides/build-guide.json
                         # 挖掘最强棋盘组合构筑指引（带随从等级），供 --shaping ...,guide --build-guide 使用
make ai-test             # ai-core / ai-model / ai-train 测试（--features train）
make ai-check            # Rust format + clippy（--features train，警告即错误）

# 数据、演示与分阶段训练
make ai-board-pairs      # 生成棋盘对
make ai-relations        # 生成商店协同关系表（默认 5000 局）
make train-board-value   # 训练估值网络并校准
make ai-teacher-demos    # 启发式教师演示（分片写 demos-<n>.bin）
make train-behavior-cloning  # 行为克隆热启动
make train-recruit       # 单座位构筑（RESUME=1 续训 / CLEAN=1 重跑）
make train-full-game     # 八人自博弈混训（RESUME / CLEAN 同上）
make base-build          # 构建本卡表指纹共享基座（FROM_RUN=<run_id> 提升已有 run，NO_ARCHIVE=1 跳过归档）
make ai-eval             # 评测并挑最佳检查点
make ai-value-diagnostic # 价值头诊断：固定种子贪心对局，输出尺度/排序结论
make room-review         # 房间服务真实驱动路径复核

# 训练管理（启动、监控、停止、续跑与报告）
make admin-build           # 构建 admin-server、admin-app 与执行管理者 train-orchestrator
make admin-server-run      # 本机启动管理平台服务端（默认 127.0.0.1:8790）
make supervisor-run        # 前台启动执行管理者（默认 127.0.0.1:8791；客户端会按需自动拉起）
make train-orchestrator-run CONFIG=<参数 JSON>  # 命令行向执行管理者提交训练，提交后立即返回
make train-orchestrator-run CONFIG=<组配置 JSON>  # 实际入口：train-orchestrator experiment --config <组配置 JSON> 提交 fan-out 实验组
make admin-app-run         # 启动 macOS 客户端
make admin-check           # admin/ workspace 的格式、clippy 与测试

# 扫描与分析
make ai-sweep            # 串行跑 train/configs/*.toml，汇总 summary.tsv
make ai-curves RUN=<run-id|metrics.jsonl|运行目录>
make ai-profile          # 固定 20 次更新的分段计时
make ai-bench            # release 微基准，stdout 一行 JSON
```

| 变量 | 默认 | 作用 |
| --- | --- | --- |
| `AI_MODELS` | `../output/models`（相对 `server/`） | 分阶段训练产物根目录 |
| `RUN_ID` | 空（自动生成） | 管理页启动时的子目录名，落在 `train-data/<卡表指纹>/<RUN_ID>/`（`train-data/` 已加入 `.gitignore`） |
| `SEED` | `0` | 各阶段随机种子 |
| `GAMES` | `8000` | 棋盘对局数 |
| `STEPS` | 空（棋盘估值默认 `20000`） | 棋盘估值训练步数 |
| `RELATION_GAMES` | `5000` | `ai-relations` 的自博弈局数 |
| `DEMO_EPISODES` | `1000` | 编排队列的教师演示局数 |
| `DEMO_SHARD_EPISODES` | `250` | 演示单片局数 |
| `BEHAVIOR_CLONING_EPOCHS` | `8` | 行为克隆轮数（验证集早停可提前结束） |
| `BEHAVIOR_CLONING_MAX_DEMOS_MB` | 空（Python 缺省 8192） | 单片演示大小上限 |
| `EPISODES` | 单座位构筑 `5000` / 八人完整对局 `600` | 本次对局数 |
| `RECRUIT_EPISODES` / `FULL_GAME_EPISODES` | 空 | 分别覆盖两个阶段的局数 |
| `BATCH_EPISODES` | `8` | 每次 PPO 更新采集的局数 |
| `RECRUIT_EVAL_SEEDS` | `200` | 单座位构筑评测局数 |
| `REWARD_MODE` | 空（`combat`） | 单座位构筑奖励口径：`combat` 真实战斗胜负 / `value` 估值价值头（仅对照，会被策略利用） |
| `SNAPSHOT_EVAL_SEEDS` | `100` | 单座位构筑快照/曲线评测种子数（`--snapshot-eval-seeds`）；完整对局评测分级见正文 |
| `SEEDS` | `2000` | `ai-eval` 种子数（`room-review` 默认 200，用同名变量区分） |
| `ANCHOR` | 空（只跑启发式） | 评测锚点，逗号分隔；`AI_ALL_ANCHOR` 缺省 `heuristic,weak` |
| `DIR` / `RUN` | 空 | `ai-eval` 的目录或运行目录 |
| `DECODE` / `TOP_K` / `SIMS` / `END_TURN_PENALTY` | `greedy` / `2` / `64` / `0` | 评测解码方式（`greedy`、`sample`、`rerank`、`puct`） |
| `COMPARE_DECODE` | 空（不跑） | 评测对照解码，结果写 `eval.json` 的 `alternate` |
| `SAMPLE_TEMPERATURE` | `1.0` | 八人完整对局训练采样温度（小于 1 会放大退化模式，仅实验用）；评测 `DECODE=sample` 时也作为采样温度 |
| `SNAPSHOT_EVERY` / `CHECKPOINT_EVERY` | `0`（按总局数四等分） | 联盟快照 / 检查点间隔（局） |
| `SAMPLE_THREADS` | 空（自动） | 并行采样线程数 |
| `AI_FEATURES` | `train` | 训练相关 cargo feature |
| `ABLATE_FEATURES` | 空（关） | `on` 时把新增特征整组置零，贯穿数据/演示/训练/评测 |
| `SHAPING` | 空（内置默认 `enhanced,rule,learned`） | 势函数列表，逗号分隔；几种就开几个 `current` 座位各用一个：`enhanced`（增强规则型）/ `rule` / `learned` / `guide`（需配 `BUILD_GUIDE`） |
| `BUILD_GUIDE` | 空 | 手工阶段命令的构筑指引 JSON 路径；编排器 `full-game` 从 `RunParams.build_guide` 透传 |
| `REFERENCE_WEIGHTS` / `KL_COEF` | 空 / 空（关闭） | 手工阶段命令可选的行为克隆参考权重与类别下限系数；编排器只在 `full-game` 自动传行为克隆产物，默认系数 0.03 |
| `MAX_REARRANGE` | `5` | 完整对局训练采样、离线评测与线上解码的站位预算（构筑阶段固定用默认值） |
| `HEURISTIC_SEATS` | `1` | 把 N 个非 `current` 座位固定为启发式；默认保留 1 个外部锚点防止自博弈整体漂移，设 `0` 可关闭 |
| `OBJECTIVE` | `ppo` | `ppo` / `grpo` |
| `RESUME` / `CLEAN` | 空 | 续训 / 删 `run/` 重跑 |
| `AI_PROFILE_BATCH` / `ITERS` | `2` / `10000` | 分段计时每轮局数 / 微基准迭代数 |
| `MODEL_DIR` / `SEEDS` / `SEED_BASE` / `THREADS` / `ANCHORS` / `LEARNERS` | `output/models/full-game` / `200` / `1_000_000` / 自动 / `full` / `3` | `room-review` 参数；`LEARNERS` 是每局神经策略座位数 |

价值头诊断（`make ai-value-diagnostic DIR=<权重目录> SEEDS=200 ANCHOR=heuristic`）只跑贪心对局，记录学习者每步 `V(s)` 与最终名次回报，报告 Pearson/Spearman、仿射标定系数与分箱校准误差，默认写 `output/value-diagnostic.json`。它不参与验收门槛：`Spearman` 接近 0 说明排序失效，应先重训 critic；排序正常但 `slope` 远离 1 或 `intercept` 远离 0 说明尺度偏差，仿射标定即可。诊断只覆盖状态级校准，不评估动作级反事实排序。

阶段依赖固定：棋盘估值的 `pairs.jsonl` 与 `deploy.safetensors` 是行为克隆与单座位构筑的输入；行为克隆的产物作为单座位构筑初始化；单座位构筑的产物是八人完整对局的演员初始化（缺失时允许随机初始化，仅冒烟用）。

搜索教师（`ai-train search-teacher`，仅 `train` feature）用束搜索生成演示：默认 `--beam 4`、`--lookahead 2`、`--samples 8`、`--opponents 4`，单局内存随 beam × 采样 × 前瞻急剧上升，满参 400 局在 64 GiB 机器上 RSS 约 33 GB。长任务必须用 `--shard-episodes N` 每 N 局落一片 `demos-<n>.bin` 并释放该片决策，再用 `--threads` 限制并发线程；进程中途被杀只丢当前片。降参到 beam 2 / 前瞻 1 / 采样 4 / 对手 3 时单局约 8 秒、峰值约 1.2 GB。

训练代码全部在 `train` feature 后：`cargo test --workspace` 与 `make lint` 默认不编译；`make check` 中 `test` 与 `ai-test` 串行执行（两者用不同 feature 构建同一测试二进制）。合并队列的 `server` 模块验证用 `make server-test-if-changed`：按改动 crate 选择测试包，只跑受影响 crate 与其依赖方，无服务端改动时跳过；AI crate 自身测试不参与合并门禁，改动 AI crate 时只测试依赖它的非 AI crate。

### 训练管理

训练编排位于 `server/crates/train-orchestrator`：run 目录与阶段表、启动/停止/续跑、子进程、统计报告、`catalog` 指纹与**训练任务执行管理**都在该 crate。编排 crate 提供常驻执行管理者 `train-orchestrator serve`（默认监听 `127.0.0.1:8791`，端点 `output/admin/supervisor.json`，单实例锁 `output/admin/supervisor.lock`，日志 `output/logs/admin/supervisor.log`）与命令行二进制 `train-orchestrator`（`serve`、`run --config <参数 JSON> [--repo-root]`、`resume --run-id <RUN_ID> [--mode restart-stage|continue-stage] [--repo-root]`，`make train-orchestrator-run CONFIG=<路径>` 为封装）。

- **执行责任**：所有训练操作（启动、停止、续跑、删除、进度、日志、报告、复用候选）由执行管理者独占并通过与旧 `admin-server` 相同的训练 REST 接口对外提供；阶段串联的推进任务运行在执行管理者进程内，独立于 `admin-server`、管理端客户端与命令行提交进程，任意客户端退出都不影响训练从第一阶段走到终态。
- **自动拉起**：`admin-server` 与命令行在发现执行管理者未运行（端点缺失、PID 不在或健康检查失败）时，以独立会话拉起本仓库的 `server/target/release/train-orchestrator serve`，最多等 5 秒就绪；二进制缺失时报错提示先执行 `make admin-build`。同一仓库只允许一个实例（`flock`），并发启动以先取得锁的实例为准。
- **启动恢复**：执行管理者启动、开始对外服务前扫描当前卡表指纹下未完成的 run（不含已失败或已取消）：阶段仍在运行且 `run-meta.json` 的 PID 存活时接续监控该进程，退出后产物齐全则收尾并继续后续阶段，产物不全则补跑；进程已退出或阶段未开始则自动按阶段内续跑恢复，缺少可续训进度时回落为重跑本阶段。恢复动作写执行管理者日志与对应 run 日志边界行（`=== 自动恢复：… ===`）。状态仍为 `running` 的实验组同步恢复驱动：全部臂已终态时收尾为 `completed`，否则重新占用实验组、按原顺序继续未完成臂（已有 run 目录的臂接续/补跑，尚未提交的臂按公共参数与覆盖重新提交），避免旧驱动随进程退出后组内剩余臂停摆。执行管理者自身被停止时不终止训练子进程，下次启动按上述流程接上。
- **`admin-server` 与命令行分工**：`admin-server` 只保留 `GET /api/health`、`/api/cards*`、`/api/skills*` 与认证，训练路由（`/api/runs*`、`/api/reuse-options`）按原方法、路径、查询与请求体转发给执行管理者并原样返回状态码与响应体；命令行 `run`/`resume` 与 `admin-server run --config` 提交给执行管理者后立即返回，不等待终态。
- `admin-server` 阶段卡片开关、复用来源、参数、续跑模式与「快速诊断」预设逻辑均不变，全部由执行管理者的编排逻辑处理。

服务端 `admin/target/release/admin-server serve --repo-root <仓库根>` 监听 `127.0.0.1:8790`（`--bind` 可改；非回环地址必须显式给 `--token` 或 `ADMIN_TOKEN`）。首次启动生成 32 位令牌写 `output/admin/token`（0600），并写 `output/admin/endpoint.json`（端口、token、PID）；同一状态目录只允许一个实例。客户端 `admin-app` 默认连本机：地址为回环时未填令牌就读 `endpoint.json`，连接失败且开启自动拉起时会启动 `admin-server serve`；远程地址只连接、不拉起。执行管理者默认沿用同一令牌文件，端点令牌单独记录在 `supervisor.json`。

接口统一要求 `Authorization: Bearer <token>`，写操作另要求 `Content-Type: application/json`：`GET /api/health`、`GET/POST /api/runs`、`GET/DELETE /api/runs/{id}`、`POST /api/runs/{id}/stop|resume`、`GET /api/runs/{id}/report?source=eval|train&role=`、`GET /api/runs/{id}/log?tail=`、`GET /api/runs/{id}/games|heroes|champions|champion-stats|card-stats|economy`。错误体固定为 `{"error": code, "message": ...}`。

卡牌与技能接口与训练接口同级：`GET /api/cards`、`GET /api/cards/{id}`、`GET /api/cards/{id}/face`、`GET /api/skills`、`GET /api/skills/{id}`。卡牌索引支持 `q`、`card_type`、`era`、`subtype`、`taxon`、`level`、`scientist`、`in_shop_pool` 与 `play`；技能索引支持 `q`、`keyword` 与 `cost`；响应带 `version` 与 `locale`，未知 id 返回 `404`。卡面从 `CIVILIZATION_CARD_FACE_DIR` 或仓库内 `client/assets/common/cards/faces` 读取，未配置时返回 `404`。

run 目录新增 `run-meta.json` 与 `stages/<key>.json`；评测与训练逐局明细写 `full-game/eval-games.jsonl` 与 `full-game/train-games.jsonl`，报告接口按明细聚合英雄名次、冠军阵容、随从统计与座位经济，并生成 `<run>/report.md`。报告页对局曲线（平均名次、前四率、第一名率）来自当前数据源的逐局明细：按对局序号分成至多 20 桶求均值，按座位角色拆曲线，角色筛选只保留所选角色；训练源按 `episode_index` 排序，评测源按明细中的对局顺序。报告另含训练指标曲线（熵、学习率、梯度），读 `full-game/run/metrics.jsonl`（训练指标与训练明细表同一 `full-game` 目录，复用完整对局时取旧 run），横轴取 `round`（缺失时取 `step`），`role` 为空、不随角色筛选变化。`report.md` 的「最强棋盘组合」按冠军终局棋盘的随从组合（`card_id` + 金色）归并，按最高战力（全部随从攻击与生命之和）降序输出前 20 组，给出出现次数、平均战力、常用英雄与最高战力代表随从；随从标签带等级（星级，来自卡表 `level`）；管理页报告页同口径展示该节。座位经济含买/卖/刷新/升时代/技能，以及新增的 `ends`、`freezes`、`unfreezes`：定位「不买牌」是结束回合太快还是被冻结等动作挤占。`report.md` 的统计表统一输出最小/中位/最大/平均，英雄名次按座位角色（学习方/启发式/联盟/锚点）拆表展示；并自动带「诊断」一节：训练健康、经济动作、金币利用率、时代推进、数值异常、后期退化与验收优势。训练健康的跳过更新只作为详情展示、不单独判注意；数值异常同时扫描 `train-games.jsonl` 与 `eval-games.jsonl`，全座位最大攻击超过 1,000,000 判注意。旧 run 没有这些文件，只读展示且不支持续跑。

**默认预设**：管理页「启动训练」抽屉「参数」分组的「默认」预设把参数设为棋盘对 8000、演示 1000（分片 250）、行为克隆 10 轮、构筑 5000、完整对局 600、最终评测 2000 种子、快照评测 300、锚点 `heuristic,weak`，并默认启用 `rule,enhanced,guide` 势函数与 `output/ai-guides/build-guide.json` 构筑指引路径（后端 `RunParams` 默认值同为 10 轮与 600 局，势函数内置默认仍 `enhanced,rule,learned`）。启用构筑指引势函数前先 `make ai-build-guide` 生成指引文件，否则完整对局阶段启动前报错。

**快速诊断预设**：管理页「启动训练」抽屉「参数」分组的「快速诊断」把参数缩到棋盘对 4000、演示 800（分片 200）、行为克隆 8 轮、构筑 1000、完整对局 768、最终评测 100、快照评测 50（沿用当前势函数选择；默认带构筑指引型时需先有指引文件或手动取消）。它用最小代价跑完整链，只验证流程是否跑通与是否塌缩，不替代 2000 种子的验收评测，也不用于判定策略形态。压缩依据 run-20261217-154646 实测：行为克隆 `val_accuracy` 前 8 轮拿走大部分收益（0.4254 → 0.4310，20 轮 0.4432）且未触发早停；完整对局快照 768 局最佳（+1.81），1128 局已退化到 −0.96、1500 局 −3.06，再多局数只重复展示塌缩。

**快速诊断的适用边界**（run-20261214-160606 探针结论，`output/ai-runs/develop/run-20261214-160606/handoff-context.md`）：快速诊断的产物**上限就很低**。行为克隆 5 轮时 `val_accuracy` 仍在上升（0.459 → 0.472，未触发早停），是被轮次上限截断的；recruit 500 局也只有默认的 1/10。PPO 拿到的起点本身就是弱策略，200 局只够 9–32 次更新，不足以纠正，只能把策略推向「结束回合」这个不需要经济信号的低能态。实测同一套 200 局 PPO：从 12-13 基线 recruit 权重建模得 +0.25 ±0.29、argmax 场均买牌 35.1、空场 0/400；从快速诊断的 recruit 起跑得 −2.29 ±0.34、argmax 买牌 2.2、空场 43%。因此：

- 快速诊断只能看**是否塌缩与流程是否跑通**，不能用来判断 argmax 行为、经济动作或不升时代这类策略形态问题——这些结论在弱起点下会把规模不足误判成机制缺陷。
- 要判定策略形态，按默认预设规模启动（演示 1000 局 × 10 轮、pairs 8000、recruit 5000、PPO 600 局 + 构筑指引 + `kl_coef 0.03`），不要用快速诊断的弱起点；或用基线 recruit 权重起跑 200 局作探针口径（已能分辨 0.3 级优势差异）。
- 「50% 空场」「不升时代」这类诊断在快速诊断下命中率高，别据此改奖励或解码。

探针口径（只改一个变量：PPO 起点换成 12-13 基线 recruit 权重，200 局 + 同一评测）已验证可分辨 0.3 级优势差异：基线 `deploy.safetensors` 重评 +0.39 ±0.30、训练出的探针策略 +0.25 ±0.29、弱上游 run −2.29 ±0.34。

**深度分析报告**：`python3 scripts/ai_run_report.py train-data/<卡表指纹>/<run>` 直接读原始产物生成 `<run>/report-deep.md`，内容含阶段耗时、训练动态、最终评测、快照评选、训练/评测画像与自动诊断，不依赖 admin-server；`--out` 可改输出路径。

## 7. 产物与日志

`output/` 是纯缓存，可整体删除；真源是卡表与训练代码。

```
output/models/board-value/pairs.jsonl            # 棋盘对（含 catalog_hash）
output/models/board-value/deploy.safetensors     # 棋盘估值网络
output/models/board-value/manifest.json          # schema、weights_version、catalog_hash、结构参数、指标
output/models/recruit/{deploy.safetensors,manifest.json,eval.json,run/}
output/models/full-game/{deploy.safetensors,manifest.json,eval.json,run/,snapshots/}
output/models/full-game/best/deploy.safetensors  # 快照评选出的最佳检查点（由编排队列写出）
output/models/demos.bin                          # 单阶段教师演示（全链为 demos-<n>.bin 分片）
```

管理平台训练产物落在仓库根的 `train-data/<卡表指纹>/`：共享基座 `base/`（`base-meta.json`、`stages/`、`board-value/`、`demos-*.bin`、`behavior-cloning/`、`recruit/`），分支 run `<run_id>/`（`run-meta.json`、`stages/`、`full-game/` 含 `snapshots/`、`screen-eval/`、`best/`、`report.md` 与 `report-deep.md`），跨 run 评测缓存 `eval-cache/<key>.json`，实验组记录 `experiments/<group_id>.json`；保留名 `base`、`eval-cache`、`experiments`、`guides` 不出现在 run 列表且不可用作 run_id。`ai-sweep` 写 `output/train-data/<分支>/sweep-<时间戳>/`，`ai-curves` 写 `output/ai-curves/<分支>/`，`ai-profile` 用 `output/ai-profile/`。

`run/checkpoint.safetensors` 含 `model.*` 与 `optimizer.*`，供 `--resume`；metadata 的 `episodes_done` 记录存档时的已完成局数（旧检查点没有该键）。`run/progress.json` 记录已完成局数与更新次数，续训据此只补剩余局数，退火按已完成局数 / 总计划局数自然续上。`deploy.safetensors` 是推理布局（无前缀），两者不混用。

日志：`output/logs/<分支>/<run>.log`（执行管理者；旧 run 回退 `ai-all-<run>.log`）、`output/logs/admin/supervisor.log`（执行管理者自身与自动恢复）、`ai_profile.log`、`ai_bench.log`、`room_review.json`。

## 8. 线上接入与回退

| 变量 | 默认 | 取值 |
| --- | --- | --- |
| `BOT_POLICY` | `heuristic` | `heuristic` / `neural` |
| `BOT_MODEL_DIR` | `output/models/full-game` | 含 `deploy.safetensors` 的目录 |
| `BOT_SEARCH` | `rerank`（仅 `neural` 时） | `off` / `rerank` / `puct`；价值头标定前应显式设 `off` |
| `BOT_SEARCH_TOP_K` / `BOT_SEARCH_SIMS` / `BOT_SEARCH_END_TURN_PENALTY` | `2` / `64` / `0` | 搜索解码参数 |

部署侧：`server/Dockerfile` 在 `output/models/full-game` 存在时把它打进镜像 `/models/full-game`（构建参数 `BOT_MODEL_DIR` 可改源目录），目录缺失时构建不失败、镜像不含权重；`deploy/helm/values.dev.yaml` 的 `bot.policy=neural` / `bot.modelDir` 渲染为对应环境变量；`values.prod.yaml` 未设置 `bot`，生产保持启发式。

接入步骤：

```bash
mkdir -p output/models/full-game
cp train-data/<卡表指纹>/<run>/full-game/{deploy.safetensors,manifest.json} output/models/full-game/
make room-review MODEL_DIR=$PWD/output/models/full-game SEEDS=2000
BOT_POLICY=neural BOT_MODEL_DIR=output/models/full-game make dev-bots
```

回退规则：加载失败（目录/权重缺失、形状或嵌入条目数与卡表不符、`catalog_hash` 不一致）→ 记录日志回退启发式；神经策略拒绝决策 → 单次回退启发式；启发式也返回 `None`（已出局）→ 该机器人本回合停手。`BOT_POLICY=heuristic` 始终可用，不依赖 Python、MLX 或任何训练产物。

`NeuralPolicy::plan` 是纯函数：同一状态与权重给出同一意图，不读时钟。`History` 在 `GameTask` 侧按座位维护，并在真实配对结算前写入双方战前棋盘（幽灵战跳过），与训练环境同一位置。

## 9. 重训流程

训练全链由训练任务执行管理者推进：`make admin-server-run` 起本机管理服务，`make admin-app-run` 起 macOS 客户端，客户端在管理页选择 RUN_ID 与各阶段参数后启动；命令行用 `make train-orchestrator-run CONFIG=<参数 JSON>` 提交。提交后执行管理者 `train-orchestrator serve` 按阶段表直接执行 `ai-train` 并推进到终态，每阶段结束写 `stages/<key>.json`；`admin-server` 与命令行只作为客户端，退出不影响训练。运行中阶段的进度由详情接口即时计算：教师演示按 `demos-*.bin` 分片计数，其余阶段从日志尾部最后一条对应标签的进度行解析。服务端在每个阶段启动与结束时向日志追加 `=== 阶段 中文名（key）开始/结束 时间 ===` 边界行。训练子命令统一打印进度行 `进度[阶段标签]：已完成/总数 单位（说明）`（如 `进度[单座位构筑]：1552/5000 局（更新 194，均回报 +0.12）`、`进度[八人完整对局]：1200/3000 局（更新 150，名次 4.2，…）`、`进度[评测]：200/2000 局（锚点 heuristic）`）；Python 阶段（棋盘估值、行为克隆）每行 `flush=True`，避免重定向到文件时缓冲不落盘。日志仍写 `output/logs/<分支>/<run>.log`。停止向训练进程组发 `SIGTERM`，10 秒未退出再 `SIGKILL`；同一时间只允许一个活动 run（跨所有卡表指纹），同一 RUN_ID 不允许并发。删除 run（`DELETE /api/runs/{id}`）移除 run 目录与 `run-meta.json` 记录的日志文件；运行中或启动中返回 `409 already_running`，产物仍被其他 run 当复用来源时返回 `409 conflict` 并列出引用方，需先删引用方。

断点续跑按阶段进行：服务端读 `run-meta.json` 与全部 `stages/*.json`，找到第一个未完成或产物校验失败的阶段，从该阶段开始，已完成阶段的产物不动。续跑模式两档：

- **重跑本阶段**（默认）：清空该阶段及其后的运行目录与明细，从阶段起点重跑。
- **阶段内续训**：保留该阶段目录并给阶段命令加 `--resume`，只补剩余工作；其后阶段照常清理。全部 7 个阶段都支持：棋盘对按批次（每批 1000 局，`board-value/pairs-batches/` + `pairs-progress.json`）跳过已完成批次；棋盘估值与行为克隆按检查点（`checkpoint.safetensors`、`best.safetensors`、`progress.json`）恢复模型/优化器与早停状态；教师演示跳过已有 `demos-*.bin` 分片；单座位构筑与八人完整对局按 `run/checkpoint.safetensors` + `run/progress.json` 补剩余局数；分级评测按各段 `eval-progress.json`（粗筛在 `snapshots/`、复筛在 `screen-eval/`、验收在 `full-game/`）跳过已评检查点并合并 `eval.json`，未完成检查点的明细行在重评前清除。缺少对应进度记录时返回参数错误并要求改用重跑。

模式在创建 run 时选择并存 `run-meta.json` 的 `params.resume_mode`；手动续跑可按次覆盖，不写回。全部阶段完成时续跑只提示「无需重启」。`admin-server` 与命令行退出不影响训练继续推进；执行管理者自身被停止时训练子进程继续运行，下次启动自动按运行时状态恢复并接续（阶段内续跑，没有可续进度时重跑本阶段）。

启动时用阶段卡片开关选择本次执行的阶段：表单是七张阶段卡片，默认全开，每张卡片内只放该阶段用到的参数；停用阶段记为 `skipped`，备注「未选择执行」，不启动子进程。被启用阶段依赖的停用基座阶段默认从本指纹基座 `base/` 取（校验 `base-meta.json` 与产物指纹），缺基座时启动前报错；非基座上游仍需在旧数据列表选来源。启用执行与使用旧数据互斥。完整对局初始化来源由 `full_game_init` 指定（`recruit` 默认 / `behavior-cloning` / `board-value`；R4 跳过单座位构筑时用 `behavior-cloning`），`kl_coef > 0` 仍需行为克隆参考权重；无行为克隆时门槛直接选棋盘估值初始化（R5）。选择存 `run-meta.json` 的 `params.stages`，续跑沿用启动时的选择，跳过阶段保持跳过；旧 run 没有该字段时按复用字段推导。方案见[训练可执行阶段选择](../../versions/v0.2/update/2026-12-15-train-stage-selection/technical.md)。

按阶段复用已有产物：阶段卡片停用后，从「旧数据」列表里选一份旧产物（棋盘对、棋盘估值、教师演示、行为克隆、单座位构筑、八人完整对局六个产物阶段）；候选由服务端按当前卡表指纹维护，只能从列表选，不能手填路径。停用阶段记为 `skipped`，备注写明复用路径，下游命令参数引用旧 run 路径，不复制文件。混合部分复用时其余阶段照常执行；复用完整对局时分级评测仍写新 run 的 `full-game/`，训练指标与训练明细读旧 run。参数存 `run-meta.json` 的 `params.reuse`，启动与续跑前校验来源文件，缺失返回参数错误。复用来源必须位于当前卡表指纹目录 `train-data/<当前卡表指纹>/` 下，且来源产物（`pairs.jsonl` 头部、`manifest.json`、`demos-*.bin` 元数据、`behavior-cloning.json`）的 `catalog_hash` 与当前卡表一致；不一致或缺少指纹直接返回参数错误。续跑同样要求 run 的卡表指纹与当前卡表一致。接口 `GET /api/reuse-options` 返回当前卡表指纹下各阶段的候选（`run_id`、创建时间、产物路径），按创建时间倒序；同一份产物被多个 run 引用时只保留产物所在的 run。方案见[训练产物按阶段复用](../../versions/v0.2/update/2026-12-15-train-artifact-reuse/technical.md)、[训练产物目录按卡表指纹分层](../../versions/v0.2/update/2026-12-15-train-catalog-fingerprint/technical.md)与[启动训练改为单一阶段列表](../../versions/v0.2/update/2026-12-15-train-stage-list/technical.md)。

1. **卡表或规则变化**：`catalog_hash` 必变，旧棋盘对、演示、权重全部作废；从 `make ai-board-pairs` 起跑，或在管理页启动一个新 run。旧 `run/checkpoint.safetensors` 不要 `RESUME=1`，先 `CLEAN=1`。跨 run 热启动（`--pairs` / `--board-value` / `--recruit` 复用上一轮产物）在 `catalog_hash` 不一致时会被拒绝。
2. **只改训练代码或超参**：卡表未变时可复用上一轮 `pairs.jsonl` 与部署权重做热启动，省掉棋盘估值与单座位构筑：

   ```bash
   make train-full-game AI_MODELS=$PWD/output/train-data/develop/<新 run> \
       PAIRS=$PWD/output/train-data/develop/<上一轮>/board-value/pairs.jsonl \
       BOARD_VALUE=$PWD/output/train-data/develop/<上一轮>/board-value \
       RECRUIT=$PWD/output/train-data/develop/<上一轮>/recruit
   make ai-eval DIR=$PWD/output/train-data/develop/<新 run>/full-game SEEDS=2000 ANCHOR=heuristic,weak
   ```

3. **续训**：单座位构筑每轮用固定 LR/熵；八人完整对局退火按已完成局数 / 总计划局数计算，续训时 `episodes` 从进度记录恢复，与不中断路径在同一局数处得到同一进度。续训的起始局数以检查点 metadata 的 `episodes_done` 为准并与 `run/progress.json` 对齐：进度领先检查点（检查点之后训练过的批次不在已恢复状态里）时回退到检查点局数补跑中间差额，检查点领先进度时以检查点为准不重跑；旧检查点没有该元数据时按进度记录的已完成局数续训。没有进度记录时报错，旧运行目录用重跑本阶段。换计划（如改 `EPISODES`）需新起运行目录。续训不恢复联盟快照池，联赛从锚点重新累积。
4. **版本递增**：观测布局变化同时递增 `ai_core::SCHEMA_VERSION` 与 `ai_model::WEIGHTS_VERSION`；只改权重格式递增 `WEIGHTS_VERSION`。加载端按版本与 `catalog_hash` 拒绝。
5. **检查点选择**：只看固定种子集上的评测指标，不看训练损失或训练内胜率；优先看 `full-game/best/` 与快照对比。
6. **验收对照**：新 run 只有在同口径（同种子集、同锚点、同解码）上不劣于当前基线时才值得替换 `output/models/full-game`。当前同口径基线是 s11：启发式优势 +0.539 ±0.097、平均名次 4.028。
7. **接入后复核**：`make room-review` 与离线评测逐局对比，确认一致后再切 `BOT_POLICY=neural`。

## 9.1 基座共享与 fan-out 实验组（2026-12-24）

- **基座**：`make base-build` 依次执行 `board-pairs` 到 `recruit` 五个基座阶段写入 `train-data/<hash>/base/`，写 `base-meta.json`（`catalog_hash`、`created_at`、`source`、`params`、各阶段产物指纹）。`FROM_RUN=<run_id>` 从已完成 run 硬链接（失败回退复制）提升，来源参数与默认预设不同需 `CONFIRM=1`；重建遇未完成 run 拒绝，旧基座归档 `base.old-*`（`NO_ARCHIVE=1` 跳过）。管理页训练页展示基座状态、参数、指纹与归档，可触发构建与删除归档（仍被 run 引用时拒绝）。
- **实验组**：`POST /api/experiments`（命令行 `train-orchestrator experiment --config <组配置 JSON>`）提交 `{group_id?, common, arms:[{label?, overrides}]}`；公共参数合并默认预设，未指定 `stages` 时默认 `["full-game","eval"]`；启动前全臂校验，任一无效整体拒绝。按提交顺序串行创建子 run，单臂失败记 `failed` 不阻塞后续臂；成员 `run-meta.json` 记 `experiment_group`；记录写 `train-data/<hash>/experiments/<group_id>.json`（`base_fingerprint`、`common`、各臂 `run_id`/`label`/`overrides`/`status`/`advantage`/`ci`/`mean_placement`/`best_snapshot` 与统一 `eval` 口径）。`POST /api/experiments/{id}/retry` 只重跑失败臂。管理页「启动实验组」按行提交多臂，训练页展示按优势降序的对比表并标注验收门槛（优势 ≥ +0.3 且 95% 置信区间不跨 0）。
- **R4 / R5**：代码已支持跳过单座位构筑（`full_game_init=behavior-cloning`）与跳过行为克隆（门槛退回棋盘估值、`kl_coef=0`），`recruit_mix` 可覆盖。真实对照实验（多训练种子、300 种子粗筛 + 2000×`heuristic,weak` 验收）待跑，结论未定。

## 10. 已知限制与后续方向

- **行为克隆质量**：kind 准确率 0.55 未到 70%，靠 top1 过门槛；BC 起点本身很弱（同口径 −3.06），强化学习是主要增益来源。用搜索教师提升 BC 的对照实验失败（略差于主线），不再投入。
- **训练强度不单调**：完整对局全程优势 0.43–0.83 震荡、最佳在约 24% 进度处，已用「缩短默认局数 + 快照评选」缓解；根本原因未查明（联赛/熵底/价值头都可能）。
- **搜索解码不可用**：`rerank` 明显劣于贪心，根因是价值头对回合中状态系统性低估；修复方向是价值头标定（回合中状态的训练样本与目标）。线上 `BOT_SEARCH` 缺省仍是 `rerank`，神经策略必须显式 `off`。
- **无可用神经权重**：`output/models` 里是旧卡表的 s9-fix 权重，被 `catalog_hash` 校验拒绝；s11 产物未经房间复核，尚未接入。
- **后续规划**：迁移到单台 DGX Spark 的调研与技术方案见 `docs/requirements/ai-train-dgx-spark.md` 与 `docs/versions/v0.2/update/2026-12-05-ai-train-dgx-spark/technical.md`。
- **已否决方向（一句话）**：特征整组置零的实验只有方向意义、未据此改产品；棋盘槽位自注意力对照未达合入判据，保持 MLP 主干；「加大结束回合罚项」更差，已放弃；「给解码加站位限流」早先实测更差，2026-12-25 复评时训练已加入结果棋盘去重，评测侧按训练同口径过滤后 a1 权重优势 +2.22 → +2.87、耗时降约 6 倍，改为训练、离线评测与线上解码统一启用（见 [bugfix](../../versions/v0.2/bugfix/2026-12-25-eval-rearrange-loop/bugfix.md)）。

## 11. 卡牌协同关系与商店策略

商店刷新的「最相关」策略读取 `server/data/current/relations.json`：卡牌-卡牌与卡牌-英雄的两级关系，取值 `0..10`。关系表由 `ai-train relations` 用当前卡表跑启发式自博弈统计，不依赖神经权重，因此卡表变化后可以直接重生。

**生成口径**（`make ai-relations`，默认 5000 局、seed 0）：

- 每局按最终名次加权（第 1 名 8，第 8 名 1），统计每名玩家最终棋盘内的卡牌两两共现、每张卡与英雄的共现，以及单卡/英雄/总权重。
- 共现强度用平滑提升度 `(共现 + 1) × 总权重 / ((单卡 + 1) × (另一侧 + 1))`；只保留 `> 1` 的关系，单卡与英雄权重低于 20、关系另一端低于 5 的不进表。
- 每一行按提升度降序、id 升序稳定排序，行内分档：前 10% 为 `10`，最低为 `1`，无正相关为 `0`。卡牌-卡牌查询取双向最大值。

**规则引擎接入**：`Catalog::set_relations` 在加载期校验 id 与 `0..10`；`GameConfig.shop_strategy` 选择策略，缺省 `most_relevant`。`roll_player` 仍先用 `shop_weights` 定星级，再在合格随从中筛相关性为 `10` 的子集；子集为空时回到全部候选，子集非空时先按原「随从 / 效果牌」数量比例决定类别——随从只在子集里抽，效果牌仍在全部效果牌里抽，保持原商店比例。关系表为空时行为与 `random` 完全一致。训练栈通过 `Catalog::from_json` 构造目录、不加载关系表，因此训练与评测的商店分布与测试夹具保持不变；关系表只影响房间服务与 `sim::embedded_catalog`，`sim` 的确定性基线已按新分布重定。

**数据校验**：`scripts/validate_relations.py` 比对 `catalog_hash`（卡牌、英雄、全部技能 id 的 FNV-1a）并检查所有 id；已接入 `make data-check`。卡表或技能表变化后必须重跑 `make ai-relations`，否则校验失败。

**限制**：统计口径用最终棋盘作为玩家构筑的代理，受启发式打法与最终阵容数量限制；关系是统计关联，不是因果协同。分档是行内相对排名，因此 `10` 表示「该卡关系集合中的最高一档」，不表示绝对强度。

## 相关文档

- [技术现状索引](../README.md)
- [房间服务与联网](room-service/README.md)
- [DGX Spark 训练需求](../../requirements/ai-train-dgx-spark.md)
