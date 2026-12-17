"""棋盘估值 Bradley-Terry 监督训练：损失、校准、数据校验与产物契约。"""

from __future__ import annotations

import json
from collections.abc import Sequence
from pathlib import Path
from typing import Any

import mlx.core as mx
import mlx.utils as mlx_utils
import numpy as np
import pytest
from safetensors import safe_open
from safetensors.numpy import load_file

from train.board_value import (
    CARD_EMB,
    DEFAULT_EVAL_INTERVAL,
    DEFAULT_HELD_OUT,
    DEFAULT_PATIENCE,
    DEFAULT_STEPS,
    DEFAULT_WEIGHT_DECAY,
    FEATURE_DIM,
    HIDDEN,
    LAYERS,
    Dataset,
    _logistic_loss,
    bradley_terry_loss,
    brier,
    build_model,
    ece,
    load_dataset,
    main,
    pair_probabilities,
    split_indices,
    train_model,
    value_batch,
)
from train.model import ModelConfig, Policy, forward_scored

#: 棋盘估值会训练的张量前缀：主干含 LayerNorm、价值头与英雄嵌入。
TRAINED_PREFIXES = ("trunk.", "trunk_norm.", "value.", "hero.emb")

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
} | {f"trunk.{layer}.{field}" for layer in range(4) for field in ("weight", "bias")} | {
    f"trunk_norm.{layer}.{field}" for layer in range(4) for field in ("weight", "bias")
}


def _write_dataset(
    root: Path,
    *,
    obs_dim: int = 6,
    pairs: int = 8,
    schema: int = 4,
    card_count: int = 7,
    hero_count: int = 3,
    skill_count: int = 11,
    seed: int = 0,
    heroes: Sequence[str] | None = None,
) -> dict[str, Any]:
    """写一份最小棋盘估值数据集、返回表头。"""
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
        "weights_version": 6,
        "card_count": card_count,
        "hero_count": hero_count,
        "skill_count": skill_count,
    }
    lines = [json.dumps(header)]
    for index in range(pairs):
        hero = heroes[index] if heroes is not None else f"h{index}"
        lines.append(
            json.dumps(
                {
                    "a": {"hero": hero, "playstyles": index % 3, "board": []},
                    "b": {
                        "hero": f"{hero}b",
                        "playstyles": (index + 1) % 3,
                        "board": [],
                    },
                    "a_wins": index % 2 == 0,
                    "obs_a": index * 2,
                    "obs_b": index * 2 + 1,
                }
            )
        )
    root.mkdir(parents=True, exist_ok=True)
    (root / "pairs.jsonl").write_text("\n".join(lines) + "\n", encoding="utf-8")
    obs = rng.normal(size=(samples, obs_dim)).astype("<f4")
    # 估值前向按 obs[3] 解码英雄下标;随机值会越界,统一写成英雄 0。
    obs[:, 3] = 1.0 / 64.0
    obs.tofile(root / "obs.bin")
    return header


def _flat(model: Policy) -> dict[str, mx.array]:
    return dict(mlx_utils.tree_flatten(model.parameters()))


def _is_trained(name: str) -> bool:
    return name.startswith(TRAINED_PREFIXES)


def _small_model(obs_dim: int = 6) -> Policy:
    cfg = ModelConfig(hidden=8, layers=2, card_emb=4, obs_dim=obs_dim, feature_dim=FEATURE_DIM)
    return Policy(cfg)


def _dataset(
    strata: Sequence[tuple[str, int, str, int]],
    wins: Sequence[float] | None = None,
) -> Dataset:
    """按分层键直接构造一份最小 Dataset、供切分测试使用。"""
    pairs = len(strata)
    header: dict[str, Any] = {"obs_dim": 4}
    return Dataset(
        header=header,
        obs=np.zeros((pairs * 2, 4), dtype=np.float32),
        a_wins=np.asarray(
            wins
            if wins is not None
            else [1.0 if index % 2 == 0 else 0.0 for index in range(pairs)],
            dtype=np.float32,
        ),
        obs_a=np.arange(pairs * 2, dtype=np.int64)[::2],
        obs_b=np.arange(pairs * 2, dtype=np.int64)[1::2],
        strata=tuple(strata),
    )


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


def test_load_dataset_reads_strata_keys(tmp_path: Path) -> None:
    _write_dataset(tmp_path, pairs=2, heroes=["alpha", "beta"])
    dataset = load_dataset(tmp_path)
    assert dataset.strata[0] == ("alpha", 0, "alphab", 1)
    assert dataset.strata[1] == ("beta", 1, "betab", 2)


