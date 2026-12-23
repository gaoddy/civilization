"""单座位构筑行为克隆：演示数据校验、训练行为、产物契约与 init 配置推导。"""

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

from train.behavior_cloning import (
    DEFAULT_BATCH_SIZE,
    DEFAULT_EPOCHS,
    DEFAULT_EVAL_INTERVAL,
    DEFAULT_PATIENCE,
    DEFAULT_VALIDATION_SPLIT,
    DEPLOY_FILE,
    SUMMARY_FILE,
    DemoDataset,
    evaluate,
    evaluate_with_kind_accuracy,
    load_demos,
    load_init,
    main,
    train_model,
)
from train.model import ModelConfig, Policy, forward_scored, save_safetensors
from train.tests.demos_fixture import write_demos

FEATURE_DIM = 42
OBS_DIM = 6
CARD_COUNT = 5
HERO_COUNT = 3
SKILL_COUNT = 4
SMALL_CONFIG = ModelConfig(
    hidden=8,
    layers=2,
    card_emb=4,
    obs_dim=OBS_DIM,
    feature_dim=FEATURE_DIM,
)

#: 与 `server/crates/ai-model/src/forward.rs` 一致的全部张量名。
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
} | {f"trunk.{layer}.{field}" for layer in range(2) for field in ("weight", "bias")} | {
    f"trunk_norm.{layer}.{field}" for layer in range(2) for field in ("weight", "bias")
}

#: 只读参数：价值头与英雄头不参与行为克隆。
FROZEN_PREFIXES = ("value.", "hero_head.")
#: critic 路径：主干、价值头、英雄头都必须与 `--init` 逐位相同。
FROZEN_CRITIC_PREFIXES = ("trunk.", "trunk_norm.", "value.", "hero_head.")


def _small_model(seed: int = 0) -> Policy:
    mx.random.seed(seed)
    model = Policy(SMALL_CONFIG)
    model.card.emb = mx.random.normal((CARD_COUNT, SMALL_CONFIG.card_emb)) * 0.02
    model.hero.emb = mx.random.normal((HERO_COUNT, SMALL_CONFIG.card_emb)) * 0.02
    model.skill.emb = mx.random.normal((SKILL_COUNT, SMALL_CONFIG.card_emb)) * 0.02
    return model


def _metadata(strategy_version: str = "demo-v") -> dict[str, str]:
    return {
        "schema_version": "6",
        "weights_version": "6",
        "card_count": str(CARD_COUNT),
        "hero_count": str(HERO_COUNT),
        "skill_count": str(SKILL_COUNT),
        "strategy_version": strategy_version,
    }


def _write_init(path: Path, metadata: dict[str, str] | None = None) -> Policy:
    model = _small_model()
    save_safetensors(model, path, metadata if metadata is not None else _metadata())
    return model


def _demo_row(
    index: int,
    *,
    chosen: int = 2,
    kinds: Sequence[int] = (1, 1, 1, 1),
    strategy_version: str = "demo-v",
) -> dict[str, Any]:
    """一条演示：所有候选同 kind、教师固定选第 2 个、组内头必须学会区分。"""
    rng = np.random.default_rng(index)
    features: list[list[float]] = []
    for position, kind in enumerate(kinds):
        values = [0.0] * FEATURE_DIM
        values[kind] = 1.0
        # 第 16 位标记「教师是否选了这个候选」、给组内头一个可学的信号。
        values[16] = 1.0 if position == chosen else 0.0
        features.append(values)
    count = len(kinds)
    obs = rng.normal(size=OBS_DIM)
    # 夹具不选英雄(obs[3]=0),价值路径按零嵌入处理;真实演示由 Rust 写入下标。
    obs[3] = 0.0
    return {
        "obs": obs.astype(float).tolist(),
        "features": features,
        "cards": [index % CARD_COUNT for _ in range(count)],
        "heroes": [index % HERO_COUNT for _ in range(count)],
        "skills": [index % SKILL_COUNT for _ in range(count)],
        "targets": [-1 for _ in range(count)],
        "kinds": list(kinds),
        "chosen": chosen,
        "strategy_version": strategy_version,
    }


