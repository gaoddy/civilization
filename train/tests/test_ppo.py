"""PPO 损失与稳定性措施(R17-R19/R21)的回归测试。

批次语义见 `train/ppo.py` 模块文档：`actions[i]` 是决策 i 组内候选下标,
`offsets` 是每决策有效候选数的前缀和。
"""

from __future__ import annotations

import math
from typing import cast

import mlx.core as mx
import mlx.optimizers as optim
import mlx.utils as mlx_utils
import numpy as np
import pytest

from train.model import ModelConfig, Policy
from train.ppo import (
    FEATURE_DIM,
    EntropyGuard,
    PpoBatch,
    PpoConfig,
    entropy_target,
    normalise_advantages,
    ppo_loss,
    ratio_and_clip,
    update,
)

OBS_DIM = 6
CARD_EMB = 4
HIDDEN = 8


def _model() -> Policy:
    model = Policy(
        ModelConfig(
            hidden=HIDDEN,
            layers=1,
            card_emb=CARD_EMB,
            obs_dim=OBS_DIM,
            feature_dim=FEATURE_DIM,
        )
    )
    # 占位嵌入表只有一行;测试用的下标不超过这些表长。
    model.card.emb = mx.zeros((8, CARD_EMB))
    model.hero.emb = mx.zeros((16, CARD_EMB))
    model.skill.emb = mx.zeros((8, CARD_EMB))
    return model


def _batch(
    counts: list[int],
    *,
    kinds: list[list[int]] | None = None,
    advantages: np.ndarray | None = None,
    logps: np.ndarray | None = None,
) -> PpoBatch:
    n = len(counts)
    width = max(max(counts, default=0), 1)
    offsets = np.zeros(n + 1, dtype=np.int32)
    offsets[1:] = np.cumsum(counts, dtype=np.int32)
    obs = np.zeros((n, OBS_DIM), dtype=np.float32)
    features = np.zeros((n, width, FEATURE_DIM), dtype=np.float32)
    cards = np.full((n, width), -1, dtype=np.int32)
    heroes = np.full((n, width), -1, dtype=np.int32)
    skills = np.full((n, width), -1, dtype=np.int32)
    targets = np.full((n, width), -1, dtype=np.int32)
    kinds_array = np.full((n, width), -1, dtype=np.int32)
    actions = np.full((n,), -1, dtype=np.int32)
    for row, count in enumerate(counts):
        obs[row, 0] = row * 0.1
        for slot in range(count):
            features[row, slot] = np.full(FEATURE_DIM, 0.1 * (slot + 1), dtype=np.float32)
            cards[row, slot] = 0
            skills[row, slot] = 0
            targets[row, slot] = 0
            kinds_array[row, slot] = kinds[row][slot] if kinds is not None else 0
        if count > 0:
            actions[row] = 0
    return PpoBatch(
        obs=mx.array(obs),
        features=mx.array(features),
        cards=mx.array(cards),
        heroes=mx.array(heroes),
        skills=mx.array(skills),
        targets=mx.array(targets),
        kinds=mx.array(kinds_array),
        offsets=mx.array(offsets),
        actions=mx.array(actions),
        logps=mx.array(logps if logps is not None else np.zeros(n, dtype=np.float32)),
        values=mx.array(np.zeros(n, dtype=np.float32)),
        advantages=mx.array(
            advantages if advantages is not None else np.ones(n, dtype=np.float32)
        ),
        returns=mx.array(np.zeros(n, dtype=np.float32)),
    )


def _eval_metrics(loss: mx.array, metrics: dict[str, mx.array]) -> dict[str, float]:
    mx.eval(loss, *metrics.values())
    return {name: _scalar(value) for name, value in metrics.items()}


def _scalar(value: mx.array) -> float:
    return float(cast(float, value.item()))


def _params(model: Policy) -> list[np.ndarray]:
    return [
        np.array(array)
        for _, array in cast(
            list[tuple[str, mx.array]],
            mlx_utils.tree_flatten(model.parameters()),  # type: ignore[no-untyped-call]
        )
    ]


# ---------------------------------------------------------------------------
# ratio 参考实现
# ---------------------------------------------------------------------------


