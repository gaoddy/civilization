"""配合对照排序训练(臂 M)：读取 `control-pairs` 产物、按类别平衡后做 Bradley-Terry 排序。

数据复用棋盘估值的 `pairs.jsonl` + `obs.bin`;`controls.jsonl` 与数据行一一对应、
记录每条对照的类别(换牌/换站位)与引入的卡、用于类别加权和新机制卡子集指标。
"""

from __future__ import annotations

import json
from collections import Counter
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import mlx.core as mx
import mlx.optimizers as optim
import numpy as np
import numpy.typing as npt
from mlx.nn.utils import value_and_grad

from train.board_attention import BoardAttentionValue
from train.board_value import (
    DEFAULT_BATCH_SIZE,
    DEFAULT_EVAL_BATCH,
    DEFAULT_HELD_OUT,
    DEFAULT_LR,
    Dataset,
    _apply_trainable_update,
    load_dataset,
    value_batch,
)
from train.model import Policy

CONTROLS_FILE = "controls.jsonl"
KINDS = ("replace", "reposition", "effect", "order", "hero", "hero_recruit")
#: 与 Rust `control_pairs::NEW_MECHANIC_MINIONS` 一致：近期新机制涉及的商店随从。
FOCUS_CARDS = frozenset(
    {
        "bacteria-king", "crocodile-king", "giant-squid", "locust", "parasitic-wasp",
        "parrot", "penguin", "plant-photosynthesis", "python", "robot-dog", "salmon",
        "shiitake", "staghorn-coral", "steam-locomotive", "trypanosome",
        "viking-warrior", "virus-king", "war-elephant", "whale-shark", "cuttlefish",
        "nautilus-juvenile", "octopus-hunter", "tentacle-storm",
    }
)  # fmt: skip


@dataclass(frozen=True)
class Controls:
    """棋盘对数据加上逐条对照元数据。"""

    dataset: Dataset
    kinds: tuple[str, ...]
    #: 变体引入的卡;换站位为 None。
    introduced: tuple[str | None, ...]
    #: `a` 胜率减 `b` 胜率,用作软标签与样本权重。
    deltas: tuple[float, ...]
    #: 起始基准棋盘的组号;同组对照整组进训练集或留出集,避免跨集合泄漏。
    groups: tuple[int, ...]


