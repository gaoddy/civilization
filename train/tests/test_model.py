"""MLX 模型与 `server/crates/ai-model` 的参数布局、前向行为对照测试。"""

from pathlib import Path
from typing import cast

import mlx.core as mx
import mlx.utils as mlx_utils
import numpy as np
import pytest
from safetensors import safe_open
from safetensors.numpy import load_file, save_file

from train.model import (
    ModelConfig,
    Policy,
    forward_scored,
    hierarchical_logits,
    load_safetensors,
    save_safetensors,
)

CFG = ModelConfig(hidden=32, layers=2, card_emb=8, obs_dim=20, feature_dim=10)

# `server/crates/ai-model/src/forward.rs` + `weights.rs` 用到的全部张量名。
PARAMETER_NAMES = {
    "card.emb",
    "hero.emb",
    "skill.emb",
    "trunk.0.weight",
    "trunk.0.bias",
    "trunk.1.weight",
    "trunk.1.bias",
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
}


def _flat(model: Policy) -> dict[str, mx.array]:
    flat = mlx_utils.tree_flatten(model.parameters())  # type: ignore[no-untyped-call]
    return cast(dict[str, mx.array], dict(flat))


def _inputs(count: int = 3, kinds: tuple[int, ...] = (0, 5, 6)) -> dict[str, mx.array]:
    """全部索引用 -1：嵌入走零向量,占位表只有一行也能安全前向。"""
    absent = mx.full((count,), -1, dtype=mx.int32)
    return {
        "obs": mx.zeros((CFG.obs_dim,)),
        "features": mx.zeros((count, CFG.feature_dim)),
        "cards": absent,
        "heroes": absent,
        "skills": absent,
        "targets": absent,
        "kinds": mx.array(kinds, dtype=mx.int32),
    }


def test_config_field_order_is_hidden_layers_card_emb_obs_feature():
    cfg = ModelConfig(1, 2, 3, 4, 5)
    assert (cfg.hidden, cfg.layers, cfg.card_emb, cfg.obs_dim, cfg.feature_dim) == (
        1,
        2,
        3,
        4,
        5,
    )
    # Rust 夹具的 cfg 只有四字段,缺省特征宽度取当前 ACTION_FEATURE_DIM。
    assert ModelConfig(1, 2, 3, 4).feature_dim == 42


def test_parameter_names_match_rust_layout():
    flat = _flat(Policy(CFG))
    assert set(flat) == PARAMETER_NAMES


def test_parameter_shapes_mirror_rust_weight_layout():
    flat = _flat(Policy(CFG))
    assert flat["trunk.0.weight"].shape == (CFG.hidden, CFG.obs_dim)
    assert flat["trunk.1.weight"].shape == (CFG.hidden, CFG.hidden)
    assert flat["cand.0.weight"].shape == (
        CFG.hidden,
        4 * CFG.card_emb + CFG.feature_dim + CFG.hidden,
    )
    assert flat["attn.q.weight"].shape == (CFG.hidden, CFG.hidden)
    assert flat["attn.ln.weight"].shape == (CFG.hidden,)
    assert flat["kind.weight"].shape == (16, CFG.hidden)
    assert flat["group.0.weight"].shape == (CFG.hidden, CFG.hidden)
    assert flat["group.1.weight"].shape == (1, CFG.hidden)
    assert flat["value.1.weight"].shape == (1, CFG.hidden)
    assert flat["hero_head.0.weight"].shape == (CFG.hidden, CFG.card_emb + CFG.hidden)
    assert flat["hero_head.1.weight"].shape == (1, CFG.hidden)


def test_forward_scored_returns_documented_keys_and_shapes():
    out = forward_scored(Policy(CFG), **_inputs())
    assert set(out) == {"logits", "kind_logits", "group_logits", "value"}
    assert out["logits"].shape == (3,)
    assert out["kind_logits"].shape == (16,)
    assert out["group_logits"].shape == (3,)
    assert out["value"].shape == (1,)
    # logits 已是层级 log 概率,softmax 之和为 1。
    total = float(mx.sum(mx.exp(out["logits"])))
    assert abs(total - 1.0) < 1e-5


