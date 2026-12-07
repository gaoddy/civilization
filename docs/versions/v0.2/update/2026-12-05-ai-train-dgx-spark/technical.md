待确认

# AI 训练迁移到单台 NVIDIA DGX Spark 技术方案

状态：待确认
关联需求：[R-ENG-SRV-062 AI 训练迁移到单台 NVIDIA DGX Spark](../../../../requirements/ai-train-dgx-spark.md)

## 1. 边界

- 改 `train/`：依赖、模型、优化器、检查点、数值基线与静态检查。
- 不改 `server/crates/ai-core` 的观测与动作编码、`ai-model` 的权重格式与推理、`ai-train` 的采样、编排与评测逻辑。golden 的来源标记与断言随数值基线更新（`ai-train/src/golden.rs`、`ai-model/tests/golden.rs`）。
- 不改 `deploy.safetensors` 的张量名、形状、dtype 与 metadata 约定。
- 不引入多机分布式训练；整链在单台 Spark 上运行。

## 2. 现状

| 组件 | 现状 | 迁移影响 |
| --- | --- | --- |
| 训练编排 `server/crates/ai-train` | 采样、批次拼装、联盟、退火与评测；参数更新委托 Python | 不变 |
| 参数更新 `train/` | Python 3.13 + MLX 0.32.5，UDS 控制协议与共享内存批次 | 替换为 PyTorch + CUDA |
| 推理 `server/crates/ai-model` | 纯 Rust，读取 `deploy.safetensors`，不依赖 ML 运行时 | 不变 |
| 检查点 | safetensors，`model.*` / `optimizer.*`，优化器状态为 MLX AdamW 状态树 | 结构与旧检查点不兼容 |
| 传输 | `run/batch.bin` 共享内存三缓冲 + Unix domain socket | 不变 |
| 环境 | `make ai-python-setup` 用 uv 装到 `output/ai-venv` | 不变 |
| 运行入口 | `make/ai.mk` 的训练目标 | 不变 |

规模与路径事实：

- `train/*.py` 共约 5800 行；19 个文件引用 MLX，其中 8 个在 `train/tests/`、1 个为根目录对照脚本、10 个为核心库与工具。
- Rust 通过 `bridge::python_interpreter()` 取 `output/ai-venv/bin/python`，可用 `AI_TRAIN_PYTHON` 覆盖；该路径在 Linux 下同样成立。
- 训练检查点只给 Python 训练栈续训；推理产物 `deploy.safetensors` 张量名不带前缀，两者不混用。
- 截至 2026-12-08：`train/` 仍使用 MLX；没有运行中的训练进程；`s12-2026-12-07` 以 `chain.failed` 结束；`s14-2026-12-08` 只有棋盘估值、行为克隆与演示分片，已按定夺放弃。

硬件与工具链事实：

- DGX Spark：GB10 Grace Blackwell，20 核 ARM，128 GB LPDDR5X 统一内存，273 GB/s，CUDA 13.0。
- 当前开发机：M1 Max，64 GB。
- `https://download.pytorch.org/whl/cu130` 已提供 `cp313` + `manylinux_2_28_aarch64` 的 PyTorch 轮子（2.9.0–2.14.1），Python 3.13.12 不需降级。

## 3. 目标环境

- 训练机为 DGX OS（Ubuntu），CUDA 13.0 驱动可用；`uv` 与 `rustup` 可安装 aarch64 Linux 工具链。
- Python 版本沿用 `train/.python-version` 的 3.13.12，由 uv 提供。
- `train/pyproject.toml` 依赖固定为：`torch==2.14.1`、`safetensors==0.8.0`、`numpy==2.5.5`；移除 `mlx`。
- PyTorch 使用 cu130 索引；macOS 测试机从 PyPI 安装同版本 PyTorch，跑 CPU/MPS。
- 重新生成 `train/uv.lock`，同一锁文件覆盖 `linux-aarch64` 与 `darwin-arm64`；已用 `uv lock` 验证可生成双源锁文件。
- cu130 索引对 `cp313` + `manylinux_2_28_aarch64` 提供 `2.9.0`–`2.14.1`。`2.13.0` 起的 aarch64 轮子架构为 `8.0/9.0/10.0/11.0/12.0`，不含 GB10 的 `12.1`，且 release 轮子不带 PTX；`2.9.x` 的 cu130 列表带 `12.0+PTX`。CUDA 二进制兼容规则允许 `sm_120` cubin 在 `12.1` 上执行，是否可用以 Spark 实机验证为准。
- Spark 到位后先跑 CUDA 最小验证：`torch.cuda.is_available()`、`torch.cuda.get_device_name(0)`、一次矩阵乘与一次 `nn.Linear` 前向+反向。失败时改用 `torch==2.9.1`。

