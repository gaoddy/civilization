"""多个种子的对照数据合并：行号、组号偏移与表头一致性。"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from train.control_ranking import load_controls
from train.merge_controls import merge_controls

OBS_DIM = 6


def _write_source(root: Path, pairs: int, seed: int, catalog_hash: str = "h") -> None:
    header: dict[str, Any] = {
        "kind": "header",
        "schema": 2,
        "catalog_hash": catalog_hash,
        "games": 10,
        "seed": seed,
        "pairs": pairs,
        "obs_dim": OBS_DIM,
        "samples": pairs * 2,
        "strategy_version": f"seed-{seed}",
        "schema_version": 6,
        "weights_version": 6,
        "card_count": 3,
        "hero_count": 2,
        "skill_count": 2,
    }
    side = {"hero": "h", "playstyles": 0, "board": []}
    lines = [json.dumps(header)]
    meta = []
    for row in range(pairs):
        lines.append(
            json.dumps(
                {"a": side, "b": side, "a_wins": True, "obs_a": row * 2, "obs_b": row * 2 + 1}
            )
        )
        record = {"kind": "replace", "delta": 0.5, "introduced_card": None, "group": row // 2}
        meta.append(json.dumps(record))
    root.mkdir(parents=True, exist_ok=True)
    (root / "pairs.jsonl").write_text("\n".join(lines) + "\n", encoding="utf-8")
    (root / "controls.jsonl").write_text("\n".join(meta) + "\n", encoding="utf-8")
    obs = np.full((pairs * 2, OBS_DIM), float(seed), dtype="<f4")
    obs[:, 3] = 0.0
    obs.tofile(root / "obs.bin")


def test_merge_offsets_rows_and_groups(tmp_path: Path) -> None:
    _write_source(tmp_path / "a", 4, seed=1)
    _write_source(tmp_path / "b", 6, seed=2)
    out = tmp_path / "out"
    merge_controls([tmp_path / "a", tmp_path / "b"], out)

    controls = load_controls(out)
    assert controls.dataset.pairs == 10
    # a 的组号 0,0,1,1;b 的组号整体后移 2。
    assert controls.groups == (0, 0, 1, 1, 2, 2, 3, 3, 4, 4)
    dataset = controls.dataset
    assert int(dataset.obs_a[4]) == 8
    assert float(dataset.obs[dataset.obs_a[0]][0]) == 1.0
    assert float(dataset.obs[dataset.obs_a[9]][0]) == 2.0
    header = json.loads((out / "pairs.jsonl").read_text(encoding="utf-8").splitlines()[0])
    assert header["pairs"] == 10
    assert header["samples"] == 20
    assert header["games"] == 20


def test_merge_rejects_mismatched_catalog(tmp_path: Path) -> None:
    _write_source(tmp_path / "a", 2, seed=1)
    _write_source(tmp_path / "b", 2, seed=2, catalog_hash="other")
    with pytest.raises(ValueError, match="catalog_hash"):
        merge_controls([tmp_path / "a", tmp_path / "b"], tmp_path / "out")
