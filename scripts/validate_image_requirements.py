#!/usr/bin/env python3
"""校验图片生成需求列表与实际素材。

读取 docs/current/technical/client/image-generation/requirements.md 的表格，检查：
- 状态、生成方式取值合法，任务文档链接存在；
- 已生成/程序生成/派生生成的行：文件存在，PNG 尺寸与「成品尺寸」一致，模式行数量一致；
- client/assets/**/*.png 都被某一行具体路径或模式覆盖；
- 四套资源包的对局背景、HUD 与 digits.fnt 齐全；
- packs 下的任务文档含「## 参数」与固定字段；
- 登记的缩放比例与出图画布/成品尺寸一致（非整数倍只告警）。

只使用标准库，PNG 尺寸直接读 IHDR。
"""

from __future__ import annotations

import argparse
import re
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
IMAGE_GENERATION = Path("docs/current/technical/client/image-generation")
REQUIREMENTS = IMAGE_GENERATION / "requirements.md"

STATUSES = {"已生成", "待生成", "程序生成", "派生生成", "待接入"}
REQUIRED_STATUSES = {"已生成", "程序生成", "派生生成"}
GENERATORS = {"AI 出图", "程序生成", "派生生成", "拼图裁切", "未登记"}
PARAM_KEYS = ("平台", "成品尺寸", "出图画布", "内容位置", "绿幕/拼图", "成品路径", "后处理")
PACKS = ("default", "china_ink", "china_palace", "greece_marble")
# 每包必需的 HUD 贴图；新增槽位在四包重出前后都可以先只落部分包，缺文件由包回退默认包。
HUD_REQUIRED = (
    "river_band.png",
    "turn_plate.png",
    "gold_plate.png",
    "countdown_plate.png",
    "frame.png",
    "coin_icon.png",
    "icon_upgrade.png",
    "icon_reroll.png",
    "icon_freeze.png",
    "aim_arrow.png",
    "aim_target_frame.png",
    "digits.png",
    "shop_region.png",
    "board_region.png",
)

SIZE_RE = re.compile(r"^(\d+)×(\d+)$")
SCALE_RE = re.compile(r"^([0-9]+(?:\.[0-9]+)?)×$")
PATH_CELL_RE = re.compile(r"`([^`]+)`")
LINK_RE = re.compile(r"\[[^\]]*\]\(([^)]+)\)")
TABLE_SEPARATOR_RE = re.compile(r"^\s*\|[\s:|-]+\|\s*$")


class Report:
    def __init__(self) -> None:
        self.errors: list[str] = []
        self.warnings: list[str] = []

    def error(self, message: str) -> None:
        self.errors.append(message)

    def warn(self, message: str) -> None:
        self.warnings.append(message)


def png_size(path: Path) -> tuple[int, int] | None:
    """读取 PNG 的 IHDR 宽高；文件头不合法时返回 None。"""
    try:
        with path.open("rb") as handle:
            if handle.read(8) != b"\x89PNG\r\n\x1a\n":
                return None
            length = handle.read(4)
            if len(length) != 4 or handle.read(4) != b"IHDR":
                return None
            data = handle.read(8)
            if len(data) != 8:
                return None
            width, height = struct.unpack(">II", data)
            return width, height
    except OSError:
        return None


def iter_rows(text: str):
    """产出 requirements.md 中带「任务 id」「成品路径」的表行。"""
    lines = text.splitlines()
    index = 0
    while index < len(lines):
        if lines[index].lstrip().startswith("|") and (
            index + 1 < len(lines) and TABLE_SEPARATOR_RE.match(lines[index + 1])
        ):
            header = [cell.strip() for cell in lines[index].strip().strip("|").split("|")]
            rows = []
            cursor = index + 2
            while cursor < len(lines) and lines[cursor].lstrip().startswith("|"):
                cells = [cell.strip() for cell in lines[cursor].strip().strip("|").split("|")]
                if len(cells) == len(header):
                    rows.append(dict(zip(header, cells)))
                cursor += 1
            if "任务 id" in header and "成品路径" in header:
                yield rows
            index = cursor
        else:
            index += 1


def unquote(value: str) -> str:
    match = PATH_CELL_RE.search(value)
    return match.group(1).strip() if match else value.strip()


