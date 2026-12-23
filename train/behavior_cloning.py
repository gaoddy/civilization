"""行为克隆(Behavior Cloning)：用 R9 教师演示热启动策略网络。

演示由 Rust `ai-train teacher-demos` 生成的二进制 `demos-<n>.bin`(格式 v2, 列式布局):
一条决策一行 `obs`/`chosen`, 候选特征与五个索引数组按候选连续存放, 用
`candidate_offsets` 定位。候选顺序与 `ai_model::forward_scored` 的
`logits` 一致(`hierarchical_logits` 只改变归一化范围、不改变顺序)、因此损失
直接用 ``-log softmax(logits)[chosen]``。

只训练动作分支(候选、注意力、类别与组内头以及三张嵌入); 主干 `trunk.*`、
价值头 `value.*` 与选英雄头 `hero_head.*` 原样保留自 `--init`。单座位构筑/八人完整对局从棋盘估值取
主干与价值头作 critic, 一旦行为克隆改动主干, 冻结的价值头就会配到漂移后的主干上,
价值奖励与评论家静默失真。因此 `deploy.safetensors` 可以把行为克隆目录直接作为
`train-recruit --board-value` 传入, 同时提供策略热启动与未漂移的 critic。
`deploy.safetensors` 写成推理布局(无 `model.` 前缀)、metadata 原样保留
R11 要求的 5 个键、供 Rust `ai_model::Weights::load` 读回。
"""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import mlx.core as mx
import mlx.optimizers as optim
import mlx.utils as mlx_utils
import numpy as np
import numpy.typing as npt
from mlx.nn.utils import value_and_grad
from safetensors import safe_open

from train.checkpoint import load_checkpoint, save_checkpoint
from train.demos_bin import DemoDataset as DemoDataset
from train.demos_bin import concat_demos, read_demos
from train.model import (
    ACTION_KIND_SLOTS,
    ModelConfig,
    Policy,
    forward_scored,
    load_safetensors,
    save_safetensors,
)

DEFAULT_EPOCHS = 10
DEFAULT_BATCH_SIZE = 512
DEFAULT_LR = 3e-4
DEFAULT_EVAL_BATCH = 512
#: 从演示里划出的验证集比例, 只用于早停。
DEFAULT_VALIDATION_SPLIT = 0.2
#: 每多少 epoch 在验证集上评估一次。
DEFAULT_EVAL_INTERVAL = 2
#: 连续多少次评估无改善就停止。
DEFAULT_PATIENCE = 5
#: 单片演示文件硬上限; v2 不压缩, 250 局一片约 4 GiB, 超过直接拒绝。
DEFAULT_MAX_DEMOS_BYTES = 8 * 1024 * 1024 * 1024
#: 超过该体积先告警, 提示演示分片已到需要更多内存的规模。
WARN_DEMOS_BYTES = 4 * 1024 * 1024 * 1024

DEPLOY_FILE = "deploy.safetensors"
SUMMARY_FILE = "behavior-cloning.json"
METRICS_FILE = "metrics.jsonl"
CHECKPOINT_FILE = "checkpoint.safetensors"
BEST_FILE = "best.safetensors"
PROGRESS_FILE = "progress.json"

#: 只更新这些前缀下的张量、其余(`trunk.*`、`value.*`、`hero_head.*`、`hero.emb`)保持 init 原值。
#: `hero.emb` 同时进估值前向,由棋盘估值阶段训练;行为克隆更新它会改变估值输出。
TRAINED_PREFIXES = (
    "cand.",
    "attn.",
    "kind.",
    "group.",
    "card.emb",
    "skill.emb",
)
#: R11：Rust `Weights::load` 要求存在的 metadata 键。
REQUIRED_METADATA = (
    "schema_version",
    "weights_version",
    "card_count",
    "hero_count",
    "skill_count",
)


@dataclass(frozen=True)
class BehaviorCloningResult:
    """一次行为克隆训练的评估结果。"""

    epochs: int
    samples: int
    initial_accuracy: float
    accuracy: float
    initial_loss: float
    final_loss: float
    kind_accuracy: float
    random_baseline: float
    validation_accuracy: float
    validation_kind_accuracy: float
    validation_random_baseline: float
    validation_samples: int
    early_stopped: bool
    best_epoch: int