# ---------------------------------------------------------------------------
# 留出切分(与 Rust `split_pairs` 同口径)
# ---------------------------------------------------------------------------


def test_split_indices_is_deterministic_and_covers_all_pairs() -> None:
    dataset = _dataset([("a", 0, "b", 0)] * 20)
    first_train, first_held = split_indices(dataset)
    second_train, second_held = split_indices(dataset)
    np.testing.assert_array_equal(first_train, second_train)
    np.testing.assert_array_equal(first_held, second_held)

    assert DEFAULT_HELD_OUT == 0.2
    # 20 对、0.2 → step=5, 第 0/5/10/15 位(排序后)留出。
    assert first_held.size == 4
    assert first_train.size == 16
    assert set(first_train.tolist()).isdisjoint(first_held.tolist())
    assert sorted(first_train.tolist() + first_held.tolist()) == list(range(20))


def test_split_indices_stratifies_by_hero_before_row_order() -> None:
    strata = [("z", 0, "a", 0), ("a", 0, "z", 0), ("m", 0, "b", 0), ("b", 0, "m", 0)]
    dataset = _dataset(strata)
    _, held = split_indices(dataset, 0.5)
    # 稳定排序后顺序为 1(a),3(b),2(m),0(z); step=2 取第 0、2 位。
    np.testing.assert_array_equal(held, np.array([1, 2]))


def test_split_indices_orders_equal_heroes_by_playstyles() -> None:
    strata = [("a", 9, "x", 0), ("a", 1, "x", 0), ("a", 5, "x", 0), ("a", 3, "x", 0)]
    dataset = _dataset(strata)
    _, held = split_indices(dataset, 0.5)
    # 按 playstyles 排序为 1(1),3(3),2(5),0(9); 取第 0、2 位。
    np.testing.assert_array_equal(held, np.array([1, 2]))


@pytest.mark.parametrize("held_out", [0.0, -0.1, 1.0, 1.5, float("nan")])
def test_split_indices_rejects_invalid_ratio(held_out: float) -> None:
    dataset = _dataset([("a", 0, "b", 0)] * 4)
    with pytest.raises(ValueError, match="held_out"):
        split_indices(dataset, held_out)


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


def test_value_batch_and_forward_scored_use_hero_embedding(tmp_path: Path) -> None:
    """估值前向必须读取 obs 英雄下标对应的 `hero.emb` 行。

    固定观测、只改英雄嵌入：两条价值路径都应变化且彼此一致;英雄嵌入
    为零时两条路径都回落到不含英雄项的基线。
    """
    _write_dataset(tmp_path)
    dataset = load_dataset(tmp_path)
    model = _small_model(dataset.header["obs_dim"])
    card_emb = model.cfg.card_emb
    row = np.zeros(dataset.header["obs_dim"], dtype=np.float32)
    row[3] = 1.0 / 64.0  # 英雄 0 的观测编码。
    features = np.zeros((0, FEATURE_DIM), dtype=np.float32)

    model.hero.emb = mx.zeros((2, card_emb))
    base_batch = np.array(value_batch(model, mx.array(row.reshape(1, -1))))
    base_single = np.array(
        forward_scored(model, mx.array(row), mx.array(features), [], [], [], [], [])["value"]
    )
    np.testing.assert_allclose(base_batch, base_single, rtol=1e-6, atol=1e-6)

    model.hero.emb = mx.array(
        [[0.5] * card_emb, [-0.25] * card_emb], dtype=mx.float32
    )
    hero_batch = np.array(value_batch(model, mx.array(row.reshape(1, -1))))
    hero_single = np.array(
        forward_scored(model, mx.array(row), mx.array(features), [], [], [], [], [])["value"]
    )
    assert not np.allclose(base_batch, hero_batch), "value_batch 必须读取 hero.emb"
    assert not np.allclose(base_single, hero_single), "forward_scored 必须读取 hero.emb"
    np.testing.assert_allclose(hero_batch, hero_single, rtol=1e-6, atol=1e-6)


