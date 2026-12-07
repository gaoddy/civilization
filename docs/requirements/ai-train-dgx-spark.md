# AI 训练迁移到单台 NVIDIA DGX Spark

本文登记「AI 训练迁移到单台 NVIDIA DGX Spark」需求；只写目标、约束与验收，不描述实现方案。

## 编号、状态与实现版本

- 编号：R-ENG-SRV-062
- 类型与模块：工程能力 / 服务端
- 状态：待确认
- 实现版本：v0.2

## 背景与目标

当前训练栈由 Rust `ai-train` 负责环境步进、采样与训练编排，参数更新与离线训练委托 `train/` Python 包，运行在 Apple Silicon 上并使用 MLX 0.32.5。本需求把参数更新与离线训练迁到单台 NVIDIA DGX Spark（GB10，20 核 ARM，128 GB 统一内存，CUDA 13.0），由 PyTorch + CUDA 承担；不改变对局行为、观测与动作编码、线上推理。

## 需求规则与验收

### 训练环境

- DGX Spark 上可完成 Python 训练环境的安装与检查：`make ai-python-setup`、`make ai-python-check` 通过。
- 训练侧使用 Python 3.13.12，沿用 `train/.python-version`；PyTorch 使用 CUDA 13.0 的 aarch64 轮子。
- 训练代码只保留一种实现，不再保留 MLX。
- Spark 到位后先验证 PyTorch cu130 轮子可执行：`torch.cuda.is_available()` 为真，矩阵乘与 `nn.Linear` 前向+反向成功；不通过时按技术方案改用带 PTX 的版本。

### 训练链

- `make ai-all` 全链可在 Spark 上完成：棋盘对、棋盘估值、教师演示、行为克隆、单座位构筑、八人完整对局、评测与报告。
- Rust 侧的训练编排、采样、环境步进、联盟与评测逻辑不变。
- 训练产物留在 Spark 的 `output/ai-runs/`；只回传 `deploy.safetensors` 与报告，不把完整 run 目录当作交付物。

### 兼容契约

- `deploy.safetensors` 的张量名、形状、`f32` dtype 与 metadata 约定保持与 `ai-model` 一致。
- golden 前向对照与 Python-Rust LayerNorm 对照通过。
- 小规模全链的棋盘估值 loss、行为克隆门槛、单座位构筑胜率与八人名次与 Mac 基线同量级。

### 检查点

- 迁移后的训练检查点可续训。
- 旧 MLX 检查点不要求兼容；跨硬件继续训练从 `deploy.safetensors` 热启。
- 联盟快照为推理布局，迁移后可继续作为对手加载。

### 运行前提

- 切换前必须结束正在执行的训练 run，不在训练过程中替换环境。

## 排除项

- 不改对局规则、观测与动作空间、`SCHEMA_VERSION` 与 `WEIGHTS_VERSION`。
- 不做多机分布式训练。
- 不把 Python worker 单独部署到远端并保留本机 UDS 与共享内存传输。
- 不在 Spark 上部署服务端、客户端或 Godot。

## 待定夺事项

| 编号 | 事项 | 影响 | 提出日期 |
| --- | --- | --- | --- |
| Q002 | Mac 端是否保留 PyTorch 本地训练能力（CPU/MPS），还是训练只在 Spark 运行 | 影响依赖、测试与后续维护成本 | 2026-12-05 |
| Q003 | DGX Spark 的交付状态、系统版本、CUDA 驱动与 `uv`/`rustup` 可用性 | 影响环境搭建与首次验证 | 2026-12-05 |

## 定夺记录

| 日期 | 编号 | 结论 |
| --- | --- | --- |
| 2026-12-08 | Q001 | 放弃未完成的 `s14-2026-12-08` run，直接进入迁移；切换前不再补跑。 |

## 关联文档

- [技术方案](../versions/v0.2/update/2026-12-05-ai-train-dgx-spark/technical.md)
- [AI 机器人与训练](../current/technical/ai-bot-training.md)
- [v0.2 版本入口](../versions/v0.2/README.md)