# ---------------------------------------------------------------------------
# 数据读取
# ---------------------------------------------------------------------------


def load_demos(
    path: str | Path, *, max_bytes: int = DEFAULT_MAX_DEMOS_BYTES
) -> DemoDataset:
    """读取二进制 `demos.bin` 并校验体积上限。"""
    return read_demos(path, max_bytes=max_bytes, warn_bytes=WARN_DEMOS_BYTES)


# ---------------------------------------------------------------------------
# init 加载与配置推导
# ---------------------------------------------------------------------------


def load_init(path: str | Path) -> tuple[Policy, ModelConfig, dict[str, str]]:
    """从棋盘估值 `deploy.safetensors` 推导 512x4 配置并加载权重。

    配置全部从张量形状反推、不硬编码：`kind.weight` 给出 hidden、`trunk.*`
    的层数给出 layers、`trunk.0.weight` 给出 obs_dim、`card.emb` 与 metadata
    的条目数给出 card_emb、`cand.0.weight` 给出候选 token 宽度与 feature_dim。
    """
    target = Path(path)
    with safe_open(str(target), framework="numpy") as handle:
        metadata = handle.metadata() or {}
        for key in REQUIRED_METADATA:
            value = metadata.get(key)
            if value is None or not str(value).strip():
                raise ValueError(f"初始权重 {target} 缺少 metadata {key}")
        card_count = _metadata_int(metadata, "card_count")
        hero_count = _metadata_int(metadata, "hero_count")
        skill_count = _metadata_int(metadata, "skill_count")
        names = set(handle.keys())

        kind_weight = handle.get_tensor("kind.weight")
        if int(kind_weight.size) % ACTION_KIND_SLOTS != 0:
            raise ValueError("kind.weight 长度不能被动作类别数整除")
        hidden = int(kind_weight.size) // ACTION_KIND_SLOTS

        layer_indices = sorted(
            int(name.split(".")[1])
            for name in names
            if name.startswith("trunk.") and name.endswith(".weight")
        )
        if not layer_indices:
            raise ValueError("初始权重缺少 trunk.* 张量")
        layers = layer_indices[-1] + 1
        if sorted(layer_indices) != list(range(layers)):
            raise ValueError(f"trunk 层号不连续：{layer_indices}")

        trunk_weight = handle.get_tensor("trunk.0.weight")
        if hidden <= 0 or int(trunk_weight.size) % hidden != 0:
            raise ValueError("trunk.0.weight 长度与 hidden 不符")
        obs_dim = int(trunk_weight.size) // hidden

        card_table = handle.get_tensor("card.emb")
        if card_count <= 0 or int(card_table.size) % card_count != 0:
            raise ValueError("card.emb 长度与 metadata card_count 不符")
        card_emb = int(card_table.size) // card_count

        cand_weight = handle.get_tensor("cand.0.weight")
        if hidden <= 0 or int(cand_weight.size) % hidden != 0:
            raise ValueError("cand.0.weight 长度与 hidden 不符")
        candidate_token = int(cand_weight.size) // hidden
        feature_dim = candidate_token - 4 * card_emb - hidden
        if feature_dim <= 0:
            raise ValueError(f"候选 token 宽度 {candidate_token} 推导出非法特征宽度")

        # 嵌入表行数必须与 metadata 一致、load_safetensors 会再次校验。
        for name, count in (
            ("card.emb", card_count),
            ("hero.emb", hero_count),
            ("skill.emb", skill_count),
        ):
            if name not in names:
                raise ValueError(f"初始权重缺少 {name}")
            size = int(handle.get_tensor(name).size)
            if count <= 0 or size % count != 0:
                raise ValueError(f"{name} 长度与 metadata 条目数 {count} 不符")

    config = ModelConfig(
        hidden=hidden,
        layers=layers,
        card_emb=card_emb,
        obs_dim=obs_dim,
        feature_dim=feature_dim,
    )
    mx.random.seed(0)
    model = Policy(config)
    load_safetensors(model, target)
    return model, config, dict(metadata)


