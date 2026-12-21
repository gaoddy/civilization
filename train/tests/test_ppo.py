"""PPO 损失与稳定性措施(R17-R19/R21)的回归测试。

批次语义见 `train/ppo.py` 模块文档：`actions[i]` 是决策 i 组内候选下标,
`offsets` 是每决策有效候选数的前缀和。
"""

from __future__ import annotations

import json
import math
from typing import cast

import mlx.core as mx
import mlx.optimizers as optim
import mlx.utils as mlx_utils
import numpy as np
import pytest

from train.model import PICK_HERO_KIND, ModelConfig, Policy
from train.ppo import (
    FEATURE_DIM,
    EntropyGuard,
    PpoBatch,
    PpoConfig,
    clip_gradients,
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


def _as_float(metrics: dict[str, float | bool | None], name: str) -> float:
    """读回 `update` 的数值指标;失败/跳过路径为 None 或 bool 时直接断言失败。"""
    value = metrics[name]
    assert isinstance(value, float)
    return value


def _params(model: Policy) -> list[np.ndarray]:
    return [
        np.array(array)
        for _, array in cast(
            list[tuple[str, mx.array]],
            mlx_utils.tree_flatten(model.parameters()),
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


def test_ppo_loss_pick_hero_branch_uses_hero_head() -> None:
    """选英雄整批(kind=14)走独立头:logp 与熵来自其原始分数的 log-softmax。"""
    model = _model()
    batch = _batch([3], kinds=[[PICK_HERO_KIND] * 3])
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
    logits = np.asarray(scores["logits"], dtype=np.float64)
    shifted = logits - logits.max()
    logp = shifted - math.log(float(np.sum(np.exp(shifted))))
    expected = float(-np.sum(np.exp(logp) * logp))
    assert values["entropy"] == pytest.approx(expected, rel=1e-5, abs=1e-6)
    assert values["entropy"] > 0.0
    assert math.isfinite(values["loss"])
    assert math.isfinite(values["policy_loss"])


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
    metrics = update(model, optimizer, batch, PpoConfig(min_update_decisions=512), 0.01)
    assert metrics["skipped"] is True
    assert metrics["decision_count"] == 2.0
    # 没跑更新就没有测量值;None 可安全 JSON 序列化。
    assert metrics["loss"] is None
    assert metrics["entropy"] is None
    json.dumps(metrics, allow_nan=False)
    assert int(optimizer.state["step"].item()) == 0
    for expected, actual in zip(before, _params(model), strict=True):
        np.testing.assert_array_equal(expected, actual)


# ---------------------------------------------------------------------------
# R17：全局梯度范数裁剪
# ---------------------------------------------------------------------------


def test_clip_gradients_scales_by_global_norm_and_preserves_direction() -> None:
    # 5 与 12 正交拼成全局范数 13;阈值 1.0 应缩放 1/13。
    grads = [
        mx.array([[3.0, 0.0], [0.0, 4.0]], dtype=mx.float32),
        mx.array([12.0], dtype=mx.float32),
    ]
    scaled, before, after, clipped = clip_gradients(grads, 1.0)
    mx.eval(*scaled, before, after)
    assert clipped is True
    assert _scalar(before) == pytest.approx(13.0, rel=1e-6)
    # 关键:R17 要求的「真的按全局范数等比缩放」。
    assert _scalar(after) == pytest.approx(1.0, rel=1e-5)
    original = np.concatenate([np.asarray(g, dtype=np.float64).ravel() for g in grads])
    actual = np.concatenate([np.asarray(g, dtype=np.float64).ravel() for g in scaled])
    np.testing.assert_allclose(actual, original * (1.0 / 13.0), rtol=1e-5, atol=1e-7)
    # 方向不变:缩放前后向量成比例(余弦相似度为 1)。
    cosine = float(actual @ original / (np.linalg.norm(actual) * np.linalg.norm(original)))
    assert cosine == pytest.approx(1.0, rel=1e-6)


def test_clip_gradients_leaves_small_norm_unchanged() -> None:
    grads = [mx.array([0.3, 0.4], dtype=mx.float32)]
    scaled, before, after, clipped = clip_gradients(grads, 1.0)
    mx.eval(*scaled, before, after)
    assert clipped is False
    assert _scalar(before) == pytest.approx(0.5, rel=1e-6)
    assert _scalar(after) == pytest.approx(0.5, rel=1e-6)
    np.testing.assert_array_equal(np.asarray(scaled[0]), np.asarray(grads[0]))


def test_update_clips_gradients_by_global_norm() -> None:
    model = _model()
    cfg = PpoConfig(min_update_decisions=1, epochs=1, grad_clip=1e-12, lr=1e-3)
    optimizer = optim.AdamW(learning_rate=cfg.lr)
    batch = _batch([1, 1])
    metrics = update(model, optimizer, batch, cfg, 0.01)
    assert metrics["skipped"] is False
    assert metrics["clipped"] is True
    before = _as_float(metrics, "grad_norm")
    after = _as_float(metrics, "grad_norm_after")
    assert before > cfg.grad_clip
    # `grad_norm_after` 必须是缩放后的实测范数:删除缩放会等于 before 而失败。
    assert after <= cfg.grad_clip * (1.0 + 1e-5)
    assert after == pytest.approx(cfg.grad_clip, rel=1e-3)
    assert _as_float(metrics, "nan_count") == 0.0
    assert int(optimizer.state["step"].item()) == 1
    assert all(np.isfinite(array).all() for array in _params(model))


def test_update_default_epochs_runs_four_steps() -> None:
    model = _model()
    config = PpoConfig(min_update_decisions=1)  # epochs 默认 4。
    optimizer = optim.AdamW(learning_rate=config.lr)
    batch = _batch([2, 2])
    metrics = update(model, optimizer, batch, config, 0.01)
    assert metrics["skipped"] is False
    assert int(optimizer.state["step"].item()) == 4
    assert _as_float(metrics, "nan_count") == 0.0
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
    metrics = update(model, optimizer, batch, config, 0.01)
    assert metrics["skipped"] is True
    assert _as_float(metrics, "nan_count") > 0.0
    # 失败路径的数值指标不得是 NaN:写 None,标准 JSON 可序列化。
    assert metrics["loss"] is None
    assert metrics["policy_loss"] is None
    assert metrics["value_loss"] is None
    assert metrics["entropy"] is None
    json.dumps(metrics, allow_nan=False)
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
    # `initial_entropy` 是初始熵奖励系数;退火值高于系数下限时取退火值。
    config = PpoConfig(entropy=0.01, entropy_floor_ratio=0.1)
    assert entropy_target(config, 0.01) == pytest.approx(0.01)
    # 退火到 0 时用初始系数的 10%(默认 0.01 -> 0.001)。
    decayed = PpoConfig(entropy=0.0, entropy_floor_ratio=0.1)
    assert entropy_target(decayed, 0.01) == pytest.approx(0.001)
    # 初始系数更大时下限随之放大。
    assert entropy_target(decayed, 0.5) == pytest.approx(0.05)


def test_entropy_guard_records_first_observation_as_baseline() -> None:
    guard = EntropyGuard(alert_ratio=0.05)
    # 首轮实测熵成为基准 H0,不参与告警。
    assert guard.observe(2.0) is False
    assert guard.entropy_baseline == 2.0
    assert guard.low_streak == 0
    # 阈值是 0.05 * H0 = 0.1;3 次低于阈值才告警。
    assert guard.observe(0.2) is False
    assert guard.observe(0.05) is False
    assert guard.observe(0.05) is False
    assert guard.observe(0.05) is True


def test_entropy_guard_alarms_after_three_consecutive_low_updates() -> None:
    guard = EntropyGuard(entropy_baseline=10.0, alert_ratio=0.05)
    assert guard.observe(0.1) is False
    assert guard.observe(0.1) is False
    assert guard.observe(0.1) is True
    assert guard.low_streak == 3
    # 一次回到阈值以上就清零。
    assert guard.observe(1.0) is False
    assert guard.low_streak == 0
    assert guard.alarm is False


def test_update_seeds_guard_entropy_baseline_from_first_measurement() -> None:
    model = _model()
    config = PpoConfig(min_update_decisions=1, epochs=1)
    optimizer = optim.AdamW(learning_rate=config.lr)
    batch = _batch([3], kinds=[[0, 0, 1]])
    guard = EntropyGuard()
    result = update(model, optimizer, batch, config, 0.01, guard)
    measured = _as_float(result, "entropy")
    assert measured > 0.0
    # H0 是实测 nats,由 guard 自己记录,不是 `initial_entropy` 系数。
    assert guard.entropy_baseline == pytest.approx(measured)
    assert result["entropy_alarm"] is False


def test_update_reports_entropy_alarm_after_three_low_updates() -> None:
    model = _model()
    # entropy=0 让系数下限生效:max(0.1 * 0.01, 0) = 0.001。
    config = PpoConfig(min_update_decisions=1, epochs=1, entropy=0.0)
    optimizer = optim.AdamW(learning_rate=config.lr)
    # 单候选决策的观测熵恒为 0;显式给 guard 一个 H0=3.0 的基准,阈值 0.15。
    batch = _batch([1, 1])
    guard = EntropyGuard(entropy_baseline=3.0)
    results = [update(model, optimizer, batch, config, 0.01, guard) for _ in range(3)]
    assert [_as_float(result, "entropy_low_streak") for result in results] == [
        1.0,
        2.0,
        3.0,
    ]
    assert results[0]["entropy_alarm"] is False
    assert results[1]["entropy_alarm"] is False
    assert results[2]["entropy_alarm"] is True
    # 三个字段的语义分开:实测 nats、系数下限、本步实际系数。
    assert _as_float(results[0], "entropy") == pytest.approx(0.0)
    assert _as_float(results[0], "entropy_target") == pytest.approx(0.001)
    assert _as_float(results[0], "entropy_coef") == pytest.approx(0.001)


def test_update_reports_python_timings_when_requested() -> None:
    model = _model()
    config = PpoConfig(min_update_decisions=512, epochs=1)
    optimizer = optim.AdamW(learning_rate=config.lr)
    batch = _batch([2] * 600)
    timings: dict[str, float] = {}
    result = update(model, optimizer, batch, config, 0.01, timings=timings)
    assert result["skipped"] is False
    for key in (
        "python_forward_us",
        "python_backward_us",
        "python_optimizer_us",
    ):
        value = timings.get(key)
        assert isinstance(value, float), f"{key} 缺失"
        assert value >= 0.0


# ---------------------------------------------------------------------------
# 参考策略经济动作类别下限：防止 PPO 把稀有但正确的动作类别压成零概率
# ---------------------------------------------------------------------------


def test_kind_floor_is_zero_for_identical_reference() -> None:
    mx.random.seed(1)
    model = _model()
    batch = _batch([3, 2], kinds=[[0, 1, 2], [0, 0]])
    loss, metrics = ppo_loss(
        model,
        batch,
        PpoConfig(),
        temperature=1.0,
        reference=model,
        kl_coef=0.5,
    )
    values = _eval_metrics(loss, metrics)
    assert values["kind_floor"] == pytest.approx(0.0, abs=1e-6)
    assert values["loss"] == pytest.approx(
        values["policy_loss"] + 0.5 * values["value_loss"] - 0.01 * values["entropy"],
        rel=1e-4,
    )


def test_kind_floor_is_positive_and_scales_the_loss() -> None:
    model = _model()
    reference = _model()
    # 固定类别头: 当前策略把升时代(类别 3)压低, 参考策略偏好它.
    model.kind.weight = mx.zeros_like(model.kind.weight)
    model.kind.bias = mx.array([10.0, 10.0, 10.0, -10.0] + [0.0] * 12, dtype=mx.float32)
    reference.kind.weight = mx.zeros_like(reference.kind.weight)
    reference.kind.bias = mx.array(
        [0.0, 0.0, 0.0, 10.0] + [0.0] * 12, dtype=mx.float32
    )
    mx.eval(model.parameters(), reference.parameters())
    batch = _batch([3, 2], kinds=[[0, 1, 3], [0, 0]])
    cfg = PpoConfig()
    base_loss, base_metrics = ppo_loss(model, batch, cfg)
    floor_loss, floor_metrics = ppo_loss(
        model, batch, cfg, temperature=1.0, reference=reference, kl_coef=0.75
    )
    base = _eval_metrics(base_loss, base_metrics)
    values = _eval_metrics(floor_loss, floor_metrics)
    assert values["kind_floor"] > 0.0
    # 只有下限项改变标量损失：policy/value/entropy 与无参考时一致。
    assert values["policy_loss"] == pytest.approx(base["policy_loss"], rel=1e-5)
    assert values["value_loss"] == pytest.approx(base["value_loss"], rel=1e-5)
    assert values["entropy"] == pytest.approx(base["entropy"], rel=1e-5)
    assert values["loss"] == pytest.approx(
        base["loss"] + 0.75 * values["kind_floor"], rel=1e-4
    )


def test_kind_floor_ignores_non_economy_kinds() -> None:
    mx.random.seed(1)
    model = _model()
    mx.random.seed(2)
    reference = _model()
    batch = _batch([3, 2], kinds=[[0, 0, 0], [0, 4]])
    loss, metrics = ppo_loss(
        model,
        batch,
        PpoConfig(),
        temperature=1.0,
        reference=reference,
        kl_coef=0.5,
    )
    values = _eval_metrics(loss, metrics)
    assert values["kind_floor"] == pytest.approx(0.0, abs=1e-6)


def test_update_accepts_reference_policy_and_kl_coef() -> None:
    mx.random.seed(1)
    model = _model()
    mx.random.seed(2)
    reference = _model()
    cfg = PpoConfig(min_update_decisions=1, epochs=1, lr=1e-3)
    optimizer = optim.AdamW(learning_rate=cfg.lr)
    batch = _batch([3, 2], kinds=[[0, 1, 2], [0, 0]])
    metrics = update(
        model,
        optimizer,
        batch,
        cfg,
        0.01,
        reference=reference,
        kl_coef=0.1,
    )
    assert metrics["skipped"] is False
    assert _as_float(metrics, "nan_count") == 0.0
    assert _as_float(metrics, "kind_floor") >= 0.0
    assert all(np.isfinite(array).all() for array in _params(model))
