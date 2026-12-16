"""检查点往返、版本校验与续训等价性(E1)。

覆盖：
- `model.*` / `optimizer.*` 张量命名与 metadata;
- `weights_version` / `schema_version` 不符时报错;
- 缺张量时报错;
- 保存后重载再走下一步,与不中断连续两步的参数一致(证明 AdamW 动量与 step 恢复)。
"""

from __future__ import annotations

from pathlib import Path
from typing import cast

import mlx.core as mx
import mlx.optimizers as optim
import mlx.utils as mlx_utils
import numpy as np
import pytest
from safetensors import safe_open
from safetensors.numpy import save_file

from train.model import ModelConfig, Policy

OBS_DIM = 6
CARD_EMB = 4
HIDDEN = 8
FEATURE_DIM = 3
LEARNING_RATE = 1e-2


def _model(seed: int = 0) -> Policy:
    mx.random.seed(seed)
    model = Policy(
        ModelConfig(
            hidden=HIDDEN,
            layers=1,
            card_emb=CARD_EMB,
            obs_dim=OBS_DIM,
            feature_dim=FEATURE_DIM,
        )
    )
    # 占位嵌入表只有一行;扩大后检查点的形状更接近真实模型。
    model.card.emb = mx.zeros((8, CARD_EMB))
    model.hero.emb = mx.zeros((16, CARD_EMB))
    model.skill.emb = mx.zeros((8, CARD_EMB))
    return model


def _optimizer(model: Policy) -> optim.Optimizer:
    optimizer = optim.AdamW(learning_rate=LEARNING_RATE)
    optimizer.init(model.parameters())
    return optimizer


def _parameters(model: Policy) -> dict[str, np.ndarray]:
    flattened = cast(
        list[tuple[str, mx.array]],
        mlx_utils.tree_flatten(model.parameters()),
    )
    return {name: np.array(array) for name, array in flattened}


def _loss(model: Policy) -> mx.array:
    total = mx.array(0.0, dtype=mx.float32)
    flattened = cast(
        list[tuple[str, mx.array]],
        mlx_utils.tree_flatten(model.parameters()),
    )
    for _, array in flattened:
        total = total + mx.sum(array * array)
    return total


def _train_step(model: Policy, optimizer: optim.Optimizer) -> None:
    """一次梯度步进;损失只依赖参数,测试不引入随机采样。"""
    grads = mx.grad(_loss)(model)
    optimizer.update(model, grads)
    mx.eval(model.parameters(), optimizer.state)


def test_checkpoint_round_trip(tmp_path):
    from train.checkpoint import load_checkpoint, save_checkpoint

    model = _model()
    path = tmp_path / "step-7.safetensors"
    save_checkpoint(
        model,
        {"m": {"x": model.trunk[0].weight}},
        7,
        {"strategy_version": "s"},
        path,
    )
    state, _, step, meta = load_checkpoint(path)
    assert step == 7 and meta["strategy_version"] == "s"
    assert state["trunk.0.weight"].shape == model.trunk[0].weight.shape


def test_tensor_prefixes_and_metadata(tmp_path):
    from train.checkpoint import load_checkpoint, save_checkpoint

    model = _model()
    path = tmp_path / "step-3.safetensors"
    metadata = {
        "strategy_version": "seed-0",
        "catalog_hash": "abc123",
        "weights_version": "7",
        "schema_version": "7",
    }
    save_checkpoint(model, _optimizer(model), 3, metadata, path)

    with safe_open(str(path), framework="numpy") as handle:
        keys = list(handle.keys())
        assert all(key.startswith(("model.", "optimizer.")) for key in keys)
        assert "model.trunk.0.weight" in keys
        assert "optimizer.step" in keys
        assert "optimizer.trunk.0.weight.m" in keys
        assert "optimizer.trunk.0.weight.v" in keys
        assert "trunk.0.weight" not in keys

    _, optimizer_state, step, loaded = load_checkpoint(path)
    assert step == 3
    assert loaded["strategy_version"] == "seed-0"
    assert loaded["catalog_hash"] == "abc123"
    assert loaded["weights_version"] == "7"
    assert loaded["schema_version"] == "7"
    assert int(optimizer_state["step"].item()) == 0  # optimizer.init 不推进 step


