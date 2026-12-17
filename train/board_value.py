"""棋盘估值监督训练：在 Rust `ai-train board-pairs` 的棋盘对上做 Bradley-Terry。

数据由 Rust 生成、Python 不重算观测：`pairs.jsonl` 首行是表头、其余每行给出
两个观测行号与胜负。`obs.bin` 是按 `a0,b0,a1,b1,...` 排列的小端 f32。

只训练主干 `trunk.*`、价值头 `value.*` 与英雄嵌入 `hero.emb`;其余动作头
(卡/技能嵌入、候选、注意力、类别与组内头、英雄头)原样保留在
`deploy.safetensors` 里、供单座位构筑用 `load_matching_filtered` 只接管
主干、价值头与英雄嵌入。

训练只用分层训练子集; Brier/ECE 只在留出的确定性子集上计算, 口径与 Rust
`ai-train train-board-value` 的 `split_pairs` + `calibrate` 一致。
"""

from __future__ import annotations

import argparse
import json
import math
import sys
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any, cast

import mlx.core as mx
import mlx.optimizers as optim
import mlx.utils as mlx_utils
import numpy as np
import numpy.typing as npt
from mlx.nn.utils import value_and_grad

from train.checkpoint import load_checkpoint, save_checkpoint
from train.model import ModelConfig, Policy, save_safetensors

#: 设计固定结构(spec §5.6)。不从 CLI 读取、避免产物形状漂移。
HIDDEN = 512
LAYERS = 4
CARD_EMB = 32
#: 观测特征之外的动作特征宽度。棋盘估值不用候选头、仅用于构造同构模型。
FEATURE_DIM = 42
#: Rust `ai_train::DATA_SCHEMA_VERSION`。
DATA_SCHEMA_VERSION = 4

DEFAULT_STEPS = 20_000
DEFAULT_BATCH_SIZE = 512
DEFAULT_LR = 3e-4
#: AdamW 解耦 weight decay; 与 Rust `BoardValueConfig::weight_decay` 默认值一致。
DEFAULT_WEIGHT_DECAY = 1e-3
DEFAULT_LOG_EVERY = 100
#: 早停评估间隔; 每这么多步在 held-out 上评估一次。
DEFAULT_EVAL_INTERVAL = 500
#: 连续多少次评估无改善就停止。
DEFAULT_PATIENCE = 5
DEFAULT_EVAL_BATCH = 1024
#: 分层留出比例; 与 Rust `BoardValueConfig::held_out` 默认值一致。
DEFAULT_HELD_OUT = 0.2

DEPLOY_FILE = "deploy.safetensors"
SUMMARY_FILE = "board-value.json"
METRICS_FILE = "metrics.jsonl"
CHECKPOINT_FILE = "checkpoint.safetensors"
BEST_FILE = "best.safetensors"
PROGRESS_FILE = "progress.json"
#: 每多少步写一次训练检查点;续跑最多重跑最后这一段。
CHECKPOINT_EVERY = 500

#: 只更新这些前缀下的张量。其余张量原样导出。
#: `trunk_norm.*` 让主干归一化层参与训练。
#: `hero.emb` 让估值与阵容英雄的配合可通过价值头学习。
TRAINED_PREFIXES = ("trunk.", "trunk_norm.", "value.", "hero.emb")


@dataclass(frozen=True)
class Dataset:
    """一份已校验的棋盘对数据。"""

    header: dict[str, Any]
    #: `(samples, obs_dim)` 的观测矩阵。
    obs: npt.NDArray[np.float32]
    #: `(pairs,)`。1 表示 `obs_a` 一方获胜。
    a_wins: npt.NDArray[np.float32]
    obs_a: npt.NDArray[np.int64]
    obs_b: npt.NDArray[np.int64]
    #: 每对的 `(a.hero, a.playstyles, b.hero, b.playstyles)`;
    #: 与 Rust `split_pairs` 的排序键一致、用于确定性分层留出。
    strata: tuple[tuple[str, int, str, int], ...]

    @property
    def pairs(self) -> int:
        return int(self.a_wins.size)


@dataclass(frozen=True)
class TrainingResult:
    """一次棋盘估值训练的评估结果。"""

    steps: int
    brier: float
    ece: float
    final_loss: float
    train_pairs: int
    held_out_pairs: int
    early_stopped: bool
    best_step: int
    final_held_out_loss: float
    weight_decay: float


