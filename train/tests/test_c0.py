"""C0 Bradley-Terry 监督训练：损失、校准、数据校验与产物契约。"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any, cast

import mlx.core as mx
import mlx.utils as mlx_utils
import numpy as np
import pytest
from safetensors import safe_open
from safetensors.numpy import load_file

from train.c0 import (
    CARD_EMB,
    FEATURE_DIM,
    HIDDEN,
    LAYERS,
    bradley_terry_loss,
    brier,
    build_model,
    ece,
    load_dataset,
    main,
    train_model,
    value_batch,
)
from train.model import ModelConfig, Policy, forward_scored

#: 动作头张量前缀。其余(trunk/value)才是 C0 会训练的部分。
TRAINED_PREFIXES = ("trunk.", "value.")

#: 512x4 结构下与 `server/crates/ai-model/src/forward.rs` 一致的全部张量名。
EXPECTED_TENSORS = {
    "card.emb",
    "hero.emb",
    "skill.emb",
    "cand.0.weight",
    "cand.0.bias",
    "attn.ln.weight",
    "attn.ln.bias",
    "attn.q.weight",
    "attn.q.bias",
    "attn.k.weight",
    "attn.k.bias",
    "attn.v.weight",
    "attn.v.bias",
    "attn.o.weight",
    "attn.o.bias",
    "kind.weight",
    "kind.bias",
    "group.0.weight",
    "group.0.bias",
    "group.1.weight",
    "group.1.bias",
    "value.0.weight",
    "value.0.bias",
    "value.1.weight",
    "value.1.bias",
    "hero_head.0.weight",
    "hero_head.0.bias",
    "hero_head.1.weight",
    "hero_head.1.bias",
} | {f"trunk.{layer}.{field}" for layer in range(4) for field in ("weight", "bias")}


def _write_dataset(
    root: Path,
    *,
    obs_dim: int = 6,
    pairs: int = 8,
    schema: int = 2,
    card_count: int = 7,
    hero_count: int = 3,
    skill_count: int = 11,
    seed: int = 0,
) -> dict[str, Any]:
    """写一份最小 C0 数据集、返回表头。"""
    rng = np.random.default_rng(seed)
    samples = pairs * 2
    header: dict[str, Any] = {
        "kind": "header",
        "schema": schema,
        "catalog_hash": "test",
        "games": pairs,
        "seed": seed,
        "pairs": pairs,
        "obs_dim": obs_dim,
        "samples": samples,
        "strategy_version": "seed-42",
        "schema_version": 6,
        "weights_version": 5,
        "card_count": card_count,
        "hero_count": hero_count,
        "skill_count": skill_count,
    }
    lines = [json.dumps(header)]
    for index in range(pairs):
        lines.append(
            json.dumps(
                {
                    "a": {},
                    "b": {},
                    "a_wins": index % 2 == 0,
                    "obs_a": index * 2,
                    "obs_b": index * 2 + 1,
                }
            )
        )
    root.mkdir(parents=True, exist_ok=True)
    (root / "pairs.jsonl").write_text("\n".join(lines) + "\n", encoding="utf-8")
    obs = rng.normal(size=(samples, obs_dim)).astype("<f4")
    obs.tofile(root / "obs.bin")
    return header


def _flat(model: Policy) -> dict[str, mx.array]:
    return cast(dict[str, mx.array], dict(mlx_utils.tree_flatten(model.parameters())))  # type: ignore[no-untyped-call]


def _is_trained(name: str) -> bool:
    return name.startswith(TRAINED_PREFIXES)


def _small_model(obs_dim: int = 6) -> Policy:
    cfg = ModelConfig(hidden=8, layers=2, card_emb=4, obs_dim=obs_dim, feature_dim=FEATURE_DIM)
    return Policy(cfg)


# ---------------------------------------------------------------------------
# 损失与校准(简报 Step 1)
# ---------------------------------------------------------------------------


def test_bradley_terry_prefers_correct_order() -> None:
    diff = np.array([2.0, -2.0])
    wins = np.array([1.0, 0.0])
    assert bradley_terry_loss(diff, wins) < bradley_terry_loss(-diff, wins)


def test_brier_and_ece_bounds() -> None:
    probs = np.array([0.9, 0.1, 0.5])
    labels = np.array([1.0, 0.0, 1.0])
    assert 0.0 <= brier(probs, labels) <= 1.0
    assert 0.0 <= ece(probs, labels, bins=10) <= 1.0


def test_ece_is_zero_when_perfectly_calibrated_per_bin() -> None:
    # 同一桶内预测均值等于标签均值(0.5 对 0.5)、ECE 为 0。
    # 个体预测仍有误差、Brier 不为 0。
    probs = np.array([0.5, 0.5, 0.5, 0.5])
    labels = np.array([0.0, 1.0, 0.0, 1.0])
    assert ece(probs, labels, bins=10) == pytest.approx(0.0, abs=1e-12)
    assert brier(probs, labels) == pytest.approx(0.25)


# ---------------------------------------------------------------------------
# 数据读取与校验
# ---------------------------------------------------------------------------


def test_load_dataset_reads_pairs_and_obs(tmp_path: Path) -> None:
    header = _write_dataset(tmp_path)
    dataset = load_dataset(tmp_path)
    assert dataset.header["card_count"] == header["card_count"]
    assert dataset.obs.shape == (header["samples"], header["obs_dim"])
    assert dataset.obs.dtype == np.float32
    np.testing.assert_array_equal(dataset.obs_a, np.arange(header["samples"])[::2])
    np.testing.assert_array_equal(dataset.obs_b, np.arange(header["samples"])[1::2])
    np.testing.assert_array_equal(
        dataset.a_wins, np.array([1.0 if i % 2 == 0 else 0.0 for i in range(header["pairs"])])
    )


def test_load_dataset_rejects_unknown_schema(tmp_path: Path) -> None:
    _write_dataset(tmp_path, schema=1)
    with pytest.raises(ValueError, match="schema"):
        load_dataset(tmp_path)


def test_load_dataset_rejects_obs_dim_mismatch(tmp_path: Path) -> None:
    # 表头写 7 维、实际每行只有 6 个 float、必须拒绝而不是错位读取。
    _write_dataset(tmp_path, obs_dim=7)
    obs = np.zeros(6 * 16, dtype="<f4")
    obs.tofile(tmp_path / "obs.bin")
    with pytest.raises(ValueError, match="obs_dim"):
        load_dataset(tmp_path)


def test_load_dataset_rejects_truncated_obs(tmp_path: Path) -> None:
    header = _write_dataset(tmp_path)
    obs = np.zeros(header["samples"] * header["obs_dim"] - 1, dtype="<f4")
    obs.tofile(tmp_path / "obs.bin")
    with pytest.raises(ValueError, match=r"obs_dim|长度"):
        load_dataset(tmp_path)


# ---------------------------------------------------------------------------
# 模型配置与数值实现
# ---------------------------------------------------------------------------


def test_build_model_uses_fixed_512x4_config_and_header_counts(tmp_path: Path) -> None:
    header = _write_dataset(tmp_path)
    model = build_model(load_dataset(tmp_path).header, seed=0)
    assert (model.cfg.hidden, model.cfg.layers, model.cfg.card_emb) == (HIDDEN, LAYERS, CARD_EMB)
    assert (HIDDEN, LAYERS, CARD_EMB) == (512, 4, 32)
    assert model.cfg.obs_dim == header["obs_dim"]
    assert model.cfg.feature_dim == FEATURE_DIM
    # 嵌入表行数来自表头、不是占位表的一行。
    assert model.card.emb.shape == (header["card_count"], CARD_EMB)
    assert model.hero.emb.shape == (header["hero_count"], CARD_EMB)
    assert model.skill.emb.shape == (header["skill_count"], CARD_EMB)


def test_value_batch_matches_forward_scored_value(tmp_path: Path) -> None:
    _write_dataset(tmp_path)
    dataset = load_dataset(tmp_path)
    model = _small_model(dataset.header["obs_dim"])
    row = np.asarray(dataset.obs[0], dtype=np.float32)

    batched = value_batch(model, mx.array(row.reshape(1, -1)))
    single = forward_scored(
        model,
        mx.array(row),
        mx.zeros((0, FEATURE_DIM)),
        [],
        [],
        [],
        [],
        [],
    )["value"]
    np.testing.assert_allclose(np.array(batched), np.array(single), rtol=1e-6, atol=1e-6)


# ---------------------------------------------------------------------------
# 训练行为与产物契约
# ---------------------------------------------------------------------------


def test_train_model_updates_trunk_and_value_but_not_action_heads(tmp_path: Path) -> None:
    _write_dataset(tmp_path)
    dataset = load_dataset(tmp_path)
    model = _small_model(dataset.header["obs_dim"])
    before = {name: np.array(array) for name, array in _flat(model).items()}

    result = train_model(
        model,
        dataset,
        steps=2,
        seed=0,
        batch_size=4,
        log_every=1,
        log_path=tmp_path / "metrics.jsonl",
    )
    assert result.steps == 2
    assert np.isfinite(result.brier)
    assert np.isfinite(result.ece)

    after = {name: np.array(array) for name, array in _flat(model).items()}
    assert set(before) == set(after)
    for name, array in before.items():
        if _is_trained(name):
            continue
        # 逐位不变：动作头既不参与更新、也不能被随机初始化覆盖。
        np.testing.assert_array_equal(after[name], array, err_msg=name)

    changed = [
        name
        for name, array in before.items()
        if _is_trained(name) and not np.array_equal(after[name], array)
    ]
    assert changed, "trunk/value 至少应有一个张量发生变化"

    lines = (tmp_path / "metrics.jsonl").read_text(encoding="utf-8").strip().splitlines()
    assert len(lines) == 2
    for line in lines:
        record = json.loads(line)
        assert record["kind"] == "step"
        assert np.isfinite(record["loss"])


def test_main_writes_deploy_metadata_from_header_and_c0_json(tmp_path: Path) -> None:
    data = tmp_path / "data"
    out = tmp_path / "out"
    header = _write_dataset(data)

    assert main(["--data", str(data), "--out", str(out), "--steps", "1", "--batch-size", "4"]) == 0

    weights_path = out / "deploy.safetensors"
    summary_path = out / "c0.json"
    assert weights_path.is_file()
    assert summary_path.is_file()
    assert (out / "metrics.jsonl").is_file()

    raw = load_file(str(weights_path))
    # 张量名与 `server/crates/ai-model/src/forward.rs` 一致、动作头一个不少。
    assert set(raw) == EXPECTED_TENSORS
    assert all(array.ndim == 1 and array.dtype == np.float32 for array in raw.values())

    with safe_open(str(weights_path), framework="numpy") as handle:
        metadata = handle.metadata()
    assert metadata is not None
    # R11：Rust `Weights::load` 要求的 5 个键、值全部来自表头。
    assert metadata["schema_version"] == str(header["schema_version"])
    assert metadata["weights_version"] == str(header["weights_version"])
    assert metadata["card_count"] == str(header["card_count"])
    assert metadata["hero_count"] == str(header["hero_count"])
    assert metadata["skill_count"] == str(header["skill_count"])
    assert metadata["strategy_version"] == header["strategy_version"]
    assert metadata["step"] == "1"
    assert np.isfinite(float(metadata["brier"]))
    assert np.isfinite(float(metadata["ece"]))

    summary = json.loads(summary_path.read_text(encoding="utf-8"))
    assert summary["steps"] == 1
    assert summary["strategy_version"] == header["strategy_version"]
    assert np.isfinite(summary["brier"])
    assert np.isfinite(summary["ece"])
