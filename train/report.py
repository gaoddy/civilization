"""训练 run 汇总报告：只读各阶段产物、生成一份 markdown。

读取 `<run>/board-value`、`<run>/behavior-cloning`、`<run>/recruit`、
`<run>/full-game` 下的
`manifest.json`(行为克隆阶段为 `behavior-cloning.json`)、`recruit/eval.json`、
`full-game/eval.json` 与
`full-game/run/metrics.jsonl`, 原样汇总; 不重算评测口径、不改写任何产物。
"""

from __future__ import annotations

import argparse
import json
from collections.abc import Sequence
from pathlib import Path
from typing import Any, cast

MISSING = "缺失"

#: 阶段目录、标题与按优先级识别的汇总文件。
STAGES: tuple[tuple[str, str, tuple[str, ...]], ...] = (
    # board-value.json 记录实际步数与早停信息; manifest 的 steps 是上限。
    ("board-value", "棋盘估值监督训练", ("board-value.json", "manifest.json")),
    ("behavior-cloning", "行为克隆", ("behavior-cloning.json", "manifest.json")),
    ("recruit", "单座位构筑训练", ("manifest.json", "eval.json")),
    ("full-game", "八人完整对局训练", ("manifest.json",)),
)

#: 训练链的输入产物, 仅报告存在性。
INPUTS: tuple[tuple[str, str], ...] = (
    ("board-value/pairs.jsonl", "棋盘对"),
    ("board-value/obs.bin", "棋盘观测"),
    ("demos-*.bin", "教师演示"),
)

#: 锚点明细的列; 字段缺失时原样写「缺失」。
ANCHOR_FIELDS: tuple[str, ...] = (
    "anchor",
    "mean",
    "advantage",
    "advantage_ci95",
    "wins",
    "losses",
    "games",
    "truncated",
)


def _load_json(path: Path) -> dict[str, Any] | None:
    """读取 JSON 对象; 文件不存在或不是合法对象时返回 `None`。"""
    try:
        text = path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return None
    try:
        parsed = json.loads(text)
    except json.JSONDecodeError:
        return None
    return cast(dict[str, Any], parsed) if isinstance(parsed, dict) else None


def _read_rows(path: Path) -> tuple[list[dict[str, Any]], int]:
    """读取 JSONL; 返回对象行与坏行数, 坏行不阻断报告。"""
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return [], 0
    rows: list[dict[str, Any]] = []
    malformed = 0
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped:
            continue
        try:
            parsed = json.loads(stripped)
        except json.JSONDecodeError:
            malformed += 1
            continue
        if isinstance(parsed, dict):
            rows.append(cast(dict[str, Any], parsed))
        else:
            malformed += 1
    return rows, malformed


def _as_dict(value: object) -> dict[str, Any]:
    return cast(dict[str, Any], value) if isinstance(value, dict) else {}


def _cell(value: object) -> str:
    """表格单元：字符串原样, 其余按 JSON 字面量展示(数字不重算)。"""
    if isinstance(value, str):
        return value.replace("|", "\\|")
    return json.dumps(value, ensure_ascii=False).replace("|", "\\|")


def _table(headers: Sequence[str], rows: Sequence[Sequence[object]]) -> list[str]:
    lines = [
        "| " + " | ".join(headers) + " |",
        "| " + " | ".join("---" for _ in headers) + " |",
    ]
    for row in rows:
        lines.append("| " + " | ".join(_cell(value) for value in row) + " |")
    return lines


def _missing(message: str) -> list[str]:
    return [f"- 状态：{MISSING}({message})", ""]


#: 消融开关的记录来源, 按优先级列出; 多来源不一致时逐个列出。
ABLATION_SOURCES: tuple[str, ...] = (
    "full-game/manifest.json",
    "recruit/manifest.json",
    "full-game/eval.json",
)


def _ablation_state(value: object) -> str:
    """单个来源的消融状态; 非布尔值明确写「未记录/无法判定」。"""
    if isinstance(value, bool):
        return "开启" if value else "关闭"
    return "未记录/无法判定"


def _ablation_label(run: Path) -> str:
    """汇总 manifest / eval 里的 `ablate_features`。

    无来源写「未记录」; 各来源一致时写单一状态; 不一致时列出每个来源的值,
    不静默取第一个。
    """
    recorded: list[tuple[str, object]] = []
    for relative in ABLATION_SOURCES:
        summary = _load_json(run / relative)
        if summary is not None and "ablate_features" in summary:
            recorded.append((relative, summary["ablate_features"]))
    if not recorded:
        return "未记录"
    states = {_ablation_state(value) for _, value in recorded}
    if len(states) == 1:
        return next(iter(states))
    detail = "; ".join(
        f"{relative}={_ablation_state(value)}" for relative, value in recorded
    )
    return f"不一致: {detail}"


