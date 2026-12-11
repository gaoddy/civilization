#!/usr/bin/env python3
"""AI 训练链进度报告。

读取 ``output/logs/<分支>/ai-all-<RUN_ID>.log`` 与
``output/ai-runs/<分支>/<RUN_ID>/`` 下的阶段产物，生成一份 Markdown 进度报告。
与 ``make ai-report``（``train/report.py``，只在全链结束后汇总 run）不同，
本脚本面向运行中的训练链：阶段时间线、关键指标、完整对局进度与预计完成时间。

用法::

    python3 scripts/ai_chain_report.py
    python3 scripts/ai_chain_report.py --run-id s14-2026-12-11
    python3 scripts/ai_chain_report.py --root /path/to/Civilization --out /tmp/progress.md

``--run-id`` 缺省取 ``output/ai-runs/<分支>/`` 下最新的非 ``sweep-`` 目录；
``--out`` 缺省 ``output/logs/<分支>/ai-chain-progress-<RUN_ID>.md``。
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from dataclasses import dataclass
from datetime import datetime, timedelta
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]

TIME_FORMAT = "%Y-%m-%d %H:%M:%S"
MISSING = "缺失"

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
        return "进行中"
    if chain_end is not None and stage.end == chain_end and exit_code not in (None, 0):
        return "失败"
    return "完成"


def _full_game_start(lines: list[str]) -> int | None:
    for index, raw in enumerate(lines):
        match = STAGE_RE.match(raw.rstrip())
        if match and match.group(1).strip() == "八人完整对局":
            return index
    return None


def _full_game_updates(lines: list[str]) -> list[Update]:
    start = _full_game_start(lines)
    if start is None:
        return []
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


def _as_float(value: Any) -> float | None:
    try:
        return float(value)
    except (TypeError, ValueError):
        return None


def _stage_summary(name: str, lines: list[str], data: dict[str, Any]) -> str:
    if name == "棋盘对":
        pairs = data.get("pairs")
        return f"{pairs:,} 对" if isinstance(pairs, int) else "—"
    if name == "棋盘估值":
        board = data.get("board")
        if not board:
            return MISSING
        brier = _as_float(board.get("brier"))
        ece = _as_float(board.get("ece"))
        best_step = board.get("best_step")
        parts = []
        if brier is not None:
            parts.append(f"brier {brier:.4f}")
        if ece is not None:
            parts.append(f"ECE {ece:.4f}")
        if board.get("early_stopped") and best_step is not None:
            parts.append(f"早停于第 {best_step} 步")
        return " · ".join(parts) if parts else MISSING
    if name == "教师演示":
        demo = data.get("demo")
        return f"{demo[0]} 个分片、共 {demo[1]} 局" if demo else MISSING
    if name == "行为克隆":
        bc = data.get("bc")
        if not bc:
            return MISSING
        top1 = _as_float(bc.get("validation_top1_accuracy"))
        kind = _as_float(bc.get("validation_kind_accuracy"))
        parts = []
        if top1 is not None:
            parts.append(f"top1 {top1:.4f}")
        if kind is not None:
            parts.append(f"kind {kind:.4f}")
        return " · ".join(parts) if parts else MISSING
    if name == "行为克隆门槛":
        return _gate_text(data.get("bc") or {}, lines)
    if name == "单座位构筑":
        recruit = data.get("recruit")
        if not recruit:
            return MISSING
        win_rate = _as_float(recruit.get("win_rate"))
        return f"胜率 {win_rate:.3f}" if win_rate is not None else MISSING
    if name == "八人完整对局":
        games, total = data.get("games"), data.get("total")
        if games is None:
            return MISSING
        return f"局 {games}/{total}" if total else f"局 {games}"
    if name == "最终评测":
        row = data.get("best_eval")
        if not row:
            return MISSING
        _path, anchor = row
        advantage = _as_float(anchor.get("advantage"))
        ci = _as_float(anchor.get("advantage_ci95"))
        if advantage is None:
            return MISSING
        return f"{anchor.get('anchor')} 优势 {advantage:+.3f} ±{ci:.3f}" if ci is not None else f"{anchor.get('anchor')} 优势 {advantage:+.3f}"
    if name == "快照评选":
        row = data.get("snapshot_best")
        if row:
            return _display(Path(row[0]), data["root"])
        best = data.get("best_path")
        return _display(best, data["root"]) if best else MISSING
    if name == "报告":
        report = data.get("report")
        return _display(report, data["root"]) if report else MISSING
    return "—"


def _collect(root: Path, run_dir: Path, lines: list[str]) -> dict[str, Any]:
    board = _load_json(run_dir / "board-value" / "board-value.json")
    bc = _load_json(run_dir / "behavior-cloning" / "behavior-cloning.json")
    recruit_eval = _load_json(run_dir / "recruit" / "eval.json")
    recruit_manifest = _load_json(run_dir / "recruit" / "manifest.json")
    updates = _full_game_updates(lines)
    total = _full_game_total(lines)
    games = updates[-1].games if updates else None

    demo_match = None
    for raw in lines:
        match = DEMO_RE.search(raw)
        if match:
            demo_match = (int(match.group(1)), int(match.group(2)))

    recruit_line = None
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

    recruit = dict(recruit_manifest)
    recruit.update(recruit_eval)
    if recruit_line:
        recruit.update(recruit_line)

    full_game = run_dir / "full-game"
    eval_summary = _load_json(full_game / "eval.json")
    best_eval = _best_eval_row(eval_summary)
    snapshot_eval = _load_json(full_game / "snapshots" / "eval.json")
    snapshot_best = _best_eval_row(snapshot_eval)
    best_path = full_game / "best" / "deploy.safetensors"
    report = run_dir / "report.md"

    return {
        "root": root,
        "board": board,
        "pairs": (board.get("train_pairs") or 0) + (board.get("held_out_pairs") or 0)
        if board
        else None,
        "bc": bc,
        "recruit": recruit,
        "demo": demo_match,
        "updates": updates,
        "games": games,
        "total": total,
        "eval": eval_summary,
        "best_eval": best_eval,
        "snapshot_eval": snapshot_eval,
        "snapshot_best": snapshot_best,
        "best_path": best_path if best_path.exists() else None,
        "report": report if report.exists() else None,
        "metrics_tail": _read_metrics_tail(full_game / "run" / "metrics.jsonl"),
    }


def _full_game_section(data: dict[str, Any], stages: list[Stage], now: datetime) -> list[str]:
    lines: list[str] = []
    games, total = data.get("games"), data.get("total")
    stage = next((item for item in stages if item.name == "八人完整对局"), None)
    if games is None or stage is None:
        return lines
    lines.append("### 八人完整对局进度")
    lines.append("")
    if total:
        percent = games / total * 100.0
        lines.append(f"- 已跑：**{games} / {total} 局**（{percent:.1f}%）")
    else:
        lines.append(f"- 已跑：**{games} 局**（未从日志解析到总局数）")
    in_progress = stage.end is None
    end = stage.end or now
    elapsed = (end - stage.start).total_seconds()
    lines.append(f"- 已用：{_fmt_duration(elapsed)}")
    # 阶段已结束时不再外推：完成态的总局数、速率与 ETA 没有意义。
    if in_progress and games > 0 and elapsed > 0 and total and total > games:
        rate = games / (elapsed / 60.0)
        remaining = (total - games) / rate * 60.0
        eta = end + timedelta(seconds=remaining)
        lines.append(f"- 速度：{rate:.1f} 局/分钟")
        lines.append(
            f"- 预计完成：**{eta.strftime(TIME_FORMAT)}**（约 {_fmt_duration(remaining)} 后）"
        )
    last: Update | None = data["updates"][-1] if data.get("updates") else None
    if last is not None:
        lines.append(
            f"- 最近更新 #{last.index}：名次 {last.placement:.2f}、策略损失 {last.policy_loss:+.4f}、"
            f"价值损失 {last.value_loss:.4f}、熵 {last.entropy:.3f}、clip {last.clip:.2f}"
        )
    tail = data.get("metrics_tail") or {}
    if tail:
        skipped = tail.get("skipped_updates")
        if skipped:
            lines.append(f"- 最近一轮：跳过更新 {skipped} 次")
    snapshots = data.get("snapshots")
    if snapshots is not None:
        lines.append(f"- 中途快照：{snapshots} 份")
    lines.append("")
    return lines


def _report_body(root: Path, run_id: str, branch: str, log: Path, run_dir: Path) -> str:
    text = log.read_text(encoding="utf-8", errors="replace")
    lines = text.splitlines()
    stages, chain_end, exit_code = _parse_stages(lines)
    now = datetime.now()

    data = _collect(root, run_dir, lines)
    snapshots_dir = run_dir / "full-game" / "snapshots"
    data["snapshots"] = (
        len([path for path in snapshots_dir.glob("*") if path.is_dir()])
        if snapshots_dir.is_dir()
        else None
    )

    if (run_dir / "chain.done").exists():
        status = "完成"
    elif (run_dir / "chain.failed").exists():
        status = "失败"
    elif stages:
        status = "运行中"
    else:
        status = "未开始"

    start = stages[0].start if stages else None
    end = chain_end or now
    elapsed = _fmt_duration((end - start).total_seconds()) if start else MISSING

    out: list[str] = []
    out.append(f"# AI 训练链进度：{run_id}")
    out.append("")
    out.append("| 项 | 值 |")
    out.append("| --- | --- |")
    out.append(f"| 分支 | {branch} |")
    out.append(f"| 状态 | {status} |")
    out.append(f"| 生成时间 | {now.strftime(TIME_FORMAT)} |")
    out.append(f"| 已用时长 | {elapsed} |")
    out.append(f"| 产物目录 | {_display(run_dir, root)} |")
    out.append(f"| 日志 | {_display(log, root)} |")
    out.append("")

    if stages:
        out.append("## 阶段时间线")
        out.append("")
        out.append("| 阶段 | 开始 | 结束 | 耗时 | 状态 | 摘要 |")
        out.append("| --- | --- | --- | --- | --- | --- |")
        for stage in stages:
            stage_end = stage.end or now
            summary = _stage_summary(stage.name, lines, data)
            out.append(
                f"| {stage.name} | {stage.start.strftime(TIME_FORMAT)} | "
                f"{stage.end.strftime(TIME_FORMAT) if stage.end else '—'} | "
                f"{_fmt_duration((stage_end - stage.start).total_seconds())} | "
                f"{_stage_status(stage, chain_end, exit_code)} | {summary} |"
            )
        out.append("")

    out.append("## 关键指标")
    out.append("")

    board = data.get("board") or {}
    if board:
        out.append("### 棋盘估值")
        out.append("")
        out.append(
            f"- brier {_as_float(board.get('brier')):.4f}、ECE {_as_float(board.get('ece')):.4f}"
        )
        train_pairs = board.get("train_pairs")
        held_out = board.get("held_out_pairs")
        if train_pairs is not None and held_out is not None:
            out.append(f"- 训练 {train_pairs:,} 对、留出 {held_out:,} 对")
        steps = board.get("steps")
        best_step = board.get("best_step")
        if board.get("early_stopped"):
            out.append(f"- 早停于第 {best_step} 步（上限 {steps} 步）")
        elif steps is not None:
            out.append(f"- 跑满 {steps} 步（未触发早停）")
        out.append("")

    bc = data.get("bc") or {}
    if bc:
        out.append("### 行为克隆")
        out.append("")
        top1 = _as_float(bc.get("validation_top1_accuracy"))
        kind = _as_float(bc.get("validation_kind_accuracy"))
        baseline = _as_float(bc.get("validation_random_baseline"))
        if top1 is not None:
            out.append(f"- 验证集 top1：{top1:.4f}")
        if kind is not None:
            out.append(f"- 验证集 kind：{kind:.4f}")
        if baseline:
            out.append(f"- 随机基线：{baseline:.4f}（top1 为基线 {top1 / baseline:.1f} 倍）" if top1 else f"- 随机基线：{baseline:.4f}")
        if bc.get("early_stopped"):
            out.append(
                f"- 早停于第 {bc.get('epochs')} 轮，best epoch {bc.get('best_epoch')}"
            )
        out.append(f"- 门槛：{_gate_text(bc, lines)}")
        out.append("")

    recruit = data.get("recruit") or {}
    if recruit:
        out.append("### 单座位构筑")
        out.append("")
        if recruit.get("episodes") is not None:
            out.append(f"- 训练局数：{recruit.get('episodes')} 局")
        if recruit.get("updates") is not None:
            out.append(f"- 更新次数：{recruit.get('updates')}（跳过 {recruit.get('skipped', 0)}）")
        mean_return = _as_float(recruit.get("mean_return"))
        if mean_return is not None:
            out.append(f"- 平均回报：{mean_return:.3f}")
        win_rate = _as_float(recruit.get("win_rate"))
        margin = _as_float(recruit.get("margin"))
        if win_rate is not None:
            text = f"- 200 局评测胜率：{win_rate:.3f}"
            if margin is not None:
                text += f"、均差 {margin:+.3f}"
            out.append(text)
        out.append("")

    out.extend(_full_game_section(data, stages, now))

    best_eval = data.get("best_eval")
    if best_eval:
        path, anchor = best_eval
        out.append("### 最终评测")
        out.append("")
        out.append(f"- 检查点：{path}")
        out.append(
            f"- 锚点 {anchor.get('anchor')}：名次 {_as_float(anchor.get('mean')):.2f}、"
            f"优势 {_as_float(anchor.get('advantage')):+.3f} ±{_as_float(anchor.get('advantage_ci95')):.3f}、"
            f"胜/负 {anchor.get('wins')}/{anchor.get('losses')}、{anchor.get('games')} 局"
        )
        advantage = _as_float(anchor.get("advantage"))
        ci = _as_float(anchor.get("advantage_ci95"))
        if advantage is not None and ci is not None:
            passed = advantage >= 0.3 and advantage - ci > 0
            out.append(f"- 验收对照（优势 ≥ 0.3 且 95% CI 不跨 0）：{'通过' if passed else '未达标'}")
        out.append("")

    snapshot_best = data.get("snapshot_best")
    if snapshot_best:
        path, anchor = snapshot_best
        out.append("### 快照评选")
        out.append("")
        out.append(f"- 最佳快照：{path}")
        out.append(
            f"- 锚点 {anchor.get('anchor')}：名次 {_as_float(anchor.get('mean')):.2f}、"
            f"优势 {_as_float(anchor.get('advantage')):+.3f} ±{_as_float(anchor.get('advantage_ci95')):.3f}"
        )
        out.append("")

    out.append("## 产物")
    out.append("")
    out.append("| 产物 | 状态 |")
    out.append("| --- | --- |")
    artifacts: tuple[tuple[str, Path], ...] = (
        ("board-value/pairs.jsonl", run_dir / "board-value" / "pairs.jsonl"),
        ("board-value/obs.bin", run_dir / "board-value" / "obs.bin"),
        ("board-value/deploy.safetensors", run_dir / "board-value" / "deploy.safetensors"),
        ("behavior-cloning/deploy.safetensors", run_dir / "behavior-cloning" / "deploy.safetensors"),
        ("recruit/deploy.safetensors", run_dir / "recruit" / "deploy.safetensors"),
        ("full-game/deploy.safetensors", run_dir / "full-game" / "deploy.safetensors"),
        ("full-game/best/deploy.safetensors", run_dir / "full-game" / "best" / "deploy.safetensors"),
        ("report.md", run_dir / "report.md"),
    )
    demos = sorted(run_dir.glob("demos-*.bin"))
    if demos:
        total_size = sum(path.stat().st_size for path in demos)
        out.append(f"| demos-*.bin | 存在（{len(demos)} 个，{_fmt_size(total_size)}） |")
    else:
        out.append("| demos-*.bin | 缺失 |")
    for label, path in artifacts:
        if path.exists():
            out.append(f"| {label} | 存在（{_fmt_size(path.stat().st_size)}） |")
        else:
            out.append(f"| {label} | 缺失 |")
    out.append("")
    return "\n".join(out) + "\n"


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="生成 AI 训练链进度报告（Markdown）")
    parser.add_argument("--run-id", default="", help="训练 RUN_ID；缺省取最新非 sweep 目录")
    parser.add_argument("--root", type=Path, default=ROOT, help="仓库根目录")
    parser.add_argument("--out", type=Path, default=None, help="报告输出路径")
    args = parser.parse_args(argv)

    root = args.root.resolve()
    branch = _branch(root)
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

    out = args.out or (root / "output" / "logs" / branch / f"ai-chain-progress-{run_id}.md")
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(_report_body(root, run_id, branch, log, run_dir), encoding="utf-8")
    print(f"报告：{out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