# ---------------------------------------------------------------------------
# 损失与校准
# ---------------------------------------------------------------------------


def bradley_terry_loss(diff: npt.ArrayLike, wins: npt.ArrayLike) -> float:
    """`sigmoid(diff)` 对 `wins` 的 BCE(带 logits 的稳定写法)。"""
    diff_array = np.asarray(diff, dtype=np.float64)
    wins_array = np.asarray(wins, dtype=np.float64)
    values = (
        np.maximum(diff_array, 0.0)
        - diff_array * wins_array
        + np.log1p(np.exp(-np.abs(diff_array)))
    )
    return float(np.mean(values))


def brier(probs: npt.ArrayLike, labels: npt.ArrayLike) -> float:
    """Brier 分数：`mean((p - y)^2)`、取值 [0, 1](标签为 0/1 时)。"""
    probabilities = np.asarray(probs, dtype=np.float64)
    targets = np.asarray(labels, dtype=np.float64)
    return float(np.mean((probabilities - targets) ** 2))


def ece(probs: npt.ArrayLike, labels: npt.ArrayLike, bins: int = 10) -> float:
    """期望校准误差：按预测概率分桶、加权桶内 |平均预测 - 平均标签|。"""
    probabilities = np.asarray(probs, dtype=np.float64)
    targets = np.asarray(labels, dtype=np.float64)
    if probabilities.size == 0:
        return 0.0
    if bins < 1:
        raise ValueError("bins 至少为 1")
    edges = np.linspace(0.0, 1.0, bins + 1)
    # 内边界决定归属、1.0 落入最后一桶。
    indices = np.clip(np.digitize(probabilities, edges[1:-1]), 0, bins - 1)
    total = float(probabilities.size)
    value = 0.0
    for bucket in range(bins):
        mask = indices == bucket
        count = float(np.count_nonzero(mask))
        if count == 0.0:
            continue
        gap = abs(float(probabilities[mask].mean()) - float(targets[mask].mean()))
        value += count / total * gap
    return float(value)


# ---------------------------------------------------------------------------
# 数据读取
# ---------------------------------------------------------------------------


def load_dataset(root: str | Path) -> Dataset:
    """读取并校验 `<root>/pairs.jsonl` 与 `<root>/obs.bin`。

    `schema != 4`、`obs_dim` 与观测行长度不符、行号错位或字节数不整除时
    抛 `ValueError`、避免训练读到错位的观测。
    """
    directory = Path(root)
    pairs_path = directory / "pairs.jsonl"
    obs_path = directory / "obs.bin"
    if not pairs_path.is_file():
        raise ValueError(f"缺少数据集文件：{pairs_path}")
    if not obs_path.is_file():
        raise ValueError(f"缺少数据集文件：{obs_path}")

    lines = [
        line for line in pairs_path.read_text(encoding="utf-8").splitlines() if line.strip()
    ]
    if not lines:
        raise ValueError(f"{pairs_path} 是空文件")
    header_value: Any = json.loads(lines[0])
    if not isinstance(header_value, dict) or header_value.get("kind") != "header":
        raise ValueError(f"{pairs_path} 首行不是表头(kind != header)")
    header = cast(dict[str, Any], header_value)

    schema = _header_int(header, "schema")
    if schema != DATA_SCHEMA_VERSION:
        raise ValueError(f"数据 schema 版本不符：文件为 {schema}、当前要求 {DATA_SCHEMA_VERSION}")
    pairs = _header_int(header, "pairs")
    if pairs <= 0:
        raise ValueError(f"表头 pairs 必须为正、实际为 {pairs}")
    samples = _header_int(header, "samples")
    if samples != pairs * 2:
        raise ValueError(f"表头 samples 不符：samples={samples}、pairs={pairs} 应为 {pairs * 2}")
    obs_dim = _header_int(header, "obs_dim")
    if obs_dim <= 0:
        raise ValueError(f"表头 obs_dim 必须为正、实际为 {obs_dim}")

    raw = np.fromfile(obs_path, dtype="<f4")
    if raw.size % samples != 0 or raw.size // samples != obs_dim:
        row_length = raw.size // samples if samples else 0
        raise ValueError(
            f"obs.bin 的 obs_dim 不符：表头 {obs_dim}、实际每行 {row_length} 个 float"
        )
    obs = raw.reshape(samples, obs_dim)

    rows = _read_rows(lines[1:], pairs_path)
    if len(rows) != pairs:
        raise ValueError(f"数据行数与表头不符：表头 pairs={pairs}、实际 {len(rows)}")

    obs_a = np.empty(pairs, dtype=np.int64)
    obs_b = np.empty(pairs, dtype=np.int64)
    a_wins = np.empty(pairs, dtype=np.float32)
    strata: list[tuple[str, int, str, int]] = []
    for index, row in enumerate(rows):
        first = _row_int(row, "obs_a", index)
        second = _row_int(row, "obs_b", index)
        if first != index * 2 or second != index * 2 + 1:
            raise ValueError(
                f"第 {index} 对行号错位：obs_a={first} obs_b={second}、"
                f"应为 obs_a={index * 2} obs_b={index * 2 + 1}"
            )
        obs_a[index] = first
        obs_b[index] = second
        a_wins[index] = 1.0 if _row_bool(row, "a_wins", index) else 0.0

        sample_a = _row_sample(row, "a", index)
        sample_b = _row_sample(row, "b", index)
        strata.append(
            (
                _sample_str(sample_a, "hero", index, "a"),
                _sample_int(sample_a, "playstyles", index, "a"),
                _sample_str(sample_b, "hero", index, "b"),
                _sample_int(sample_b, "playstyles", index, "b"),
            )
        )

    return Dataset(
        header=header,
        obs=obs,
        a_wins=a_wins,
        obs_a=obs_a,
        obs_b=obs_b,
        strata=tuple(strata),
    )