def test_value_batch_unselected_hero_uses_zero_embedding(tmp_path: Path) -> None:
    """没有英雄 (obs[3]=0) 时不许读表第 0 行,必须与零嵌入等价。"""
    _write_dataset(tmp_path)
    dataset = load_dataset(tmp_path)
    model = _small_model(dataset.header["obs_dim"])
    card_emb = model.cfg.card_emb
    row = np.zeros(dataset.header["obs_dim"], dtype=np.float32)
    row[3] = 0.0  # 未选英雄。

    model.hero.emb = mx.zeros((1, card_emb))
    zero = np.array(value_batch(model, mx.array(row.reshape(1, -1))))
    model.hero.emb = mx.full((1, card_emb), 10.0, dtype=mx.float32)
    filled = np.array(value_batch(model, mx.array(row.reshape(1, -1))))
    np.testing.assert_allclose(zero, filled, rtol=0, atol=0)


def test_train_model_updates_hero_embedding_of_used_hero_only(tmp_path: Path) -> None:
    """`hero.emb` 进入可训练前缀;只有本批用到的英雄行会更新。"""
    _write_dataset(tmp_path)
    dataset = load_dataset(tmp_path)
    model = _small_model(dataset.header["obs_dim"])
    card_emb = model.cfg.card_emb
    model.hero.emb = mx.array(
        [[0.1] * card_emb, [0.2] * card_emb], dtype=mx.float32
    )
    before = {name: np.array(array) for name, array in _flat(model).items()}

    # 本用例只验证梯度掩码: 固定 weight_decay=0, 避免 AdamW 的正则项
    # 也衰减未使用英雄行。
    train_model(model, dataset, steps=2, seed=0, batch_size=4, weight_decay=0.0)

    after = {name: np.array(array) for name, array in _flat(model).items()}
    # 数据集所有观测都是英雄 0：第 0 行必须更新、第 1 行梯度为零不得变化。
    assert not np.array_equal(after["hero.emb"][0], before["hero.emb"][0])
    np.testing.assert_array_equal(after["hero.emb"][1], before["hero.emb"][1])
    for name in before:
        if name.startswith(("cand.", "attn.", "kind.", "group.", "hero_head.")):
            np.testing.assert_array_equal(after[name], before[name], err_msg=name)


def test_mx_logistic_loss_matches_numpy_reference(tmp_path: Path) -> None:
    _write_dataset(tmp_path)
    dataset = load_dataset(tmp_path)
    model = _small_model(dataset.header["obs_dim"])
    obs_a = mx.array(dataset.obs[dataset.obs_a[:4]])
    obs_b = mx.array(dataset.obs[dataset.obs_b[:4]])
    wins = mx.array(dataset.a_wins[:4])

    got = float(_logistic_loss(model, obs_a, obs_b, wins))
    diff = np.array(value_batch(model, obs_a), dtype=np.float64) - np.array(
        value_batch(model, obs_b), dtype=np.float64
    )
    expected = bradley_terry_loss(diff, dataset.a_wins[:4])
    assert got == pytest.approx(expected, rel=1e-5, abs=1e-6)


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


def test_train_model_reports_metrics_on_held_out_pairs(tmp_path: Path) -> None:
    _write_dataset(tmp_path)
    dataset = load_dataset(tmp_path)
    model = _small_model(dataset.header["obs_dim"])

    result = train_model(model, dataset, steps=5, seed=0, batch_size=4)
    train_indices, held_indices = split_indices(dataset)
    assert result.train_pairs == train_indices.size
    assert result.held_out_pairs == held_indices.size

    probabilities = pair_probabilities(model, dataset, held_indices)
    assert result.brier == pytest.approx(brier(probabilities, dataset.a_wins[held_indices]))
    assert result.ece == pytest.approx(ece(probabilities, dataset.a_wins[held_indices]))


def test_train_model_does_not_train_on_held_out_pairs(tmp_path: Path) -> None:
    _write_dataset(tmp_path)
    dataset = load_dataset(tmp_path)
    _, held_indices = split_indices(dataset)

    # 只翻转留出对的标签: 训练批次若全在训练子集, 参数应与原数据集逐步一致。
    flipped_wins = dataset.a_wins.copy()
    flipped_wins[held_indices] = 1.0 - flipped_wins[held_indices]
    flipped = Dataset(
        header=dataset.header,
        obs=dataset.obs,
        a_wins=flipped_wins,
        obs_a=dataset.obs_a,
        obs_b=dataset.obs_b,
        strata=dataset.strata,
    )

    mx.random.seed(0)
    first = _small_model(dataset.header["obs_dim"])
    mx.random.seed(0)
    second = _small_model(dataset.header["obs_dim"])

    train_model(first, dataset, steps=3, seed=0, batch_size=4)
    train_model(second, flipped, steps=3, seed=0, batch_size=4)

    first_params = _flat(first)
    second_params = _flat(second)
    assert set(first_params) == set(second_params)
    for name, array in first_params.items():
        np.testing.assert_array_equal(
            np.array(array), np.array(second_params[name]), err_msg=name
        )


