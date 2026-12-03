"""配合对照排序训练：元数据读取、按类别平衡的权重与排序准确率。"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from train.control_ranking import kind_weights, load_controls, ranking_accuracy


def _write_controls(
    root: Path, kinds: list[str], cards: list[str | None], obs_dim: int = 6
) -> None:
    pairs = len(kinds)
    samples = pairs * 2
    header: dict[str, Any] = {
        "kind": "header",
        "schema": 2,
        "catalog_hash": "test",
        "games": pairs,
        "seed": 0,
        "pairs": pairs,
        "obs_dim": obs_dim,
        "samples": samples,
        "strategy_version": "seed-42",
        "schema_version": 6,
        "weights_version": 6,
        "card_count": 3,
        "hero_count": 2,
        "skill_count": 2,
    }
    lines = [json.dumps(header)]
    meta = []
    for index, (kind, card) in enumerate(zip(kinds, cards, strict=True)):
        side = {"hero": f"h{index}", "playstyles": 0, "board": []}
        lines.append(
            json.dumps(
                {
                    "a": side,
                    "b": side,
                    "a_wins": index % 2 == 0,
                    "obs_a": index * 2,
                    "obs_b": index * 2 + 1,
                }
            )
        )
        meta.append(
            json.dumps(
                {"kind": kind, "delta": 0.5, "introduced_card": card, "group": index // 4}
            )
        )
    root.mkdir(parents=True, exist_ok=True)
    (root / "pairs.jsonl").write_text("\n".join(lines) + "\n", encoding="utf-8")
    (root / "controls.jsonl").write_text("\n".join(meta) + "\n", encoding="utf-8")
    rng = np.random.default_rng(0)
    obs = rng.normal(size=(samples, obs_dim)).astype("<f4")
    # 估值前向按 obs[3] 解码英雄下标;随机值会越界,统一写成英雄 0。
    obs[:, 3] = 1.0 / 64.0
    obs.tofile(root / "obs.bin")


def test_load_controls_reads_kinds_and_cards(tmp_path: Path) -> None:
    _write_controls(tmp_path, ["replace", "reposition"], ["parrot", None])
    controls = load_controls(tmp_path)
    assert controls.kinds == ("replace", "reposition")
    assert controls.introduced == ("parrot", None)
    assert controls.dataset.pairs == 2


def test_load_controls_rejects_row_count_mismatch(tmp_path: Path) -> None:
    _write_controls(tmp_path, ["replace", "reposition"], ["parrot", None])
    meta = tmp_path / "controls.jsonl"
    meta.write_text(meta.read_text(encoding="utf-8").splitlines()[0] + "\n", encoding="utf-8")
    with pytest.raises(ValueError, match=r"controls.jsonl"):
        load_controls(tmp_path)


def test_load_controls_rejects_unknown_kind(tmp_path: Path) -> None:
    _write_controls(tmp_path, ["replace", "swap"], ["parrot", None])
    with pytest.raises(ValueError, match="kind"):
        load_controls(tmp_path)


def test_load_controls_accepts_effect_kind(tmp_path: Path) -> None:
    _write_controls(tmp_path, ["replace", "effect"], ["parrot", "disarm"])
    controls = load_controls(tmp_path)
    assert controls.kinds == ("replace", "effect")
    assert controls.introduced == ("parrot", "disarm")


def test_load_controls_accepts_order_kind(tmp_path: Path) -> None:
    _write_controls(tmp_path, ["replace", "order"], ["parrot", None])
    controls = load_controls(tmp_path)
    assert controls.kinds == ("replace", "order")
    assert controls.introduced == ("parrot", None)


def test_load_controls_accepts_hero_kind(tmp_path: Path) -> None:
    _write_controls(tmp_path, ["replace", "hero"], ["parrot", None])
    controls = load_controls(tmp_path)
    assert controls.kinds == ("replace", "hero")
    assert controls.introduced == ("parrot", None)


def test_load_controls_accepts_hero_recruit_kind(tmp_path: Path) -> None:
    _write_controls(tmp_path, ["replace", "hero_recruit"], ["parrot", None])
    controls = load_controls(tmp_path)
    assert controls.kinds == ("replace", "hero_recruit")


def test_load_controls_reads_delta(tmp_path: Path) -> None:
    _write_controls(tmp_path, ["replace", "order"], ["parrot", None])
    controls = load_controls(tmp_path)
    assert controls.deltas == (0.5, 0.5)


def test_soft_targets_follow_delta() -> None:
    from train.control_ranking import soft_targets

    targets = soft_targets(np.array([0.5, -0.5, 0.0625, -1.0]))
    assert targets[0] > 0.5 > targets[1]
    assert targets[3] == pytest.approx(0.0)
    assert abs(targets[2] - 0.5) < abs(targets[0] - 0.5)


def test_delta_weights_scale_with_abs_delta() -> None:
    from train.control_ranking import delta_weights

    weights = delta_weights(np.array([0.5, -0.25, 0.125]))
    assert weights[0] > weights[1] > weights[2] > 0.0
    assert weights.mean() == pytest.approx(1.0)


def test_kind_weights_balance_total_weight_per_kind() -> None:
    kinds = ("replace",) + ("reposition",) * 3
    weights = kind_weights(kinds)
    replace_total = sum(w for w, k in zip(weights, kinds, strict=True) if k == "replace")
    reposition_total = sum(w for w, k in zip(weights, kinds, strict=True) if k == "reposition")
    assert replace_total == pytest.approx(reposition_total)
    assert sum(weights) == pytest.approx(len(kinds))


def test_ranking_accuracy_counts_weighted_correct_pairs() -> None:
    diff = np.array([1.0, -1.0, 2.0, -2.0])
    wins = np.array([1.0, 1.0, 0.0, 0.0])
    assert ranking_accuracy(diff, wins) == pytest.approx(0.5)
    assert ranking_accuracy(np.array([]), np.array([])) == 0.0


def test_train_control_ranking_learns_and_reports_by_kind(tmp_path: Path) -> None:
    from train.control_ranking import train_control_ranking

    kinds = ["replace", "reposition"] * 20
    cards = ["parrot" if kind == "replace" else None for kind in kinds]
    _write_controls(tmp_path, kinds, cards, obs_dim=6)
    controls = load_controls(tmp_path)
    from train.board_value import build_model

    model = build_model(controls.dataset.header, seed=0)
    result = train_control_ranking(model, controls, steps=3, seed=0, batch_size=8)
    assert set(result.accuracy_by_kind) == {"replace", "reposition"}
    assert 0.0 <= result.accuracy <= 1.0
    assert result.focus_accuracy is not None
    assert result.held_out_pairs > 0


def test_main_writes_deploy_and_summary(tmp_path: Path) -> None:
    from train.control_ranking import main

    data = tmp_path / "data"
    out = tmp_path / "out"
    kinds = ["replace", "reposition"] * 20
    cards = ["parrot" if kind == "replace" else None for kind in kinds]
    _write_controls(data, kinds, cards, obs_dim=6)
    code = main(["--data", str(data), "--out", str(out), "--steps", "2", "--batch-size", "8"])
    assert code == 0
    assert (out / "deploy.safetensors").is_file()
    summary = json.loads((out / "control-ranking.json").read_text(encoding="utf-8"))
    assert set(summary["accuracy_by_kind"]) == {"replace", "reposition"}
    assert summary["steps"] == 2


def test_split_by_base_keeps_each_base_board_on_one_side(tmp_path: Path) -> None:
    from train.control_ranking import split_by_base

    pairs = 40
    kinds = ["replace", "reposition"] * (pairs // 2)
    _write_controls(tmp_path, kinds, [None] * pairs, obs_dim=6)
    obs = np.fromfile(tmp_path / "obs.bin", dtype="<f4").reshape(pairs * 2, 6)
    # 每 4 对共用同一个基准棋盘(b 一侧观测相同)。
    for index in range(pairs):
        obs[index * 2 + 1] = obs[(index // 4) * 8 + 1]
    obs.tofile(tmp_path / "obs.bin")
    controls = load_controls(tmp_path)

    train, held = split_by_base(controls, 0.2)
    assert held.size > 0
    assert set(train.tolist()).isdisjoint(held.tolist())
    assert sorted(train.tolist() + held.tolist()) == list(range(pairs))
    for side in (train, held):
        groups = {int(i) // 4 for i in side}
        for group in groups:
            members = {group * 4 + k for k in range(4)}
            assert members <= set(side.tolist())


def test_split_by_base_follows_group_even_when_b_boards_differ(tmp_path: Path) -> None:
    """招募期英雄对照的 b 各不相同,同一起始棋盘的组号相同,必须整组落在同一侧。"""
    from train.control_ranking import split_by_base

    pairs = 40
    _write_controls(tmp_path, ["hero_recruit"] * pairs, [None] * pairs, obs_dim=6)
    controls = load_controls(tmp_path)
    assert controls.groups[:5] == (0, 0, 0, 0, 1)

    train, held = split_by_base(controls, 0.2)
    assert held.size > 0
    assert set(train.tolist()).isdisjoint(held.tolist())
    for side in (train, held):
        for group in {int(i) // 4 for i in side}:
            assert {group * 4 + k for k in range(4)} <= set(side.tolist())


def test_load_controls_rejects_missing_group(tmp_path: Path) -> None:
    _write_controls(tmp_path, ["replace", "order"], ["parrot", None])
    meta = tmp_path / "controls.jsonl"
    lines = [json.loads(line) for line in meta.read_text(encoding="utf-8").splitlines()]
    del lines[0]["group"]
    meta.write_text("\n".join(json.dumps(row) for row in lines) + "\n", encoding="utf-8")
    with pytest.raises(ValueError, match="group"):
        load_controls(tmp_path)


def test_train_control_ranking_updates_board_attention_arm(tmp_path: Path) -> None:
    import mlx.core as mx

    from train.board_attention import BoardAttentionValue
    from train.control_ranking import train_control_ranking

    kinds = ["replace", "reposition"] * 20
    cards = ["parrot" if kind == "replace" else None for kind in kinds]
    _write_controls(tmp_path, kinds, cards, obs_dim=560)
    controls = load_controls(tmp_path)

    mx.random.seed(0)
    model = BoardAttentionValue(obs_dim=560, hidden=16)
    before = _snapshot(model)
    result = train_control_ranking(model, controls, steps=3, seed=0, batch_size=8)
    after = _snapshot(model)

    assert set(result.accuracy_by_kind) == {"replace", "reposition"}
    assert not np.allclose(before["embed.weight"], after["embed.weight"])
    assert not np.allclose(before["attn.q.weight"], after["attn.q.weight"])
    assert not np.allclose(before["position"], after["position"])


def _snapshot(model: Any) -> dict[str, Any]:
    import mlx.utils as mlx_utils

    flat = dict(mlx_utils.tree_flatten(model.parameters()))
    return {name: np.array(value) for name, value in flat.items()}


def test_main_supports_board_attention_arm(tmp_path: Path) -> None:
    from train.control_ranking import main

    data = tmp_path / "data"
    out = tmp_path / "out"
    kinds = ["replace", "reposition"] * 20
    cards = ["parrot" if kind == "replace" else None for kind in kinds]
    _write_controls(data, kinds, cards, obs_dim=560)
    code = main(
        [
            "--data",
            str(data),
            "--out",
            str(out),
            "--steps",
            "2",
            "--batch-size",
            "8",
            "--arm",
            "board",
        ]
    )
    assert code == 0
    summary = json.loads((out / "control-ranking.json").read_text(encoding="utf-8"))
    assert summary["arm"] == "board"
    assert not (out / "deploy.safetensors").exists()
