"""`train.report` 汇总报告：全阶段、缺阶段与空指标三种情况。"""

from __future__ import annotations

import json
from pathlib import Path

from train.report import main, render


def _write_json(path: Path, payload: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def _write_metrics(path: Path, rows: list[dict[str, object]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        "".join(json.dumps(row, ensure_ascii=False) + "\n" for row in rows),
        encoding="utf-8",
    )


def _full_run(root: Path) -> Path:
    """构造一份所有阶段产物齐全的最小 run 目录。"""
    run = root / "run"
    for relative in (
        "board-value/pairs.jsonl",
        "board-value/obs.bin",
        "demos-0.bin",
        "demos-1.bin",
    ):
        target = run / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text("", encoding="utf-8")
    _write_json(
        run / "board-value" / "manifest.json",
        {"schema": 2, "pairs": 2000, "brier": 0.12, "ece": 0.03},
    )
    _write_json(run / "board-value" / "board-value.json", {"brier": 0.12, "steps": 20000})
    _write_json(
        run / "behavior-cloning" / "behavior-cloning.json",
        {"accuracy": 0.9, "samples": 512, "epochs": 3},
    )
    _write_json(
        run / "recruit" / "manifest.json",
        {"episodes": 200, "mean_return": 3.5},
    )
    _write_json(
        run / "recruit" / "eval.json",
        {"win_rate": 0.5, "mean_margin": 0.25, "games": 32, "seeds": 32},
    )
    _write_json(run / "full-game" / "manifest.json", {"episodes": 1000, "mean_placement": 2.5})
    _write_json(
        run / "full-game" / "eval.json",
        {
            "seeds": 2000,
            "best": "full-game/checkpoint.safetensors",
            "checkpoints": [
                {
                    "path": "full-game/checkpoint.safetensors",
                    "report": {
                        "mean_placement": 2.75,
                        "win_rate": 0.5,
                        "anchors": [
                            {
                                "anchor": "heuristic",
                                "mean": 4.0,
                                "advantage": 1.25,
                                "advantage_ci95": 0.5,
                                "wins": 10,
                                "losses": 5,
                                "games": 20,
                                "truncated": 0,
                            }
                        ],
                    },
                }
            ],
        },
    )
    _write_metrics(
        run / "full-game" / "run" / "metrics.jsonl",
        [
            {"kind": "update", "round": 1, "entropy": 1.5},
            {"kind": "update", "round": 2, "entropy": 1.25},
        ],
    )
    return run


def test_full_run_lists_every_stage(tmp_path: Path) -> None:
    text = render(_full_run(tmp_path))
    assert "缺失" not in text
    assert "棋盘估值监督训练" in text
    assert '"brier": 0.12' in text
    assert "行为克隆" in text
    assert '"accuracy": 0.9' in text
    assert "单座位构筑训练" in text
    assert '"win_rate": 0.5' in text
    assert '"mean_margin": 0.25' in text
    assert "八人完整对局训练" in text
    assert "多锚点评测" in text
    assert "heuristic" in text
    assert "2.75" in text
    assert "记录数：2" in text
    assert '"round": 2' in text


def test_board_value_summary_precedes_manifest(tmp_path: Path) -> None:
    """board-value.json 含实际步数与早停信息, 报告应先于 manifest 展示。"""
    run = _full_run(tmp_path)
    _write_json(
        run / "board-value" / "board-value.json",
        {"steps": 1234, "early_stopped": True, "best_step": 900},
    )
    text = render(run)
    assert text.index("`board-value/board-value.json`") < text.index(
        "`board-value/manifest.json`"
    )
    assert '"early_stopped": true' in text
    assert '"best_step": 900' in text


def test_missing_stages_are_labelled(tmp_path: Path) -> None:
    run = tmp_path / "run"
    _write_json(run / "board-value" / "manifest.json", {"pairs": 10})
    _write_json(run / "behavior-cloning" / "behavior-cloning.json", {"accuracy": 0.5})
    text = render(run)
    assert "缺失" in text
    assert "未找到 manifest.json" in text
    assert "未找到 `full-game/eval.json`" in text
    assert "未找到 `full-game/run/metrics.jsonl`" in text
    assert "棋盘估值监督训练" in text
    assert '"pairs": 10' in text


def test_empty_metrics_reports_no_updates(tmp_path: Path) -> None:
    run = _full_run(tmp_path)
    (run / "full-game" / "run" / "metrics.jsonl").write_text("", encoding="utf-8")
    text = render(run)
    assert "记录数：0" in text
    assert "无更新记录" in text
    assert "缺失" not in text


def test_ablation_mode_is_reported_and_missing_marked(tmp_path: Path) -> None:
    run = _full_run(tmp_path)
    assert "特征消融：未记录" in render(run)

    _write_json(
        run / "full-game" / "manifest.json",
        {"episodes": 1000, "mean_placement": 2.5, "ablate_features": True},
    )
    assert "特征消融：开启" in render(run)

    _write_json(
        run / "full-game" / "manifest.json",
        {"episodes": 1000, "mean_placement": 2.5, "ablate_features": False},
    )
    assert "特征消融：关闭" in render(run)


def test_recruit_win_rate_comes_from_real_eval_json(tmp_path: Path) -> None:
    """真实产物形态: manifest 不含胜率, 只有 recruit/eval.json 有; 报告仍须输出胜率。"""
    run = _full_run(tmp_path)
    manifest = json.loads((run / "recruit" / "manifest.json").read_text(encoding="utf-8"))
    assert "win_rate" not in manifest
    assert "mean_margin" not in manifest
    text = render(run)
    recruit_eval = text.split("### `recruit/eval.json`", 1)[1].split("###", 1)[0]
    assert '"win_rate": 0.5' in recruit_eval
    assert '"mean_margin": 0.25' in recruit_eval
    assert '"games": 32' in recruit_eval
    assert '"seeds": 32' in recruit_eval


def test_ablation_non_bool_is_unjudgeable(tmp_path: Path) -> None:
    run = _full_run(tmp_path)
    _write_json(run / "full-game" / "manifest.json", {"ablate_features": "on"})
    assert "特征消融：未记录/无法判定" in render(run)


def test_ablation_conflicting_sources_are_listed(tmp_path: Path) -> None:
    run = _full_run(tmp_path)
    _write_json(run / "recruit" / "manifest.json", {"ablate_features": True})
    _write_json(run / "full-game" / "manifest.json", {"ablate_features": False})
    text = render(run)
    assert "特征消融：不一致" in text
    assert "recruit/manifest.json=开启" in text
    assert "full-game/manifest.json=关闭" in text


def test_invalid_utf8_is_treated_as_missing(tmp_path: Path) -> None:
    run = tmp_path / "run"
    path = run / "board-value" / "manifest.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"\xff\xfe\x00")
    assert "不是合法 JSON 对象" in render(run)


def test_main_writes_report(tmp_path: Path) -> None:
    run = _full_run(tmp_path)
    out = tmp_path / "report" / "report.md"
    assert main(["--run", str(run), "--out", str(out)]) == 0
    assert out.is_file()
    assert "训练 run 报告" in out.read_text(encoding="utf-8")