def test_ratio_is_one_at_same_logp() -> None:
    logp = np.array([-0.1, -2.0])
    ratio, clipped = ratio_and_clip(logp, logp, np.array([1.0, 1.0]), 0.2)
    np.testing.assert_allclose(ratio, 1.0)
    np.testing.assert_allclose(clipped, 1.0)


def test_large_ratio_is_clipped() -> None:
    _, clipped = ratio_and_clip(np.array([5.0]), np.array([-5.0]), np.array([1.0]), 0.2)
    assert clipped[0] == 1.2


# ---------------------------------------------------------------------------
# 优势归一化与 Rust `normalise_advantages` 同口径
# ---------------------------------------------------------------------------


def test_normalise_advantages_matches_rust() -> None:
    values = normalise_advantages(np.array([1.0, 2.0, 3.0], dtype=np.float32))
    deviation = math.sqrt(2.0 / 3.0)
    np.testing.assert_allclose(
        values,
        np.array([-1.0 / deviation, 0.0, 1.0 / deviation], dtype=np.float32),
        rtol=1e-6,
    )
    # 单元素原样返回。
    np.testing.assert_array_equal(normalise_advantages(np.array([4.0])), np.array([4.0]))
    # 标准差趋零时只减均值。
    np.testing.assert_allclose(normalise_advantages(np.array([2.0, 2.0, 2.0])), 0.0)
    assert normalise_advantages(np.array([], dtype=np.float32)).size == 0


# ---------------------------------------------------------------------------
# 候选数 0/1 不产生 NaN
# ---------------------------------------------------------------------------


def test_ppo_loss_single_candidate_is_finite_and_zero_entropy() -> None:
    model = _model()
    batch = _batch([1, 1])
    loss, metrics = ppo_loss(model, batch, PpoConfig())
    values = _eval_metrics(loss, metrics)
    assert math.isfinite(values["loss"])
    assert values["entropy"] == pytest.approx(0.0, abs=1e-7)
    assert math.isfinite(values["policy_loss"])
    assert math.isfinite(values["value_loss"])


def test_ppo_loss_zero_candidates_is_finite() -> None:
    model = _model()
    batch = _batch([0, 1])
    loss, metrics = ppo_loss(model, batch, PpoConfig())
    values = _eval_metrics(loss, metrics)
    assert math.isfinite(values["loss"])
    assert math.isfinite(values["entropy"])
    assert math.isfinite(values["policy_loss"])


def test_ppo_loss_entropy_matches_hierarchical_reference() -> None:
    model = _model()
    batch = _batch([3], kinds=[[0, 0, 1]])
    loss, metrics = ppo_loss(model, batch, PpoConfig())
    values = _eval_metrics(loss, metrics)
    scores = model(
        batch.obs[0],
        batch.features[0, :3],
        batch.cards[0, :3],
        batch.heroes[0, :3],
        batch.skills[0, :3],
        batch.targets[0, :3],
        batch.kinds[0, :3],
    )
    logits = np.array(scores["logits"], dtype=np.float64)
    probabilities = np.exp(logits)
    expected = float(-np.sum(probabilities * logits))
    assert values["entropy"] == pytest.approx(expected, rel=1e-5, abs=1e-6)
    assert math.isfinite(values["loss"])


# ---------------------------------------------------------------------------
# 每批内优势归一化：缩放原始优势不改变损失
# ---------------------------------------------------------------------------


def test_ppo_loss_normalises_advantages_per_batch() -> None:
    model = _model()
    batch_a = _batch([2, 2], advantages=np.array([1.0, 10.0], dtype=np.float32))
    batch_b = _batch([2, 2], advantages=np.array([10.0, 100.0], dtype=np.float32))
    loss_a, _ = ppo_loss(model, batch_a, PpoConfig())
    loss_b, _ = ppo_loss(model, batch_b, PpoConfig())
    mx.eval(loss_a, loss_b)
    assert _scalar(loss_a) == pytest.approx(_scalar(loss_b), rel=1e-5)


# ---------------------------------------------------------------------------
# R19：小批次跳过更新且不污染优化器
# ---------------------------------------------------------------------------


