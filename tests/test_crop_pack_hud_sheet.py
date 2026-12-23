#!/usr/bin/env python3
"""资源包数字图集归一：统一字高、基线与格内水平居中。"""

import importlib.util
import tempfile
import unittest
from pathlib import Path

try:
    import numpy as np
    from PIL import Image

    HAS_IMAGING = True
except ImportError:  # scripts/crop_pack_hud_sheet.py 的运行时依赖，缺失时跳过
    HAS_IMAGING = False

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "crop_pack_hud_sheet.py"


def load_script():
    spec = importlib.util.spec_from_file_location("crop_pack_hud_sheet", SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def drifting_sheet():
    """构造四包共有的漂移拼图：三行基线不同、字高不同、k 高出数字且有一格越线。"""
    width, height = 512, 528
    image = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    pixels = np.array(image)
    glyphs = "0123456789.k"
    row_baselines = [164, 148, 132]
    glyph_specs = []
    for index, glyph in enumerate(glyphs):
        column, row = index % 4, index // 4
        baseline = row * 176 + row_baselines[row]
        if glyph == ".":
            glyph_height, glyph_width = 24, 24
        elif glyph == "k":
            glyph_height, glyph_width = 150, 48
        else:
            glyph_height, glyph_width = (120, 40)
        center = column * 128 + 64
        if index == 0:  # 越出等分格线 2px，验证整行提取而非按格裁切
            center += 46
        left = center - glyph_width // 2
        top = baseline - glyph_height + 1
        pixels[top : baseline + 1, left : left + glyph_width] = (255, 255, 255, 255)
        glyph_specs.append((glyph, glyph_height))
    return Image.fromarray(pixels, "RGBA"), glyph_specs


@unittest.skipUnless(HAS_IMAGING, "需要 Pillow 与 numpy（scripts/crop_pack_hud_sheet.py 的运行时依赖）")
class DigitsBaselineTest(unittest.TestCase):
    def setUp(self):
        self.script = load_script()
        self.tmp = tempfile.TemporaryDirectory()
        self.out = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def glyph_boxes(self, atlas):
        alpha = np.array(atlas.convert("RGBA"))[..., 3]
        boxes = []
        for index in range(12):
            row, column = divmod(index, 4)
            cell = alpha[row * 176 : (row + 1) * 176, column * 128 : (column + 1) * 128]
            ys, xs = np.where(cell > 128)
            boxes.append((int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max())))
        return boxes

    def test_drifting_rows_are_aligned_to_baseline(self):
        sheet, specs = drifting_sheet()
        layout = self.script.LAYOUTS["digits"]
        self.assertEqual(self.script.crop_grid(sheet, layout, self.out), 0)
        atlas = Image.open(self.out / "digits.png")
        self.assertEqual(atlas.size, (512, 528))
        boxes = self.glyph_boxes(atlas)
        for (glyph, _), (left, top, right, bottom) in zip(specs, boxes):
            self.assertAlmostEqual(bottom, self.script.DIGIT_BASELINE, delta=1, msg=f"{glyph!r} 基线应统一")
            if glyph != ".":
                self.assertAlmostEqual(
                    bottom - top + 1,
                    self.script.DIGIT_HEIGHT,
                    delta=1,
                    msg=f"{glyph!r} 字高应统一",
                )
            center = (left + right) / 2.0
            self.assertAlmostEqual(center, 63.5, delta=1.0, msg=f"{glyph!r} 应水平居中")
        fnt = (self.out / "digits.fnt").read_text(encoding="utf-8")
        self.assertIn("base=140", fnt)
        self.assertIn("size=163", fnt)

    def test_missing_glyph_is_rejected(self):
        sheet, _ = drifting_sheet()
        pixels = np.array(sheet)
        pixels[2 * 176 : 3 * 176, 3 * 128 : 4 * 128] = 0
        layout = self.script.LAYOUTS["digits"]
        with self.assertRaises(ValueError):
            self.script.crop_grid(Image.fromarray(pixels, "RGBA"), layout, self.out)


if __name__ == "__main__":
    unittest.main()