`train/pyproject.toml` 的索引与来源配置：

```toml
[[tool.uv.index]]
name = "pytorch-cu130"
url = "https://download.pytorch.org/whl/cu130"
explicit = true

[tool.uv.sources]
torch = [{ index = "pytorch-cu130", marker = "sys_platform == 'linux'" }]
```

## 4. 迁移方案

### 4.1 模型层 `train/model.py`

- `mlx.nn.Module`、`Linear`、`LayerNorm` 替换为 `torch.nn` 对应类型，`__call__` 改为 `forward`。
- 参数命名保持与 `ai-model` 的 safetensors 布局一致：嵌入表继续用 `card.emb`、`hero.emb`、`skill.emb` 作为参数名，不使用 `nn.Embedding` 默认的 `weight`；其余 `trunk.<i>.weight|bias`、`cand.0.*`、`attn.{ln,q,k,v,o}.*`、`kind.*`、`group.<i>.*`、`value.<i>.*`、`hero_head.<i>.*` 不变。
- 前向数学逐段保留；多头切分用 `view(count, heads, head_dim).transpose(0, 1)`，与现有 reshape + transpose 等价。
- 读写改用 `state_dict`；写出 `deploy.safetensors` 时仍为无前缀、`f32`、与 Rust 一致的形状。

### 4.2 检查点 `train/checkpoint.py`

- 保留 safetensors 容器与 `model.` / `optimizer.` 前缀，保留 `step` 与版本 metadata。
- 优化器状态按参数名展平为 `optimizer.<name>.exp_avg`、`optimizer.<name>.exp_avg_sq`、`optimizer.<name>.step`。
- 旧 MLX 检查点不能续训；迁移后第一次训练从 `deploy.safetensors` 或空权重开始。

### 4.3 训练循环

涉及 `train/ppo.py`、`train/behavior_cloning.py`、`train/board_value.py`、`train/control_ranking.py`、`train/board_attention.py`：

- `value_and_grad` 替换为 `loss.backward()` + `optimizer.step()` + `optimizer.zero_grad()`。
- 移除 `mx.eval` 的懒执行语义；计时字段 `python_forward_us` / `python_backward_us` / `python_optimizer_us` 改用 `torch.cuda.Event` 或 `torch.cuda.synchronize()` 采集，口径写在实现处。
- `mx.take_along_axis` 改为 `torch.gather`；`logsumexp`、`softmax`、`mean` 使用 PyTorch 同名算子。
- 关闭 TF32：`torch.backends.cuda.matmul.allow_tf32 = False`、`torch.backends.cudnn.allow_tf32 = False`，保持与 Rust `f32` 对照的容差。
- 随机种子由 `mx.random.seed(0)` 改为 `torch.manual_seed(0)`；Rust 侧随机流不变。
- 设备选择按 `cuda > mps > cpu`，训练机走 CUDA，Mac 测试机走 MPS 或 CPU。

### 4.4 传输层 `train/worker.py`

- UDS 控制协议与共享内存批次读取逻辑不变。
- 批次由 `numpy` 转 `torch.from_numpy(...).to(device)`；不再构造 `mx.array`。
- 续训回填由 `mlx.utils.tree_unflatten` 改为 `load_state_dict(strict=True)`。

### 4.5 数值基线

- `train/gen_golden.py` 的 `producer` 改为 `torch`，重新生成并提交 `server/crates/ai-model/tests/golden/expected.json`。
- `server/crates/ai-model/tests/golden.rs` 的 `producer` 断言与 `ai-train/src/golden.rs` 的字段注释同步改为 `"torch"`。
- `train/test_layernorm_parity.py` 用 `torch.nn.LayerNorm` 与 Rust 实现对照，容差沿用 `1e-5`，先在 CPU 上确认。
- `train/model.py` 的前向对照测试同步改为 PyTorch 输出。
- 单算子实测（torch 2.14.1 对 MLX 0.32.5）：LayerNorm、掩码 log-softmax、softmax/熵、take/gather、512×512 matmul 的最大绝对差均不超过 `1.9e-6`，低于 golden 容差的 `1e-5` 绝对项。完整前向的累计误差以 §5.2 对照为准。

## 5. 不变量与验收

### 5.1 不变量

- `deploy.safetensors` 张量名、形状与 `f32` dtype 与 `ai-model::Weights` 一致，嵌入表条目数 metadata 不变。
- Rust 采样、环境步进、联盟、评测与随机流不变。
- `SCHEMA_VERSION` 与 `WEIGHTS_VERSION` 不变。

### 5.2 验收命令与门槛