def _read_rows(lines: Sequence[str], path: Path) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    for number, line in enumerate(lines, start=2):
        value: Any = json.loads(line)
        if not isinstance(value, dict):
            raise ValueError(f"{path} 第 {number} 行不是 JSON 对象")
        rows.append(cast(dict[str, Any], value))
    return rows


def _header_int(header: Mapping[str, Any], key: str) -> int:
    value = header.get(key)
    if isinstance(value, bool) or not isinstance(value, int):
        raise ValueError(f"表头字段 {key} 应为整数、实际为 {value!r}")
    return value


def _header_str(header: Mapping[str, Any], key: str) -> str:
    value = header.get(key)
    if not isinstance(value, str) or not value:
        raise ValueError(f"表头字段 {key} 应为非空字符串、实际为 {value!r}")
    return value


def _row_int(row: Mapping[str, Any], key: str, index: int) -> int:
    value = row.get(key)
    if isinstance(value, bool) or not isinstance(value, int):
        raise ValueError(f"第 {index} 对字段 {key} 应为整数、实际为 {value!r}")
    return value


def _row_bool(row: Mapping[str, Any], key: str, index: int) -> bool:
    value = row.get(key)
    if not isinstance(value, bool):
        raise ValueError(f"第 {index} 对字段 {key} 应为布尔值、实际为 {value!r}")
    return value


def _row_sample(row: Mapping[str, Any], key: str, index: int) -> dict[str, Any]:
    value = row.get(key)
    if not isinstance(value, dict):
        raise ValueError(f"第 {index} 对字段 {key} 应为对象、实际为 {value!r}")
    return cast(dict[str, Any], value)


def _sample_str(sample: Mapping[str, Any], key: str, index: int, side: str) -> str:
    value = sample.get(key)
    if not isinstance(value, str) or not value:
        raise ValueError(f"第 {index} 对 {side}.{key} 应为非空字符串、实际为 {value!r}")
    return value


def _sample_int(sample: Mapping[str, Any], key: str, index: int, side: str) -> int:
    value = sample.get(key)
    if isinstance(value, bool) or not isinstance(value, int):
        raise ValueError(f"第 {index} 对 {side}.{key} 应为整数、实际为 {value!r}")
    return value