def _write_demos(
    path: Path,
    *,
    count: int = 64,
    chosen: int = 2,
    kinds: Sequence[int] = (1, 1, 1, 1),
    strategy_version: str = "demo-v",
) -> None:
    write_demos(
        path,
        [
            _demo_row(
                index, chosen=chosen, kinds=kinds, strategy_version=strategy_version
            )
            for index in range(count)
        ],
        strategy_version=strategy_version,
    )


def _value_output(model: Policy, dataset: DemoDataset, index: int) -> np.ndarray:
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
    return np.array(scores["value"])


def _flat(model: Policy) -> dict[str, mx.array]:
    return dict(mlx_utils.tree_flatten(model.parameters()))


# ---------------------------------------------------------------------------
# 数据读取
# ---------------------------------------------------------------------------


def test_load_demos_reads_all_fields_and_strategy_version(tmp_path: Path) -> None:
    path = tmp_path / "demos.bin"
    _write_demos(path, count=3)
    dataset = load_demos(path)

    assert isinstance(dataset, DemoDataset)
    assert dataset.samples == 3
    assert dataset.strategy_version == "demo-v"
    assert dataset.catalog_hash == "test-catalog"
    assert not dataset.ablated
    assert dataset.obs.shape == (3, OBS_DIM)
    assert dataset.feature_dim == FEATURE_DIM
    assert dataset.candidates == 12
    assert dataset.features_at(0).shape == (4, FEATURE_DIM)
    np.testing.assert_array_equal(dataset.chosen, np.array([2, 2, 2]))
    np.testing.assert_array_equal(dataset.index_at("kinds", 0), np.array([1, 1, 1, 1]))
    assert dataset.index_at("targets", 0).tolist() == [-1, -1, -1, -1]


def test_load_demos_rejects_chosen_out_of_range(tmp_path: Path) -> None:
    path = tmp_path / "demos.bin"
    write_demos(path, [_demo_row(0, chosen=4)])
    with pytest.raises(ValueError, match="chosen"):
        load_demos(path)


def test_load_demos_rejects_truncated_file(tmp_path: Path) -> None:
    path = tmp_path / "demos.bin"
    data = write_demos(path, [_demo_row(0)])
    path.write_bytes(data[:-4])
    with pytest.raises(ValueError, match="文件长度"):
        load_demos(path)


def test_load_demos_rejects_empty_file(tmp_path: Path) -> None:
    path = tmp_path / "demos.bin"
    path.write_bytes(b"")
    with pytest.raises(ValueError, match="不足固定头"):
        load_demos(path)


def test_load_demos_rejects_file_above_size_limit(tmp_path: Path) -> None:
    path = tmp_path / "demos.bin"
    _write_demos(path, count=2)
    with pytest.raises(ValueError, match="上限"):
        load_demos(path, max_bytes=8)


# ---------------------------------------------------------------------------
# init 推导与加载
# ---------------------------------------------------------------------------


def test_load_init_derives_config_and_keeps_counts(tmp_path: Path) -> None:
    path = tmp_path / "init.safetensors"
    _write_init(path)
    model, config, metadata = load_init(path)

    assert config == SMALL_CONFIG
    assert (config.hidden, config.layers, config.card_emb) == (8, 2, 4)
    assert int(model.card.emb.shape[0]) == CARD_COUNT
    assert int(model.hero.emb.shape[0]) == HERO_COUNT
    assert int(model.skill.emb.shape[0]) == SKILL_COUNT
    assert metadata["schema_version"] == "6"


def test_load_init_requires_r11_metadata(tmp_path: Path) -> None:
    path = tmp_path / "init.safetensors"
    metadata = _metadata()
    del metadata["card_count"]
    _write_init(path, metadata)
    with pytest.raises(ValueError, match="card_count"):
        load_init(path)


# ---------------------------------------------------------------------------
# 训练行为
# ---------------------------------------------------------------------------