def _metadata_int(metadata: Mapping[str, str], key: str) -> int:
    raw = metadata.get(key)
    if raw is None:
        raise ValueError(f"初始权重缺少 metadata {key}")
    try:
        value = int(raw)
    except ValueError as error:
        raise ValueError(f"metadata {key}={raw!r} 不是整数") from error
    if value <= 0:
        raise ValueError(f"metadata {key} 必须为正、实际为 {value}")
    return value


# ---------------------------------------------------------------------------
# 损失与训练
# ---------------------------------------------------------------------------


def _logits(model: Policy, dataset: DemoDataset, index: int) -> mx.array:
    span = dataset.candidate_slice(index)
    scores = forward_scored(
        model,
        dataset.obs[index],
        dataset.features[span],
        dataset.cards[span],
        dataset.heroes[span],
        dataset.skills[span],
        dataset.targets[span],
        dataset.kinds[span],
    )
    return scores["logits"]


def _sample_loss(model: Policy, dataset: DemoDataset, index: int) -> mx.array:
    """`-log softmax(hierarchical_logits)[chosen]`。

    普通招募时模型返回的 `logits` 已是层级 log 概率、再做一次 log-softmax
    与直接取负 log 概率等价(概率和为 1)、选英雄整批时模型返回原始分数、
    这里同样正确。
    """
    logits = _logits(model, dataset, index)
    logp = logits - mx.logsumexp(logits)
    return -logp[int(dataset.chosen[index])]


def _bucket_inputs(
    dataset: DemoDataset, bucket_indices: npt.NDArray[np.int64], count: int
) -> tuple[
    npt.NDArray[np.float32],
    npt.NDArray[np.float32],
    npt.NDArray[np.int32],
    npt.NDArray[np.int32],
    npt.NDArray[np.int32],
    npt.NDArray[np.int32],
    npt.NDArray[np.int32],
    npt.NDArray[np.int64],
]:
    """把同一候选数的决策 gather 成 `(B, ...)` 批输入, 不走 Python 逐样本循环。"""
    indices = np.asarray(bucket_indices, dtype=np.int64)
    starts = dataset.candidate_offsets[indices]
    positions = starts[:, None] + np.arange(count, dtype=np.int64)[None, :]
    return (
        dataset.obs[indices],
        dataset.features[positions],
        dataset.cards[positions],
        dataset.heroes[positions],
        dataset.skills[positions],
        dataset.targets[positions],
        dataset.kinds[positions],
        dataset.chosen[indices],
    )


def _score_bucket(
    model: Policy,
    dataset: DemoDataset,
    bucket_indices: npt.NDArray[np.int64],
    count: int,
) -> tuple[mx.array, npt.NDArray[np.int64], npt.NDArray[np.int32]]:
    """对一个候选数一致的 bucket 做前向, 返回整行 log 概率、教师动作与类别。"""
    (
        obs_batch,
        features_batch,
        cards_batch,
        heroes_batch,
        skills_batch,
        targets_batch,
        kinds_batch,
        actions,
    ) = _bucket_inputs(dataset, bucket_indices, count)
    logits = model.bucket_logits(
        mx.array(obs_batch),
        mx.array(features_batch),
        mx.array(cards_batch),
        mx.array(heroes_batch),
        mx.array(skills_batch),
        mx.array(targets_batch),
        mx.array(kinds_batch),
    )
    return logits, actions, kinds_batch


def _bucket_counts(
    dataset: DemoDataset, indices: npt.NDArray[np.int64]
) -> npt.NDArray[np.int64]:
    offsets = dataset.candidate_offsets
    return offsets[indices + 1] - offsets[indices]