def split_indices(
    dataset: Dataset, held_out: float = DEFAULT_HELD_OUT
) -> tuple[npt.NDArray[np.int64], npt.NDArray[np.int64]]:
    """按分层键稳定排序后等距抽取留出, 返回 `(train, held)` 下标。

    与 Rust `split_pairs` 同口径: 按 `(a.hero, a.playstyles, b.hero,
    b.playstyles)` 稳定排序, `step = round(1 / held_out).max(2)`, 排序后第
    `position % step == 0` 位进入留出; 若一侧为空且样本至少 2 对, 退回按
    原始顺序等距抽取。留出样本不参与训练、只用于 Brier/ECE。
    """
    if not math.isfinite(held_out) or held_out <= 0.0 or held_out >= 1.0:
        raise ValueError(f"held_out 必须在 (0, 1) 内、实际为 {held_out!r}")
    step = max(2, math.floor(1.0 / held_out + 0.5))
    order = sorted(range(dataset.pairs), key=lambda index: dataset.strata[index])
    train = [index for position, index in enumerate(order) if position % step != 0]
    held = [index for position, index in enumerate(order) if position % step == 0]
    if (not train or not held) and dataset.pairs >= 2:
        train = [index for index in range(dataset.pairs) if index % step != 0]
        held = [index for index in range(dataset.pairs) if index % step == 0]
    return np.asarray(train, dtype=np.int64), np.asarray(held, dtype=np.int64)


class EarlyStopping:
    """早停机制：validation loss 不再改善时停止训练并恢复最佳权重。"""

    def __init__(self, patience: int = DEFAULT_PATIENCE, min_delta: float = 1e-4):
        """
        Args:
            patience: 允许多少次评估无改善后触发早停.
            min_delta: 最小改进阈值, 小于此值视为无改善.
        """
        if patience < 1:
            raise ValueError("patience 至少为 1")
        self.patience = patience
        self.min_delta = min_delta
        self.best_loss = float("inf")
        self.best_step = 0
        self.counter = 0
        self.best_weights: Any = None
        self.triggered = False

    def step(self, val_loss: float, model: Policy, step: int) -> bool:
        """记录一次验证结果, 返回是否应该停止训练."""
        if val_loss < self.best_loss - self.min_delta:
            self.best_loss = val_loss
            self.best_step = step
            self.counter = 0
            # MLX 数组不可变; 保存参数树的引用即可固定最佳权重。
            self.best_weights = model.parameters()
            return False
        self.counter += 1
        if self.counter >= self.patience:
            self.triggered = True
            return True
        return False

    def restore_best(self, model: Policy) -> None:
        """恢复最佳权重到模型。"""
        if self.best_weights is not None:
            model.update(self.best_weights)


def _write_progress(path: Path, steps_done: int, early_stopping: EarlyStopping) -> None:
    """原子写入进度：早停状态与当前步数,供续跑恢复。"""
    payload = {
        "schema": 1,
        "steps_done": steps_done,
        "best_loss": None
        if math.isinf(early_stopping.best_loss)
        else early_stopping.best_loss,
        "best_step": early_stopping.best_step,
        "counter": early_stopping.counter,
        "triggered": early_stopping.triggered,
    }
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
    tmp.replace(path)


# ---------------------------------------------------------------------------
# 模型与训练
# ---------------------------------------------------------------------------


def build_model(header: Mapping[str, Any], seed: int = 0) -> Policy:
    """按固定 512x4/32 结构与表头计数构造策略网络。"""
    cfg = ModelConfig(
        hidden=HIDDEN,
        layers=LAYERS,
        card_emb=CARD_EMB,
        obs_dim=_header_int(header, "obs_dim"),
        feature_dim=FEATURE_DIM,
    )
    mx.random.seed(seed)
    model = Policy(cfg)
    # 占位嵌入表只有一行。按表头条目数重建、metadata 与张量才一致。
    model.card.emb = _embedding_table(_header_int(header, "card_count"), CARD_EMB)
    model.hero.emb = _embedding_table(_header_int(header, "hero_count"), CARD_EMB)
    model.skill.emb = _embedding_table(_header_int(header, "skill_count"), CARD_EMB)
    return model


def _embedding_table(rows: int, dim: int) -> mx.array:
    if rows < 0:
        raise ValueError(f"嵌入表行数不能为负：{rows}")
    return (mx.random.normal((rows, dim)) * 0.02).astype(mx.float32)


def value_batch(model: Policy, obs: mx.array) -> mx.array:
    """批量走主干与价值头、返回 `(batch,)`。

    直接复用 `Policy._trunk` / `Policy._value_batched`,与 `forward_scored`
    的估值逐位同构;英雄项由观测第 4 位解码,图只经过 `trunk.*`、`value.*`
    与 `hero.emb`,动作头不参与。
    """
    if obs.ndim != 2 or int(obs.shape[1]) != model.cfg.obs_dim:
        raise ValueError(f"观测形状 {tuple(obs.shape)} 应为 (batch, {model.cfg.obs_dim})")
    return model._value_batched(model._trunk(obs), obs)


