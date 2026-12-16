#!/usr/bin/env python3
"""对比多个单座位构筑 run 的 manifest 与 holdout 曲线。

用法：
    python3 scripts/ai_compare_runs.py <run 目录> [<run 目录> ...]

每个参数可以是 run 根目录（含 manifest.json）或 manifest.json 路径。
输出 markdown 表格，便于直接贴到实验记录或对话里。
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path


def load_manifest(target: Path) -> tuple[Path, dict]:
    path = target / "manifest.json" if target.is_dir() else target
    with path.open(encoding="utf-8") as handle:
        return target, json.load(handle)


def rate(value) -> str:
    return "-" if value is None else f"{value:.3f}"


def number(value) -> str:
    return "-" if value is None else str(value)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs", nargs="+", type=Path, help="run 目录或 manifest.json")
    args = parser.parse_args()

    headers = [
        "run",
        "episodes",
        "holdout",
        "train",
        "gap",
        "best",
        "final",
        "distribution",
        "holdout_ratio",
        "reward_shape",
        "combat_samples",
        "entropy",
    ]
    rows = []
    curves = []
    for run in args.runs:
        root, manifest = load_manifest(run)
        config = manifest.get("config") or {}
        holdout = (manifest.get("eval_holdout") or {}).get("win_rate")
        train = (manifest.get("eval_train") or {}).get("win_rate")
        rows.append(
            {
                "run": root.name,
                "episodes": number(manifest.get("episodes")),
                "holdout": rate(holdout),
                "train": rate(train),
                "gap": rate(manifest.get("gap")),
                "best": number(manifest.get("best_episodes")),
                "final": rate(manifest.get("final_holdout_win_rate")),
                "distribution": number(manifest.get("distribution")),
                "holdout_ratio": number(config.get("holdout_ratio")),
                "reward_shape": config.get("reward_shape", "-"),
                "combat_samples": number(config.get("combat_samples")),
                "entropy": number(config.get("entropy")),
            }
        )
        curves.append((root.name, manifest.get("eval_curve") or []))

    print("| " + " | ".join(headers) + " |")
    print("|" + "|".join(" --- " for _ in headers) + "|")
    for row in rows:
        print("| " + " | ".join(str(row[header]) for header in headers) + " |")

    for name, curve in curves:
        print(f"\n### {name} 的 holdout 曲线\n")
        if not curve:
            print("（无评测点）")
            continue
        print("| episodes | holdout | mean_margin |")
        print("| --- | --- | --- |")
        for point in curve:
            print(
                f"| {point.get('episodes')} | {rate(point.get('win_rate'))} "
                f"| {rate(point.get('mean_margin'))} |"
            )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
