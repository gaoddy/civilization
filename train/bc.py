"""C1 行为克隆(BC)：用 R9 教师演示热启动策略网络。

演示由 Rust `ai-train teacher-demos` 生成：每行一条决策、`chosen` 是教师动作
在该决策候选列表中的下标。候选顺序与 `ai_model::forward_scored` 的 `logits`
一致(`hierarchical_logits` 只改变归一化范围、不改变顺序)、因此损失直接用
``-log softmax(logits)[chosen]``。

只训练动作分支(候选、注意力、类别与组内头以及三张嵌入); 主干 `trunk.*`、
价值头 `value.*` 与选英雄头 `hero_head.*` 原样保留自 `--init`。C1/C2 从 C0 取
主干与价值头作 critic, 一旦 BC 改动主干, 冻结的价值头就会配到漂移后的主干上,
价值奖励与评论家静默失真。因此 `deploy.safetensors` 可以把 BC 目录直接作为
`train-c1 --c0` 传入, 同时提供策略热启动与未漂移的 critic。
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
from typing import Any, cast

import mlx.core as mx
import mlx.optimizers as optim
import mlx.utils as mlx_utils
import numpy as np
import numpy.typing as npt
from mlx.nn.utils import value_and_grad
from safetensors import safe_open

from train.model import (
    ACTION_KIND_SLOTS,
    ModelConfig,
    Policy,
    forward_scored,
    load_safetensors,
    save_safetensors,
)

DEFAULT_EPOCHS = 3
DEFAULT_BATCH_SIZE = 256
DEFAULT_LR = 3e-4
DEFAULT_EVAL_BATCH = 512
#: 演示文件硬上限; 超过直接拒绝, 避免 GB 级输入把内存吃穿。
DEFAULT_MAX_DEMOS_BYTES = 512 * 1024 * 1024
#: 超过该体积先告警, 提示演示数据已到需要压缩/分批的规模。
WARN_DEMOS_BYTES = 128 * 1024 * 1024

DEPLOY_FILE = "deploy.safetensors"
SUMMARY_FILE = "bc.json"
METRICS_FILE = "metrics.jsonl"

#: 只更新这些前缀下的张量、其余(`trunk.*`、`value.*`、`hero_head.*`)保持 init 原值。
TRAINED_PREFIXES = (
    "cand.",
    "attn.",
    "kind.",
    "group.",
    "card.emb",
    "hero.emb",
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
class DemoDataset:
    """一份已校验的教师演示。"""

    #: `(samples, obs_dim)` 的观测矩阵。
    obs: npt.NDArray[np.float32]
    #: 每条决策的候选特征、形状 `(candidates, feature_dim)`。
    features: tuple[npt.NDArray[np.float32], ...]
    cards: tuple[npt.NDArray[np.int32], ...]
    heroes: tuple[npt.NDArray[np.int32], ...]
    skills: tuple[npt.NDArray[np.int32], ...]
    targets: tuple[npt.NDArray[np.int32], ...]
    kinds: tuple[npt.NDArray[np.int32], ...]
    #: 每条决策的教师动作下标。
    chosen: npt.NDArray[np.int64]
    strategy_version: str

    @property
    def samples(self) -> int:
        return int(self.obs.shape[0])

    @property
    def obs_dim(self) -> int:
        return int(self.obs.shape[1])

    @property
    def feature_dim(self) -> int:
        return int(self.features[0].shape[1]) if self.features else 0


@dataclass(frozen=True)
class BCResult:
    """一次 BC 训练的评估结果。"""

    epochs: int
    samples: int
    initial_accuracy: float
    accuracy: float
    initial_loss: float
    final_loss: float


# ---------------------------------------------------------------------------
# 数据读取
# ---------------------------------------------------------------------------


def load_demos(
    path: str | Path, *, max_bytes: int = DEFAULT_MAX_DEMOS_BYTES
) -> DemoDataset:
    """流式读取 JSONL 演示并校验字段长度、下标范围与版本一致性。

    逐行解析、不把整个文件读成字符串; `max_bytes` 是文件体积硬上限。
    """
    target = Path(path)
    size = target.stat().st_size
    if size > max_bytes:
        raise ValueError(
            f"演示文件 {target} 体积 {size} 字节超过上限 {max_bytes}; "
            "请压缩或分批生成"
        )
    if size > WARN_DEMOS_BYTES:
        print(
            f"警告：演示文件 {target} 体积 {size / (1024 * 1024):.1f} MB, "
            "已进入需要分批/压缩的规模",
            file=sys.stderr,
        )

    obs_rows: list[npt.NDArray[np.float32]] = []
    feature_rows: list[npt.NDArray[np.float32]] = []
    card_rows: list[npt.NDArray[np.int32]] = []
    hero_rows: list[npt.NDArray[np.int32]] = []
    skill_rows: list[npt.NDArray[np.int32]] = []
    target_rows: list[npt.NDArray[np.int32]] = []
    kind_rows: list[npt.NDArray[np.int32]] = []
    chosen: list[int] = []
    versions: set[str] = set()
    obs_dim: int | None = None
    feature_dim: int | None = None
    number = 0

    with target.open(encoding="utf-8") as handle:
        for line in handle:
            if not line.strip():
                continue
            number += 1
            value: Any = json.loads(line)
            if not isinstance(value, dict):
                raise ValueError(f"{target} 第 {number} 行不是 JSON 对象")
            row = cast(dict[str, Any], value)

            observation = _float_list(row.get("obs"), "obs", number)
            if obs_dim is None:
                obs_dim = len(observation)
            elif len(observation) != obs_dim:
                raise ValueError(
                    f"第 {number} 行 obs 长度 {len(observation)} 与首行 {obs_dim} 不符"
                )

            features_value = row.get("features")
            if not isinstance(features_value, list) or not features_value:
                raise ValueError(f"第 {number} 行 features 应为非空数组")
            features: list[list[float]] = []
            for position, candidate in enumerate(features_value):
                features.append(_float_list(candidate, f"features[{position}]", number))
            if feature_dim is None:
                feature_dim = len(features[0])
                if feature_dim == 0:
                    raise ValueError(f"第 {number} 行 features 的候选宽度为 0")
            if any(len(values) != feature_dim for values in features):
                raise ValueError(f"第 {number} 行 features 的候选宽度不一致")

            count = len(features)
            cards = _int_list(row.get("cards"), "cards", number)
            heroes = _int_list(row.get("heroes"), "heroes", number)
            skills = _int_list(row.get("skills"), "skills", number)
            targets = _int_list(row.get("targets"), "targets", number)
            kinds = _int_list(row.get("kinds"), "kinds", number)
            for name, values in (
                ("cards", cards),
                ("heroes", heroes),
                ("skills", skills),
                ("targets", targets),
                ("kinds", kinds),
            ):
                if len(values) != count:
                    raise ValueError(
                        f"第 {number} 行 {name} 长度 {len(values)} 与候选数 {count} 不符"
                    )
            if any(kind < 0 or kind >= ACTION_KIND_SLOTS for kind in kinds):
                raise ValueError(f"第 {number} 行 kinds 超出 [0, {ACTION_KIND_SLOTS})")

            chosen_value = row.get("chosen")
            if isinstance(chosen_value, bool) or not isinstance(chosen_value, int):
                raise ValueError(f"第 {number} 行 chosen 应为整数")
            if not 0 <= chosen_value < count:
                raise ValueError(f"第 {number} 行 chosen={chosen_value} 超出候选数 {count}")

            version = row.get("strategy_version")
            if not isinstance(version, str) or not version:
                raise ValueError(f"第 {number} 行 strategy_version 应为非空字符串")
            versions.add(version)

            obs_rows.append(np.asarray(observation, dtype=np.float32))
            feature_rows.append(np.asarray(features, dtype=np.float32))
            card_rows.append(np.asarray(cards, dtype=np.int32))
            hero_rows.append(np.asarray(heroes, dtype=np.int32))
            skill_rows.append(np.asarray(skills, dtype=np.int32))
            target_rows.append(np.asarray(targets, dtype=np.int32))
            kind_rows.append(np.asarray(kinds, dtype=np.int32))
            chosen.append(chosen_value)

    if number == 0:
        raise ValueError(f"演示文件为空：{target}")
    if len(versions) != 1:
        raise ValueError(f"演示的 strategy_version 不一致：{sorted(versions)}")
    if obs_dim is None or obs_dim == 0:
        raise ValueError("演示的 obs 为空")
    obs = np.stack(obs_rows)
    if not bool(np.isfinite(obs).all()):
        raise ValueError("obs 含非有限值")

    return DemoDataset(
        obs=obs,
        features=tuple(feature_rows),
        cards=tuple(card_rows),
        heroes=tuple(hero_rows),
        skills=tuple(skill_rows),
        targets=tuple(target_rows),
        kinds=tuple(kind_rows),
        chosen=np.asarray(chosen, dtype=np.int64),
        strategy_version=next(iter(versions)),
    )


def _float_list(value: Any, field: str, line: int) -> list[float]:
    if not isinstance(value, list) or not value:
        raise ValueError(f"第 {line} 行 {field} 应为非空数组")
    result: list[float] = []
    for item in value:
        if isinstance(item, bool) or not isinstance(item, (int, float)):
            raise ValueError(f"第 {line} 行 {field} 含非数值项 {item!r}")
        number = float(item)
        if not np.isfinite(number):
            raise ValueError(f"第 {line} 行 {field} 含非有限值")
        result.append(number)
    return result


def _int_list(value: Any, field: str, line: int) -> list[int]:
    if not isinstance(value, list):
        raise ValueError(f"第 {line} 行 {field} 应为数组")
    result: list[int] = []
    for item in value:
        if isinstance(item, bool) or not isinstance(item, int):
            raise ValueError(f"第 {line} 行 {field} 含非整数项 {item!r}")
        result.append(item)
    return result


# ---------------------------------------------------------------------------
# init 加载与配置推导
# ---------------------------------------------------------------------------


def load_init(path: str | Path) -> tuple[Policy, ModelConfig, dict[str, str]]:
    """从 C0 `deploy.safetensors` 推导 512x4 配置并加载权重。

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
    scores = forward_scored(
        model,
        dataset.obs[index],
        dataset.features[index],
        dataset.cards[index],
        dataset.heroes[index],
        dataset.skills[index],
        dataset.targets[index],
        dataset.kinds[index],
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


def _batch_loss(model: Policy, dataset: DemoDataset, indices: Sequence[int]) -> mx.array:
    # Policy.forward_scored 一次只接受一份观测与一组候选(无 batch/segment 维),
    # 候选数又逐决策不同, 因此这里逐样本前向; 批量前向列为后续项。
    if not indices:
        return mx.array(0.0, dtype=mx.float32)
    losses = [_sample_loss(model, dataset, int(index)) for index in indices]
    return mx.stack(losses).mean()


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
        losses: list[mx.array] = []
        hits: list[mx.array] = []
        for raw in chunk:
            index = int(raw)
            logits = _logits(model, dataset, index)
            logp = logits - mx.logsumexp(logits)
            losses.append(-logp[int(dataset.chosen[index])])
            hits.append((mx.argmax(logits) == int(dataset.chosen[index])).astype(mx.int32))
        loss_array = mx.stack(losses)
        hit_array = mx.stack(hits)
        mx.eval(loss_array, hit_array)
        total_loss += float(np.sum(np.array(loss_array, dtype=np.float64)))
        correct += int(np.sum(np.array(hit_array)))
    count = int(order.size)
    return correct / count, total_loss / count


def train_model(
    model: Policy,
    dataset: DemoDataset,
    *,
    epochs: int = DEFAULT_EPOCHS,
    batch_size: int = DEFAULT_BATCH_SIZE,
    lr: float = DEFAULT_LR,
    seed: int = 0,
    log_path: str | Path | None = None,
) -> BCResult:
    """跑 `epochs` 轮交叉熵训练、返回训练前后的准确率与损失。"""
    if epochs < 1:
        raise ValueError("epochs 至少为 1")
    if batch_size < 1:
        raise ValueError("batch_size 至少为 1")
    if dataset.samples < 1:
        raise ValueError("演示没有样本")

    initial_accuracy, initial_loss = evaluate(model, dataset)
    loss_and_grad = value_and_grad(model, _batch_loss)
    optimizer = optim.Adam(learning_rate=lr)
    rng = np.random.default_rng(seed)
    handle = _open_log(log_path)
    final_loss = initial_loss
    accuracy = initial_accuracy
    try:
        for epoch in range(epochs):
            order = rng.permutation(dataset.samples)
            for start in range(0, dataset.samples, batch_size):
                batch = [int(index) for index in order[start : start + batch_size]]
                loss, grads = loss_and_grad(model, dataset, batch)
                mx.eval(loss, grads)
                final_loss = float(loss.item())
                _apply_trainable_update(model, optimizer, grads)
                mx.eval(model.parameters())  # type: ignore[no-untyped-call]
            accuracy, epoch_loss = evaluate(model, dataset)
            final_loss = epoch_loss
            print(
                f"epoch {epoch + 1}/{epochs}：loss={epoch_loss:.6f} accuracy={accuracy:.4f}"
            )
            if handle is not None:
                handle.write(
                    json.dumps(
                        {
                            "kind": "epoch",
                            "epoch": epoch + 1,
                            "loss": epoch_loss,
                            "accuracy": accuracy,
                        }
                    )
                    + "\n"
                )
                handle.flush()
    finally:
        if handle is not None:
            handle.close()

    return BCResult(
        epochs=epochs,
        samples=dataset.samples,
        initial_accuracy=initial_accuracy,
        accuracy=accuracy,
        initial_loss=initial_loss,
        final_loss=final_loss,
    )


def _apply_trainable_update(
    model: Policy, optimizer: optim.Adam, grads: Any
) -> None:
    """只把可训练前缀的梯度交给优化器、其余张量不更新。"""
    flat_params = _flat(model.parameters())  # type: ignore[no-untyped-call]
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
    return cast(dict[str, mx.array], dict(mlx_utils.tree_flatten(tree)))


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
    init_metadata: Mapping[str, str], dataset: DemoDataset, result: BCResult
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
    result: BCResult,
) -> Path:
    target = Path(out_dir) / DEPLOY_FILE
    save_safetensors(model, target, deploy_metadata(init_metadata, dataset, result))
    return target


