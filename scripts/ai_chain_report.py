#!/usr/bin/env python3
"""AI 训练链进度报告：JSON 数据 + Markdown 渲染 + HTML 查看页。

采集只做一次（``_collect``），三种输出同源：

- JSON ``ai-chain-progress-<RUN_ID>.json``：页面刷新读取的数据源；
- HTML ``ai-chain-progress-<RUN_ID>.html``：静态模板，每 5 秒 fetch JSON 重绘；
- Markdown ``--md`` 时额外生成，由同一份数据渲染。

与 ``make ai-report``（``train/report.py``，只在全链结束后汇总 run）不同，
本脚本面向运行中的训练链：阶段时间线、关键指标、完整对局进度与预计完成时间。

用法::

    python3 scripts/ai_chain_report.py
    python3 scripts/ai_chain_report.py --run-id s14-2026-12-11 --md
    python3 scripts/ai_chain_report.py --serve [--port 8765] [--no-open]

``--run-id`` 缺省取 ``output/ai-runs/<分支>/`` 下最新的非 ``sweep-`` 目录；
输出目录缺省 ``output/logs/<分支>/``，HTML 通过同目录的 HTTP 服务读取 JSON。
"""

from __future__ import annotations

import argparse
import functools
import http.server
import json
import re
import subprocess
import sys
import threading
import time
import webbrowser
from collections.abc import Callable
from dataclasses import dataclass
from datetime import datetime, timedelta
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
SCRIPT_DIR = Path(__file__).resolve().parent
TEMPLATE = SCRIPT_DIR / "ai_chain_report.html"
ECHARTS = SCRIPT_DIR / "vendor" / "echarts.min.js"

TIME_FORMAT = "%Y-%m-%d %H:%M:%S"
MISSING = "缺失"
REFRESH_SECONDS = 5

STATUS_TEXT = {
    "completed": "完成",
    "failed": "失败",
    "running": "运行中",
    "not_started": "未开始",
}
STAGE_STATUS_TEXT = {
    "completed": "完成",
    "failed": "失败",
    "running": "进行中",
}

STAGE_RE = re.compile(r"^\[stage\] (.+?) 开始 (\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2})")
CHAIN_END_RE = re.compile(
    r"^\[stage\] ai-all 结束 (\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}) 退出码 (-?\d+)"
)
UPDATE_RE = re.compile(
    r"^更新 (\d+)：局 (\d+)，名次 ([\d.]+)，策略损失 (-?[\d.]+)，价值损失 ([\d.]+)，"
    r"熵 ([\d.]+)，clip ([\d.]+)，决策 (\d+)"
)
DEMO_RE = re.compile(r"教师演示完成：(\d+) 个分片、共 (\d+) 局")
RECRUIT_RE = re.compile(
    r"单座位构筑训练完成：(\d+) 局，(\d+) 次更新（跳过 (\d+)），"
    r"平均回报 (-?[\d.]+)，胜率 ([\d.]+)，均差 (-?[\d.]+)"
)
FULL_GAME_MAKE_RE = re.compile(r"train-full-game.*?EPISODES=(\d+)")
FULL_GAME_ARGS_RE = re.compile(r"--episodes (\d+)")
BC_GATE_FAIL_RE = re.compile(r"BC 未达标")
ACCEPTANCE_MIN_ADVANTAGE = 0.3


@dataclass
class Stage:
    name: str
    start: datetime
    end: datetime | None = None


@dataclass
class Update:
    index: int
    games: int
    placement: float
    policy_loss: float
    value_loss: float
    entropy: float
    clip: float
    decisions: int


def _parse_time(text: str) -> datetime:
    return datetime.strptime(text, TIME_FORMAT)


def _fmt_duration(seconds: float) -> str:
    seconds = max(int(seconds), 0)
    hours, rem = divmod(seconds, 3600)
    minutes, secs = divmod(rem, 60)
    if hours:
        return f"{hours}h{minutes:02d}m"
    if minutes:
        return f"{minutes}m{secs:02d}s"
    return f"{secs}s"


def _fmt_size(size: int) -> str:
    value = float(size)
    for unit in ("B", "KiB", "MiB", "GiB", "TiB"):
        if value < 1024 or unit == "TiB":
            return f"{size} B" if unit == "B" else f"{value:.1f} {unit}"
        value /= 1024
    return f"{size} B"


def _as_float(value: Any) -> float | None:
    try:
        return float(value)
    except (TypeError, ValueError):
        return None


def _display(path: Path, root: Path) -> str:
    try:
        return str(path.relative_to(root))
    except ValueError:
        return str(path)


def _branch(root: Path) -> str:
    name = ""
    try:
        result = subprocess.run(
            ["git", "-C", str(root), "symbolic-ref", "--short", "-q", "HEAD"],
            capture_output=True,
            text=True,
            check=False,
        )
        if result.returncode == 0:
            name = result.stdout.strip()
        if not name:
            result = subprocess.run(
                ["git", "-C", str(root), "rev-parse", "--short", "HEAD"],
                capture_output=True,
                text=True,
                check=False,
            )
            if result.returncode == 0:
                name = result.stdout.strip()
    except OSError:
        name = ""
    return (name or "local").replace("/", "-")