def _batch_loss(model: Policy, dataset: DemoDataset, indices: Sequence[int]) -> mx.array:
    """批量前向：按候选数分桶调用 `score_batch`, 避免逐样本循环。"""
    if not indices:
        return mx.array(0.0, dtype=mx.float32)

    indices_arr = np.asarray(indices, dtype=np.int64)
    counts = _bucket_counts(dataset, indices_arr)

    all_logps: list[mx.array] = []
    for count in np.unique(counts):
        bucket_indices = indices_arr[counts == count]
        if bucket_indices.size == 0:
            continue
        logits, actions, _ = _score_bucket(model, dataset, bucket_indices, int(count))
        chosen = mx.take_along_axis(
            logits, mx.array(actions, dtype=mx.int32)[:, None], axis=1
        ).reshape((-1,))
        all_logps.append(chosen)

    if not all_logps:
        return mx.array(0.0, dtype=mx.float32)

    logps = mx.concatenate(all_logps)
    return -logps.mean()


def evaluate(
    model: Policy,
    dataset: DemoDataset,
    indices: Sequence[int] | npt.NDArray[np.int64] | None = None,
) -> tuple[float, float]:
    """返回 `(准确率, 平均交叉熵)`、`indices` 缺省为全量。"""
    order = (
        np.arange(dataset.samples, dtype=np.int64)
        if indices is None
        else np.asarray(indices, dtype=np.int64)
    )
    if order.size == 0:
        return 0.0, 0.0

    correct = 0
    total_loss = 0.0
    for start in range(0, int(order.size), DEFAULT_EVAL_BATCH):
        chunk = order[start : start + DEFAULT_EVAL_BATCH]
        counts = _bucket_counts(dataset, chunk)

        for count in np.unique(counts):
            bucket_indices = chunk[counts == count]
            if bucket_indices.size == 0:
                continue

            logits_bucket, actions, _ = _score_bucket(
                model, dataset, bucket_indices, int(count)
            )
            mx.eval(logits_bucket)
            logits = np.array(logits_bucket, dtype=np.float64)
            rows = np.arange(logits.shape[0])
            predictions = logits.argmax(axis=1)
            total_loss += float(np.sum(-logits[rows, actions]))
            correct += int(np.sum(predictions == actions))

    count = int(order.size)
    return correct / count, total_loss / count


def evaluate_with_kind_accuracy(
    model: Policy,
    dataset: DemoDataset,
    indices: Sequence[int] | npt.NDArray[np.int64] | None = None,
) -> dict[str, float]:
    """返回 top-1 准确率、交叉熵、kind 准确率与随机基线。

    56 个候选里 top-1 太苛刻; 按候选的动作类别(kind)比较更能反映策略
    是否学到教师的动作类型。随机基线取 `1 / 平均候选数`。
    """
    order = (
        np.arange(dataset.samples, dtype=np.int64)
        if indices is None
        else np.asarray(indices, dtype=np.int64)
    )
    if order.size == 0:
        return {
            "top1_accuracy": 0.0,
            "loss": 0.0,
            "kind_accuracy": 0.0,
            "random_baseline": 0.0,
            "samples": 0.0,
        }

    correct = 0
    kind_correct = 0
    total_loss = 0.0
    counts_all: list[npt.NDArray[np.int64]] = []
    for start in range(0, int(order.size), DEFAULT_EVAL_BATCH):
        chunk = order[start : start + DEFAULT_EVAL_BATCH]
        counts = _bucket_counts(dataset, chunk)
        counts_all.append(counts)
        for count in np.unique(counts):
            bucket_indices = chunk[counts == count]
            if bucket_indices.size == 0:
                continue

            logits_bucket, actions, kinds_batch = _score_bucket(
                model, dataset, bucket_indices, int(count)
            )
            mx.eval(logits_bucket)
            logits = np.array(logits_bucket, dtype=np.float64)
            rows = np.arange(logits.shape[0])
            predictions = logits.argmax(axis=1)
            correct += int(np.sum(predictions == actions))
            kind_correct += int(
                np.sum(kinds_batch[rows, predictions] == kinds_batch[rows, actions])
            )
            total_loss += float(np.sum(-logits[rows, actions]))

    count = int(order.size)
    avg_candidates = float(np.concatenate(counts_all).mean())
    return {
        "top1_accuracy": correct / count,
        "loss": total_loss / count,
        "kind_accuracy": kind_correct / count,
        "random_baseline": (1.0 / avg_candidates) if avg_candidates > 0 else 0.0,
        "samples": float(count),
    }