def test_forward_scored_handles_no_candidates():
    out = forward_scored(Policy(CFG), **_inputs(count=0, kinds=()))
    assert out["logits"].shape == (0,)
    assert out["kind_logits"].shape == (16,)
    assert out["group_logits"].shape == (0,)
    assert out["value"].shape == (1,)


def test_hero_choice_batch_uses_hero_head():
    out = forward_scored(Policy(CFG), **_inputs(count=2, kinds=(14, 14)))
    assert out["logits"].shape == (2,)
    # 选英雄整批走 hero_head,类别头与组内头不参与。
    assert out["kind_logits"].shape == (0,)
    assert out["group_logits"].shape == (0,)
    assert out["value"].shape == (1,)


def test_hierarchical_logits_normalises_over_present_groups_only():
    kind = np.zeros(16, dtype=np.float32)
    kind[5] = 100.0  # 本批没有类别 5 的候选,不应获得概率质量。
    logits = hierarchical_logits(
        mx.array(kind), mx.zeros((3,)), mx.array([0, 0, 1], dtype=mx.int32)
    )
    np.testing.assert_allclose(
        np.array(logits), np.log(np.array([0.25, 0.25, 0.5])), atol=1e-6
    )


def test_hierarchical_logits_uses_sibling_group_logits():
    kind = mx.zeros((16,))
    group = mx.array([0.0, 1.0, 0.0])
    groups = mx.array([2, 2, 3], dtype=mx.int32)
    logits = hierarchical_logits(kind, group, groups)
    log_half = float(np.log(0.5))
    log_siblings = float(np.log(np.exp(0.0) + np.exp(1.0)))
    want = [log_half - log_siblings, log_half + 1.0 - log_siblings, log_half]
    np.testing.assert_allclose(np.array(logits), want, atol=1e-6)


def test_candidate_permutation_permutes_logits():
    model = Policy(CFG)
    rng = np.random.default_rng(0)
    features = rng.normal(size=(3, CFG.feature_dim)).astype(np.float32)
    kinds = np.array([5, 0, 6], dtype=np.int32)
    base = _inputs(count=3, kinds=tuple(int(kind) for kind in kinds))
    base["features"] = mx.array(features)
    out = forward_scored(model, **base)

    perm = [2, 0, 1]
    shuffled = dict(base)
    shuffled["features"] = mx.array(features[perm])
    shuffled["kinds"] = mx.array(kinds[perm])
    permuted = forward_scored(model, **shuffled)
    np.testing.assert_allclose(
        np.array(permuted["logits"]), np.array(out["logits"])[perm], atol=1e-6
    )


def test_forward_scored_accepts_plain_python_lists():
    """Task 3 的夹具以 JSON 列表传入,不能要求调用方先转 mx.array。"""
    out = forward_scored(
        Policy(CFG),
        [0.0] * CFG.obs_dim,
        [[0.0] * CFG.feature_dim] * 3,
        [-1, -1, -1],
        [-1, -1, -1],
        [-1, -1, -1],
        [-1, -1, -1],
        [0, 5, 6],
    )
    assert out["logits"].shape == (3,)
    assert out["value"].shape == (1,)


def test_forward_scored_accepts_empty_candidate_lists():
    out = forward_scored(
        Policy(CFG),
        [0.0] * CFG.obs_dim,
        [],
        [],
        [],
        [],
        [],
        [],
    )
    assert out["logits"].shape == (0,)
    assert out["kind_logits"].shape == (16,)