def _latest_run(runs_root: Path) -> str:
    candidates = [
        path for path in runs_root.glob("*") if path.is_dir() and not path.name.startswith("sweep-")
    ]
    if not candidates:
        return ""
    candidates.sort(key=lambda path: path.stat().st_mtime, reverse=True)
    return candidates[0].name


def _load_json(path: Path) -> dict[str, Any]:
    try:
        parsed = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError):
        return {}
    return parsed if isinstance(parsed, dict) else {}


def _read_metrics_tail(path: Path) -> dict[str, Any]:
    try:
        lines = [line for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
    except (OSError, UnicodeDecodeError):
        return {}
    if not lines:
        return {}
    try:
        parsed = json.loads(lines[-1])
    except json.JSONDecodeError:
        return {}
    return parsed if isinstance(parsed, dict) else {}


def _parse_stages(lines: list[str]) -> tuple[list[Stage], datetime | None, int | None]:
    stages: list[Stage] = []
    chain_end: datetime | None = None
    exit_code: int | None = None
    for raw in lines:
        line = raw.rstrip()
        match = STAGE_RE.match(line)
        if match:
            name = match.group(1).strip()
            # ai_chain.sh 自己写的一行是投递标记，不是训练阶段。
            if name != "ai-all":
                stages.append(Stage(name, _parse_time(match.group(2))))
            continue
        match = CHAIN_END_RE.match(line)
        if match:
            chain_end = _parse_time(match.group(1))
            exit_code = int(match.group(2))
    for index, stage in enumerate(stages):
        if index + 1 < len(stages):
            stage.end = stages[index + 1].start
        elif chain_end is not None:
            stage.end = chain_end
    return stages, chain_end, exit_code


def _stage_status(
    stage: Stage, chain_end: datetime | None, exit_code: int | None
) -> str:
    if stage.end is None:
        return "running"
    if chain_end is not None and stage.end == chain_end and exit_code not in (None, 0):
        return "failed"
    return "completed"


def _full_game_start(lines: list[str]) -> int | None:
    for index, raw in enumerate(lines):
        match = STAGE_RE.match(raw.rstrip())
        if match and match.group(1).strip() == "八人完整对局":
            return index
    return None


def _full_game_updates(lines: list[str]) -> list[Update]:
    # 全链日志有 `[stage] 八人完整对局` 分界；单次训练的日志没有，从第一行开始扫。
    start = _full_game_start(lines)
    if start is None:
        start = 0
    updates = []
    for raw in lines[start:]:
        match = UPDATE_RE.match(raw.rstrip())
        if not match:
            continue
        updates.append(
            Update(
                index=int(match.group(1)),
                games=int(match.group(2)),
                placement=float(match.group(3)),
                policy_loss=float(match.group(4)),
                value_loss=float(match.group(5)),
                entropy=float(match.group(6)),
                clip=float(match.group(7)),
                decisions=int(match.group(8)),
            )
        )
    return updates


def _full_game_total(lines: list[str]) -> int | None:
    total: int | None = None
    for raw in lines:
        match = FULL_GAME_MAKE_RE.search(raw)
        if match:
            total = int(match.group(1))
    if total is not None:
        return total
    for raw in lines:
        match = FULL_GAME_ARGS_RE.search(raw)
        if match:
            total = int(match.group(1))
    return total


def _eval_anchors(summary: dict[str, Any]) -> list[tuple[str, dict[str, Any]]]:
    rows: list[tuple[str, dict[str, Any]]] = []
    for checkpoint in summary.get("checkpoints") or []:
        if not isinstance(checkpoint, dict):
            continue
        path = str(checkpoint.get("path") or "")
        report = checkpoint.get("report") or {}
        if not isinstance(report, dict):
            continue
        for anchor in report.get("anchors") or []:
            if isinstance(anchor, dict):
                rows.append((path, anchor))
    return rows


def _best_eval_row(summary: dict[str, Any]) -> tuple[str, dict[str, Any]] | None:
    rows = _eval_anchors(summary)
    if not rows:
        return None
    best = str(summary.get("best") or "")
    for path, anchor in rows:
        if best and path == best and anchor.get("anchor") == "heuristic":
            return path, anchor
    for path, anchor in rows:
        if anchor.get("anchor") == "heuristic":
            return path, anchor
    return rows[0]


def _eval_metrics(root: Path, summary: dict[str, Any]) -> dict[str, Any] | None:
    row = _best_eval_row(summary)
    if row is None:
        return None
    path, anchor = row
    advantage = _as_float(anchor.get("advantage"))
    ci = _as_float(anchor.get("advantage_ci95"))
    passed = None
    if advantage is not None and ci is not None:
        passed = advantage >= ACCEPTANCE_MIN_ADVANTAGE and advantage - ci > 0
    return {
        "checkpoint": _display(Path(path), root),
        "anchor": anchor.get("anchor"),
        "mean": _as_float(anchor.get("mean")),
        "advantage": advantage,
        "ci95": ci,
        "wins": anchor.get("wins"),
        "losses": anchor.get("losses"),
        "games": anchor.get("games"),
        "passed": passed,
    }


def _gate_text(summary: dict[str, Any], lines: list[str]) -> str:
    kind = _as_float(summary.get("validation_kind_accuracy"))
    top1 = _as_float(summary.get("validation_top1_accuracy"))
    baseline = _as_float(summary.get("validation_random_baseline")) or 0.043
    if any(BC_GATE_FAIL_RE.search(line) for line in lines):
        return "未达标（已跳过 BC，从棋盘估值初始化）"
    if kind is None or top1 is None:
        return MISSING
    passed = kind >= 0.70 or top1 >= 3.0 * baseline
    return "通过" if passed else "未达标（已跳过 BC，从棋盘估值初始化）"


def _stage_summary(name: str, ctx: dict[str, Any]) -> str:
    if name == "棋盘对":
        board = ctx.get("board_value") or {}
        train_pairs = board.get("train_pairs")
        held_out = board.get("held_out_pairs")
        if train_pairs is None or held_out is None:
            return "—"
        return f"{train_pairs + held_out:,} 对"
    if name == "棋盘估值":
        board = ctx.get("board_value")
        if not board:
            return MISSING
        parts = []
        if board["brier"] is not None:
            parts.append(f"brier {board['brier']:.4f}")
        if board["ece"] is not None:
            parts.append(f"ECE {board['ece']:.4f}")
        if board["early_stopped"] and board["best_step"] is not None:
            parts.append(f"早停于第 {board['best_step']} 步")
        return " · ".join(parts) if parts else MISSING
    if name == "教师演示":
        demo = ctx.get("demo")
        return f"{demo['shards']} 个分片、共 {demo['episodes']} 局" if demo else MISSING
    if name == "行为克隆":
        bc = ctx.get("behavior_cloning")
        if not bc:
            return MISSING
        parts = []
        if bc["top1"] is not None:
            parts.append(f"top1 {bc['top1']:.4f}")
        if bc["kind"] is not None:
            parts.append(f"kind {bc['kind']:.4f}")
        return " · ".join(parts) if parts else MISSING
    if name == "行为克隆门槛":
        return ctx.get("gate", MISSING)
    if name == "单座位构筑":
        recruit = ctx.get("recruit")
        if not recruit or recruit["win_rate"] is None:
            return MISSING
        return f"胜率 {recruit['win_rate']:.3f}"
    if name == "八人完整对局":
        full = ctx.get("full_game")
        if not full or full["games"] is None:
            return MISSING
        if full["total"]:
            return f"局 {full['games']}/{full['total']}"
        return f"局 {full['games']}"
    if name == "最终评测":
        final = ctx.get("final_eval")
        if not final or final["advantage"] is None:
            return MISSING
        text = f"{final['anchor']} 优势 {final['advantage']:+.3f}"
        if final["ci95"] is not None:
            text += f" ±{final['ci95']:.3f}"
        return text
    if name == "快照评选":
        snapshot = ctx.get("snapshot_eval")
        if snapshot:
            return snapshot["checkpoint"]
        return MISSING
    if name == "报告":
        report = ctx.get("report")
        return report or MISSING
    return "—"


def _collect(root: Path, run_id: str, branch: str, log: Path, run_dir: Path) -> dict[str, Any]:
    now = datetime.now()
    text = log.read_text(encoding="utf-8", errors="replace")
    lines = text.splitlines()
    stages_raw, chain_end, exit_code = _parse_stages(lines)

    if (run_dir / "chain.done").exists():
        status = "completed"
    elif (run_dir / "chain.failed").exists():
        status = "failed"
    elif stages_raw:
        status = "running"
    else:
        status = "not_started"

    started = stages_raw[0].start if stages_raw else None
    ended = chain_end or now
    elapsed_seconds = int((ended - started).total_seconds()) if started else 0

    board = _load_json(run_dir / "board-value" / "board-value.json")
    board_value = None
    if board:
        board_value = {
            "brier": _as_float(board.get("brier")),
            "ece": _as_float(board.get("ece")),
            "train_pairs": board.get("train_pairs"),
            "held_out_pairs": board.get("held_out_pairs"),
            "steps": board.get("steps"),
            "early_stopped": bool(board.get("early_stopped")),
            "best_step": board.get("best_step"),
        }

    bc = _load_json(run_dir / "behavior-cloning" / "behavior-cloning.json")
    gate = _gate_text(bc, lines)
    behavior_cloning = None
    if bc:
        behavior_cloning = {
            "top1": _as_float(bc.get("validation_top1_accuracy")),
            "kind": _as_float(bc.get("validation_kind_accuracy")),
            "random_baseline": _as_float(bc.get("validation_random_baseline")),
            "epochs": bc.get("epochs"),
            "best_epoch": bc.get("best_epoch"),
            "early_stopped": bool(bc.get("early_stopped")),
            "gate": gate,
        }

    recruit_eval = _load_json(run_dir / "recruit" / "eval.json")
    recruit_manifest = _load_json(run_dir / "recruit" / "manifest.json")
    recruit_line: dict[str, Any] = {}
    for raw in lines:
        match = RECRUIT_RE.search(raw)
        if match:
            recruit_line = {
                "episodes": int(match.group(1)),
                "updates": int(match.group(2)),
                "skipped": int(match.group(3)),
                "mean_return": float(match.group(4)),
                "win_rate": float(match.group(5)),
                "margin": float(match.group(6)),
            }
    recruit: dict[str, Any] | None = None
    if recruit_eval or recruit_manifest or recruit_line:
        merged = dict(recruit_manifest)
        merged.update(recruit_eval)
        merged.update(recruit_line)
        recruit = {
            "episodes": merged.get("episodes"),
            "updates": merged.get("updates"),
            "skipped": merged.get("skipped_updates", merged.get("skipped", 0)),
            "mean_return": _as_float(merged.get("mean_return")),
            "win_rate": _as_float(merged.get("win_rate")),
            "margin": _as_float(merged.get("margin")),
        }

    demo = None
    for raw in lines:
        match = DEMO_RE.search(raw)
        if match:
            demo = {"shards": int(match.group(1)), "episodes": int(match.group(2))}

    updates = _full_game_updates(lines)
    total = _full_game_total(lines)
    games = updates[-1].games if updates else None
    full_game_stage = next((item for item in stages_raw if item.name == "八人完整对局"), None)
    full_game = None
    if full_game_stage is not None or updates:
        in_progress = full_game_stage is not None and full_game_stage.end is None
        stage_end = full_game_stage.end if full_game_stage else None
        elapsed = (
            int(((stage_end or now) - full_game_stage.start).total_seconds())
            if full_game_stage
            else 0
        )
        rate = None
        eta = None
        progress = None
        if games is not None and total:
            progress = games / total
        # 阶段已结束时不再外推：完成态的总局数、速率与 ETA 没有意义。
        if in_progress and games and total and total > games and elapsed > 0:
            rate = games / (elapsed / 60.0)
            remaining = (total - games) / rate * 60.0
            eta = ((stage_end or now) + timedelta(seconds=remaining)).strftime(TIME_FORMAT)
        last_update = None
        if updates:
            last = updates[-1]
            last_update = {
                "index": last.index,
                "games": last.games,
                "placement": last.placement,
                "policy_loss": last.policy_loss,
                "value_loss": last.value_loss,
                "entropy": last.entropy,
                "clip": last.clip,
                "decisions": last.decisions,
            }
        full_game = {
            "games": games,
            "total": total,
            "progress": progress,
            "elapsed_seconds": elapsed,
            "rate_per_minute": rate,
            "eta": eta,
            "in_progress": in_progress,
            "last_update": last_update,
            "snapshots": None,
            "skipped_updates": (_read_metrics_tail(run_dir / "full-game" / "run" / "metrics.jsonl")).get(
                "skipped_updates"
            ),
        }

    snapshots_dir = run_dir / "full-game" / "snapshots"
    if snapshots_dir.is_dir() and full_game is not None:
        full_game["snapshots"] = len([path for path in snapshots_dir.glob("*") if path.is_dir()])

    final_eval = _eval_metrics(root, _load_json(run_dir / "full-game" / "eval.json"))
    snapshot_eval = _eval_metrics(
        root, _load_json(run_dir / "full-game" / "snapshots" / "eval.json")
    )
    report_path = run_dir / "report.md"

    acceptance = None
    if final_eval and final_eval["advantage"] is not None:
        ci = final_eval["ci95"]
        passed = final_eval["advantage"] >= ACCEPTANCE_MIN_ADVANTAGE and (
            ci is None or final_eval["advantage"] - ci > 0
        )
        acceptance = {
            "anchor": final_eval["anchor"],
            "threshold": ACCEPTANCE_MIN_ADVANTAGE,
            "advantage": final_eval["advantage"],
            "ci95": ci,
            "passed": passed,
        }

    artifacts: list[dict[str, Any]] = []
    demos = sorted(run_dir.glob("demos-*.bin"))
    artifacts.append(
        {
            "name": "demos-*.bin",
            "exists": bool(demos),
            "count": len(demos),
            "size_bytes": sum(path.stat().st_size for path in demos),
        }
    )
    for name in (
        "board-value/pairs.jsonl",
        "board-value/obs.bin",
        "board-value/deploy.safetensors",
        "behavior-cloning/deploy.safetensors",
        "recruit/deploy.safetensors",
        "full-game/deploy.safetensors",
        "full-game/best/deploy.safetensors",
        "report.md",
    ):
        path = run_dir / name
        artifacts.append(
            {
                "name": name,
                "exists": path.is_file(),
                "count": None,
                "size_bytes": path.stat().st_size if path.is_file() else None,
            }
        )

    ctx = {
        "board_value": board_value,
        "behavior_cloning": behavior_cloning,
        "recruit": recruit,
        "demo": demo,
        "full_game": full_game,
        "final_eval": final_eval,
        "snapshot_eval": snapshot_eval,
        "gate": gate,
        "report": _display(report_path, root) if report_path.is_file() else None,
    }

    stages = []
    for stage in stages_raw:
        stage_end = stage.end or now
        stages.append(
            {
                "name": stage.name,
                "start": stage.start.strftime(TIME_FORMAT),
                "end": stage.end.strftime(TIME_FORMAT) if stage.end else None,
                "duration_seconds": int((stage_end - stage.start).total_seconds()),
                "status": _stage_status(stage, chain_end, exit_code),
                "summary": _stage_summary(stage.name, ctx),
            }
        )

    return {
        "schema": 1,
        "run_id": run_id,
        "branch": branch,
        "generated_at": now.strftime(TIME_FORMAT),
        "status": status,
        "started_at": started.strftime(TIME_FORMAT) if started else None,
        "elapsed_seconds": elapsed_seconds,
        "run_dir": _display(run_dir, root),
        "log": _display(log, root),
        "stages": stages,
        "board_value": board_value,
        "behavior_cloning": behavior_cloning,
        "recruit": recruit,
        "full_game": full_game,
        "final_eval": final_eval,
        "snapshot_eval": snapshot_eval,
        "acceptance": acceptance,
        "artifacts": artifacts,
    }


RUN_SERIES_KEYS = ("entropy", "grad_norm", "rank_advantage", "decision_count", "lr")
RUN_ACTIVE_SECONDS = 180


def _collect_run(root: Path, run_dir: Path, log_path: Path | None) -> dict[str, Any]:
    """采集单次训练 run（`run/metrics.jsonl` + 可选日志），供页面实时查看。"""
    now = datetime.now()
    metrics = run_dir / "run" / "metrics.jsonl"
    manifest = _load_json(run_dir / "manifest.json")
    lines: list[str] = []
    if log_path is not None and log_path.is_file():
        lines = log_path.read_text(encoding="utf-8", errors="replace").splitlines()

    updates = [
        {
            "index": update.index,
            "games": update.games,
            "placement": update.placement,
            "policy_loss": update.policy_loss,
            "value_loss": update.value_loss,
            "entropy": update.entropy,
            "clip": update.clip,
            "decisions": update.decisions,
        }
        for update in _full_game_updates(lines)
    ]

    series: dict[str, list[list[float]]] = {key: [] for key in RUN_SERIES_KEYS}
    skipped_updates = 0
    last_round = 0
    last_batch: dict[str, Any] = {}
    # 第 N 次更新发生在哪一轮；日志里的名次/价值损失按轮次对齐到同一横轴。
    update_rounds: list[int] = []
    if metrics.is_file():
        for raw in metrics.read_text(encoding="utf-8", errors="replace").splitlines():
            try:
                row = json.loads(raw)
            except json.JSONDecodeError:
                continue
            skipped = int(row.get("skipped_updates") or 0)
            skipped_updates += skipped
            round_index = _as_float(row.get("round"))
            if round_index is not None:
                last_round = int(round_index)
            for key in RUN_SERIES_KEYS:
                value = _as_float(row.get(key))
                if value is not None and round_index is not None:
                    series[key].append([int(round_index), round(value, 6)])
            # 跳过的批次字段全空；最近一行常是跳过项，所以只取真正训练过的那批。
            if skipped == 0:
                last_batch = row
                if round_index is not None:
                    update_rounds.append(int(round_index))

    def update_round(index: int) -> int:
        return update_rounds[index - 1] if 0 < index <= len(update_rounds) else last_round

    series["value_loss"] = [
        [update_round(update["index"]), update["value_loss"]] for update in updates
    ]
    series["placement"] = [[update_round(update["index"]), update["placement"]] for update in updates]

    snapshots = []
    snap_root = run_dir / "snapshots"
    if snap_root.is_dir():
        for child in sorted(path for path in snap_root.iterdir() if path.is_dir()):
            weights = child / "deploy.safetensors"
            if not weights.is_file():
                continue
            entry: dict[str, Any] = {
                "name": child.name,
                "size_bytes": weights.stat().st_size,
                "modified": datetime.fromtimestamp(weights.stat().st_mtime).strftime(TIME_FORMAT),
                "advantage": None,
                "ci95": None,
                "mean": None,
            }
            evaluation = _load_json(child / "eval.json")
            checkpoints = evaluation.get("checkpoints") or []
            if checkpoints:
                report = checkpoints[0].get("report") or {}
                entry["advantage"] = _as_float(report.get("advantage"))
                entry["ci95"] = _as_float(report.get("advantage_ci95"))
                entry["mean"] = _as_float(report.get("mean_placement"))
            snapshots.append(entry)

    active = metrics.is_file() and (now.timestamp() - metrics.stat().st_mtime) < RUN_ACTIVE_SECONDS
    finished = any("训练完成" in raw for raw in lines)
    if not metrics.is_file():
        status = "not_started"
    elif finished and not active:
        status = "completed"
    elif active:
        status = "running"
    else:
        status = "stopped"

    latest = updates[-1] if updates else None
    latest_row: dict[str, Any] = {
        "update": latest["index"] if latest else None,
        "round": last_round,
        "games": latest["games"] if latest else None,
        "placement": latest["placement"] if latest else None,
        "policy_loss": latest["policy_loss"] if latest else None,
        "value_loss": latest["value_loss"] if latest else None,
        "entropy": _as_float(last_batch.get("entropy")) if last_batch else None,
        "grad_norm": _as_float(last_batch.get("grad_norm")) if last_batch else None,
        "lr": _as_float(last_batch.get("lr")) if last_batch else None,
        "rank_advantage": _as_float(last_batch.get("rank_advantage")) if last_batch else None,
        "decision_count": _as_float(last_batch.get("decision_count")) if last_batch else None,
    }
    if latest_row["entropy"] is None and latest:
        latest_row["entropy"] = latest["entropy"]

    # manifest.json 在训练结束时才写；运行中从日志里取势函数口径。
    shaping = manifest.get("shaping")
    if not shaping:
        for raw in lines:
            match = re.search(r"势函数：(\S+)", raw)
            if match:
                shaping = match.group(1)
                break

    run_id = run_dir.name if run_dir.name != "full-game" else run_dir.parent.name
    return {
        "schema": 1,
        "kind": "train-run",
        "run_id": run_id,
        "branch": _branch(root),
        "generated_at": now.strftime(TIME_FORMAT),
        "status": status,
        "run_dir": _display(run_dir, root),
        "log": _display(log_path, root) if log_path is not None and log_path.is_file() else None,
        "episodes_done": latest["games"] if latest else 0,
        "episodes_target": manifest.get("episodes") or _full_game_total(lines),
        "updates": len(updates),
        "rounds": last_round,
        "skipped_updates": skipped_updates,
        "series": series,
        "latest": latest_row,
        "snapshots": snapshots,
        "manifest": {
            "shaping": shaping,
            "objective": manifest.get("objective"),
            "lr": _as_float(manifest.get("lr")),
            "entropy": _as_float(manifest.get("entropy")),
            "grad_clip": _as_float(manifest.get("grad_clip")),
            "recruit_mix": _as_float(manifest.get("recruit_mix")),
            "league_size": manifest.get("league_size"),
            "snapshot_every": manifest.get("snapshot_every"),
            "episodes": manifest.get("episodes"),
            "seed": manifest.get("seed"),
            "obs_dim": manifest.get("obs_dim"),
        },
    }


def _num(value: float | None, digits: int) -> str:
    return "—" if value is None else f"{value:.{digits}f}"


def _render_markdown(data: dict[str, Any]) -> str:
    out: list[str] = []
    out.append(f"# AI 训练链进度：{data['run_id']}")
    out.append("")
    out.append("| 项 | 值 |")
    out.append("| --- | --- |")
    out.append(f"| 分支 | {data['branch']} |")
    out.append(f"| 状态 | {STATUS_TEXT.get(data['status'], data['status'])} |")
    out.append(f"| 生成时间 | {data['generated_at']} |")
    out.append(f"| 已用时长 | {_fmt_duration(data['elapsed_seconds'])} |")
    out.append(f"| 产物目录 | {data['run_dir']} |")
    out.append(f"| 日志 | {data['log']} |")
    out.append("")

    if data["stages"]:
        out.append("## 阶段时间线")
        out.append("")
        out.append("| 阶段 | 开始 | 结束 | 耗时 | 状态 | 摘要 |")
        out.append("| --- | --- | --- | --- | --- | --- |")
        for stage in data["stages"]:
            out.append(
                f"| {stage['name']} | {stage['start']} | {stage['end'] or '—'} | "
                f"{_fmt_duration(stage['duration_seconds'])} | "
                f"{STAGE_STATUS_TEXT.get(stage['status'], stage['status'])} | {stage['summary']} |"
            )
        out.append("")

    out.append("## 关键指标")
    out.append("")

    board = data.get("board_value")
    if board:
        out.append("### 棋盘估值")
        out.append("")
        out.append(f"- brier {_num(board['brier'], 4)}、ECE {_num(board['ece'], 4)}")
        if board["train_pairs"] is not None and board["held_out_pairs"] is not None:
            out.append(
                f"- 训练 {board['train_pairs']:,} 对、留出 {board['held_out_pairs']:,} 对"
            )
        if board["early_stopped"]:
            out.append(f"- 早停于第 {board['best_step']} 步（上限 {board['steps']} 步）")
        elif board["steps"] is not None:
            out.append(f"- 跑满 {board['steps']} 步（未触发早停）")
        out.append("")

    bc = data.get("behavior_cloning")
    if bc:
        out.append("### 行为克隆")
        out.append("")
        out.append(f"- 验证集 top1：{_num(bc['top1'], 4)}")
        out.append(f"- 验证集 kind：{_num(bc['kind'], 4)}")
        if bc["random_baseline"]:
            text = f"- 随机基线：{bc['random_baseline']:.4f}"
            if bc["top1"] is not None:
                text += f"（top1 为基线 {bc['top1'] / bc['random_baseline']:.1f} 倍）"
            out.append(text)
        if bc["early_stopped"]:
            out.append(f"- 早停于第 {bc['epochs']} 轮，best epoch {bc['best_epoch']}")
        out.append(f"- 门槛：{bc['gate']}")
        out.append("")

    recruit = data.get("recruit")
    if recruit:
        out.append("### 单座位构筑")
        out.append("")
        if recruit["episodes"] is not None:
            out.append(f"- 训练局数：{recruit['episodes']} 局")
        if recruit["updates"] is not None:
            out.append(f"- 更新次数：{recruit['updates']}（跳过 {recruit['skipped']}）")
        if recruit["mean_return"] is not None:
            out.append(f"- 平均回报：{recruit['mean_return']:.3f}")
        if recruit["win_rate"] is not None:
            text = f"- 200 局评测胜率：{recruit['win_rate']:.3f}"
            if recruit["margin"] is not None:
                text += f"、均差 {recruit['margin']:+.3f}"
            out.append(text)
        out.append("")

    full = data.get("full_game")
    if full and full["games"] is not None:
        out.append("### 八人完整对局进度")
        out.append("")
        if full["total"]:
            out.append(
                f"- 已跑：**{full['games']} / {full['total']} 局**"
                f"（{full['progress'] * 100:.1f}%）"
            )
        else:
            out.append(f"- 已跑：**{full['games']} 局**（未从日志解析到总局数）")
        out.append(f"- 已用：{_fmt_duration(full['elapsed_seconds'])}")
        if full["rate_per_minute"] is not None and full["eta"]:
            out.append(f"- 速度：{full['rate_per_minute']:.1f} 局/分钟")
            out.append(f"- 预计完成：**{full['eta']}**")
        last = full["last_update"]
        if last:
            out.append(
                f"- 最近更新 #{last['index']}：名次 {last['placement']:.2f}、"
                f"策略损失 {last['policy_loss']:+.4f}、价值损失 {last['value_loss']:.4f}、"
                f"熵 {last['entropy']:.3f}、clip {last['clip']:.2f}"
            )
        if full["skipped_updates"]:
            out.append(f"- 最近一轮：跳过更新 {full['skipped_updates']} 次")
        if full["snapshots"] is not None:
            out.append(f"- 中途快照：{full['snapshots']} 份")
        out.append("")

    final_eval = data.get("final_eval")
    if final_eval:
        out.append("### 最终评测")
        out.append("")
        out.append(f"- 检查点：{final_eval['checkpoint']}")
        out.append(
            f"- 锚点 {final_eval['anchor']}：名次 {_num(final_eval['mean'], 2)}、"
            f"优势 {final_eval['advantage']:+.3f} ±{_num(final_eval['ci95'], 3)}、"
            f"胜/负 {final_eval['wins']}/{final_eval['losses']}、{final_eval['games']} 局"
        )
        acceptance = data.get("acceptance")
        if acceptance:
            verdict = "通过" if acceptance["passed"] else "未达标"
            out.append(
                f"- 验收对照（优势 ≥ {acceptance['threshold']} 且 95% CI 不跨 0）：{verdict}"
            )
        out.append("")

    snapshot_eval = data.get("snapshot_eval")
    if snapshot_eval:
        out.append("### 快照评选")
        out.append("")
        out.append(f"- 最佳快照：{snapshot_eval['checkpoint']}")
        out.append(
            f"- 锚点 {snapshot_eval['anchor']}：名次 {_num(snapshot_eval['mean'], 2)}、"
            f"优势 {snapshot_eval['advantage']:+.3f} ±{_num(snapshot_eval['ci95'], 3)}"
        )
        out.append("")

    out.append("## 产物")
    out.append("")
    out.append("| 产物 | 状态 |")
    out.append("| --- | --- |")
    for artifact in data["artifacts"]:
        if not artifact["exists"]:
            out.append(f"| {artifact['name']} | 缺失 |")
            continue
        size = _fmt_size(artifact["size_bytes"] or 0)
        if artifact["count"]:
            out.append(f"| {artifact['name']} | 存在（{artifact['count']} 个，{size}） |")
        else:
            out.append(f"| {artifact['name']} | 存在（{size}） |")
    out.append("")
    return "\n".join(out) + "\n"


def _write_outputs(
    root: Path,
    run_id: str,
    data: dict[str, Any],
    out_dir: Path,
    want_markdown: bool,
    prefix: str = "ai-chain-progress",
) -> tuple[Path, Path, Path | None]:
    out_dir.mkdir(parents=True, exist_ok=True)
    # 页面用相对路径加载 echarts；复制到页面同目录，离线也能打开。
    vendor_dir = out_dir / "vendor"
    vendor_dir.mkdir(parents=True, exist_ok=True)
    vendor_target = vendor_dir / ECHARTS.name
    if ECHARTS.is_file() and (
        not vendor_target.is_file()
        or vendor_target.stat().st_size != ECHARTS.stat().st_size
    ):
        vendor_target.write_bytes(ECHARTS.read_bytes())
    json_path = out_dir / f"{prefix}-{run_id}.json"
    json_path.write_text(
        json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    template = TEMPLATE.read_text(encoding="utf-8")
    html_path = out_dir / f"{prefix}-{run_id}.html"
    html_path.write_text(
        template.replace("__RUN_ID__", run_id).replace("__PREFIX__", prefix),
        encoding="utf-8",
    )
    md_path = None
    if want_markdown:
        md_path = out_dir / f"{prefix}-{run_id}.md"
        md_path.write_text(_render_markdown(data), encoding="utf-8")
    return json_path, html_path, md_path


def _serve(
    directory: Path,
    page: str,
    port: int,
    no_open: bool,
    prefix: str = "ai-chain-progress",
    regenerate: Callable[[], None] | None = None,
) -> int:
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(directory))
    try:
        server = http.server.ThreadingHTTPServer(("127.0.0.1", port), handler)
    except OSError as error:
        print(f"无法监听 127.0.0.1:{port}：{error}", file=sys.stderr)
        return 1
    url = f"http://127.0.0.1:{server.server_port}/{page}"
    print(f"打开：{url}")
    print(f"数据：http://127.0.0.1:{server.server_port}/{prefix}-*.json（页面每 {REFRESH_SECONDS} 秒刷新）")
    if regenerate is not None:
        print(f"采集：每 {REFRESH_SECONDS} 秒重新采集并改写 JSON，直到 Ctrl-C")

        def loop() -> None:
            while True:
                time.sleep(REFRESH_SECONDS)
                try:
                    regenerate()
                except Exception as error:  # noqa: BLE001 - 采集失败不能让服务退出
                    print(f"采集失败：{error}", file=sys.stderr)

        threading.Thread(target=loop, daemon=True).start()
    if not no_open:
        webbrowser.open(url)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="生成 AI 训练链进度报告（JSON / HTML / Markdown）")
    parser.add_argument("--run-id", default="", help="训练 RUN_ID；缺省取最新非 sweep 目录")
    parser.add_argument(
        "--run-dir",
        type=Path,
        default=None,
        help="单次训练目录（含 run/metrics.jsonl）；给出时直接看该 run，不读全链日志",
    )
    parser.add_argument(
        "--log",
        type=Path,
        default=None,
        help="--run-dir 时可选：该次训练的输出日志，用于解析每次更新的名次与损失",
    )
    parser.add_argument("--root", type=Path, default=ROOT, help="仓库根目录")
    parser.add_argument("--out-dir", type=Path, default=None, help="输出目录")
    parser.add_argument("--md", action="store_true", help="同时生成 Markdown 报告")
    parser.add_argument("--serve", action="store_true", help="生成后用 HTTP 服务提供页面")
    parser.add_argument("--port", type=int, default=8765, help="--serve 端口（0 表示随机）")
    parser.add_argument("--no-open", action="store_true", help="--serve 时不自动打开浏览器")
    args = parser.parse_args(argv)

    root = args.root.resolve()
    branch = _branch(root)

    if args.run_dir is not None:
        run_dir = args.run_dir.resolve()
        if not (run_dir / "run").is_dir():
            print(f"不是训练目录（缺少 run/）：{run_dir}", file=sys.stderr)
            return 2
        run_log = args.log.resolve() if args.log else None
        data = _collect_run(root, run_dir, run_log)
        out_dir = args.out_dir or (root / "output" / "logs" / branch)
        json_path, html_path, md_path = _write_outputs(
            root, data["run_id"], data, out_dir, False, prefix="ai-run-progress"
        )
        print(f"JSON：{json_path}")
        print(f"页面：{html_path}")
        if md_path is not None:
            print(f"Markdown：{md_path}")
        if args.serve:

            def regenerate() -> None:
                fresh = _collect_run(root, run_dir, run_log)
                _write_outputs(root, fresh["run_id"], fresh, out_dir, False, prefix="ai-run-progress")

            return _serve(
                out_dir,
                html_path.name,
                args.port,
                args.no_open,
                prefix="ai-run-progress",
                regenerate=regenerate,
            )
        return 0

    runs_root = root / "output" / "ai-runs" / branch
    run_id = args.run_id or _latest_run(runs_root)
    if not run_id:
        print(f"没有找到训练产物目录：{runs_root}", file=sys.stderr)
        return 2

    run_dir = runs_root / run_id
    log = root / "output" / "logs" / branch / f"ai-all-{run_id}.log"
    if not log.is_file():
        print(f"没有找到训练日志：{log}", file=sys.stderr)
        return 2

    out_dir = args.out_dir or (root / "output" / "logs" / branch)
    data = _collect(root, run_id, branch, log, run_dir)
    json_path, html_path, md_path = _write_outputs(root, run_id, data, out_dir, args.md)
    print(f"JSON：{json_path}")
    print(f"页面：{html_path}")
    if md_path is not None:
        print(f"Markdown：{md_path}")

    if args.serve:

        def regenerate_chain() -> None:
            fresh = _collect(root, run_id, branch, log, run_dir)
            _write_outputs(root, run_id, fresh, out_dir, args.md)

        return _serve(
            out_dir,
            html_path.name,
            args.port,
            args.no_open,
            regenerate=regenerate_chain,
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