def write_summary(
    config: ModelConfig,
    dataset: DemoDataset,
    out_dir: str | Path,
    result: BCResult,
) -> Path:
    target = Path(out_dir) / SUMMARY_FILE
    payload = {
        "accuracy": result.accuracy,
        "initial_accuracy": result.initial_accuracy,
        "initial_loss": result.initial_loss,
        "final_loss": result.final_loss,
        "epochs": result.epochs,
        "samples": result.samples,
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
        prog="python -m train.bc",
        description="用 Rust teacher-demos 的演示做行为克隆、热启动 C1。",
    )
    parser.add_argument("--demos", required=True, type=Path, help="演示 JSONL 路径")
    parser.add_argument("--init", required=True, type=Path, help="C0 deploy.safetensors")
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
    args = parser.parse_args(argv)

    try:
        dataset = load_demos(args.demos, max_bytes=args.max_demos_mb * 1024 * 1024)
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
        )
        save_deploy(model, init_metadata, dataset, out, result)
        write_summary(config, dataset, out, result)
    except (OSError, ValueError) as error:
        print(f"错误：{error}", file=sys.stderr)
        return 1

    print(
        f"BC 完成：{result.epochs} 轮、{result.samples} 条演示、"
        f"准确率 {result.initial_accuracy:.4f} → {result.accuracy:.4f}、"
        f"产物写入 {Path(args.out)}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
