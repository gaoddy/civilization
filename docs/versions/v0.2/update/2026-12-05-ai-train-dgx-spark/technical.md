待确认

# AI 训练迁移到单台 NVIDIA DGX Spark 技术方案

状态：待确认
关联需求：[R-ENG-SRV-062 AI 训练迁移到单台 NVIDIA DGX Spark](../../../../requirements/ai-train-dgx-spark.md)

## 1. 边界

- 改 `train/`：依赖、模型、优化器、检查点、数值基线与静态检查。
- 不改 `server/crates/ai-core` 的观测与动作编码、`ai-model` 的权重格式与推理、`ai-train` 的采样与编排逻辑。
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

硬件与工具链事实：

- DGX Spark：GB10 Grace Blackwell，20 核 ARM，128 GB LPDDR5X 统一内存，273 GB/s，CUDA 13.0。
- 当前开发机：M1 Max，64 GB。
- `https://download.pytorch.org/whl/cu130` 已提供 `cp313` + `manylinux_2_28_aarch64` 的 PyTorch 轮子（2.9.0–2.14.1），Python 3.13.12 不需降级。

## 3. 目标环境

- 训练机为 DGX OS（Ubuntu），CUDA 13.0 驱动可用；`uv` 与 `rustup` 可安装 aarch64 Linux 工具链。
- Python 版本沿用 `train/.python-version` 的 3.13.12，由 uv 提供。
- `train/pyproject.toml` 依赖固定为：PyTorch 选定版本、`safetensors==0.8.0`、`numpy==2.5.5`；移除 `mlx`。
- PyTorch 使用 cu130 索引；macOS 测试机从 PyPI 安装同版本 PyTorch，跑 CPU/MPS。
- 重新生成 `train/uv.lock`，同一锁文件覆盖 `linux-aarch64` 与 `darwin-arm64`。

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
- `train/test_layernorm_parity.py` 用 `torch.nn.LayerNorm` 与 Rust 实现对照，容差沿用 `1e-5`，先在 CPU 上确认。
- `train/model.py` 的前向对照测试同步改为 PyTorch 输出。

## 5. 不变量与验收

### 5.1 不变量

- `deploy.safetensors` 张量名、形状与 `f32` dtype 与 `ai-model::Weights` 一致，嵌入表条目数 metadata 不变。
- Rust 采样、环境步进、联盟、评测与随机流不变。
- `SCHEMA_VERSION` 与 `WEIGHTS_VERSION` 不变。

### 5.2 验收命令与门槛

| 阶段 | 命令 | 通过标准 |
| --- | --- | --- |
| 环境 | `make ai-python-setup`、`make ai-python-check` | 退出码 0 |
| Rust 训练测试 | `make ai-test` | 退出码 0 |
| 数值对照 | `train/test_layernorm_parity.py`、golden 对照 | LayerNorm `max_diff < 1e-5`；golden 对照通过 |
| 全链冒烟 | `make ai-all RUN_ID=spark-smoke GAMES=50 DEMO_EPISODES=20 RECRUIT_EPISODES=50 FULL_GAME_EPISODES=50 SEEDS=50` | 全阶段完成，产物齐全 |
| 指标对比 | 冒烟 run 与 Mac 基线同口径 | 棋盘估值 loss、BC 门槛、构筑胜率与八人名次同量级 |
| 正式全链 | `make ai-all RUN_ID=<id>` | 全阶段完成，`report.md` 生成 |

## 6. 实施顺序

1. 结束正在执行的训练 run，记录当前 Mac 基线（各阶段耗时与评测指标）。
2. 更新 `train/pyproject.toml` 与 `train/uv.lock`，移除 MLX，加入 PyTorch。
3. 移植 `train/model.py` 与 `train/checkpoint.py`，先通过 golden 与 LayerNorm 对照。
4. 移植 `train/ppo.py`、`behavior_cloning.py`、`board_value.py`、`control_ranking.py`、`board_attention.py` 与 `worker.py`，通过各自单测。
5. 在 Spark 上执行环境、Rust 训练测试与全链冒烟，与 Mac 基线对比。
6. 执行正式全链，产物留 Spark，只回传 `deploy.safetensors` 与 `report.md`。
7. 回写 `docs/current/technical/ai-bot-training.md`、`AGENTS.md` 与版本技术基线。

## 7. 风险

- 单步更新的内存带宽上限为 273 GB/s，低于当前 M1 Max 的 400 GB/s；收益主要来自 20 核采样并行与 128 GB 容量，实际吞吐以 Spark 上的 `make ai-profile` 为准。
- 旧 MLX 检查点不能续训，切换后需要从 `deploy.safetensors` 或空权重重新开始。
- PyTorch 的数值归约顺序与 MLX 不同，golden 期望值会变化，必须重新生成并提交。
- macOS 测试机需要能安装同版本 PyTorch；`uv.lock` 的平台标记要同时覆盖 Linux 与 macOS，否则 `uv sync --frozen` 在 Mac 上失败。
- 单台 Spark 没有冗余；长 run 使用 `tmux`，日志按 `output/logs/<分支>/` 落盘。
- 待定夺事项见需求文档 Q001–Q003。
