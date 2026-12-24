"""R21/R25 指标文件：一行式更新记录、汇总行与纯标准库 SVG 曲线。

指标文件由 `train.worker` **独占写入**：Rust 只在 `train` 消息里附带当轮
`stats`,Python 把自身 PPO 指标与 stats 合并成一行追加到
`run_dir/metrics.jsonl`。本模块只做格式化与读取,不参与训练状态。

行格式(键顺序固定,便于 diff)：

``{"kind":"update","round":..,"step":..,"lr":..,"entropy":..,
"entropy_target":..,"kind_floor":..,"grad_norm":..,"clipped":..,"skipped_updates":..,
"decision_count":..,"truncation_rate":..,"no_op_rearrange_rate":..,"nan_count":..,
"opponent_rank_spread":..,"rank_advantage":..}``

缺失或非数值项写 JSON ``null``;不写 NaN/Infinity,保证 `json.loads` 可回读。
"""

from __future__ import annotations

import argparse
import json
import math
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any, cast

#: `metrics.jsonl` 一行的完整键集合与顺序。
UPDATE_FIELDS: tuple[str, ...] = (
    "kind",
    "round",
    "step",
    "lr",
    "entropy",
    "entropy_target",
    "kind_floor",
    "grad_norm",
    "clipped",
    "skipped_updates",
    "decision_count",
    "truncation_rate",
    "no_op_rearrange_rate",
    "nan_count",
    "opponent_rank_spread",
    "rank_advantage",
)

#: Rust `stats` 对象可能携带的四项;缺失写 `null`。
STATS_FIELDS: tuple[str, ...] = (
    "truncation_rate",
    "no_op_rearrange_rate",
    "opponent_rank_spread",
    "rank_advantage",
)

#: 曲线选择：`(字段, 标题)`;`rank_advantage` 是名次优势(正数更好)。
CURVES: tuple[tuple[str, str], ...] = (
    ("entropy", "观测熵 (nats)"),
    ("grad_norm", "grad_norm"),
    ("rank_advantage", "名次优势"),
)

_PANEL_WIDTH = 860
_PANEL_HEIGHT = 160
_PANEL_LEFT = 96
_PANEL_TOP = 70
_PANEL_GAP = 40


def _finite_number(value: object) -> float | None:
    """只接受有限数值;bool 不算数值(避免 `True` 被写成 1.0)。"""
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    number = float(value)
    return number if math.isfinite(number) else None


def _stats_number(stats: Mapping[str, Any] | None, key: str) -> float | None:
    if stats is None:
        return None
    return _finite_number(stats.get(key))


def update_row(
    *,
    round_no: int,
    step: int,
    lr: float,
    metrics: Mapping[str, Any],
    stats: Mapping[str, Any] | None,
) -> dict[str, Any]:
    """把一轮 PPO 指标与 Rust 当轮统计合并成固定键序的一行。"""
    clipped = metrics.get("clipped")
    skipped = metrics.get("skipped")
    is_skipped = skipped is True
    row: dict[str, Any] = {
        "kind": "update",
        "round": round_no,
        "step": step,
        "lr": _finite_number(lr),
        "entropy": _finite_number(metrics.get("entropy")),
        "entropy_target": _finite_number(metrics.get("entropy_target")),
        "kind_floor": None if is_skipped else _finite_number(metrics.get("kind_floor")),
        # 跳过轮没有做梯度更新,R19 的占位 0 不是实测值;写 null 才不会让汇总
        # 与曲线把「没训练」误读成 grad_norm=0。
        "grad_norm": None if is_skipped else _finite_number(metrics.get("grad_norm")),
        "clipped": clipped if isinstance(clipped, bool) else None,
        "skipped_updates": 1 if is_skipped else 0,
        # 真实更新训练到的决策数: 跳过轮没有进梯度, 写 null 而不是 0。
        "decision_count": None if is_skipped else _finite_number(metrics.get("decision_count")),
        "truncation_rate": _stats_number(stats, "truncation_rate"),
        "no_op_rearrange_rate": _stats_number(stats, "no_op_rearrange_rate"),
        "nan_count": None if is_skipped else _finite_number(metrics.get("nan_count")),
        "opponent_rank_spread": _stats_number(stats, "opponent_rank_spread"),
        "rank_advantage": _stats_number(stats, "rank_advantage"),
    }
    return row


def append_update(path: str | Path, row: Mapping[str, Any]) -> None:
    """追加一行并立刻 flush;目录不存在时创建。"""
    target = Path(path)
    target.parent.mkdir(parents=True, exist_ok=True)
    line = json.dumps(
        {field: row.get(field) for field in UPDATE_FIELDS},
        ensure_ascii=False,
        allow_nan=False,
        separators=(",", ":"),
    )
    with target.open("a", encoding="utf-8") as file:
        file.write(line + "\n")
        file.flush()


