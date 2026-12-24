"""R21/R25 指标行与 SVG 曲线的回归测试。"""

from __future__ import annotations

import json
import os
from pathlib import Path

from train.metrics import (
    UPDATE_FIELDS,
    append_update,
    read_rows,
    render_svg,
    resolve_metrics_path,
    run_id_for,
    summary_row,
    update_row,
)


def _metrics(**overrides: object) -> dict[str, object]:
    base: dict[str, object] = {
        "skipped": False,
        "entropy": 1.5,
        "entropy_target": 0.001,
        "grad_norm": 0.25,
        "clipped": True,
        "nan_count": 0.0,
        "decision_count": 512.0,
    }
    base.update(overrides)
    return base


def test_update_row_merges_stats_and_fills_missing_with_null() -> None:
    row = update_row(
        round_no=3,
        step=7,
        lr=0.0002,
        metrics=_metrics(),
        stats={
            "truncation_rate": 0.125,
            "no_op_rearrange_rate": None,
            "opponent_rank_spread": 1.5,
            # rank_advantage 缺失按 null 处理
        },
    )
    assert list(row) == list(UPDATE_FIELDS)
    assert row["kind"] == "update"
    assert row["round"] == 3
    assert row["step"] == 7
    assert row["lr"] == 0.0002
    assert row["entropy"] == 1.5
    assert row["entropy_target"] == 0.001
    assert row["grad_norm"] == 0.25
    assert row["clipped"] is True
    assert row["skipped_updates"] == 0
    assert row["decision_count"] == 512.0
    assert row["truncation_rate"] == 0.125
    assert row["no_op_rearrange_rate"] is None
    assert row["opponent_rank_spread"] == 1.5
    assert row["rank_advantage"] is None


def test_update_row_decision_count_is_null_when_missing() -> None:
    metrics = _metrics()
    del metrics["decision_count"]
    row = update_row(round_no=1, step=1, lr=0.0003, metrics=metrics, stats=None)
    assert row["decision_count"] is None


def test_update_row_decision_count_is_null_when_skipped() -> None:
    metrics = _metrics(skipped=True)
    row = update_row(round_no=1, step=1, lr=0.0003, metrics=metrics, stats=None)
    assert row["skipped_updates"] == 1
    assert row["decision_count"] is None, "跳过轮不算训练决策数"


def test_update_row_without_stats_writes_all_null() -> None:
    row = update_row(round_no=1, step=1, lr=0.0003, metrics=_metrics(), stats=None)
    for field in (
        "truncation_rate",
        "no_op_rearrange_rate",
        "opponent_rank_spread",
        "rank_advantage",
    ):
        assert row[field] is None


def test_skipped_update_marks_skipped_updates_and_null_metrics() -> None:
    # R19 跳过时 worker 仍会带 grad_norm=0.0 / nan_count=0.0 的占位值;
    # 它们不是实测值,必须写成 null,否则汇总会读成「训练了但梯度为 0」。
    row = update_row(
        round_no=2,
        step=2,
        lr=0.0003,
        metrics=_metrics(
            skipped=True, entropy=None, grad_norm=0.0, nan_count=0.0, clipped=False
        ),
        stats=None,
    )
    assert row["skipped_updates"] == 1
    assert row["entropy"] is None
    assert row["grad_norm"] is None
    assert row["nan_count"] is None


def test_append_and_read_rows_round_trip(tmp_path: Path) -> None:
    path = tmp_path / "metrics.jsonl"
    row = update_row(round_no=1, step=1, lr=0.0003, metrics=_metrics(), stats=None)
    append_update(path, row)
    append_update(path, row)
    lines = path.read_text(encoding="utf-8").splitlines()
    assert len(lines) == 2
    assert json.loads(lines[0])["round"] == 1
    assert read_rows(path) == [row, row]


def test_read_rows_skips_blank_and_malformed_lines(tmp_path: Path) -> None:
    path = tmp_path / "metrics.jsonl"
    path.write_text('{"kind":"update","round":1}\n\nnot json\n[]\n', encoding="utf-8")
    assert read_rows(path) == [{"kind": "update", "round": 1}]


def test_render_svg_with_no_rows_is_valid_and_explains_empty() -> None:
    svg = render_svg([])
    assert svg.startswith("<svg")
    assert svg.rstrip().endswith("</svg>")
    assert "无数据" in svg


def test_render_svg_with_single_point_still_draws_marker() -> None:
    rows = [update_row(round_no=1, step=1, lr=0.0003, metrics=_metrics(), stats=None)]
    svg = render_svg(rows)
    assert "<svg" in svg
    assert "<circle" in svg
    assert "熵" in svg and "grad_norm" in svg


def test_render_svg_tolerates_missing_curve_fields() -> None:
    rows = [
        {"kind": "update", "round": 1, "step": 1, "entropy": None, "grad_norm": None},
        {"kind": "update", "round": 2, "step": 2, "grad_norm": 0.5},
        {"kind": "update", "round": 3, "step": 3, "rank_advantage": -1.25},
    ]
    svg = render_svg(rows)
    assert "<svg" in svg
    assert "<polyline" in svg


def test_run_id_for_uses_run_directory_name() -> None:
    assert (
        run_id_for("output/train-data/dev/sweep-1/full-game-baseline/run/metrics.jsonl")
        == "full-game-baseline"
    )
    assert run_id_for("output/train-data/dev/seed-0/metrics.jsonl") == "seed-0"


def test_summary_uses_last_trained_row_not_skipped_tail(tmp_path: Path) -> None:
    run_dir = tmp_path / "full-game-baseline" / "run"
    run_dir.mkdir(parents=True)
    (run_dir.parent / "manifest.json").write_text(
        json.dumps({"episodes": 10, "seed": 0, "mean_placement": 3.5}),
        encoding="utf-8",
    )
    trained = update_row(
        round_no=1,
        step=4,
        lr=0.0003,
        metrics=_metrics(entropy=1.25, grad_norm=0.5),
        stats=None,
    )
    skipped = update_row(
        round_no=2,
        step=4,
        lr=0.0003,
        metrics=_metrics(
            skipped=True, entropy=None, grad_norm=0.0, nan_count=0.0, clipped=False
        ),
        stats=None,
    )
    append_update(run_dir / "metrics.jsonl", trained)
    append_update(run_dir / "metrics.jsonl", skipped)

    row = summary_row(run_dir.parent, "full-game-baseline")
    assert row[0] == "full-game-baseline"
    assert row[5] == "1.25", "熵应取最后一条真正训练过的行"
    assert row[6] == "0.5", "grad_norm 不该取跳过轮的 0"


def test_resolve_metrics_path_prefers_newest_same_name_run(tmp_path: Path) -> None:
    base = tmp_path / "output" / "train-data" / "dev"
    old = base / "sweep-1" / "full-game-baseline" / "run" / "metrics.jsonl"
    new = base / "sweep-2" / "full-game-baseline" / "run" / "metrics.jsonl"
    for path in (old, new):
        path.parent.mkdir(parents=True)
        path.write_text('{"kind":"update","round":1}\n', encoding="utf-8")
    os.utime(old, ns=(1_000_000_000, 1_000_000_000))
    os.utime(new, ns=(2_000_000_000, 2_000_000_000))

    assert resolve_metrics_path("full-game-baseline", "dev", tmp_path) == new
