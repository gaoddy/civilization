"""训练检查点：`model.*` / `optimizer.*` 展平读写与续训状态恢复(E1)。

与推理产物严格区分
==================

- **检查点**(本模块)：张量名带 ``model.`` / ``optimizer.`` 前缀,另存
  ``step`` 与 metadata;只给 Python 训练栈自己续训用。
- **推理产物** ``deploy.safetensors``：张量名不带前缀,与 Rust
  `ai-model` 的 safetensors 布局一致,由 `train.model.save_safetensors` 写出。
  两者**不可混用**：Rust `Weights::load` 只认无前缀布局,而检查点需要同时
  保存优化器动量。

续训语义
========

`save_checkpoint` 写模型参数、优化器状态树(`mlx.optimizers.AdamW.state`,
含每个参数的 `m` / `v` 与优化器内部 `step`)以及训练轮次 `step`。重启时
`load_checkpoint` 返回可直接回填的三份状态：

.. code-block:: python

    model_state, optimizer_state, step, metadata = load_checkpoint(path)
    model.update(mlx.utils.tree_unflatten(list(model_state.items())), strict=True)
    optimizer.state = optimizer_state

LR 与熵退火按 `step` 确定性重算,因此不保存 RNG、联盟池或采样器累加器;
续训轨迹与不中断轨迹不逐位相同,但统计等价(见设计 §5.4 E1)。

metadata 约定
=============

- 值统一写成字符串(safetensors 只接受字符串 metadata);调用方传入非字符串
  值时用 JSON 编码。
- `weights_version` / `schema_version` 缺省填入当前镜像的 Rust 版本;加载时
  必须存在且与期望值一致,否则报错。
- `step` 由参数写入,加载时单独返回,不出现在返回的 metadata 里。
"""

from __future__ import annotations

import json
from collections.abc import Mapping
from pathlib import Path
from typing import Any, cast

import mlx.core as mx
import mlx.optimizers as optim
import mlx.utils as mlx_utils
import numpy as np
from mlx.nn.layers.base import Module
from safetensors import safe_open
from safetensors.numpy import save_file

#: 检查点里的模型参数前缀(推理产物没有前缀)。
MODEL_PREFIX = "model."
#: 检查点里的优化器状态前缀。
OPTIMIZER_PREFIX = "optimizer."

#: 与 Rust `ai_model::WEIGHTS_VERSION` 镜像;权重布局或估值语义变化时同步提升。
WEIGHTS_VERSION = 7
#: 与 Rust `ai_core::SCHEMA_VERSION` 镜像;观测/动作 schema 变化时同步提升。
SCHEMA_VERSION = 7

_METADATA_STEP = "step"
_METADATA_WEIGHTS_VERSION = "weights_version"
_METADATA_SCHEMA_VERSION = "schema_version"


def save_checkpoint(
    model: Module,
    optimizer: optim.Optimizer | Mapping[str, Any],
    step: int,
    metadata: Mapping[str, Any],
    path: str | Path,
) -> None:
    """把模型、优化器状态与轮次写成一个 safetensors 检查点。

    `optimizer` 可以是 `mlx.optimizers.AdamW` 实例(取其 `.state`),也可以是
    已展平前的状态树(测试或外部恢复场景)。张量保持原形状与 dtype：模型参数
    通常是二维,优化器动量与 `step` 是标量。

    嵌入表等模型参数按 `mlx.utils.tree_flatten` 的名字展开(如
    ``trunk.0.weight``),写入时统一加 ``model.`` / ``optimizer.`` 前缀。
    """
    if isinstance(step, bool) or not isinstance(step, int) or step < 0:
        raise ValueError(f"检查点 step 必须是非负整数,实际为 {step!r}")
    tensors: dict[str, np.ndarray] = {}
    for name, array in _flatten(model.parameters()):
        tensors[MODEL_PREFIX + name] = _numpy_leaf(f"{MODEL_PREFIX}{name}", array)

    state = optimizer.state if isinstance(optimizer, optim.Optimizer) else optimizer
    for name, array in _flatten(state):
        tensors[OPTIMIZER_PREFIX + name] = _numpy_leaf(f"{OPTIMIZER_PREFIX}{name}", array)

    target = Path(path)
    target.parent.mkdir(parents=True, exist_ok=True)
    save_file(
        tensors,
        str(target),
        metadata=_normalise_metadata(metadata, step),
    )