def test_main_writes_deploy_metadata_from_header_and_board_value_json(tmp_path: Path) -> None:
    data = tmp_path / "data"
    out = tmp_path / "out"
    header = _write_dataset(data)

    assert (
        main(
            [
                "--data",
                str(data),
                "--out",
                str(out),
                "--steps",
                "1",
                "--batch-size",
                "4",
                "--held-out",
                "0.5",
            ]
        )
        == 0
    )

    weights_path = out / "deploy.safetensors"
    summary_path = out / "board-value.json"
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
    # 8 对数据、held_out 0.5 (step=2)、分层排序后逐 2 取 1 进留出集。
    assert summary["train_pairs"] == 4
    assert summary["held_out_pairs"] == 4
    assert np.isfinite(summary["brier"])
    assert np.isfinite(summary["ece"])
    # 早停口径必须进入摘要、供训练管理服务端报告读取。
    assert summary["early_stopped"] is False
    assert summary["best_step"] == 1
    assert np.isfinite(summary["final_held_out_loss"])
    assert summary["weight_decay"] == pytest.approx(DEFAULT_WEIGHT_DECAY)


def test_training_defaults_follow_foundation_plan() -> None:
    """计划 1.2/1.3 的默认口径：2 万步上限、每 500 步评估、patience 5、wd 1e-3。"""
    assert DEFAULT_STEPS == 20_000
    assert DEFAULT_EVAL_INTERVAL == 500
    assert DEFAULT_PATIENCE == 5
    assert pytest.approx(DEFAULT_WEIGHT_DECAY) == 1e-3


def test_train_model_early_stops_on_held_out_and_reports_best_step(tmp_path: Path) -> None:
    """held-out loss 连续 patience 次无改善时停止, 并记录最佳步数。"""
    _write_dataset(tmp_path, pairs=64)
    dataset = load_dataset(tmp_path)
    model = _small_model(dataset.header["obs_dim"])

    result = train_model(
        model,
        dataset,
        steps=200,
        batch_size=8,
        eval_interval=10,
        patience=1,
        early_stopping_min_delta=1.0,
        seed=0,
    )

    assert result.early_stopped is True
    assert result.steps == 20
    assert result.best_step == 10
    assert np.isfinite(result.final_held_out_loss)


def test_train_model_restores_best_step_when_not_early_stopped(tmp_path: Path) -> None:
    """未触发早停时也恢复最佳检查点：训练到 30 步与停在最佳 10 步的参数一致。"""
    _write_dataset(tmp_path, pairs=64)
    dataset = load_dataset(tmp_path)
    mx.random.seed(0)
    short = _small_model(dataset.header["obs_dim"])
    mx.random.seed(0)
    long = _small_model(dataset.header["obs_dim"])

    short_result = train_model(
        short,
        dataset,
        steps=10,
        batch_size=8,
        eval_interval=10,
        patience=10,
        early_stopping_min_delta=1.0,
        seed=0,
    )
    long_result = train_model(
        long,
        dataset,
        steps=30,
        batch_size=8,
        eval_interval=10,
        patience=10,
        early_stopping_min_delta=1.0,
        seed=0,
    )

    assert short_result.early_stopped is False
    assert long_result.early_stopped is False
    assert long_result.best_step == 10
    long_params = _flat(long)
    for name, array in _flat(short).items():
        np.testing.assert_array_equal(
            np.array(array), np.array(long_params[name]), err_msg=name
        )


def test_train_model_restores_best_step_when_early_stopping(tmp_path: Path) -> None:
    """触发早停时恢复到最佳步: 训练 3 步(第 2 步触发)与停在最佳 1 步参数一致。"""
    _write_dataset(tmp_path, pairs=64)
    dataset = load_dataset(tmp_path)
    mx.random.seed(0)
    best = _small_model(dataset.header["obs_dim"])
    mx.random.seed(0)
    stopped = _small_model(dataset.header["obs_dim"])

    best_result = train_model(
        best,
        dataset,
        steps=1,
        batch_size=8,
        eval_interval=1,
        patience=1,
        early_stopping_min_delta=1.0,
        seed=0,
    )
    stopped_result = train_model(
        stopped,
        dataset,
        steps=3,
        batch_size=8,
        eval_interval=1,
        patience=1,
        early_stopping_min_delta=1.0,
        seed=0,
    )

    assert best_result.early_stopped is False
    assert stopped_result.early_stopped is True
    assert stopped_result.best_step == 1
    assert stopped_result.steps == 2
    stopped_params = _flat(stopped)
    for name, array in _flat(best).items():
        np.testing.assert_array_equal(
            np.array(array), np.array(stopped_params[name]), err_msg=name
        )