def _logistic_loss(
    model: Policy, obs_a: mx.array, obs_b: mx.array, wins: mx.array
) -> mx.array:
    diff = value_batch(model, obs_a) - value_batch(model, obs_b)
    # BCEWithLogits 的数值稳定写法。
    losses = mx.maximum(diff, 0.0) - diff * wins + mx.log1p(mx.exp(-mx.abs(diff)))
    return mx.mean(losses)


def train_model(
    model: Policy,
    dataset: Dataset,
    *,
    steps: int,
    seed: int = 0,
    batch_size: int = DEFAULT_BATCH_SIZE,
    lr: float = DEFAULT_LR,
    weight_decay: float = DEFAULT_WEIGHT_DECAY,
    log_every: int = DEFAULT_LOG_EVERY,
    eval_interval: int = DEFAULT_EVAL_INTERVAL,
    patience: int = DEFAULT_PATIENCE,
    held_out: float = DEFAULT_HELD_OUT,
    early_stopping_min_delta: float = 1e-4,
    log_path: str | Path | None = None,
    resume: bool = False,
    checkpoint_dir: str | Path | None = None,
) -> TrainingResult:
    """做 `steps` 次小批量 Bradley-Terry 更新并返回留出集指标。

    早停直接在分层 held-out 上评估：每 `eval_interval` 步计算一次 held-out
    loss, 连续 `patience` 次无改善就恢复最佳权重并停止。held-out 从不进入
    训练批次, 因此早停选择不会把训练样本泄漏进验证读数。

    Args:
        weight_decay: AdamW 的解耦 weight decay 系数.
        eval_interval: 早停评估间隔(步).
        patience: 允许多少次评估无改善.
        early_stopping_min_delta: 早停最小改进阈值.
    """
    if steps < 1:
        raise ValueError("steps 至少为 1")
    if batch_size < 1:
        raise ValueError("batch_size 至少为 1")
    if log_every < 1:
        raise ValueError("log_every 至少为 1")
    if eval_interval < 1:
        raise ValueError("eval_interval 至少为 1")
    if weight_decay < 0.0:
        raise ValueError("weight_decay 不能为负")
    if dataset.pairs < 1:
        raise ValueError("数据集没有棋盘对")

    train_indices, held_indices = split_indices(dataset, held_out)
    if train_indices.size == 0:
        # 与 Rust `train-board-value` 一致：少于两对时退回全量训练。
        train_indices = np.arange(dataset.pairs, dtype=np.int64)

    # 记录原始训练集大小, 用于返回结果统计
    original_train_size = train_indices.size

    rng = np.random.default_rng(seed)
    obs = mx.array(dataset.obs)
    obs_a_indices = dataset.obs_a
    obs_b_indices = dataset.obs_b
    labels = dataset.a_wins
    loss_and_grad = value_and_grad(model, _logistic_loss)
    # MLX 的 `Adam` 不带 weight_decay; `AdamW` 是解耦 weight decay,
    # `weight_decay=0` 时与 `Adam` 等价。
    optimizer = optim.AdamW(learning_rate=lr, weight_decay=weight_decay)
    early_stopping = EarlyStopping(patience, early_stopping_min_delta)
    checkpoint_path = Path(checkpoint_dir) / CHECKPOINT_FILE if checkpoint_dir else None
    progress_path = Path(checkpoint_dir) / PROGRESS_FILE if checkpoint_dir else None
    best_path = Path(checkpoint_dir) / BEST_FILE if checkpoint_dir else None
    start_step = 0
    expected_weights = _header_int(dataset.header, "weights_version")
    expected_schema = _header_int(dataset.header, "schema_version")
    checkpoint_metadata = {
        "weights_version": str(expected_weights),
        "schema_version": str(expected_schema),
    }
    if checkpoint_path is not None and progress_path is not None:
        if resume:
            if not progress_path.is_file():
                raise ValueError(
                    f"没有可续训的进度记录：{progress_path};请先重跑本阶段"
                )
            if not checkpoint_path.is_file():
                raise ValueError(
                    f"没有可续训的检查点：{checkpoint_path};请先重跑本阶段"
                )
            model_state, optimizer_state, start_step, _ = load_checkpoint(
                checkpoint_path,
                expected_weights_version=expected_weights,
                expected_schema_version=expected_schema,
                full_coverage=False,
            )
            model.update(mlx_utils.tree_unflatten(list(model_state.items())), strict=True)
            optimizer.state = optimizer_state
            saved = json.loads(progress_path.read_text(encoding="utf-8"))
            best_loss = saved.get("best_loss")
            early_stopping.best_loss = (
                float("inf") if best_loss is None else float(best_loss)
            )
            early_stopping.best_step = int(saved.get("best_step", 0))
            early_stopping.counter = int(saved.get("counter", 0))
            early_stopping.triggered = bool(saved.get("triggered", False))
            if best_path is not None and best_path.is_file():
                best_state, _, _, _ = load_checkpoint(
                    best_path,
                    expected_weights_version=expected_weights,
                    expected_schema_version=expected_schema,
                    full_coverage=False,
                )
                early_stopping.best_weights = mlx_utils.tree_unflatten(
                    list(best_state.items())
                )
        elif checkpoint_path.exists() or progress_path.exists():
            raise ValueError(
                f"产物目录已有检查点({checkpoint_path});要续训请加 --resume,或先清理该目录"
            )

    handle = _open_log(log_path)
    print(f"进度[棋盘估值]：{start_step}/{steps} 步", flush=True)
    final_loss = float("nan")
    final_held_out_loss = float("nan")
    actual_steps = start_step
    try:
        for step in range(start_step, steps) if not early_stopping.triggered else ():
            picked = rng.integers(
                0, train_indices.size, size=min(batch_size, train_indices.size)
            )
            batch_pairs = train_indices[picked]
            batch_a = obs[mx.array(obs_a_indices[batch_pairs])]
            batch_b = obs[mx.array(obs_b_indices[batch_pairs])]
            batch_wins = mx.array(labels[batch_pairs])

            loss, grads = loss_and_grad(model, batch_a, batch_b, batch_wins)
            # 先同步、再记录 loss 与更新参数。
            mx.eval(loss, grads)
            final_loss = float(loss.item())
            _apply_trainable_update(model, optimizer, grads)
            mx.eval(model.parameters())
            actual_steps = step + 1

            if (step + 1) % log_every == 0 or step + 1 == steps:
                _write_log(
                    handle,
                    {"kind": "step", "step": step + 1, "loss": final_loss},
                )
                print(
                    f"进度[棋盘估值]：{step + 1}/{steps} 步(loss={final_loss:.6f})",
                    flush=True,
                )

            if (
                checkpoint_path is not None
                and progress_path is not None
                and (
                    (step + 1) % CHECKPOINT_EVERY == 0
                    or (step + 1) % eval_interval == 0
                )
            ):
                save_checkpoint(
                    model,
                    optimizer,
                    step=step + 1,
                    metadata=checkpoint_metadata,
                    path=checkpoint_path,
                )
                _write_progress(progress_path, step + 1, early_stopping)

            # 早停只在分层 held-out 上评估; 数据太少没有留出集时跳过。
            if held_indices.size == 0:
                continue
            if (step + 1) % eval_interval != 0 and step + 1 != steps:
                continue
            final_held_out_loss = _held_out_loss(model, dataset, held_indices)
            if (step + 1) % eval_interval == 0:
                _write_log(
                    handle,
                    {
                        "kind": "eval",
                        "step": step + 1,
                        "held_out_loss": final_held_out_loss,
                    },
                )
            improved = early_stopping.step(final_held_out_loss, model, step + 1)
            if (
                checkpoint_path is not None
                and best_path is not None
                and early_stopping.best_step == step + 1
            ):
                save_checkpoint(
                    model,
                    optimizer,
                    step=early_stopping.best_step,
                    metadata=checkpoint_metadata,
                    path=best_path,
                )
            if improved:
                _write_log(
                    handle,
                    {
                        "kind": "early_stop",
                        "step": step + 1,
                        "best_step": early_stopping.best_step,
                        "best_loss": early_stopping.best_loss,
                    },
                )
                early_stopping.restore_best(model)
                final_held_out_loss = early_stopping.best_loss
                print(
                    f"进度[棋盘估值]：{step + 1}/{steps} 步"
                    f"(早停,best_step={early_stopping.best_step},"
                    f"held_out_loss={final_held_out_loss:.6f})",
                    flush=True,
                )
                break
        if checkpoint_path is not None and progress_path is not None:
            _write_progress(progress_path, actual_steps, early_stopping)
    finally:
        if handle is not None:
            handle.close()

    # 计划 1.2 要求最终产物是 held-out 最优点; 续训前已早停时同样恢复最佳步。
    if early_stopping.best_weights is not None:
        early_stopping.restore_best(model)
        final_held_out_loss = early_stopping.best_loss
    if not math.isfinite(final_held_out_loss):
        final_held_out_loss = final_loss
    probabilities = pair_probabilities(model, dataset, held_indices)
    held_labels = labels[held_indices]
    if checkpoint_dir is not None:
        for leftover in (checkpoint_path, progress_path, best_path):
            if leftover is not None:
                leftover.unlink(missing_ok=True)
    return TrainingResult(
        steps=actual_steps,
        brier=brier(probabilities, held_labels),
        ece=ece(probabilities, held_labels),
        final_loss=final_loss,
        train_pairs=int(original_train_size),
        held_out_pairs=int(held_indices.size),
        early_stopped=early_stopping.triggered,
        best_step=early_stopping.best_step,
        final_held_out_loss=final_held_out_loss,
        weight_decay=weight_decay,
    )