def test_train_improves_chosen_logprob_and_accuracy(tmp_path: Path) -> None:
    init = tmp_path / "init.safetensors"
    _write_init(init)
    demos = tmp_path / "demos.bin"
    _write_demos(demos)
    dataset = load_demos(demos)
    model, _, _ = load_init(init)

    initial_accuracy, initial_loss = evaluate(model, dataset)
    result = train_model(
        model,
        dataset,
        epochs=30,
        batch_size=16,
        # 主干带 LayerNorm 后输出尺度变大。候选头的稳定上限约 3e-3。
        # 这里用生产默认量级 3e-4。与 --lr 缺省值一致。
        lr=3e-4,
        seed=0,
    )
    final_accuracy, final_loss = evaluate(model, dataset)

    assert initial_accuracy < 0.5, "随机初始化的组内头不应已经命中教师动作"
    assert final_accuracy > 0.5
    assert final_accuracy > initial_accuracy
    assert final_loss < initial_loss
    assert result.accuracy == pytest.approx(final_accuracy)
    assert result.initial_accuracy == pytest.approx(initial_accuracy)


def test_train_keeps_value_and_hero_heads_untouched(tmp_path: Path) -> None:
    init = tmp_path / "init.safetensors"
    _write_init(init)
    demos = tmp_path / "demos.bin"
    _write_demos(demos)
    dataset = load_demos(demos)
    model, _, _ = load_init(init)
    before = {name: np.array(array) for name, array in _flat(model).items()}

    train_model(model, dataset, epochs=3, batch_size=16, lr=1e-2, seed=0)

    after = {name: np.array(array) for name, array in _flat(model).items()}
    assert set(before) == set(after)
    for name, array in before.items():
        if name.startswith(FROZEN_PREFIXES):
            np.testing.assert_array_equal(after[name], array, err_msg=name)
    changed = [
        name
        for name, array in before.items()
        if not name.startswith(FROZEN_PREFIXES) and not np.array_equal(after[name], array)
    ]
    assert changed, "主干或候选头至少应有一个张量发生变化"


def test_train_keeps_critic_trunk_and_value_outputs_bit_identical(tmp_path: Path) -> None:
    """行为克隆只训练动作分支：critic 的主干/价值头与价值输出都必须不动。"""
    init = tmp_path / "init.safetensors"
    _write_init(init)
    demos = tmp_path / "demos.bin"
    _write_demos(demos)
    dataset = load_demos(demos)
    model, _, _ = load_init(init)
    before = {name: np.array(array) for name, array in _flat(model).items()}
    values_before = [_value_output(model, dataset, index) for index in range(8)]

    train_model(model, dataset, epochs=3, batch_size=16, lr=1e-2, seed=0)

    after = {name: np.array(array) for name, array in _flat(model).items()}
    for name, array in before.items():
        if name.startswith(FROZEN_CRITIC_PREFIXES):
            np.testing.assert_array_equal(after[name], array, err_msg=name)
    for index, value in enumerate(values_before):
        np.testing.assert_array_equal(
            _value_output(model, dataset, index), value, err_msg=f"value[{index}]"
        )


def test_train_keeps_value_outputs_identical_when_obs_has_hero(tmp_path: Path) -> None:
    """观测带英雄时价值路径会读 `hero.emb`;行为克隆训练候选嵌入不得改变估值输出。"""
    init = tmp_path / "init.safetensors"
    _write_init(init)
    demos = tmp_path / "demos.bin"
    rows = []
    for index in range(64):
        row = _demo_row(index)
        row["obs"][3] = (index % HERO_COUNT + 1) / 64.0
        rows.append(row)
    write_demos(demos, rows, strategy_version="demo-v")
    dataset = load_demos(demos)
    model, _, _ = load_init(init)
    values_before = [_value_output(model, dataset, index) for index in range(8)]

    train_model(model, dataset, epochs=3, batch_size=16, lr=1e-2, seed=0)

    for index, value in enumerate(values_before):
        np.testing.assert_array_equal(
            _value_output(model, dataset, index), value, err_msg=f"value[{index}]"
        )


