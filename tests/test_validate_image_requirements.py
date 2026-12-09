#!/usr/bin/env python3
"""图片生成需求校验：表格解析、路径模式、尺寸与覆盖。"""

import importlib.util
import struct
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
_spec = importlib.util.spec_from_file_location(
    "validate_image_requirements",
    ROOT / "scripts" / "validate_image_requirements.py",
)
checker = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(checker)

HEADER = (
    "| 任务 id | 套图 | 成品路径 | 数量 | 平台 | 成品尺寸 | 出图画布 | 缩放 | "
    "内容位置/构图 | 生成方式 | 状态 | 任务文档 |\n"
    "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n"
)


def write_png(path: Path, width: int, height: int) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    ihdr = struct.pack(">II", width, height) + bytes([8, 2, 0, 0, 0])
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + struct.pack(">I", 13)
        + b"IHDR"
        + ihdr
        + b"\x00\x00\x00\x00"
    )


def row(task_id="t1", path="client/assets/a/b.png", count="1", size="16×16",
        canvas="16×16", scale="1×", status="已生成", generator="AI 出图",
        doc="[task](task.md)") -> str:
    return (
        f"| {task_id} | default | `{path}` | {count} | 全平台 | {size} | {canvas} | "
        f"{scale} | x | {generator} | {status} | {doc} |\n"
    )


class ImageRequirementTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        (self.root / "task.md").write_text("# task\n", encoding="utf-8")
        self.req = self.root / "requirements.md"

    def tearDown(self):
        self.tmp.cleanup()

    def check(self, rows):
        self.req.write_text(HEADER + "".join(rows), encoding="utf-8")
        report = checker.Report()
        rows = checker.check_rows(self.root, self.req, report)
        return report, rows

    def test_valid_row_passes(self):
        write_png(self.root / "client/assets/a/b.png", 16, 16)
        report, _ = self.check([row()])
        self.assertEqual(report.errors, [])

    def test_size_mismatch_fails(self):
        write_png(self.root / "client/assets/a/b.png", 32, 32)
        report, _ = self.check([row()])
        self.assertTrue(any("登记 16×16" in e for e in report.errors))

    def test_missing_file_fails(self):
        report, _ = self.check([row()])
        self.assertTrue(any("成品不存在" in e for e in report.errors))

    def test_invalid_status_and_generator_fail(self):
        write_png(self.root / "client/assets/a/b.png", 16, 16)
        report, _ = self.check([row(status="完成", generator="手画")])
        self.assertTrue(any("状态" in e for e in report.errors))
        self.assertTrue(any("生成方式" in e for e in report.errors))

    def test_pattern_count_mismatch_fails(self):
        write_png(self.root / "client/assets/a/icon_1.png", 16, 16)
        report, _ = self.check(
            [row(path="client/assets/a/icon_*.png", count="2", size="16×16")]
        )
        self.assertTrue(any("匹配 1 个文件，登记 2 个" in e for e in report.errors))

    def test_pending_row_skips_existence(self):
        report, _ = self.check([row(status="待生成")])
        self.assertEqual(report.errors, [])

    def test_non_integer_scale_warns(self):
        write_png(self.root / "client/assets/a/b.png", 16, 16)
        report, _ = self.check([row(size="16×16", canvas="40×40", scale="2.5×")])
        self.assertTrue(any("非整数倍缩放" in w for w in report.warnings))

    def test_scale_mismatch_fails(self):
        write_png(self.root / "client/assets/a/b.png", 16, 16)
        report, _ = self.check([row(size="16×16", canvas="32×32", scale="3×")])
        self.assertTrue(any("缩放登记" in e for e in report.errors))

    def test_coverage_reports_unlisted_image(self):
        write_png(self.root / "client/assets/a/b.png", 16, 16)
        write_png(self.root / "client/assets/a/c.png", 16, 16)
        report = checker.Report()
        checker.check_coverage(self.root, [{"成品路径": "`client/assets/a/b.png`"}], report)
        self.assertTrue(any("未登记图片 client/assets/a/c.png" in e for e in report.errors))

    def test_pattern_placeholders(self):
        page = checker.pattern_regex("client/assets/desktop/ui/bg/bg_<page>.png")
        self.assertTrue(page.match("client/assets/desktop/ui/bg/bg_game.png"))
        self.assertFalse(page.match("client/assets/desktop/ui/bg/bg_game_surface.png"))
        ident = checker.pattern_regex("client/assets/cards/card_<id>_face.png")
        self.assertTrue(ident.match("client/assets/cards/card_ah-q-spirit_face.png"))
        num = checker.pattern_regex("client/assets/patterns/era_<n>_pattern.png")
        self.assertTrue(num.match("client/assets/patterns/era_7_pattern.png"))
        star = checker.pattern_regex("client/assets/hud/icon_*.png")
        self.assertTrue(star.match("client/assets/hud/icon_freeze.png"))
        self.assertFalse(star.match("client/assets/hud/other.png"))

    def test_png_size(self):
        path = self.root / "client/assets/a/b.png"
        write_png(path, 7, 9)
        self.assertEqual(checker.png_size(path), (7, 9))


if __name__ == "__main__":
    unittest.main()