def _held_out_loss(
    model: Policy, dataset: Dataset, indices: npt.NDArray[np.int64]
) -> float:
    """在 held-out 对上的平均 Bradley-Terry loss。"""
    if indices.size == 0:
        return float("nan")
    total = 0.0
    for start in range(0, indices.size, DEFAULT_EVAL_BATCH):
        chunk = indices[start : start + DEFAULT_EVAL_BATCH]
        loss = _logistic_loss(
            model,
            mx.array(dataset.obs[dataset.obs_a[chunk]]),
            mx.array(dataset.obs[dataset.obs_b[chunk]]),
            mx.array(dataset.a_wins[chunk]),
        )
        mx.eval(loss)
        total += float(loss.item()) * chunk.size  # ty: ignore[invalid-argument-type]  # 标量 item() 运行时是 float; pyi 含 complex
    return total / float(indices.size)


def _write_log(handle: Any, entry: Mapping[str, Any]) -> None:
    if handle is None:
        return
    handle.write(json.dumps(entry) + "\n")
    handle.flush()


def _apply_trainable_update(
    model: Policy, optimizer: optim.Adam, grads: Any
) -> None:
    """只把 `trunk.*` / `trunk_norm.*` / `value.*` / `hero.emb` 的梯度交给优化器。

    其余张量不更新。
    """
    flat_params = _flat(model.parameters())
    flat_grads = _flat(grads)
    trainable = {
        name: flat_params[name] for name in flat_params if name.startswith(TRAINED_PREFIXES)
    }
    # 优化器按传入树的扁平顺序维护状态。这里保持与 `flat_params` 相同的顺序。
    trainable_grads = {name: flat_grads[name] for name in trainable}
    # 显式应用梯度: `apply_gradients` 返回更新后的参数树, 键与梯度树一致。
    updated = optimizer.apply_gradients(trainable_grads, trainable)
    mx.eval(list(updated.values()))
    flat_params.update(updated)
    model.update(mlx_utils.tree_unflatten(list(flat_params.items())), strict=True)