def read_rows(path: str | Path) -> list[dict[str, Any]]:
    """读取 JSONL;跳过空行、坏 JSON 与非对象行,坏数据不阻断出图。"""
    rows: list[dict[str, Any]] = []
    target = Path(path)
    if not target.is_file():
        return rows
    for line in target.read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if not stripped:
            continue
        try:
            parsed: object = json.loads(stripped)
        except json.JSONDecodeError:
            continue
        if isinstance(parsed, dict):
            rows.append(cast(dict[str, Any], parsed))
    return rows


def _points(rows: Sequence[Mapping[str, Any]], field: str) -> list[tuple[int, float]]:
    points: list[tuple[int, float]] = []
    for index, row in enumerate(rows):
        value = _finite_number(row.get(field))
        if value is not None:
            points.append((index, value))
    return points


def _panel_svg(
    *,
    top: int,
    field: str,
    title: str,
    rows: Sequence[Mapping[str, Any]],
) -> str:
    points = _points(rows, field)
    pieces: list[str] = []
    pieces.append(
        f'<text x="{_PANEL_LEFT}" y="{top - 14}" class="title">{title}</text>'
    )
    if not points:
        pieces.append(
            f'<text x="{_PANEL_LEFT + _PANEL_WIDTH / 2}" y="{top + _PANEL_HEIGHT / 2}" '
            f'class="empty" text-anchor="middle">无数据</text>'
        )
        return "\n".join(pieces)

    values = [value for _, value in points]
    low = min(values)
    high = max(values)
    if high <= low:
        high = low + 1.0
        low -= 1.0
    last_index = max(len(rows) - 1, 1)

    def x_of(index: int) -> float:
        return _PANEL_LEFT + _PANEL_WIDTH * index / last_index

    def y_of(value: float) -> float:
        fraction = (value - low) / (high - low)
        return top + _PANEL_HEIGHT * (1.0 - fraction)

    # 面板边框与两条参考刻度。
    pieces.append(
        f'<rect x="{_PANEL_LEFT}" y="{top}" width="{_PANEL_WIDTH}" '
        f'height="{_PANEL_HEIGHT}" class="frame"/>'
    )
    pieces.append(
        f'<text x="{_PANEL_LEFT - 8}" y="{top + 5}" class="axis" '
        f'text-anchor="end">{high:.4g}</text>'
    )
    pieces.append(
        f'<text x="{_PANEL_LEFT - 8}" y="{top + _PANEL_HEIGHT}" class="axis" '
        f'text-anchor="end">{low:.4g}</text>'
    )
    coordinates = " ".join(
        f"{x_of(index):.1f},{y_of(value):.1f}" for index, value in points
    )
    pieces.append(f'<polyline points="{coordinates}" class="curve"/>')
    if len(points) == 1:
        index, value = points[0]
        pieces.append(
            f'<circle cx="{x_of(index):.1f}" cy="{y_of(value):.1f}" r="3" class="dot"/>'
        )
    return "\n".join(pieces)


def render_svg(rows: Sequence[Mapping[str, Any]]) -> str:
    """把指标行渲染成三面板 SVG;空/单点/缺字段都能返回合法文件。"""
    height = _PANEL_TOP + len(CURVES) * (_PANEL_HEIGHT + _PANEL_GAP) + 30
    panels: list[str] = []
    for number, (field, title) in enumerate(CURVES):
        top = _PANEL_TOP + number * (_PANEL_HEIGHT + _PANEL_GAP)
        panels.append(_panel_svg(top=top, field=field, title=title, rows=rows))
    subtitle = f"{len(rows)} 次更新" if rows else "无更新记录"
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="960" height="{height}" '
        f'viewBox="0 0 960 {height}">\n'
        "<style>\n"
        ".bg{fill:#101418}.title{fill:#e8edf2;font:600 15px sans-serif}"
        ".empty{fill:#6b7785;font:14px sans-serif}"
        ".axis{fill:#8b97a5;font:11px monospace}"
        ".frame{fill:none;stroke:#2a333d;stroke-width:1}"
        ".curve{fill:none;stroke:#5ec8ff;stroke-width:2;"
        "stroke-linejoin:round;stroke-linecap:round}"
        ".dot{fill:#ffd166}\n"
        "</style>\n"
        f'<rect class="bg" x="0" y="0" width="960" height="{height}"/>'
        f'<text x="32" y="36" class="title">训练指标曲线</text>'
        f'<text x="32" y="54" class="axis">{subtitle}</text>\n'
        + "\n".join(panels)
        + "\n</svg>\n"
    )


def write_svg(path: str | Path, rows: Sequence[Mapping[str, Any]]) -> None:
    target = Path(path)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(render_svg(rows), encoding="utf-8")