def test_update_skips_below_min_update_decisions() -> None:
    model = _model()
    optimizer = optim.AdamW(learning_rate=3e-4)
    batch = _batch([1, 1])
    before = _params(model)
    metrics = update(model, optimizer, batch, PpoConfig(min_update_decisions=512), 1.0)
    assert metrics["skipped"] is True
    assert metrics["decision_count"] == 2.0
    assert int(optimizer.state["step"].item()) == 0
    for expected, actual in zip(before, _params(model), strict=True):
        np.testing.assert_array_equal(expected, actual)


# ---------------------------------------------------------------------------
# R17：全局梯度范数裁剪
# ---------------------------------------------------------------------------


def test_update_clips_gradients_by_global_norm() -> None:
    model = _model()
    cfg = PpoConfig(min_update_decisions=1, epochs=1, grad_clip=1e-12, lr=1e-3)
    optimizer = optim.AdamW(learning_rate=cfg.lr)
    batch = _batch([1, 1])
    metrics = update(model, optimizer, batch, cfg, 1.0)
    assert metrics["skipped"] is False
    assert metrics["clipped"] is True
    assert float(metrics["grad_norm"]) > cfg.grad_clip
    assert float(metrics["grad_norm_after"]) <= cfg.grad_clip * (1.0 + 1e-6)
    assert float(metrics["nan_count"]) == 0.0
    assert int(optimizer.state["step"].item()) == 1
    assert all(np.isfinite(array).all() for array in _params(model))


# ---------------------------------------------------------------------------
# R21：非有限梯度不步进
# ---------------------------------------------------------------------------


def test_update_skips_update_on_non_finite_gradients() -> None:
    model = _model()
    config = PpoConfig(min_update_decisions=1, epochs=1, lr=1e-3)
    optimizer = optim.AdamW(learning_rate=5e-4)
    batch = _batch([1, 1], advantages=np.array([np.nan, 1.0], dtype=np.float32))
    before = _params(model)
    before_lr = _scalar(optimizer.state["learning_rate"])
    metrics = update(model, optimizer, batch, config, 1.0)
    assert metrics["skipped"] is True
    assert float(metrics["nan_count"]) > 0.0
    assert int(optimizer.state["step"].item()) == 0
    # 失败路径不能改学习率,否则检查点里的 optimizer 状态会被污染。
    assert _scalar(optimizer.state["learning_rate"]) == before_lr
    for expected, actual in zip(before, _params(model), strict=True):
        np.testing.assert_array_equal(expected, actual)
    assert all(np.isfinite(array).all() for array in _params(model))


# ---------------------------------------------------------------------------
# R18：熵目标与连续低熵告警
# ---------------------------------------------------------------------------


def test_entropy_target_uses_relative_floor() -> None:
    config = PpoConfig(entropy=0.01, entropy_floor_ratio=0.1)
    # 退火系数高于下限时取退火值。
    assert entropy_target(config, 0.02) == pytest.approx(0.01)
    # 退火系数低于下限时取初始熵的 10%。
    assert entropy_target(config, 7.0) == pytest.approx(0.7)


def test_entropy_guard_alarms_after_three_consecutive_low_updates() -> None:
    guard = EntropyGuard(initial_entropy=10.0, alert_ratio=0.05)
    assert guard.observe(0.1) is False
    assert guard.observe(0.1) is False
    assert guard.observe(0.1) is True
    assert guard.low_streak == 3
    # 一次回到阈值以上就清零。
    assert guard.observe(1.0) is False
    assert guard.low_streak == 0
    assert guard.alarm is False


def test_update_reports_entropy_alarm_after_three_low_updates() -> None:
    model = _model()
    config = PpoConfig(min_update_decisions=1, epochs=1)
    optimizer = optim.AdamW(learning_rate=config.lr)
    # 单候选决策的熵恒为 0,低于 5% * 3.0 = 0.15。
    batch = _batch([1, 1])
    guard = EntropyGuard(initial_entropy=3.0)
    results = [update(model, optimizer, batch, config, 3.0, guard) for _ in range(3)]
    assert [float(result["entropy_low_streak"]) for result in results] == [1.0, 2.0, 3.0]
    assert results[0]["entropy_alarm"] is False
    assert results[1]["entropy_alarm"] is False
    assert results[2]["entropy_alarm"] is True
    assert float(results[0]["entropy_target"]) == pytest.approx(0.3)