@dataclass
class _ValidationTracker:
    """记录验证集最佳准确率与权重, 负责 patience 判定与恢复。"""

    patience: int
    min_delta: float
    best_accuracy: float = -1.0
    best_epoch: int = 0
    best_weights: Any = None
    counter: int = 0
    triggered: bool = False

    def update(self, accuracy: float, epoch: int, model: Policy) -> bool:
        # 第一次评估无条件记最佳, 避免 min_delta 较大时没有任何最佳权重可恢复。
        if self.best_weights is None or accuracy > self.best_accuracy + self.min_delta:
            self.best_accuracy = accuracy
            self.best_epoch = epoch
            self.counter = 0
            # MLX 数组不可变; 保存参数树引用即可固定最佳权重。
            self.best_weights = model.parameters()
            return False
        self.counter += 1
        if self.counter >= self.patience:
            self.triggered = True
            return True
        return False

    def restore(self, model: Policy) -> None:
        if self.best_weights is not None:
            model.update(self.best_weights)


def _write_bc_progress(
    path: Path,
    epochs_done: int,
    initial_accuracy: float,
    initial_loss: float,
    tracker: _ValidationTracker,
) -> None:
    """原子写入行为克隆进度与早停状态,供续跑恢复。"""
    payload = {
        "schema": 1,
        "epochs_done": epochs_done,
        "initial_accuracy": initial_accuracy,
        "initial_loss": initial_loss,
        "best_accuracy": tracker.best_accuracy,
        "best_epoch": tracker.best_epoch,
        "counter": tracker.counter,
        "triggered": tracker.triggered,
    }
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
    tmp.replace(path)