def resolve_metrics_path(value: str | Path, branch: str, root: Path) -> Path:
    """把 `RUN=` 解析成 metrics.jsonl：文件、运行目录、run-id 或扫描 sweep 目录。"""
    candidate = Path(value)
    direct = _run_dir_metrics(candidate)
    if direct is not None:
        return direct
    base = root / "output" / "train-data" / branch
    named = _run_dir_metrics(base / candidate)
    if named is not None:
        return named
    for pattern in (f"*/{candidate}/run/metrics.jsonl", f"*/{candidate}/metrics.jsonl"):
        # 同名配置会被多次 sweep;旧代码取排序后的第一条,导致曲线总看最老的一次。
        # 取 mtime 最新的那条,时间相同再用路径做稳定兜底。
        matches = [path for path in base.glob(pattern) if path.is_file()]
        if matches:
            return max(
                matches,
                key=lambda path: (path.stat().st_mtime_ns, str(path)),
            )
    raise FileNotFoundError(f"找不到 {value} 对应的 metrics.jsonl(分支 {branch})")


def _run_dir_metrics(candidate: Path) -> Path | None:
    if candidate.is_file() and candidate.name == "metrics.jsonl":
        return candidate
    if candidate.is_dir():
        for path in (candidate / "metrics.jsonl", candidate / "run" / "metrics.jsonl"):
            if path.is_file():
                return path
    return None


def run_id_for(metrics_path: str | Path, fallback: str = "run") -> str:
    """运行目录名;`.../run/metrics.jsonl` 取上一级目录名。"""
    path = Path(metrics_path)
    run_dir = path.parent if path.name == "metrics.jsonl" else path
    if run_dir.name == "run" and run_dir.parent.name:
        return run_dir.parent.name
    return run_dir.name or fallback


def summary_row(run_dir: str | Path, config: str) -> list[str]:
    """汇总一行 TSV：配置、局数/种子、名次/回报、最后一行稳定性指标。"""
    directory = Path(run_dir)
    manifest: dict[str, Any] = {}
    manifest_path = directory / "manifest.json"
    if manifest_path.is_file():
        parsed: object = json.loads(manifest_path.read_text(encoding="utf-8"))
        if isinstance(parsed, dict):
            manifest = cast(dict[str, Any], parsed)
    metrics_path = _run_dir_metrics(directory)
    rows = read_rows(metrics_path) if metrics_path is not None else []
    # 最后一行可能是跳过轮：R21 把它写成 skipped_updates=1,稳定性指标为 null。
    # 汇总要取最近一条真正训练过的行,而不是字面上的最后一行。
    last = next(
        (
            row
            for row in reversed(rows)
            if row.get("skipped_updates") == 0
            and _finite_number(row.get("entropy")) is not None
            and _finite_number(row.get("grad_norm")) is not None
        ),
        {},
    )

    def text(value: object) -> str:
        if value is None:
            return ""
        if isinstance(value, bool):
            return "1" if value else "0"
        if isinstance(value, (int, float)):
            return f"{float(value):.6g}"
        return str(value)

    return [
        config,
        text(manifest.get("episodes")),
        text(manifest.get("seed")),
        text(manifest.get("mean_placement")),
        text(manifest.get("mean_return")),
        text(last.get("entropy")),
        text(last.get("grad_norm")),
        text(last.get("truncation_rate")),
        text(metrics_path) if metrics_path is not None else "",
    ]


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="python -m train.metrics",
        description="R21 指标曲线与 sweep 汇总。",
    )
    subparsers = parser.add_subparsers(dest="command", required=True)
    curves = subparsers.add_parser("curves", help="读 metrics.jsonl 出 SVG")
    curves.add_argument("--metrics", required=True, help="metrics.jsonl、运行目录或 run-id")
    curves.add_argument("--out", help="SVG 输出路径;与 --out-dir 二选一")
    curves.add_argument("--out-dir", help="SVG 输出目录,文件名按 run-id 生成")
    curves.add_argument("--branch", default="", help="分支名;run-id 时用于定位 train-data")
    summary = subparsers.add_parser("summary", help="输出一行 TSV 汇总")
    summary.add_argument("--run-dir", required=True)
    summary.add_argument("--config", required=True)
    args = parser.parse_args(argv)

    if args.command == "curves":
        root = Path(__file__).resolve().parent.parent
        branch = str(args.branch) or "local"
        path = resolve_metrics_path(str(args.metrics), branch, root)
        if args.out:
            out = Path(str(args.out))
        elif args.out_dir:
            out = Path(str(args.out_dir)) / f"{run_id_for(path)}.svg"
        else:
            parser.error("curves 需要 --out 或 --out-dir")
        write_svg(out, read_rows(path))
        return 0
    print("\t".join(summary_row(str(args.run_dir), str(args.config))))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