def load_checkpoint(
    path: str | Path,
    *,
    expected_weights_version: int = WEIGHTS_VERSION,
    expected_schema_version: int = SCHEMA_VERSION,
    full_coverage: bool = True,
) -> tuple[dict[str, mx.array], dict[str, Any], int, dict[str, str]]:
    """读取检查点,返回 `(model_state, optimizer_state, step, metadata)`。

    - `model_state` 是**扁平**字典(键不带前缀,如 ``trunk.0.weight``),值保留
      原始形状,可直接用 `tree_unflatten` 回填模型。
    - `optimizer_state` 是嵌套状态树,可直接赋给 `optimizer.state`(含
      ``step`` / ``learning_rate`` 与各参数的 ``m`` / ``v``)。
    - `metadata` 是除 ``step`` 外的全部字符串 metadata,含版本键。
    - `full_coverage=False` 允许只训练部分张量(如棋盘估值的价值头或行为克隆的
      动作头)时检查点只含可训练参数的优化器状态;此时跳过「每个模型参数都有动量」
      的完整性校验,仍校验未知优化器张量与非有限值。

    版本不符、缺版本键、缺张量、未知前缀或非有限值都抛 `ValueError`。
    """
    model_state: dict[str, mx.array] = {}
    optimizer_state: dict[str, mx.array] = {}
    with safe_open(str(path), framework="numpy") as handle:
        raw_metadata = handle.metadata() or {}
        metadata = {key: str(value) for key, value in raw_metadata.items()}
        _require_version(metadata, _METADATA_WEIGHTS_VERSION, expected_weights_version)
        _require_version(metadata, _METADATA_SCHEMA_VERSION, expected_schema_version)
        step = _metadata_int(metadata, _METADATA_STEP)
        keys = handle.keys()
        for key in keys:
            array = handle.get_tensor(key)
            _reject_non_finite(key, array)
            if key.startswith(MODEL_PREFIX):
                name = key[len(MODEL_PREFIX) :]
                if not name:
                    raise ValueError(f"检查点含空前缀张量 {key!r}")
                model_state[name] = mx.array(array)
            elif key.startswith(OPTIMIZER_PREFIX):
                name = key[len(OPTIMIZER_PREFIX) :]
                if not name:
                    raise ValueError(f"检查点含空前缀张量 {key!r}")
                optimizer_state[name] = mx.array(array)
            else:
                raise ValueError(
                    f"检查点张量 {key!r} 缺少 {MODEL_PREFIX!r} / {OPTIMIZER_PREFIX!r} 前缀"
                )

    _validate_tree(model_state, optimizer_state, full_coverage=full_coverage)
    restored_optimizer = cast(
        dict[str, Any],
        mlx_utils.tree_unflatten(list(optimizer_state.items())),
    )
    returned = {key: value for key, value in metadata.items() if key != _METADATA_STEP}
    return model_state, restored_optimizer, step, returned


def _flatten(tree: Any) -> list[tuple[str, mx.array]]:
    return cast(
        list[tuple[str, mx.array]],
        mlx_utils.tree_flatten(tree),
    )


def _numpy_leaf(name: str, array: mx.array) -> np.ndarray:
    """转 numpy 并拒绝非有限值;形状与 dtype 保持原样。"""
    try:
        data = np.asarray(array)
    except TypeError as error:  # bf16 等 numpy 不支持的 dtype
        raise ValueError(f"张量 {name} 的 dtype {array.dtype} 无法写入检查点") from error
    if not bool(np.isfinite(data).all()):
        raise ValueError(f"张量 {name} 含非有限值,拒绝写入检查点")
    return np.ascontiguousarray(data)


def _normalise_metadata(metadata: Mapping[str, Any], step: int) -> dict[str, str]:
    normalised = {key: _metadata_string(value) for key, value in metadata.items()}
    normalised.setdefault(_METADATA_WEIGHTS_VERSION, str(WEIGHTS_VERSION))
    normalised.setdefault(_METADATA_SCHEMA_VERSION, str(SCHEMA_VERSION))
    normalised[_METADATA_STEP] = str(step)
    return normalised


def _metadata_string(value: Any) -> str:
    if isinstance(value, str):
        return value
    return json.dumps(value, ensure_ascii=False, allow_nan=False, separators=(",", ":"))


def _metadata_int(metadata: Mapping[str, str], key: str) -> int:
    raw = metadata.get(key)
    if raw is None:
        raise ValueError(f"检查点缺少 metadata {key!r}")
    try:
        return int(raw)
    except ValueError as error:
        raise ValueError(f"检查点 metadata {key}={raw!r} 不是整数") from error


def _require_version(metadata: Mapping[str, str], key: str, expected: int) -> None:
    actual = _metadata_int(metadata, key)
    if actual != expected:
        raise ValueError(
            f"检查点 {key}={actual} 与当前期望的 {expected} 不符,拒绝加载"
        )


def _reject_non_finite(name: str, array: np.ndarray) -> None:
    if not bool(np.isfinite(array).all()):
        raise ValueError(f"张量 {name} 含非有限值,拒绝加载检查点")


def _validate_tree(
    model_state: Mapping[str, mx.array],
    optimizer_state: Mapping[str, mx.array],
    *,
    full_coverage: bool = True,
) -> None:
    """检查模型/优化器张量的结构一致性(AdamW 状态时做双向覆盖校验)。

    优化器树可以是任意状态树(如占位字典);只有出现 ``.m`` / ``.v`` 叶子时,
    才按 AdamW 布局要求每个模型参数都有一对动量与二阶矩,反之亦然。这样缺张量
    的检查点会在加载时立即失败,而不是等到训练步进才形状不符。
    """
    if not model_state:
        raise ValueError("检查点不含任何模型张量")
    names = set(optimizer_state)
    momentum = {name[:-2] for name in names if name.endswith(".m")}
    variance = {name[:-2] for name in names if name.endswith(".v")}
    if not momentum and not variance:
        return
    unknown = sorted(
        name
        for name in names
        if name not in (_METADATA_STEP, "learning_rate")
        and not name.endswith((".m", ".v"))
    )
    if unknown:
        raise ValueError(f"检查点优化器张量名无法识别：{unknown}")
    model_names = set(model_state)
    missing_model = sorted((momentum | variance) - model_names)
    if missing_model:
        raise ValueError(f"检查点缺少模型张量：{missing_model}")
    if not full_coverage:
        return
    missing_momentum = sorted(model_names - momentum)
    missing_variance = sorted(model_names - variance)
    if missing_momentum or missing_variance:
        raise ValueError(
            f"检查点优化器状态不完整：缺动量 {missing_momentum},缺二阶矩 {missing_variance}"
        )