def train_model(
    model: Policy,
    dataset: DemoDataset,
    *,
    epochs: int = DEFAULT_EPOCHS,
    batch_size: int = DEFAULT_BATCH_SIZE,
    lr: float = DEFAULT_LR,
    seed: int = 0,
    validation_split: float = DEFAULT_VALIDATION_SPLIT,
    eval_interval: int = DEFAULT_EVAL_INTERVAL,
    patience: int = DEFAULT_PATIENCE,
    early_stopping_min_delta: float = 1e-4,
    log_path: str | Path | None = None,
    resume: bool = False,
    checkpoint_dir: str | Path | None = None,
) -> BehaviorCloningResult:
    """跑最多 `epochs` 轮交叉熵训练, 验证集早停并返回评估结果。

    20% 演示划作验证集, 每 `eval_interval` 轮在验证集上评估一次
    top-1 准确率; 连续 `patience` 次无改善就恢复最佳权重并停止。
    验证集不参与训练。
    """
    if epochs < 1:
        raise ValueError("epochs 至少为 1")
    if batch_size < 1:
        raise ValueError("batch_size 至少为 1")
    if eval_interval < 1:
        raise ValueError("eval_interval 至少为 1")
    if patience < 1:
        raise ValueError("patience 至少为 1")
    if not 0.0 <= validation_split < 1.0:
        raise ValueError("validation_split 必须在 [0, 1) 内")
    if dataset.samples < 1:
        raise ValueError("演示没有样本")

    initial_accuracy, initial_loss = evaluate(model, dataset)
    loss_and_grad = value_and_grad(model, _batch_loss)
    optimizer = optim.Adam(learning_rate=lr)
    rng = np.random.default_rng(seed)

    if validation_split > 0.0 and dataset.samples > 1:
        shuffled = rng.permutation(dataset.samples).astype(np.int64)
        val_size = max(1, int(dataset.samples * validation_split))
        val_indices = shuffled[:val_size]
        train_indices = shuffled[val_size:]
    else:
        val_indices = np.array([], dtype=np.int64)
        train_indices = np.arange(dataset.samples, dtype=np.int64)

    tracker = _ValidationTracker(patience, early_stopping_min_delta)
    checkpoint_path = Path(checkpoint_dir) / CHECKPOINT_FILE if checkpoint_dir else None
    progress_path = Path(checkpoint_dir) / PROGRESS_FILE if checkpoint_dir else None
    best_path = Path(checkpoint_dir) / BEST_FILE if checkpoint_dir else None
    start_epoch = 0
    if checkpoint_path is not None and progress_path is not None:
        if resume:
            if not progress_path.is_file():
                raise ValueError(f"没有可续训的进度记录：{progress_path};请先重跑本阶段")
            if not checkpoint_path.is_file():
                raise ValueError(f"没有可续训的检查点：{checkpoint_path};请先重跑本阶段")
            model_state, optimizer_state, start_epoch, _ = load_checkpoint(
                checkpoint_path, full_coverage=False
            )
            model.update(mlx_utils.tree_unflatten(list(model_state.items())), strict=True)
            optimizer.state = optimizer_state
            saved = json.loads(progress_path.read_text(encoding="utf-8"))
            initial_accuracy = float(saved.get("initial_accuracy", initial_accuracy))
            initial_loss = float(saved.get("initial_loss", initial_loss))
            tracker.best_accuracy = float(saved.get("best_accuracy", -1.0))
            tracker.best_epoch = int(saved.get("best_epoch", 0))
            tracker.counter = int(saved.get("counter", 0))
            tracker.triggered = bool(saved.get("triggered", False))
            if best_path is not None and best_path.is_file():
                best_state, _, _, _ = load_checkpoint(best_path, full_coverage=False)
                tracker.best_weights = mlx_utils.tree_unflatten(list(best_state.items()))
        elif checkpoint_path.exists() or progress_path.exists():
            raise ValueError(
                f"产物目录已有检查点({checkpoint_path});要续训请加 --resume,或先清理该目录"
            )

    handle = _open_log(log_path)
    print(f"进度[行为克隆]：{start_epoch}/{epochs} 轮", flush=True)
    completed_epochs = start_epoch
    try:
        for epoch in range(start_epoch, epochs) if not tracker.triggered else ():
            order = rng.permutation(train_indices.size)
            for start in range(0, int(train_indices.size), batch_size):
                batch = [
                    int(train_indices[index])
                    for index in order[start : start + batch_size]
                ]
                loss, grads = loss_and_grad(model, dataset, batch)
                mx.eval(loss, grads)
                _apply_trainable_update(model, optimizer, grads)
                mx.eval(model.parameters())
            completed_epochs = epoch + 1
            # 每轮只在验证集上评估; 全量指标留到训练结束算一次,
            # 避免 20 轮 x 上百万决策的逐样本前向拖长训练。
            if val_indices.size > 0:
                epoch_metrics = evaluate_with_kind_accuracy(model, dataset, val_indices)
                epoch_accuracy = epoch_metrics["top1_accuracy"]
                epoch_loss = epoch_metrics["loss"]
            else:
                epoch_accuracy = 0.0
                epoch_loss = 0.0
            print(
                f"进度[行为克隆]：{epoch + 1}/{epochs} 轮"
                f"(loss={epoch_loss:.6f},val_accuracy={epoch_accuracy:.4f})",
                flush=True,
            )
            if handle is not None:
                handle.write(
                    json.dumps(
                        {
                            "kind": "epoch",
                            "epoch": epoch + 1,
                            "loss": epoch_loss,
                            "accuracy": epoch_accuracy,
                        }
                    )
                    + "\n"
                )
                handle.flush()

            if checkpoint_path is not None:
                save_checkpoint(
                    model,
                    optimizer,
                    step=completed_epochs,
                    metadata={},
                    path=checkpoint_path,
                )
            if progress_path is not None:
                _write_bc_progress(
                    progress_path,
                    completed_epochs,
                    initial_accuracy,
                    initial_loss,
                    tracker,
                )
            if val_indices.size == 0:
                continue
            if (epoch + 1) % eval_interval != 0 and epoch + 1 != epochs:
                continue
            if handle is not None:
                handle.write(
                    json.dumps(
                        {
                            "kind": "validation",
                            "epoch": epoch + 1,
                            "accuracy": epoch_accuracy,
                        }
                    )
                    + "\n"
                )
                handle.flush()
            improved = tracker.update(epoch_accuracy, epoch + 1, model)
            if (
                checkpoint_path is not None
                and best_path is not None
                and tracker.best_epoch == epoch + 1
                and tracker.best_weights is not None
            ):
                save_checkpoint(
                    model,
                    optimizer,
                    step=tracker.best_epoch,
                    metadata={},
                    path=best_path,
                )
            if progress_path is not None:
                _write_bc_progress(
                    progress_path,
                    completed_epochs,
                    initial_accuracy,
                    initial_loss,
                    tracker,
                )
            if improved:
                tracker.restore(model)
                if handle is not None:
                    handle.write(
                        json.dumps(
                            {
                                "kind": "early_stop",
                                "epoch": epoch + 1,
                                "best_epoch": tracker.best_epoch,
                                "best_accuracy": tracker.best_accuracy,
                            }
                        )
                        + "\n"
                    )
                    handle.flush()
                break
    finally:
        if handle is not None:
            handle.close()

    # 计划 2.2 要求最终模型是最佳验证权重;续训结束后同样恢复。
    tracker.restore(model)

    final_metrics = evaluate_with_kind_accuracy(model, dataset)
    validation_metrics = (
        evaluate_with_kind_accuracy(model, dataset, val_indices)
        if val_indices.size > 0
        else final_metrics
    )
    if checkpoint_dir is not None:
        for leftover in (checkpoint_path, progress_path, best_path):
            if leftover is not None:
                leftover.unlink(missing_ok=True)
    return BehaviorCloningResult(
        epochs=completed_epochs,
        samples=dataset.samples,
        initial_accuracy=initial_accuracy,
        accuracy=final_metrics["top1_accuracy"],
        initial_loss=initial_loss,
        final_loss=final_metrics["loss"],
        kind_accuracy=final_metrics["kind_accuracy"],
        random_baseline=final_metrics["random_baseline"],
        validation_accuracy=validation_metrics["top1_accuracy"],
        validation_kind_accuracy=validation_metrics["kind_accuracy"],
        validation_random_baseline=validation_metrics["random_baseline"],
        validation_samples=int(val_indices.size),
        early_stopped=tracker.triggered,
        best_epoch=tracker.best_epoch,
    )