def _flat(tree: Any) -> dict[str, mx.array]:
    return dict(mlx_utils.tree_flatten(tree))


def pair_probabilities(
    model: Policy, dataset: Dataset, indices: npt.NDArray[np.int64]
) -> npt.NDArray[np.float64]:
    """对 `indices` 指定的棋盘对返回 `sigmoid(v_a - v_b)`。"""
    obs = mx.array(dataset.obs)
    probabilities = np.empty(indices.size, dtype=np.float64)
    for start in range(0, indices.size, DEFAULT_EVAL_BATCH):
        stop = min(start + DEFAULT_EVAL_BATCH, indices.size)
        chunk = indices[start:stop]
        first = value_batch(model, obs[mx.array(dataset.obs_a[chunk])])
        second = value_batch(model, obs[mx.array(dataset.obs_b[chunk])])
        batch = mx.sigmoid(first - second)
        mx.eval(batch)
        probabilities[start:stop] = np.array(batch, dtype=np.float64)
    return probabilities


def _open_log(path: str | Path | None) -> Any:
    if path is None:
        return None
    target = Path(path)
    target.parent.mkdir(parents=True, exist_ok=True)
    return target.open("w", encoding="utf-8")


# ---------------------------------------------------------------------------
# 产物
# ---------------------------------------------------------------------------


