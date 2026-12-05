"""多份教师演示拼接：顺序、口径一致性。"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest

from train.demos_bin import concat_demos, read_demos
from train.tests.demos_fixture import write_demos

OBS_DIM = 5


def _row(index: int) -> dict[str, Any]:
    return {
        "obs": [float(index)] * OBS_DIM,
        "features": [[float(index), 0.0, 1.0], [float(index), 1.0, 1.0]],
        "cards": [0, 0],
        "heroes": [-1, -1],
        "skills": [-1, -1],
        "targets": [-1, -1],
        "kinds": [0, 1],
        "chosen": index % 2,
        "strategy_version": "demo-v",
    }


def test_concat_keeps_order_and_counts(tmp_path: Path) -> None:
    write_demos(tmp_path / "a.bin", [_row(0), _row(1)])
    write_demos(tmp_path / "b.bin", [_row(2), _row(3), _row(4)])
    merged = concat_demos([read_demos(tmp_path / "a.bin"), read_demos(tmp_path / "b.bin")])
    assert merged.samples == 5
    assert merged.candidates == 10
    assert [float(value) for value in merged.obs[:, 0]] == [0.0, 1.0, 2.0, 3.0, 4.0]
    assert merged.counts.tolist() == [2, 2, 2, 2, 2]
    assert merged.candidate_offsets.tolist() == [0, 2, 4, 6, 8, 10]
    assert merged.chosen.tolist() == [0, 1, 0, 1, 0]


def test_concat_rejects_mismatched_catalog(tmp_path: Path) -> None:
    write_demos(tmp_path / "a.bin", [_row(0)])
    write_demos(tmp_path / "b.bin", [_row(1)], catalog_hash="other")
    with pytest.raises(ValueError, match="catalog_hash"):
        concat_demos([read_demos(tmp_path / "a.bin"), read_demos(tmp_path / "b.bin")])