def _input_section(run: Path) -> list[str]:
    rows: list[list[object]] = []
    for pattern, label in INPUTS:
        matches = sorted(run.glob(pattern))
        if not matches:
            status = MISSING
        elif len(matches) == 1:
            status = "存在"
        else:
            status = f"存在, 共 {len(matches)} 片"
        rows.append([f"`{pattern}`", label, status])
    return ["## 输入产物", "", *_table(("路径", "说明", "状态"), rows), ""]


def _stage_section(run: Path, stage: str, title: str, names: Sequence[str]) -> list[str]:
    lines = [f"## {title}(`{stage}/`)", ""]
    found = False
    for name in names:
        relative = f"{stage}/{name}"
        summary = _load_json(run / stage / name)
        if summary is None:
            if (run / stage / name).is_file():
                lines.extend(_missing(f"`{relative}` 不是合法 JSON 对象"))
                found = True
            continue
        lines.extend(
            [
                f"### `{relative}`",
                "",
                "```json",
                json.dumps(summary, ensure_ascii=False, indent=2),
                "```",
                "",
            ]
        )
        found = True
    if not found:
        lines.extend(_missing(f"未找到 {' / '.join(names)}"))
    return lines


def _anchor_section(checkpoints: Sequence[object], best: object) -> list[str]:
    chosen = next(
        (item for item in checkpoints if _as_dict(item).get("path") == best),
        checkpoints[0],
    )
    report = _as_dict(_as_dict(chosen).get("report"))
    anchors = report.get("anchors")
    if not isinstance(anchors, list) or not anchors:
        return _missing("`full-game/eval.json` 没有锚点明细")
    rows: list[list[object]] = [
        [_as_dict(anchor).get(field, MISSING) for field in ANCHOR_FIELDS] for anchor in anchors
    ]
    path = _cell(_as_dict(chosen).get("path", MISSING))
    return [f"### 锚点明细(`{path}`)", "", *_table(ANCHOR_FIELDS, rows), ""]


def _eval_section(run: Path) -> list[str]:
    lines = ["## 多锚点评测", ""]
    summary = _load_json(run / "full-game" / "eval.json")
    if summary is None:
        return [*lines, *_missing("未找到 `full-game/eval.json`")]
    for key in ("strategy_version", "seeds", "seed_base", "learner_seats", "anchors", "best"):
        if key in summary:
            lines.append(f"- {key}：{_cell(summary[key])}")
    lines.append("")
    checkpoints = summary.get("checkpoints")
    if not isinstance(checkpoints, list) or not checkpoints:
        return [*lines, *_missing("`full-game/eval.json` 没有检查点记录")]
    for entry in checkpoints:
        item = _as_dict(entry)
        path = _cell(item.get("path", MISSING))
        report = _as_dict(item.get("report"))
        lines.extend(
            [
                f"### 检查点 `{path}`",
                "",
                "```json",
                json.dumps(report, ensure_ascii=False, indent=2),
                "```",
                "",
            ]
        )
    lines.extend(_anchor_section(checkpoints, summary.get("best")))
    return lines


def _metrics_section(run: Path) -> list[str]:
    path = run / "full-game" / "run" / "metrics.jsonl"
    lines = ["## 八人完整对局训练指标(`full-game/run/metrics.jsonl`)", ""]
    if not path.is_file():
        return [*lines, *_missing("未找到 `full-game/run/metrics.jsonl`")]
    rows, malformed = _read_rows(path)
    lines.append(f"- 记录数：{len(rows)}")
    if malformed:
        lines.append(f"- 跳过坏行：{malformed}")
    if not rows:
        return [*lines, "- 状态：无更新记录(`full-game/run/metrics.jsonl` 为空)", ""]
    lines.extend(
        [
            "",
            "最后一条：",
            "",
            "```json",
            json.dumps(rows[-1], ensure_ascii=False, indent=2),
            "```",
            "",
        ]
    )
    return lines


def render(run: Path) -> str:
    """把一次 run 的全部产物汇总成 markdown 文本。"""
    sections: list[str] = [
        "# 训练 run 报告",
        "",
        f"- 运行目录：`{run}`",
        f"- 特征消融：{_ablation_label(run)}",
        "- 训练链：ai-board-pairs → train-board-value → ai-teacher-demos → "
        "train-behavior-cloning → train-recruit → train-full-game → ai-eval → ai-report",
        "",
    ]
    sections.extend(_input_section(run))
    for stage, title, names in STAGES:
        sections.extend(_stage_section(run, stage, title, names))
    sections.extend(_eval_section(run))
    sections.extend(_metrics_section(run))
    return "\n".join(sections).rstrip() + "\n"


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="python -m train.report",
        description="汇总一次训练 run 的各阶段产物为一份 markdown 报告。",
    )
    parser.add_argument(
        "--run",
        required=True,
        type=Path,
        help="run 根目录(含 board-value/behavior-cloning/recruit/full-game)",
    )
    parser.add_argument("--out", required=True, type=Path, help="输出 markdown 路径")
    args = parser.parse_args(argv)
    run = cast(Path, args.run)
    out = cast(Path, args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(render(run), encoding="utf-8")
    print(f"报告已写入：{out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