def deploy_metadata(
    header: Mapping[str, Any], result: TrainingResult
) -> dict[str, str]:
    """Rust `Weights::load` 要求的 metadata(全部为字符串)。"""
    return {
        "schema_version": str(_header_int(header, "schema_version")),
        "weights_version": str(_header_int(header, "weights_version")),
        "card_count": str(_header_int(header, "card_count")),
        "hero_count": str(_header_int(header, "hero_count")),
        "skill_count": str(_header_int(header, "skill_count")),
        "strategy_version": _header_str(header, "strategy_version"),
        "brier": f"{result.brier:.6f}",
        "ece": f"{result.ece:.6f}",
        "step": str(result.steps),
    }


def save_deploy(
    model: Policy, header: Mapping[str, Any], out_dir: str | Path, result: TrainingResult
) -> Path:
    target = Path(out_dir) / DEPLOY_FILE
    save_safetensors(model, target, deploy_metadata(header, result))
    return target


def write_summary(
    header: Mapping[str, Any], out_dir: str | Path, result: TrainingResult
) -> Path:
    target = Path(out_dir) / SUMMARY_FILE
    payload = {
        "brier": result.brier,
        "ece": result.ece,
        "train_pairs": result.train_pairs,
        "held_out_pairs": result.held_out_pairs,
        "steps": result.steps,
        "early_stopped": result.early_stopped,
        "best_step": result.best_step,
        "final_held_out_loss": result.final_held_out_loss,
        "weight_decay": result.weight_decay,
        "strategy_version": _header_str(header, "strategy_version"),
    }
    target.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return target


# ---------------------------------------------------------------------------
# 入口
# ---------------------------------------------------------------------------


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="python -m train.board_value",
        description="在 Rust board-pairs 的棋盘对上做 Bradley-Terry 监督训练。",
    )
    parser.add_argument("--data", required=True, type=Path, help="pairs.jsonl + obs.bin 所在目录")
    parser.add_argument("--out", required=True, type=Path, help="产物目录")
    parser.add_argument("--steps", type=int, default=DEFAULT_STEPS)
    parser.add_argument("--seed", type=int, default=0)
    parser.add_argument("--batch-size", type=int, default=DEFAULT_BATCH_SIZE)
    parser.add_argument("--lr", type=float, default=DEFAULT_LR)
    parser.add_argument("--weight-decay", type=float, default=DEFAULT_WEIGHT_DECAY)
    parser.add_argument("--log-every", type=int, default=DEFAULT_LOG_EVERY)
    parser.add_argument("--eval-interval", type=int, default=DEFAULT_EVAL_INTERVAL)
    parser.add_argument("--patience", type=int, default=DEFAULT_PATIENCE)
    parser.add_argument(
        "--held-out",
        type=float,
        default=DEFAULT_HELD_OUT,
        help="分层留出比例, 用于早停与 Brier/ECE (默认 0.2)",
    )
    parser.add_argument(
        "--resume",
        action="store_true",
        help="从 out 目录的检查点与进度记录续训,补满剩余步数",
    )
    args = parser.parse_args(argv)

    try:
        dataset = load_dataset(args.data)
        model = build_model(dataset.header, args.seed)
        out = Path(args.out)
        out.mkdir(parents=True, exist_ok=True)
        result = train_model(
            model,
            dataset,
            steps=args.steps,
            seed=args.seed,
            batch_size=args.batch_size,
            lr=args.lr,
            weight_decay=args.weight_decay,
            log_every=args.log_every,
            eval_interval=args.eval_interval,
            patience=args.patience,
            held_out=args.held_out,
            log_path=out / METRICS_FILE,
            resume=args.resume,
            checkpoint_dir=out,
        )
        save_deploy(model, dataset.header, out, result)
        write_summary(dataset.header, out, result)
    except (OSError, ValueError) as error:
        print(f"错误：{error}", file=sys.stderr)
        return 1

    stop = f"早停于第 {result.best_step} 步" if result.early_stopped else "未触发早停"
    print(
        f"训练完成：{result.steps} 步({stop})、训练 {result.train_pairs} 对、"
        f"留出 {result.held_out_pairs} 对、brier={result.brier:.6f} "
        f"ece={result.ece:.6f}、产物写入 {Path(args.out)}",
        flush=True,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