def load_controls(root: str | Path) -> Controls:
    """读取 `<root>` 下的棋盘对数据与 `controls.jsonl`、行数或类别不符时抛 `ValueError`。"""
    directory = Path(root)
    dataset = load_dataset(directory)
    path = directory / CONTROLS_FILE
    if not path.is_file():
        raise ValueError(f"缺少对照元数据文件：{path}")
    lines = [line for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
    if len(lines) != dataset.pairs:
        raise ValueError(
            f"{CONTROLS_FILE} 行数与棋盘对不符：{len(lines)} 行、pairs={dataset.pairs}"
        )
    kinds: list[str] = []
    introduced: list[str | None] = []
    deltas: list[float] = []
    groups: list[int] = []
    for index, line in enumerate(lines):
        row = json.loads(line)
        kind = row.get("kind") if isinstance(row, dict) else None
        if kind not in KINDS:
            raise ValueError(f"{CONTROLS_FILE} 第 {index} 行 kind 非法：{kind!r}")
        card = row.get("introduced_card")
        if card is not None and not isinstance(card, str):
            raise ValueError(f"{CONTROLS_FILE} 第 {index} 行 introduced_card 应为字符串或 null")
        delta = row.get("delta")
        if isinstance(delta, bool) or not isinstance(delta, int | float):
            raise ValueError(f"{CONTROLS_FILE} 第 {index} 行 delta 应为数字")
        group = row.get("group")
        if isinstance(group, bool) or not isinstance(group, int):
            raise ValueError(f"{CONTROLS_FILE} 第 {index} 行 group 应为整数")
        kinds.append(kind)
        introduced.append(card)
        deltas.append(float(delta))
        groups.append(group)
    return Controls(
        dataset=dataset,
        kinds=tuple(kinds),
        introduced=tuple(introduced),
        deltas=tuple(deltas),
        groups=tuple(groups),
    )


def soft_targets(deltas: npt.ArrayLike) -> npt.NDArray[np.float32]:
    """胜率差 `[-1, 1]` 线性映射成 `a` 更强的概率 `[0, 1]`:差得越大标签越接近 0/1。"""
    values = np.asarray(deltas, dtype=np.float64)
    return np.clip(0.5 + values / 2.0, 0.0, 1.0).astype(np.float32)


def delta_weights(deltas: npt.ArrayLike) -> npt.NDArray[np.float32]:
    """按 `|delta|` 加权并归一到均值 1;全为 0 时退回等权。"""
    magnitude = np.abs(np.asarray(deltas, dtype=np.float64))
    mean = magnitude.mean() if magnitude.size else 0.0
    if mean <= 0.0:
        return np.ones(magnitude.size, dtype=np.float32)
    return (magnitude / mean).astype(np.float32)


def sample_weights(kinds: Sequence[str], deltas: Sequence[float]) -> npt.NDArray[np.float32]:
    """类别均衡权重乘以类别内按 `|delta|` 归一的权重:类别总权重不变,类别内强对照权重更大。"""
    weights = np.asarray(kind_weights(kinds), dtype=np.float32)
    kind_array = np.asarray(kinds)
    delta_array = np.asarray(deltas, dtype=np.float64)
    for kind in set(kinds):
        mask = kind_array == kind
        weights[mask] *= delta_weights(delta_array[mask])
    return weights


def kind_weights(kinds: Sequence[str]) -> list[float]:
    """让每个类别的总权重相等、全体权重之和等于样本数、避免多数类别淹没少数类别。"""
    total = len(kinds)
    if total == 0:
        return []
    counts = Counter(kinds)
    per_kind = total / len(counts)
    return [per_kind / counts[kind] for kind in kinds]


def ranking_accuracy(
    diff: npt.ArrayLike,
    wins: npt.ArrayLike,
    weights: npt.ArrayLike | None = None,
) -> float:
    """`diff = v_a - v_b` 的符号与标签一致的(加权)比例;空输入返回 0。"""
    diffs = np.asarray(diff, dtype=np.float64)
    labels = np.asarray(wins, dtype=np.float64) > 0.5
    if diffs.size == 0:
        return 0.0
    correct = ((diffs > 0.0) == labels).astype(np.float64)
    if weights is None:
        return float(correct.mean())
    weight = np.asarray(weights, dtype=np.float64)
    return float((correct * weight).sum() / weight.sum())


@dataclass(frozen=True)
class ControlResult:
    """一次对照排序训练在留出集上的结果。"""

    steps: int
    final_loss: float
    train_pairs: int
    held_out_pairs: int
    #: 留出集按类别加权后的排序准确率。
    accuracy: float
    accuracy_by_kind: dict[str, float]
    #: 留出集里引入新机制卡的对照准确率;留出集没有这类对照时为 None。
    focus_accuracy: float | None


def _value(model: Policy | BoardAttentionValue, obs: mx.array) -> mx.array:
    """臂 M 走 `value_batch`、臂 B 直接前向。"""
    if isinstance(model, BoardAttentionValue):
        return model(obs)
    return value_batch(model, obs)


def _update(model: Policy | BoardAttentionValue, optimizer: optim.Adam, grads: Any) -> None:
    """臂 M 只更新主干、价值头与英雄嵌入;臂 B 的全部参数都参与训练。"""
    if isinstance(model, BoardAttentionValue):
        model.update(optimizer.apply_gradients(grads, model.parameters()))
    else:
        _apply_trainable_update(model, optimizer, grads)


def _weighted_loss(
    model: Policy | BoardAttentionValue,
    obs_a: mx.array,
    obs_b: mx.array,
    wins: mx.array,
    weights: mx.array,
) -> mx.array:
    diff = _value(model, obs_a) - _value(model, obs_b)
    losses = mx.maximum(diff, 0.0) - diff * wins + mx.log1p(mx.exp(-mx.abs(diff)))
    return mx.sum(losses * weights) / mx.sum(weights)


def split_by_base(
    controls: Controls, held_out: float = DEFAULT_HELD_OUT
) -> tuple[npt.NDArray[np.int64], npt.NDArray[np.int64]]:
    """按起始基准棋盘的组号切分:同一基准的全部对照整组进训练或整组进留出。

    组号由对照生成端写入(`controls.jsonl` 的 `group`);招募期英雄对照的 `b` 是各自的
    回合末棋盘、逐条不同,不能再以 `b` 观测字节分组。组按首次出现顺序等距抽取留出。
    """
    if not 0.0 < held_out < 1.0:
        raise ValueError(f"held_out 必须在 (0, 1) 内、实际为 {held_out!r}")
    dataset = controls.dataset
    groups: dict[int, list[int]] = {}
    for index in range(dataset.pairs):
        groups.setdefault(controls.groups[index], []).append(index)
    step = max(2, round(1.0 / held_out))
    train: list[int] = []
    held: list[int] = []
    for position, members in enumerate(groups.values()):
        (held if position % step == 0 else train).extend(members)
    return (
        np.asarray(sorted(train), dtype=np.int64),
        np.asarray(sorted(held), dtype=np.int64),
    )


def _diffs(
    model: Policy | BoardAttentionValue, dataset: Dataset, indices: npt.NDArray[np.int64]
) -> npt.NDArray[np.float64]:
    obs = mx.array(dataset.obs)
    out = np.empty(indices.size, dtype=np.float64)
    for start in range(0, indices.size, DEFAULT_EVAL_BATCH):
        chunk = indices[start : start + DEFAULT_EVAL_BATCH]
        diff = _value(model, obs[mx.array(dataset.obs_a[chunk])]) - _value(
            model, obs[mx.array(dataset.obs_b[chunk])]
        )
        mx.eval(diff)
        out[start : start + chunk.size] = np.array(diff, dtype=np.float64)
    return out


def train_control_ranking(
    model: Policy | BoardAttentionValue,
    controls: Controls,
    *,
    steps: int,
    seed: int = 0,
    batch_size: int = DEFAULT_BATCH_SIZE,
    lr: float = DEFAULT_LR,
    held_out: float = DEFAULT_HELD_OUT,
) -> ControlResult:
    """按类别平衡权重做 `steps` 次 Bradley-Terry 更新、并在留出集上报告排序准确率。"""
    if steps < 1:
        raise ValueError("steps 至少为 1")
    if batch_size < 1:
        raise ValueError("batch_size 至少为 1")
    dataset = controls.dataset
    train_idx, held_idx = split_by_base(controls, held_out)
    if train_idx.size == 0:
        train_idx = np.arange(dataset.pairs, dtype=np.int64)
    weights_all = sample_weights(controls.kinds, controls.deltas)
    targets_all = soft_targets(controls.deltas)

    rng = np.random.default_rng(seed)
    obs = mx.array(dataset.obs)
    loss_and_grad = value_and_grad(model, _weighted_loss)
    optimizer = optim.Adam(learning_rate=lr)
    final_loss = float("nan")
    for _ in range(steps):
        picked = train_idx[rng.integers(0, train_idx.size, size=min(batch_size, train_idx.size))]
        loss, grads = loss_and_grad(
            model,
            obs[mx.array(dataset.obs_a[picked])],
            obs[mx.array(dataset.obs_b[picked])],
            mx.array(targets_all[picked]),
            mx.array(weights_all[picked]),
        )
        mx.eval(loss, grads)
        final_loss = float(loss.item())
        _update(model, optimizer, grads)
        mx.eval(model.parameters())

    diffs = _diffs(model, dataset, held_idx)
    wins = dataset.a_wins[held_idx]
    held_kinds = np.asarray([controls.kinds[i] for i in held_idx])
    held_weights = weights_all[held_idx]
    by_kind = {
        kind: ranking_accuracy(diffs[held_kinds == kind], wins[held_kinds == kind])
        for kind in KINDS
        if np.any(held_kinds == kind)
    }
    focus_mask = np.asarray([controls.introduced[i] in FOCUS_CARDS for i in held_idx], dtype=bool)
    return ControlResult(
        steps=steps,
        final_loss=final_loss,
        train_pairs=int(train_idx.size),
        held_out_pairs=int(held_idx.size),
        accuracy=ranking_accuracy(diffs, wins, held_weights),
        accuracy_by_kind=by_kind,
        focus_accuracy=(
            ranking_accuracy(diffs[focus_mask], wins[focus_mask]) if focus_mask.any() else None
        ),
    )


def main(argv: Sequence[str] | None = None) -> int:
    import argparse
    import sys
    from dataclasses import asdict

    from train.board_value import HIDDEN, LAYERS, TrainingResult, build_model, save_deploy

    parser = argparse.ArgumentParser(
        prog="python -m train.control_ranking",
        description="在 control-pairs 的对照数据上做按类别平衡的排序训练。",
    )
    parser.add_argument(
        "--data", required=True, type=Path, help="pairs.jsonl、obs.bin、controls.jsonl 所在目录"
    )
    parser.add_argument("--out", required=True, type=Path, help="产物目录")
    parser.add_argument("--steps", type=int, default=5000)
    parser.add_argument("--seed", type=int, default=0)
    parser.add_argument("--batch-size", type=int, default=DEFAULT_BATCH_SIZE)
    parser.add_argument("--lr", type=float, default=DEFAULT_LR)
    parser.add_argument(
        "--arm",
        choices=("mlp", "board"),
        default="mlp",
        help="mlp=臂 M(现有主干),board=臂 B(棋盘自注意力,不产出 deploy)",
    )
    args = parser.parse_args(argv)

    try:
        controls = load_controls(args.data)
        model: Policy | BoardAttentionValue
        if args.arm == "board":
            mx.random.seed(args.seed)
            model = BoardAttentionValue(
                obs_dim=controls.dataset.obs.shape[1], hidden=HIDDEN, layers=LAYERS
            )
        else:
            model = build_model(controls.dataset.header, args.seed)
        result = train_control_ranking(
            model,
            controls,
            steps=args.steps,
            seed=args.seed,
            batch_size=args.batch_size,
            lr=args.lr,
        )
        args.out.mkdir(parents=True, exist_ok=True)
        if isinstance(model, Policy):
            # 部署元数据沿用棋盘估值格式;对照训练不产出 Brier/ECE、写 0 占位。
            placeholder = TrainingResult(
                steps=result.steps,
                brier=0.0,
                ece=0.0,
                final_loss=result.final_loss,
                train_pairs=result.train_pairs,
                held_out_pairs=result.held_out_pairs,
                early_stopped=False,
                best_step=0,
                final_held_out_loss=result.final_loss,
                weight_decay=0.0,
            )
            save_deploy(model, controls.dataset.header, args.out, placeholder)
        summary = {"arm": args.arm, **asdict(result)}
        (args.out / "control-ranking.json").write_text(
            json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
    except (OSError, ValueError) as error:
        print(f"错误：{error}", file=sys.stderr)
        return 1

    print(
        f"训练完成：{result.steps} 步、训练 {result.train_pairs} 对、"
        f"留出 {result.held_out_pairs} 对、"
        f"accuracy={result.accuracy:.4f} by_kind={result.accuracy_by_kind} "
        f"focus={result.focus_accuracy}、产物写入 {args.out}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