def _apply_trainable_update(
    model: Policy, optimizer: optim.Adam, grads: Any
) -> None:
    """只把可训练前缀的梯度交给优化器、其余张量不更新。"""
    flat_params = _flat(model.parameters())
    flat_grads = _flat(grads)
    trainable = {
        name: flat_params[name]
        for name in flat_params
        if name.startswith(TRAINED_PREFIXES)
    }
    missing = [name for name in trainable if name not in flat_grads]
    if missing:
        raise ValueError(f"可训练张量缺少梯度：{missing}")
    trainable_grads = {name: flat_grads[name] for name in trainable}
    updated = optimizer.apply_gradients(trainable_grads, trainable)
    mx.eval(list(updated.values()))
    flat_params.update(updated)
    model.update(mlx_utils.tree_unflatten(list(flat_params.items())), strict=True)


def _flat(tree: Any) -> dict[str, mx.array]:
    return dict(mlx_utils.tree_flatten(tree))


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
    init_metadata: Mapping[str, str], dataset: DemoDataset, result: BehaviorCloningResult
) -> dict[str, str]:
    """R11 的 5 个键原样来自 init、另写训练摘要。"""
    metadata = {key: str(init_metadata[key]) for key in REQUIRED_METADATA}
    metadata.update(
        {
            "strategy_version": dataset.strategy_version,
            "accuracy": f"{result.accuracy:.6f}",
            "initial_accuracy": f"{result.initial_accuracy:.6f}",
            "epochs": str(result.epochs),
            "samples": str(result.samples),
        }
    )
    return metadata


def save_deploy(
    model: Policy,
    init_metadata: Mapping[str, str],
    dataset: DemoDataset,
    out_dir: str | Path,
    result: BehaviorCloningResult,
) -> Path:
    target = Path(out_dir) / DEPLOY_FILE
    save_safetensors(model, target, deploy_metadata(init_metadata, dataset, result))
    return target


