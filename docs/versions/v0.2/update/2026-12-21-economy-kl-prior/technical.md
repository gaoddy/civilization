# 经济动作保守正则：PPO 对行为克隆参考策略 KL

> 状态：已实现；已由 `2026-12-21-build-guide-shaping` 替换为保守类别下限并加入构筑指引势函数
> 代码：`server/crates/ai-train/src/{bridge,trainer,train_recruit,train_full_game,main}.rs`、`server/crates/train-orchestrator/src/{model,stages}.rs`、`train/{model,ppo,worker}.py`、`make/ai.mk`

## 1. 背景

run-20261220-103912 的评测诊断显示经济动作全部失败：学习方刷新 / 出售 / 升时代中位 0，金币利用率 0.45。离线核对行为克隆、单座位构筑、八人完整对局三份权重对演示样本的 argmax 预测：

- 行为克隆：Sell 359 / Reroll 610 / Upgrade 513（样本 10000 条），教师类别占比 Sell 11.6%、Reroll 9.7%、Upgrade 3.5%；
- 单座位构筑：Sell 4 / Reroll 35 / Upgrade 0；
- 八人完整对局：Sell 0 / Reroll 0 / Upgrade 0。

单座位构筑阶段的奖励是单次招募回合的战斗胜负，刷新 / 升时代在该目标下没有即时收益，PPO 在前几百局内把这三类动作压到接近零概率；八人完整对局从构筑权重起跑并混入 30% 单座位构筑批，随后继续把剩余概率压完。改变势函数对这一现象没有区分度：rule / enhanced / learned 三个座位在训练明细里的经济动作数量一致。

## 2. 改动

在单座位构筑与八人完整对局的 PPO 损失里增加可选的行为克隆参考策略动作类别先验：

```
L = L_ppo + 0.5 * L_value - c_entropy * H + kl_coef * KL(q_kind || p_kind)
```

- `p_kind` / `q_kind` 是当前 / 参考策略在每个决策上的 16 类动作边际分布（由层级 softmax 的类别项得到），只用参考策略有概率的类别；反 KL 对参考有概率的类别施加正比于参考概率的回拉梯度，避免正向 KL 在稀有类别概率趋零时梯度消失。
- 只约束动作类别边际，不约束同类候选排序，PPO 仍可改进选牌、出牌目标与站位细节。
- 仅对当前策略求导，参考策略 logits 经过 `stop_gradient`；没有候选的决策不计入均值。
- 模型新增 `bucket_logits(..., temperature)`，供 KL 与行为克隆评估共用同一分桶前向。
- Rust 训练入口新增 `--reference-weights <路径>` 与 `--kl-coef <小数>`；`kl_coef > 0` 时把参考权重写到 `run_dir/reference.safetensors` 并通过握手 `Hello.kl_coef` 告知 Python worker，worker 在启动时加载参考模型。`kl_coef = 0` 关闭，行为与改动前一致。
- 编排器 `RunParams.kl_coef` 默认 `1.0`；`recruit` 与 `full-game` 阶段都传行为克隆阶段的 `deploy.safetensors` 作为参考权重。手工阶段命令通过 `make train-recruit KL_COEF=... REFERENCE_WEIGHTS=...` 或直接 CLI 参数控制。
- `manifest.json` 的 `config`（构筑）/`kl_coef`（完整对局另写入）记录生效值；参考权重只用于损失，不参与采样与评测。

## 3. 影响

- 单座位构筑与八人完整对局每轮 PPO 更新会额外做参考策略前向；采样与评测口径不变。
- 默认开启后 PPO 不再能把行为克隆学到的稀有动作类别压成零概率，但也会约束策略整体漂移幅度；系数是否合适需用小规模探针与全链训练实测确认。
- 旧 run 没有 `kl_coef` 字段时读取默认 1.0；续跑旧 run 会启用参考策略（旧 run 的参考权重取行为克隆阶段产物）。

## 4. 测试与探针

- Python：`train/tests/test_ppo.py` 新增相同参考 KL 为 0、不同参考 KL > 0 且损失只增加 `kl_coef * KL`、`update` 接受参考策略与系数三例；`train/tests/test_protocol.py` 覆盖握手 `kl_coef` 正负值；`ruff`、`ty`、`pytest -q train/tests`（186 条）全部通过。
- Rust：`cargo test -p train-orchestrator` 含新增的 `kl_prior_passes_reference_and_coef`；`cargo test -p ai-train --features train --lib bridge::`（设 `AI_TRAIN_PYTHON`）通过；`cargo check -p ai-train --features train` 与无 feature 编译通过。
- 小规模探针（120 局教师演示 + 2 轮行为克隆，再走 300–400 局单座位构筑）：行为克隆对演示样本的 argmax 类别为 Sell 11 / Reroll 703 / Upgrade 332；无 KL 的构筑 PPO 变为 Sell 68 / Reroll 72 / Upgrade 0；正向 KL 0.05 与反 KL 0.05 下三类仍归零（系数被 PPO 梯度淹没）；反 KL 1.0（全动作分布）与类别边际反 KL 1.0 均可保留经济类别（类别边际 1.0：Reroll 297 / Upgrade 684；回收均回报从无 KL 的 −13.19 改善到 −5.85）。据此定默认系数 1.0，并采用只约束类别边际的版本。