def test_weights_version_mismatch_raises(tmp_path):
    from train.checkpoint import load_checkpoint, save_checkpoint

    model = _model()
    path = tmp_path / "bad-weights.safetensors"
    save_checkpoint(model, _optimizer(model), 1, {"weights_version": "4"}, path)
    with pytest.raises(ValueError, match="weights_version"):
        load_checkpoint(path)


def test_schema_version_mismatch_raises(tmp_path):
    from train.checkpoint import load_checkpoint, save_checkpoint

    model = _model()
    path = tmp_path / "bad-schema.safetensors"
    save_checkpoint(model, _optimizer(model), 1, {"schema_version": "5"}, path)
    with pytest.raises(ValueError, match="schema_version"):
        load_checkpoint(path)


def test_missing_version_raises(tmp_path):
    from train.checkpoint import load_checkpoint, save_checkpoint

    model = _model()
    path = tmp_path / "no-version.safetensors"
    save_checkpoint(model, _optimizer(model), 1, {}, path)
    # 去掉一个版本键,模拟旧格式/手工损坏的检查点。
    with safe_open(str(path), framework="numpy") as handle:
        keys = handle.keys()
        tensors = {key: handle.get_tensor(key) for key in keys}
        metadata = dict(handle.metadata() or {})
    metadata.pop("schema_version")
    save_file(tensors, str(path), metadata=metadata)
    with pytest.raises(ValueError, match="schema_version"):
        load_checkpoint(path)


def test_missing_tensor_raises(tmp_path):
    from train.checkpoint import load_checkpoint, save_checkpoint

    model = _model()
    path = tmp_path / "step-1.safetensors"
    save_checkpoint(model, _optimizer(model), 1, {}, path)

    corrupt = tmp_path / "missing.safetensors"
    with safe_open(str(path), framework="numpy") as handle:
        keys = handle.keys()
        tensors = {key: handle.get_tensor(key) for key in keys}
        metadata = dict(handle.metadata() or {})
    del tensors["model.trunk.0.weight"]
    save_file(tensors, str(corrupt), metadata=metadata)
    with pytest.raises(ValueError, match=r"trunk\.0\.weight"):
        load_checkpoint(corrupt)


def test_optimizer_momentum_and_step_restored(tmp_path):
    from train.checkpoint import load_checkpoint, save_checkpoint

    model = _model()
    optimizer = _optimizer(model)
    _train_step(model, optimizer)
    path = tmp_path / "step-1.safetensors"
    save_checkpoint(model, optimizer, 1, {}, path)

    saved_momentum = np.array(optimizer.state["trunk"][0]["weight"]["m"])
    _, restored_state, step, _ = load_checkpoint(path)
    assert step == 1
    assert np.array_equal(np.array(restored_state["trunk"][0]["weight"]["m"]), saved_momentum)
    assert int(restored_state["step"].item()) == 1


def test_resume_equals_continuous_training(tmp_path):
    """保存后重载再走第二步,参数应与连续两步完全一致(容差内)。"""
    from train.checkpoint import load_checkpoint, save_checkpoint

    continuous = _model(seed=0)
    continuous_optimizer = _optimizer(continuous)
    _train_step(continuous, continuous_optimizer)  # step 1

    path = tmp_path / "resume.safetensors"
    save_checkpoint(continuous, continuous_optimizer, 1, {"strategy_version": "s"}, path)

    _train_step(continuous, continuous_optimizer)  # step 2, 不中断
    expected = _parameters(continuous)

    resumed = _model(seed=123)  # 不同的初始权重,恢复后必须被覆盖
    resumed_optimizer = _optimizer(resumed)
    model_state, optimizer_state, step, _ = load_checkpoint(path)
    assert step == 1
    resumed.update(
        mlx_utils.tree_unflatten(list(model_state.items())), strict=True
    )
    resumed_optimizer.state = optimizer_state
    mx.eval(resumed.parameters(), resumed_optimizer.state)

    _train_step(resumed, resumed_optimizer)  # step 2, 重载后
    actual = _parameters(resumed)

    assert set(actual) == set(expected)
    worst = max(float(np.max(np.abs(actual[name] - expected[name]))) for name in expected)
    assert worst <= 1e-6, f"续训与连续训练的偏差 {worst} 超过容差"