| 阶段 | 命令 | 通过标准 |
| --- | --- | --- |
| Spark CUDA | 实机最小脚本 | `torch.cuda.is_available()` 为真；矩阵乘与 `nn.Linear` 前向+反向成功 |
| 环境 | `make ai-python-setup`、`make ai-python-check` | 退出码 0 |
| Rust 训练测试 | `make ai-test` | 退出码 0 |
| 数值对照 | `train/test_layernorm_parity.py`、golden 对照 | LayerNorm `max_diff < 1e-5`；golden 对照通过 |
| 性能基线 | `make ai-profile`（Spark 与 Mac） | 记录 `python_forward/backward/optimizer` 与采样分段；Python 更新不成为主要耗时项 |
| 全链冒烟 | `make ai-all RUN_ID=spark-smoke GAMES=50 DEMO_EPISODES=20 RECRUIT_EPISODES=50 FULL_GAME_EPISODES=50 SEEDS=50` | 全阶段完成，产物齐全 |
| 指标对比 | 冒烟 run 与 Mac 基线同口径 | 棋盘估值 loss、BC 门槛、构筑胜率与八人名次同量级 |
| 正式全链 | `make ai-all RUN_ID=<id>` | 全阶段完成，`report.md` 生成 |

## 6. 实施顺序

1. Spark 到位后先跑 CUDA 最小验证（见 §3）；通过后按 `torch==2.14.1` 继续，失败改用 `2.9.1`。
2. 记录当前 Mac 基线（各阶段耗时与评测指标），沿用 `s11-2026-12-05` 与 `s12-2026-12-07` 的已有产物，不重跑。
3. 更新 `train/pyproject.toml` 与 `train/uv.lock`，移除 MLX，加入 PyTorch。
4. 移植 `train/model.py` 与 `train/checkpoint.py`，先通过 golden 与 LayerNorm 对照。
5. 移植 `train/ppo.py`、`behavior_cloning.py`、`board_value.py`、`control_ranking.py`、`board_attention.py` 与 `worker.py`，通过各自单测。
6. 在 Spark 上执行环境、Rust 训练测试与全链冒烟，与 Mac 基线对比。
7. 执行正式全链，产物留 Spark，只回传 `deploy.safetensors` 与 `report.md`。
8. 回写 `docs/current/technical/ai-bot-training.md`、`AGENTS.md` 与版本技术基线。

## 7. 运维与产物回传

- 仓库同步：Spark 上 `git clone` 仓库（`.git` 约 1 GB，tracked 文件 383 MB，无 Git LFS）并检出任务分支；安装 `uv`、`rustup`、`tmux` 与 C/C++ 构建工具。
- 热启动输入（可选）：`board-value/` 666 MB、`recruit/` 729 MB、`pairs.jsonl` 96 MB；演示分片 `demos-*.bin` 约 15.3 GB 只留在 Spark。
- 回传：`deploy.safetensors`（13 MB）、`manifest.json` 与 `report.md`，用 `rsync` 或 `scp`；完整 run 目录不回传。
- 日志写 Spark 的 `output/logs/<分支>/`；全链用 `make ai-chain` 在 tmux 会话运行，`make ai-chain-status` 查看状态。
- 首次接入需配置 ssh 与密钥。

## 8. 风险

- **GB10 架构**：`2.13.0` 起的稳定 cu130 aarch64 轮子不含 `sm_121` SASS 且不带 PTX；按 CUDA 同主版本兼容规则 `sm_120` cubin 可在 `12.1` 执行，但需实机验证。验证失败改用带 `12.0+PTX` 的 `2.9.1`。
- **数值对照**：单算子差异已实测；完整前向的累计误差、golden 重新生成与 Rust 侧断言仍需在实施后验证。
- **性能**：s11 八人完整对局为 1,206 次更新、3,254,491 条决策，阶段产物时间跨度约 12 小时；Python 更新占比小。同尺寸玩具模型实测 MLX 8.0 ms/step、torch MPS 12.2 ms/step、torch CPU 22.2 ms/step，框架替换对总时长影响有限；Spark 实际吞吐以 `make ai-profile` 为准。273 GB/s 带宽低于 M1 Max 的 400 GB/s，收益主要来自 20 核采样与 128 GB 容量。
- **检查点**：只损失中途续训；联盟快照为推理布局（45 个张量、`weights_version=6`），迁移后仍可作为对手加载；`pairs.jsonl` 与 `demos-*.bin` 可复用。
- **Mac 测试机**：`torch 2.14.1` 有 `cp313 macosx_14_0_arm64` 轮子（127 MB），自带 `py.typed`，`ty` 检查通过；双源锁文件已生成验证。
- **单机**：Spark 没有冗余；长 run 使用 `tmux`。
- 待定夺事项见需求文档 Q002–Q003。