def test_negative_hero_falls_back_to_obs_hero():
    """Rust `hero_index`:候选英雄下标为负时回落到 `obs.hero`。"""
    model = Policy(CFG)
    args = _inputs(count=2, kinds=(5, 6))
    args["features"] = mx.array(
        [[0.1] * CFG.feature_dim, [0.2] * CFG.feature_dim], dtype=mx.float32
    )

    obs = np.zeros(CFG.obs_dim, dtype=np.float32)
    obs[3] = 1.0 / 64.0  # hero 下标 0 的观测编码: (0 + 1) / 64。
    args["obs"] = mx.array(obs)
    from_obs = forward_scored(model, **args)["logits"]

    explicit = dict(args)
    explicit["heroes"] = mx.array([0, 0], dtype=mx.int32)
    resolved = forward_scored(model, **explicit)["logits"]

    np.testing.assert_allclose(np.array(from_obs), np.array(resolved), atol=1e-6)


def test_safetensors_round_trip_preserves_parameters(tmp_path: Path) -> None:
    model = Policy(CFG)
    path = tmp_path / "deploy.safetensors"
    save_safetensors(model, path, {"weights_version": "5"})

    raw = load_file(str(path))
    assert set(raw) == PARAMETER_NAMES
    # 与 Rust `Weights` 同格式：每个张量一维 F32。
    assert all(array.ndim == 1 for array in raw.values())
    assert all(array.dtype == np.float32 for array in raw.values())
    with safe_open(str(path), framework="numpy") as handle:
        assert handle.metadata() == {"weights_version": "5"}

    restored = Policy(CFG)
    load_safetensors(restored, path)
    original = _flat(model)
    loaded = _flat(restored)
    for name, array in original.items():
        np.testing.assert_array_equal(np.array(array), np.array(loaded[name]))


def test_load_safetensors_rebuilds_embedding_rows_from_metadata(tmp_path: Path) -> None:
    model = Policy(CFG)
    arrays = {name: np.array(array).reshape(-1) for name, array in _flat(model).items()}
    arrays["card.emb"] = np.arange(5 * CFG.card_emb, dtype=np.float32)
    arrays["hero.emb"] = np.arange(4 * CFG.card_emb, dtype=np.float32)
    arrays["skill.emb"] = np.arange(3 * CFG.card_emb, dtype=np.float32)
    path = tmp_path / "weights.safetensors"
    save_file(
        arrays,
        str(path),
        metadata={"card_count": "5", "hero_count": "4", "skill_count": "3"},
    )

    load_safetensors(model, path)
    flat = _flat(model)
    assert flat["card.emb"].shape == (5, CFG.card_emb)
    assert flat["hero.emb"].shape == (4, CFG.card_emb)
    assert flat["skill.emb"].shape == (3, CFG.card_emb)
    np.testing.assert_array_equal(
        np.array(flat["card.emb"]).reshape(-1), arrays["card.emb"]
    )


def test_load_safetensors_rejects_missing_tensor(tmp_path: Path) -> None:
    model = Policy(CFG)
    arrays = {name: np.array(array).reshape(-1) for name, array in _flat(model).items()}
    del arrays["attn.q.weight"]
    path = tmp_path / "weights.safetensors"
    save_file(arrays, str(path))

    with pytest.raises(ValueError, match=r"attn\.q\.weight"):
        load_safetensors(model, path)


def test_load_safetensors_rejects_wrong_tensor_size(tmp_path: Path) -> None:
    model = Policy(CFG)
    arrays = {name: np.array(array).reshape(-1) for name, array in _flat(model).items()}
    arrays["kind.weight"] = arrays["kind.weight"][:-1]
    path = tmp_path / "weights.safetensors"
    save_file(arrays, str(path))

    with pytest.raises(ValueError, match=r"kind\.weight"):
        load_safetensors(model, path)


def test_save_safetensors_rejects_non_finite(tmp_path: Path) -> None:
    model = Policy(CFG)
    model.card.emb = mx.full((1, CFG.card_emb), float("nan"))
    with pytest.raises(ValueError, match=r"card\.emb"):
        save_safetensors(model, tmp_path / "bad.safetensors")