def test_round_checkpoint_skips_round_zero_and_disabled_interval(
    tmp_path: Path,
) -> None:
    """round 0 不写检查点;极大间隔关闭检查点,两者都不能留下文件。"""
    from train.worker import CHECKPOINT_FILE, save_round_checkpoint

    hello = {
        "schema_version": 1,
        "weights_version": 4,
        "card_count": 8,
        "hero_count": 16,
        "skill_count": 8,
        "catalog_hash": "test",
    }
    model = _model()
    optimizer = _optimizer(model)
    path = tmp_path / CHECKPOINT_FILE

    save_round_checkpoint(model, optimizer, tmp_path, hello, 0, 20)
    assert not path.exists(), "round 0 不应写检查点"

    save_round_checkpoint(model, optimizer, tmp_path, hello, 20, 20)
    assert path.is_file(), "到达间隔的轮次应写检查点"
    path.unlink()

    huge = 2**63 - 1
    save_round_checkpoint(model, optimizer, tmp_path, hello, 0, huge)
    save_round_checkpoint(model, optimizer, tmp_path, hello, 1, huge)
    assert not path.exists(), "极大间隔应关闭检查点"


def _worker_hello() -> dict[str, object]:
    return {
        "schema_version": 7,
        "weights_version": 7,
        "hidden": HIDDEN,
        "layers": 1,
        "card_emb": CARD_EMB,
        "obs_dim": OBS_DIM,
        "feature_dim": FEATURE_DIM,
        "card_count": 8,
        "hero_count": 16,
        "skill_count": 8,
        "catalog_hash": "test-catalog",
    }


def test_round_checkpoint_records_episodes_done(tmp_path: Path) -> None:
    """检查点元数据记录当时已完成局数;续训据此把进度回退到检查点。"""
    from train.checkpoint import load_checkpoint
    from train.worker import CHECKPOINT_FILE, save_round_checkpoint

    model = _model()
    save_round_checkpoint(
        model,
        _optimizer(model),
        tmp_path,
        _worker_hello(),
        2,
        1,
        episodes_done=1552,
    )
    _, _, step, meta = load_checkpoint(tmp_path / CHECKPOINT_FILE)
    assert step == 2
    assert meta["episodes_done"] == "1552"


def test_round_checkpoint_without_episodes_keeps_old_metadata(tmp_path: Path) -> None:
    """不传局数时不写该键;保持旧检查点的元数据形状。"""
    from train.checkpoint import load_checkpoint
    from train.worker import CHECKPOINT_FILE, save_round_checkpoint

    model = _model()
    save_round_checkpoint(model, _optimizer(model), tmp_path, _worker_hello(), 2, 1)
    _, _, _, meta = load_checkpoint(tmp_path / CHECKPOINT_FILE)
    assert "episodes_done" not in meta


def test_init_model_reports_checkpoint_episodes_done(tmp_path: Path) -> None:
    """续训握手必须能把检查点里的局数报给 Rust 侧。"""
    from train.checkpoint import save_checkpoint
    from train.worker import CHECKPOINT_FILE, init_model

    hello = _worker_hello()
    model = _model()
    metadata = {
        "schema_version": "7",
        "weights_version": "7",
        "episodes_done": "1552",
    }
    save_checkpoint(model, _optimizer(model), 2, metadata, tmp_path / CHECKPOINT_FILE)
    _, _, step, episodes = init_model(hello, tmp_path)
    assert (step, episodes) == (2, 1552)


def test_init_model_without_episodes_metadata_returns_none(tmp_path: Path) -> None:
    """旧检查点没有 episodes_done 时返回 None;由 Rust 侧回落旧续训行为。"""
    from train.checkpoint import save_checkpoint
    from train.worker import CHECKPOINT_FILE, init_model

    hello = _worker_hello()
    model = _model()
    metadata = {"schema_version": "7", "weights_version": "7"}
    save_checkpoint(model, _optimizer(model), 2, metadata, tmp_path / CHECKPOINT_FILE)
    _, _, step, episodes = init_model(hello, tmp_path)
    assert (step, episodes) == (2, None)