def pattern_regex(pattern: str) -> re.Pattern[str]:
    """把需求表的路径模式转成正则：<page>/<id>/<n> 与 *。"""
    out = []
    index = 0
    while index < len(pattern):
        if pattern.startswith("<page>", index):
            out.append("[a-z]+")
            index += len("<page>")
        elif pattern.startswith("<id>", index):
            out.append("[a-z0-9][a-z0-9-]*")
            index += len("<id>")
        elif pattern.startswith("<n>", index):
            out.append("[0-9]+")
            index += len("<n>")
        elif pattern[index] == "*":
            out.append("[^/]*")
            index += 1
        else:
            out.append(re.escape(pattern[index]))
            index += 1
    return re.compile("^" + "".join(out) + "$")


def resolve_link(base: Path, cell: str) -> str | None:
    match = LINK_RE.search(cell)
    if not match:
        return None
    target = match.group(1).split("#", 1)[0]
    return target


def check_scale(row: dict[str, str], size: tuple[int, int] | None, report: Report) -> None:
    canvas = unquote(row.get("出图画布", ""))
    canvas_match = SIZE_RE.match(canvas)
    scale_match = SCALE_RE.match(unquote(row.get("缩放", "")))
    if not canvas_match or not scale_match or size is None:
        return
    canvas_w, canvas_h = map(int, canvas_match.groups())
    width_ratio = canvas_w / size[0]
    height_ratio = canvas_h / size[1]
    registered = float(scale_match.group(1))
    if abs(width_ratio - height_ratio) > 0.01:
        report.warn(f"{row['任务 id']}: 画布与成品宽高比不一致（{width_ratio:.2f}× / {height_ratio:.2f}×）")
    if abs(width_ratio - registered) > 0.01:
        report.error(
            f"{row['任务 id']}: 缩放登记为 {registered}×，实际为 {width_ratio:.2f}×"
        )
    if abs(registered - round(registered)) > 0.001:
        report.warn(f"{row['任务 id']}: 非整数倍缩放 {registered}×（历史素材可保留）")


def check_rows(root: Path, requirements: Path, report: Report) -> list[dict[str, str]]:
    text = requirements.read_text(encoding="utf-8")
    base = requirements.parent
    rows = [row for table in iter_rows(text) for row in table]
    if not rows:
        report.error("requirements.md 未找到需求表")
        return rows
    for row in rows:
        task_id = row.get("任务 id", "").strip()
        status = row.get("状态", "").strip()
        generator = row.get("生成方式", "").strip()
        if status not in STATUSES:
            report.error(f"{task_id}: 状态「{status}」不在 {sorted(STATUSES)}")
        if generator not in GENERATORS:
            report.error(f"{task_id}: 生成方式「{generator}」不在 {sorted(GENERATORS)}")
        link = resolve_link(base, row.get("任务文档", ""))
        if not link:
            report.error(f"{task_id}: 缺少任务文档链接")
        elif not (base / link).exists():
            report.error(f"{task_id}: 任务文档不存在 {link}")
        count_text = row.get("数量", "").strip()
        if not count_text.isdigit():
            report.error(f"{task_id}: 数量「{count_text}」不是整数")
            continue
        count = int(count_text)
        size_text = unquote(row.get("成品尺寸", ""))
        size_match = SIZE_RE.match(size_text)
        size = tuple(map(int, size_match.groups())) if size_match else None
        if size is None:
            report.warn(f"{task_id}: 成品尺寸「{size_text}」不是 WxH，跳过尺寸校验")
        path_text = unquote(row.get("成品路径", ""))
        if not path_text:
            report.error(f"{task_id}: 缺少成品路径")
            continue
        is_pattern = any(token in path_text for token in ("<page>", "<id>", "<n>", "*"))
        if is_pattern:
            regex = pattern_regex(path_text)
            matches = sorted(
                p for p in root.rglob("*") if p.is_file() and regex.match(p.relative_to(root).as_posix())
            )
            if status in REQUIRED_STATUSES:
                if len(matches) != count:
                    report.error(f"{task_id}: 匹配 {len(matches)} 个文件，登记 {count} 个")
                for path in matches:
                    actual = png_size(path)
                    if actual is None:
                        report.error(f"{task_id}: 不是合法 PNG {path.relative_to(root)}")
                    elif size is not None and actual != size:
                        report.error(
                            f"{task_id}: {path.relative_to(root)} 为 {actual[0]}×{actual[1]}，登记 {size[0]}×{size[1]}"
                        )
        else:
            path = root / path_text
            if count != 1:
                report.error(f"{task_id}: 具体路径的数量必须为 1")
            if status in REQUIRED_STATUSES and not path.exists():
                report.error(f"{task_id}: 成品不存在 {path_text}")
            elif path.exists():
                actual = png_size(path)
                if actual is None:
                    report.error(f"{task_id}: 不是合法 PNG {path_text}")
                elif size is not None and actual != size:
                    report.error(
                        f"{task_id}: {path_text} 为 {actual[0]}×{actual[1]}，登记 {size[0]}×{size[1]}"
                    )
        if status in REQUIRED_STATUSES:
            check_scale(row, size, report)
    return rows