def write_summary(
    config: ModelConfig,
    dataset: DemoDataset,
    out_dir: str | Path,
    result: BehaviorCloningResult,
) -> Path:
    target = Path(out_dir) / SUMMARY_FILE
    payload = {
        "accuracy": result.accuracy,
        "top1_accuracy": result.accuracy,
        "kind_accuracy": result.kind_accuracy,
        "random_baseline": result.random_baseline,
        "initial_accuracy": result.initial_accuracy,
        "initial_loss": result.initial_loss,
        "final_loss": result.final_loss,
        "epochs": result.epochs,
        "samples": result.samples,
        "early_stopped": result.early_stopped,
        "best_epoch": result.best_epoch,
        "validation_accuracy": result.validation_accuracy,
        "validation_top1_accuracy": result.validation_accuracy,
        "validation_kind_accuracy": result.validation_kind_accuracy,
        "validation_random_baseline": result.validation_random_baseline,
        "validation_samples": result.validation_samples,
        "catalog_hash": dataset.catalog_hash,
        "strategy_version": dataset.strategy_version,
        "hidden": config.hidden,
        "layers": config.layers,
        "card_emb": config.card_emb,
        "obs_dim": config.obs_dim,
        "feature_dim": config.feature_dim,
    }
    target.write_text(
        json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    return target


# ---------------------------------------------------------------------------
# 入口
# ---------------------------------------------------------------------------


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="python -m train.behavior_cloning",
        description="用 Rust teacher-demos 的演示做行为克隆、热启动单座位构筑。",
    )
    parser.add_argument("--demos", required=True, nargs="+", type=Path, help="demos-*.bin(可多个)")
    parser.add_argument("--init", required=True, type=Path, help="棋盘估值 deploy.safetensors")
    parser.add_argument("--out", required=True, type=Path, help="产物目录")
    parser.add_argument("--epochs", type=int, default=DEFAULT_EPOCHS)
    parser.add_argument("--batch-size", type=int, default=DEFAULT_BATCH_SIZE)
    parser.add_argument("--lr", type=float, default=DEFAULT_LR)
    parser.add_argument("--seed", type=int, default=0)
    parser.add_argument(
        "--max-demos-mb",
        type=int,
        default=DEFAULT_MAX_DEMOS_BYTES // (1024 * 1024),
        help="演示文件体积上限(MB); 默认 512",
    )
    parser.add_argument(
        "--resume",
        action="store_true",
        help="从 out 目录的检查点与进度记录续训,补满剩余 epoch",
    )
    args = parser.parse_args(argv)

    try:
        limit = args.max_demos_mb * 1024 * 1024
        dataset = concat_demos([load_demos(path, max_bytes=limit) for path in args.demos])
        model, config, init_metadata = load_init(args.init)
        if dataset.obs_dim != config.obs_dim:
            raise ValueError(
                f"演示 obs 宽度 {dataset.obs_dim} 与初始权重 {config.obs_dim} 不符"
            )
        if dataset.feature_dim != config.feature_dim:
            raise ValueError(
                f"演示特征宽度 {dataset.feature_dim} 与初始权重 {config.feature_dim} 不符"
            )
        out = Path(args.out)
        out.mkdir(parents=True, exist_ok=True)
        result = train_model(
            model,
            dataset,
            epochs=args.epochs,
            batch_size=args.batch_size,
            lr=args.lr,
            seed=args.seed,
            log_path=out / METRICS_FILE,
            resume=args.resume,
            checkpoint_dir=out,
        )
        save_deploy(model, init_metadata, dataset, out, result)
        write_summary(config, dataset, out, result)
    except (OSError, ValueError) as error:
        print(f"错误：{error}", file=sys.stderr)
        return 1

    stop = f"早停于第 {result.best_epoch} 轮" if result.early_stopped else "未触发早停"
    print(
        f"行为克隆完成：{result.epochs} 轮({stop})、{result.samples} 条演示、"
        f"准确率 {result.initial_accuracy:.4f} → {result.accuracy:.4f}、"
        f"kind {result.kind_accuracy:.4f}(随机 {result.random_baseline:.4f})、"
        f"产物写入 {Path(args.out)}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