def test_train_targets_flat_candidate_index_with_mixed_kinds(tmp_path: Path) -> None:
    """`chosen=3` 在 kinds=[1,1,2,2] 里的组内下标是 1; 训练必须指向扁平下标 3。"""
    init = tmp_path / "init.safetensors"
    _write_init(init)
    demos = tmp_path / "demos.bin"
    _write_demos(demos, kinds=(1, 1, 2, 2), chosen=3)
    dataset = load_demos(demos)
    model, _, _ = load_init(init)

    initial_accuracy, initial_loss = evaluate(model, dataset)
    result = train_model(model, dataset, epochs=30, batch_size=16, lr=1e-2, seed=0)
    final_accuracy, final_loss = evaluate(model, dataset)

    assert initial_accuracy < 0.5
    assert final_accuracy > 0.5
    assert final_accuracy > initial_accuracy
    assert final_loss < initial_loss
    assert result.accuracy == pytest.approx(final_accuracy)


# ---------------------------------------------------------------------------
# 产物契约
# ---------------------------------------------------------------------------


def test_main_writes_deploy_and_summary(tmp_path: Path) -> None:
    init = tmp_path / "init.safetensors"
    demos = tmp_path / "demos.bin"
    out = tmp_path / "behavior-cloning"
    metadata = _metadata()
    _write_init(init, metadata)
    _write_demos(demos)

    assert (
        main(
            [
                "--demos",
                str(demos),
                "--init",
                str(init),
                "--out",
                str(out),
                "--epochs",
                "8",
            ]
        )
        == 0
    )

    weights_path = out / DEPLOY_FILE
    summary_path = out / SUMMARY_FILE
    assert weights_path.is_file()
    assert summary_path.is_file()

    raw = load_file(str(weights_path))
    # 推理布局：没有 `model.` 前缀、张量集合与 ai-model 完全一致。
    assert set(raw) == EXPECTED_TENSORS
    assert all(array.ndim == 1 and array.dtype == np.float32 for array in raw.values())

    with safe_open(str(weights_path), framework="numpy") as handle:
        written = handle.metadata()
    assert written is not None
    # R11：Rust `Weights::load` 需要的 5 个键原样保留。
    for key in ("schema_version", "weights_version", "card_count", "hero_count", "skill_count"):
        assert written[key] == metadata[key]
    assert written["strategy_version"] == "demo-v"
    assert int(written["epochs"]) == 8
    assert np.isfinite(float(written["accuracy"]))

    summary = json.loads(summary_path.read_text(encoding="utf-8"))
    assert summary["epochs"] == 8
    assert summary["samples"] == 64
    assert summary["strategy_version"] == "demo-v"
    assert summary["catalog_hash"] == "test-catalog"
    assert np.isfinite(summary["accuracy"])
    assert np.isfinite(summary["final_loss"])


def test_main_accepts_multiple_demo_files(tmp_path: Path) -> None:
    init = tmp_path / "init.safetensors"
    first = tmp_path / "a.bin"
    second = tmp_path / "b.bin"
    out = tmp_path / "behavior-cloning"
    _write_init(init, _metadata())
    _write_demos(first)
    _write_demos(second)

    code = main(
        [
            "--demos",
            str(first),
            str(second),
            "--init",
            str(init),
            "--out",
            str(out),
            "--epochs",
            "2",
        ]
    )

    assert code == 0
    assert (out / DEPLOY_FILE).is_file()


def test_behavior_cloning_defaults_follow_foundation_plan() -> None:
    """默认 10 epoch(前 8 轮已拿走大部分收益)、batch 512、20% 验证集。

    每 2 epoch 评估、patience 5。
    """
    assert DEFAULT_EPOCHS == 10
    assert DEFAULT_BATCH_SIZE == 512
    assert pytest.approx(DEFAULT_VALIDATION_SPLIT) == 0.2
    assert DEFAULT_EVAL_INTERVAL == 2
    assert DEFAULT_PATIENCE == 5