def check_coverage(root: Path, rows: list[dict[str, str]], report: Report) -> None:
    assets = root / "client" / "assets"
    if not assets.exists():
        report.error("client/assets 不存在")
        return
    patterns = [pattern_regex(unquote(row.get("成品路径", ""))) for row in rows]
    covered = 0
    for path in sorted(assets.rglob("*.png")):
        relative = path.relative_to(root).as_posix()
        if any(regex.match(relative) for regex in patterns):
            covered += 1
        else:
            report.error(f"未登记图片 {relative}")
    if covered == 0:
        report.error("没有任何图片被需求表覆盖")


def check_packs(root: Path, report: Report) -> None:
    for pack in PACKS:
        if pack == "default":
            base = root / "client" / "assets"
        else:
            base = root / "client" / "assets" / "packs" / pack
        expected = [
            base / platform / "ui" / "bg" / "bg_game.png" for platform in ("desktop", "pad", "phone")
        ]
        expected += [
            base / platform / "ui" / "bg" / "bg_game_surface.png" for platform in ("desktop", "pad", "phone")
        ]
        expected.append(base / "common" / "ui" / "bg" / "bg_hand_scroll.png")
        hud = base / "common" / "ui" / "hud"
        expected.append(hud / "digits.fnt")
        for path in expected:
            if not path.exists():
                report.error(f"资源包 {pack} 缺少 {path.relative_to(root)}")
        for file_name in HUD_REQUIRED:
            if not (hud / file_name).exists():
                report.error(f"资源包 {pack} HUD 缺少 {file_name}")


def check_task_docs(root: Path, report: Report) -> None:
    packs = root / IMAGE_GENERATION / "packs"
    if not packs.exists():
        report.error("packs 目录不存在")
        return
    paths = []
    for pack in sorted(path for path in packs.iterdir() if path.is_dir()):
        for sub in ("pages", "game", "hud"):
            paths.extend(sorted((pack / sub).rglob("*.md")))
    for path in paths:
        text = path.read_text(encoding="utf-8")
        relative = path.relative_to(root)
        if "## 参数" not in text:
            report.error(f"{relative}: 缺少「## 参数」")
            continue
        for key in PARAM_KEYS:
            if f"| {key} |" not in text:
                report.error(f"{relative}: 参数表缺少「{key}」")


def validate(root: Path) -> Report:
    report = Report()
    requirements = root / REQUIREMENTS
    if not requirements.exists():
        report.error(f"找不到 {REQUIREMENTS}")
        return report
    rows = check_rows(root, requirements, report)
    if rows:
        check_coverage(root, rows, report)
    check_packs(root, report)
    check_task_docs(root, report)
    return report


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT, help="仓库根目录")
    args = parser.parse_args()
    report = validate(args.root.resolve())
    for warning in report.warnings:
        print(f"WARN {warning}")
    for error in report.errors:
        print(f"ERROR {error}", file=sys.stderr)
    if report.errors:
        print(f"图片生成需求校验失败：{len(report.errors)} 项", file=sys.stderr)
        return 1
    print(f"图片生成需求校验通过（{len(report.warnings)} 条告警）")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