def test_train_model_weight_decay_changes_parameter_update(tmp_path: Path) -> None:
    """weight_decay 必须真的进入优化器：相同种子与数据下参数更新不同。"""
    _write_dataset(tmp_path)
    dataset = load_dataset(tmp_path)

    mx.random.seed(0)
    without = _small_model(dataset.header["obs_dim"])
    mx.random.seed(0)
    with_decay = _small_model(dataset.header["obs_dim"])

    train_model(without, dataset, steps=5, batch_size=4, lr=1e-2, weight_decay=0.0, seed=0)
    train_model(with_decay, dataset, steps=5, batch_size=4, lr=1e-2, weight_decay=0.5, seed=0)

    before = {name: np.array(array) for name, array in _flat(without).items()}
    after = _flat(with_decay)
    changed = [
        name
        for name, array in before.items()
        if name.startswith(TRAINED_PREFIXES) and not np.array_equal(np.array(after[name]), array)
    ]
    assert changed, "weight_decay 应改变至少一个可训练张量的更新结果"
    frozen = [name for name in before if not name.startswith(TRAINED_PREFIXES)]
    assert frozen, "模型应包含冻结张量"
    for name in frozen:
        np.testing.assert_array_equal(
            before[name], np.array(after[name]), err_msg=name
        )


def _resume_dataset(pairs: int = 12, obs_dim: int = 4) -> Dataset:
    """带版本 metadata 的最小棋盘对数据集,供检查点续训测试使用。"""
    strata = [(f"h{index}", 0, f"h{index}b", 0) for index in range(pairs)]
    return Dataset(
        header={
            "obs_dim": obs_dim,
            "schema": 4,
            "weights_version": 7,
            "schema_version": 7,
        },
        obs=np.zeros((pairs * 2, obs_dim), dtype=np.float32),
        a_wins=np.asarray(
            [1.0 if index % 2 == 0 else 0.0 for index in range(pairs)], dtype=np.float32
        ),
        obs_a=np.arange(pairs * 2, dtype=np.int64)[::2],
        obs_b=np.arange(pairs * 2, dtype=np.int64)[1::2],
        strata=tuple(strata),
    )


def test_resume_continues_from_checkpoint_and_reaches_total_steps(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """中断后从检查点续训：补满剩余步数、清理临时检查点。"""
    import train.board_value as board_value

    out = tmp_path / "out"
    out.mkdir()
    dataset = _resume_dataset()
    model = _small_model(obs_dim=4)
    real_save = board_value.save_checkpoint
    calls = {"n": 0}

    def flaky_save(*args: Any, **kwargs: Any) -> Any:
        calls["n"] += 1
        if calls["n"] == 2:
            raise RuntimeError("模拟中断")
        return real_save(*args, **kwargs)

    monkeypatch.setattr(board_value, "CHECKPOINT_EVERY", 2)
    monkeypatch.setattr(board_value, "save_checkpoint", flaky_save)
    with pytest.raises(RuntimeError):
        board_value.train_model(
            model,
            dataset,
            steps=6,
            batch_size=4,
            eval_interval=1000,
            checkpoint_dir=out,
        )
    assert (out / "checkpoint.safetensors").is_file()
    assert (out / "progress.json").is_file()

    monkeypatch.setattr(board_value, "save_checkpoint", real_save)
    resumed_model = _small_model(obs_dim=4)
    result = board_value.train_model(
        resumed_model,
        dataset,
        steps=6,
        batch_size=4,
        eval_interval=1000,
        resume=True,
        checkpoint_dir=out,
    )
    assert result.steps == 6
    assert not (out / "checkpoint.safetensors").exists()
    assert not (out / "progress.json").exists()


def test_resume_without_progress_record_errors(tmp_path: Path) -> None:
    out = tmp_path / "out"
    out.mkdir()
    model = _small_model(obs_dim=4)
    with pytest.raises(ValueError, match="没有可续训的进度记录"):
        train_model(
            model,
            _resume_dataset(),
            steps=2,
            batch_size=4,
            eval_interval=1000,
            resume=True,
            checkpoint_dir=out,
        )