def test_evaluate_with_kind_accuracy_reports_kind_and_random_baseline(
    tmp_path: Path,
) -> None:
    """kind 准确率按候选 kind 比对; 随机基线取 1 / 平均候选数。"""
    init = tmp_path / "init.safetensors"
    demos = tmp_path / "demos.bin"
    _write_init(init)
    _write_demos(demos, count=64, kinds=(1, 1, 2, 2), chosen=3)
    dataset = load_demos(demos)
    model, _, _ = load_init(init)

    metrics = evaluate_with_kind_accuracy(model, dataset)

    assert 0.0 <= metrics["top1_accuracy"] <= 1.0
    assert 0.0 <= metrics["kind_accuracy"] <= 1.0
    assert metrics["random_baseline"] == pytest.approx(1.0 / 4.0)
    assert metrics["samples"] == 64
    assert metrics["loss"] >= 0.0


def test_evaluate_with_kind_accuracy_aligns_predicted_and_teacher_kinds(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    """kind 比对必须取同一行: 预测候选的 kind 对教师候选的 kind。"""
    init = tmp_path / "init.safetensors"
    demos = tmp_path / "demos.bin"
    _write_init(init)
    rows = [
        _demo_row(0, chosen=0, kinds=(3, 1, 1, 1)),
        _demo_row(1, chosen=1, kinds=(1, 3, 1, 1)),
        _demo_row(2, chosen=2, kinds=(1, 1, 3, 1)),
        _demo_row(3, chosen=3, kinds=(1, 1, 1, 3)),
        _demo_row(4, chosen=0, kinds=(2, 2, 2, 2)),
        _demo_row(5, chosen=1, kinds=(2, 2, 2, 2)),
    ]
    write_demos(demos, rows, strategy_version="demo-v")
    dataset = load_demos(demos)
    model, _, _ = load_init(init)

    def predict_bucket(model_, dataset_, bucket_indices, count):
        indices = np.asarray(bucket_indices, dtype=np.int64)
        actions = dataset_.chosen[indices]
        kinds_batch = np.stack(
            [dataset_.index_at("kinds", int(index)) for index in indices]
        )
        logits = np.full((indices.size, count), -10.0, dtype=np.float32)
        targets = (actions + 1) % count
        logits[np.arange(indices.size), targets] = 10.0
        return mx.array(logits), actions, kinds_batch

    monkeypatch.setattr("train.behavior_cloning._score_bucket", predict_bucket)
    metrics = evaluate_with_kind_accuracy(model, dataset)

    expected = np.mean(
        [
            dataset.index_at("kinds", index)[
                (int(dataset.chosen[index]) + 1) % int(dataset.counts[index])
            ]
            == dataset.index_at("kinds", index)[int(dataset.chosen[index])]
            for index in range(dataset.samples)
        ]
    )
    assert metrics["top1_accuracy"] == 0.0
    assert metrics["kind_accuracy"] == pytest.approx(float(expected))


def test_train_model_early_stops_on_validation_accuracy(tmp_path: Path) -> None:
    """验证准确率连续 patience 次无改善时停止, 并恢复最佳权重。"""
    init = tmp_path / "init.safetensors"
    demos = tmp_path / "demos.bin"
    _write_init(init)
    _write_demos(demos, count=64)
    dataset = load_demos(demos)
    model, _, _ = load_init(init)

    result = train_model(
        model,
        dataset,
        epochs=20,
        batch_size=16,
        lr=3e-4,
        seed=0,
        eval_interval=1,
        patience=1,
        early_stopping_min_delta=1.0,
    )

    assert result.early_stopped is True
    assert result.best_epoch == 1
    assert result.epochs == 2
    assert 0.0 <= result.validation_accuracy <= 1.0
    assert 0 < result.validation_samples < dataset.samples


def test_train_restores_best_epoch_when_not_early_stopped(tmp_path: Path) -> None:
    """未触发早停时也恢复最佳验证权重：训练 3 轮与停在最佳第 1 轮参数一致。"""
    init = tmp_path / "init.safetensors"
    demos = tmp_path / "demos.bin"
    _write_init(init)
    _write_demos(demos, count=64)
    dataset = load_demos(demos)
    short, _, _ = load_init(init)
    long, _, _ = load_init(init)

    short_result = train_model(
        short,
        dataset,
        epochs=1,
        batch_size=16,
        lr=3e-4,
        seed=0,
        eval_interval=1,
        patience=10,
        early_stopping_min_delta=1.0,
    )
    long_result = train_model(
        long,
        dataset,
        epochs=3,
        batch_size=16,
        lr=3e-4,
        seed=0,
        eval_interval=1,
        patience=10,
        early_stopping_min_delta=1.0,
    )

    assert short_result.early_stopped is False
    assert long_result.early_stopped is False
    assert long_result.best_epoch == 1
    long_params = _flat(long)
    for name, array in _flat(short).items():
        # MLX 惰性求值重算同一批参数时会有 1-ulp 级浮点差异。
        np.testing.assert_allclose(
            np.array(array),
            np.array(long_params[name]),
            rtol=1e-5,
            atol=1e-7,
            err_msg=name,
        )


def test_train_restores_best_epoch_when_early_stopping(tmp_path: Path) -> None:
    """触发早停时恢复到最佳轮: 训练 2 轮(第 2 轮触发)与停在最佳 1 轮参数一致。"""
    init = tmp_path / "init.safetensors"
    demos = tmp_path / "demos.bin"
    _write_init(init)
    _write_demos(demos, count=64)
    dataset = load_demos(demos)
    best, _, _ = load_init(init)
    stopped, _, _ = load_init(init)

    best_result = train_model(
        best,
        dataset,
        epochs=1,
        batch_size=16,
        lr=3e-4,
        seed=0,
        eval_interval=1,
        patience=1,
        early_stopping_min_delta=1.0,
    )
    stopped_result = train_model(
        stopped,
        dataset,
        epochs=2,
        batch_size=16,
        lr=3e-4,
        seed=0,
        eval_interval=1,
        patience=1,
        early_stopping_min_delta=1.0,
    )

    assert best_result.early_stopped is False
    assert stopped_result.early_stopped is True
    assert stopped_result.best_epoch == 1
    assert stopped_result.epochs == 2
    stopped_params = _flat(stopped)
    for name, array in _flat(best).items():
        np.testing.assert_allclose(
            np.array(array),
            np.array(stopped_params[name]),
            rtol=1e-5,
            atol=1e-7,
            err_msg=name,
        )


def test_train_evaluates_full_dataset_only_at_start_and_end(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    """每轮只评估验证集, 全量逐样本前向只在训练开始与结束各一次。"""
    init = tmp_path / "init.safetensors"
    demos = tmp_path / "demos.bin"
    _write_init(init)
    _write_demos(demos, count=64)
    dataset = load_demos(demos)
    model, _, _ = load_init(init)

    full_calls: list[None] = []
    original = evaluate
    original_kind = evaluate_with_kind_accuracy

    def counting(model_, dataset_, indices=None):
        if indices is None:
            full_calls.append(indices)
        return original(model_, dataset_, indices)

    def counting_kind(model_, dataset_, indices=None):
        if indices is None:
            full_calls.append(indices)
        return original_kind(model_, dataset_, indices)

    monkeypatch.setattr("train.behavior_cloning.evaluate", counting)
    monkeypatch.setattr(
        "train.behavior_cloning.evaluate_with_kind_accuracy", counting_kind
    )
    train_model(
        model,
        dataset,
        epochs=3,
        batch_size=16,
        eval_interval=1,
        patience=10,
    )

    # 训练开始评估一次 + 训练结束评估一次 = 2 次全量。
    assert len(full_calls) == 2


def test_main_writes_kind_accuracy_and_early_stopping_fields(tmp_path: Path) -> None:
    init = tmp_path / "init.safetensors"
    demos = tmp_path / "demos.bin"
    out = tmp_path / "behavior-cloning"
    _write_init(init)
    _write_demos(demos, count=64)

    assert (
        main(
            [
                "--demos",
                str(demos),
                "--init",
                str(init),
                "--out",
                str(out),
                "--epochs",
                "2",
            ]
        )
        == 0
    )

    summary = json.loads((out / SUMMARY_FILE).read_text(encoding="utf-8"))
    assert 0.0 <= summary["kind_accuracy"] <= 1.0
    assert summary["top1_accuracy"] == pytest.approx(summary["accuracy"])
    assert summary["random_baseline"] == pytest.approx(0.25)
    assert summary["early_stopped"] is False
    assert isinstance(summary["best_epoch"], int)
    assert 0.0 <= summary["validation_accuracy"] <= 1.0
    assert summary["validation_accuracy"] == pytest.approx(
        summary["validation_top1_accuracy"]
    )
    assert 0.0 <= summary["validation_kind_accuracy"] <= 1.0
    assert summary["validation_random_baseline"] == pytest.approx(0.25)
    assert summary["validation_samples"] > 0


def test_evaluate_accuracy_matches_per_sample_argmax_with_mixed_candidate_counts(
    tmp_path: Path,
) -> None:
    """候选数混合时,预测与标签必须按同一顺序对齐;准确率等于逐样本 argmax 命中率。"""
    from train.behavior_cloning import _logits

    init = tmp_path / "init.safetensors"
    demos = tmp_path / "demos.bin"
    _write_init(init)
    rows = []
    for index in range(60):
        kinds = (1,) * (2 + index % 3)
        rows.append(_demo_row(index, chosen=index % len(kinds), kinds=kinds))
    write_demos(demos, rows, strategy_version="demo-v")
    dataset = load_demos(demos)
    model, _, _ = load_init(init)

    expected = sum(
        int(np.argmax(np.array(_logits(model, dataset, i))) == int(dataset.chosen[i]))
        for i in range(dataset.samples)
    ) / dataset.samples
    accuracy, _ = evaluate(model, dataset)

    assert accuracy == pytest.approx(expected)


def test_resume_continues_from_checkpoint_and_reaches_total_epochs(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """行为克隆中断后续训：从已完成 epoch 继续,结束时清理临时检查点。"""
    import train.behavior_cloning as behavior_cloning

    init = tmp_path / "init.safetensors"
    demos = tmp_path / "demos.bin"
    out = tmp_path / "out"
    out.mkdir()
    _write_init(init)
    _write_demos(demos, count=16, kinds=(1, 1, 1, 1))
    dataset = load_demos(demos)
    model, _, _ = load_init(init)
    real_save = behavior_cloning.save_checkpoint
    calls = {"n": 0}

    def flaky_save(*args: Any, **kwargs: Any) -> Any:
        calls["n"] += 1
        if calls["n"] == 2:
            raise RuntimeError("模拟中断")
        return real_save(*args, **kwargs)

    monkeypatch.setattr(behavior_cloning, "save_checkpoint", flaky_save)
    with pytest.raises(RuntimeError):
        behavior_cloning.train_model(
            model,
            dataset,
            epochs=4,
            batch_size=8,
            eval_interval=1,
            patience=10,
            checkpoint_dir=out,
        )
    assert (out / "checkpoint.safetensors").is_file()
    assert (out / "progress.json").is_file()

    monkeypatch.setattr(behavior_cloning, "save_checkpoint", real_save)
    resumed_model, _, _ = load_init(init)
    result = behavior_cloning.train_model(
        resumed_model,
        dataset,
        epochs=4,
        batch_size=8,
        eval_interval=1,
        patience=10,
        resume=True,
        checkpoint_dir=out,
    )
    assert result.epochs == 4
    assert not (out / "checkpoint.safetensors").exists()
    assert not (out / "progress.json").exists()


def test_resume_without_progress_record_errors(tmp_path: Path) -> None:
    init = tmp_path / "init.safetensors"
    demos = tmp_path / "demos.bin"
    out = tmp_path / "out"
    out.mkdir()
    _write_init(init)
    _write_demos(demos, count=8)
    dataset = load_demos(demos)
    model, _, _ = load_init(init)
    with pytest.raises(ValueError, match="没有可续训的进度记录"):
        train_model(
            model,
            dataset,
            epochs=2,
            batch_size=8,
            checkpoint_dir=out,
            resume=True,
        )
