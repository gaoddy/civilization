#!/usr/bin/env python3
"""把资源包 HUD 拼图裁成独立贴图。

输入是 EvoLink 生成的纯绿底拼图（#00ff00），默认按 2×2 象限或左右两半切分，
再按绿通道主导度抠 alpha、按 alpha 边界收紧，最后缩放到登记尺寸。

用法：
    python3 scripts/crop_pack_hud_sheet.py --sheet 拼图.png --kind icons --out 输出目录
    python3 scripts/crop_pack_hud_sheet.py --sheet 长条.png --kind river --out 输出目录
    python3 scripts/crop_pack_hud_sheet.py --sheet 四包拼图.png --kind packs --out client/assets
    python3 scripts/crop_pack_hud_sheet.py --sheet 四包底板拼图.png --kind plates --out client/assets
    python3 scripts/crop_pack_hud_sheet.py --sheet 单包合并图.png --kind hud-combo --out 输出目录

依赖 Pillow 与 numpy；本机没有时用 uv 运行：
    uv run --with pillow --with numpy python scripts/crop_pack_hud_sheet.py ...
"""

import argparse
import pathlib

import numpy as np
from PIL import Image

# 绿幕阈值：d = g - max(r, b)，绿色主导度越高越接近背景。
KEY_LOW = 10.0
KEY_HIGH = 48.0

# 四包合并出图的行序与落点：`--out` 指 `client/assets` 时由这些相对目录拼出。
PACK_DIRS = [
    "common/ui/hud",
    "packs/china_ink/common/ui/hud",
    "packs/china_palace/common/ui/hud",
    "packs/greece_marble/common/ui/hud",
]

# 四包角标的落点：与 HUD 同构，独立目录。
CORNER_BADGE_DIRS = [
    "common/ui/corner-badges",
    "packs/china_ink/common/ui/corner-badges",
    "packs/china_palace/common/ui/corner-badges",
    "packs/greece_marble/common/ui/corner-badges",
]

# 象限与切分顺序对应的输出文件与目标尺寸。
LAYOUTS = {
    "icons": {
        "cells": ["quadrants"],
        "files": [
            ("coin_icon.png", (256, 256)),
            ("icon_upgrade.png", (256, 256)),
            ("icon_reroll.png", (256, 256)),
            ("icon_freeze.png", (256, 256)),
        ],
    },
    # 底板保留源图比例（约 2:1），两端装饰才不被横向压扁；运行时按控件高度等比
    # 缩放两端、只拉中段（见 `GamePackArt.draw_plate`）。
    "chrome": {
        "cells": ["quadrants"],
        "files": [
            ("turn_plate.png", (512, 256)),
            ("gold_plate.png", (512, 256)),
            ("countdown_plate.png", (512, 256)),
            ("frame.png", (256, 256)),
        ],
    },
    "aim": {
        "cells": ["halves"],
        "files": [
            ("aim_arrow.png", (256, 128)),
            ("aim_target_frame.png", (384, 384)),
        ],
    },
    # 指向引导线段：单张横向笔触虚线段，运行时沿弧线重复贴图。
    "aim-line": {
        "cells": ["whole"],
        "files": [
            ("aim_guide_line.png", (128, 40)),
        ],
    },
    # 单包合并图：4 列 × 3 行，行 1 底板与边框、行 2 图标与金币、行 3 指向。
    # 第三行右侧两格留空（纯绿），`files` 用 `None` 占位。
    "hud-combo": {
        "cells": ["combo"],
        "grid": (4, 3),
        "files": [
            ("turn_plate.png", (512, 256)),
            ("gold_plate.png", (512, 256)),
            ("countdown_plate.png", (512, 256)),
            ("frame.png", (256, 256)),
            ("coin_icon.png", (256, 256)),
            ("icon_upgrade.png", (256, 256)),
            ("icon_reroll.png", (256, 256)),
            ("icon_freeze.png", (256, 256)),
            ("aim_arrow.png", (256, 128)),
            ("aim_target_frame.png", (384, 384)),
            (None, None),
            (None, None),
        ],
    },
    "river": {
        "cells": ["whole"],
        "files": [("river_band.png", (1408, 96))],
    },
    # 数字字形：严格 4 列 × 3 行（0 1 2 3 / 4 5 6 7 / 8 9 . k），行优先。
    # 每格不做 alpha 收紧，保留统一的字号、基线与边距，拼回一张图集。
    "digits": {
        "cells": ["grid"],
        "grid": (4, 3),
        "cell": (128, 176),
        "files": [("digits.png", (512, 528))],
    },
    # 四包合并：4 行 × 4 列，每行一个包，列序为升级、刷新、冻结、方形边框。
    # 行序固定 default / china_ink / china_palace / greece_marble；`--out` 指
    # `client/assets`，落点由行内的相对目录拼出，一次出图覆盖四包同名槽位。
    "packs": {
        "cells": ["packs"],
        "rows": PACK_DIRS,
        "columns": [
            ("icon_upgrade.png", (256, 256)),
            ("icon_reroll.png", (256, 256)),
            ("icon_freeze.png", (256, 256)),
            ("frame.png", (256, 256)),
        ],
    },
    # 四包底板合并：与 `packs` 同为 4 行 × 4 列，行序相同，列序换成
    # 回合、金币、倒计时、方形边框。前三列格内是 2:1 横牌，收紧后仍是 2:1。
    "plates": {
        "cells": ["packs"],
        "rows": PACK_DIRS,
        "columns": [
            ("turn_plate.png", (512, 256)),
            ("gold_plate.png", (512, 256)),
            ("countdown_plate.png", (512, 256)),
            ("frame.png", (256, 256)),
        ],
    },
    # 四包角标：行 = 包，列 = 费用、攻击、生命。角标是圆形或血滴，
    # 收紧后按 `square` 居中补成透明方画布再缩放，保持原比例不被拉伸。
    "corner-badges": {
        "cells": ["packs"],
        "rows": CORNER_BADGE_DIRS,
        "columns": [
            ("cost.png", (256, 256)),
            ("attack.png", (256, 256)),
            ("health.png", (256, 256)),
        ],
        "square": True,
    },
    # 四包时代角标（史前–封建）：4 行 × 4 列，行 = 包，列按时代顺序。
    "corner-eras-four": {
        "cells": ["packs"],
        "rows": CORNER_BADGE_DIRS,
        "columns": [
            ("eras/prehistoric.png", (256, 256)),
            ("eras/primitive.png", (256, 256)),
            ("eras/classical.png", (256, 256)),
            ("eras/feudal.png", (256, 256)),
        ],
        "square": True,
    },
    # 四包时代角标（工业–未来）：4 行 × 3 列；与上一张同为时代列序的续段。
    "corner-eras": {
        "cells": ["packs"],
        "rows": CORNER_BADGE_DIRS,
        "columns": [
            ("eras/industrial.png", (256, 256)),
            ("eras/modern.png", (256, 256)),
            ("eras/future.png", (256, 256)),
        ],
        "square": True,
    },
}


def key_green(image: Image.Image) -> Image.Image:
    """把纯绿背景抠成透明，并压掉边缘的绿色溢出。"""
    rgba = np.array(image.convert("RGBA"), dtype=np.float32)
    red, green, blue = rgba[..., 0], rgba[..., 1], rgba[..., 2]
    dominance = green - np.maximum(red, blue)
    # 绿色主导度越高越像背景：主导度低于低阈值是完全实体，高于高阈值是完全背景。
    alpha = 1.0 - np.clip((dominance - KEY_LOW) / (KEY_HIGH - KEY_LOW), 0.0, 1.0)
    # 去绿溢：实体像素的绿通道压到红蓝的较大值附近，避免边缘发绿。
    spill = np.maximum(red, blue)
    green = np.where(alpha > 0.0, np.minimum(green, spill + (green - spill) * 0.25), green)
    rgba[..., 1] = green
    rgba[..., 3] = alpha * 255.0
    return Image.fromarray(rgba.astype(np.uint8), "RGBA")


def split_cells(image: Image.Image, mode: str) -> list[Image.Image]:
    width, height = image.size
    if mode == "whole":
        return [image]
    if mode == "halves":
        middle = width // 2
        return [image.crop((0, 0, middle, height)), image.crop((middle, 0, width, height))]
    half_width, half_height = width // 2, height // 2
    return [
        image.crop((0, 0, half_width, half_height)),
        image.crop((half_width, 0, width, half_height)),
        image.crop((0, half_height, half_width, height)),
        image.crop((half_width, half_height, width, height)),
    ]


def trim_alpha(image: Image.Image) -> Image.Image:
    alpha = np.array(image.getchannel("A"))
    rows = np.any(alpha > 8, axis=1)
    columns = np.any(alpha > 8, axis=0)
    if not rows.any() or not columns.any():
        return image
    top, bottom = int(np.argmax(rows)), int(len(rows) - np.argmax(rows[::-1]))
    left, right = int(np.argmax(columns)), int(len(columns) - np.argmax(columns[::-1]))
    return image.crop((left, top, right, bottom))


def pad_square(image: Image.Image) -> Image.Image:
    """把收紧后的内容居中放进透明方画布，避免圆形以外的血滴、象形被拉伸。"""
    width, height = image.size
    side = max(width, height)
    canvas = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    canvas.alpha_composite(image, ((side - width) // 2, (side - height) // 2))
    return canvas


## 数字图集的字符顺序：行优先，4 列 × 3 行。
GLYPHS = "0123456789.k"
## BMFont 基线：`digits.png` 每格 176 高，墨迹下沿约在格内 91%。
GLYPH_ASCENT = 140
GLYPH_ADVANCE = 104
## 归一后的 em：墨高约 0.86em，与中文回退字体同高；格子仍保留 176 像素。
GLYPH_EM = 163


def write_bmfont(atlas_path: pathlib.Path, size: tuple[int, int], layout: dict) -> pathlib.Path:
    """在数字图集旁写 BMFont 文本描述，运行时由 `FontFile.load_bitmap_font` 读取。"""
    columns, rows = layout["grid"]
    cell_width, cell_height = layout["cell"]
    scrolls: list[str] = [
        'info face="digits" size=%d bold=0 italic=0 charset="" unicode=0 '
        "stretchH=100 smooth=1 aa=1 padding=0,0,0,0 spacing=0,0" % GLYPH_EM,
        "common lineHeight=%d base=%d scaleW=%d scaleH=%d pages=1 packed=0"
        % (GLYPH_EM, GLYPH_ASCENT, size[0], size[1]),
        'page id=0 file="%s"' % atlas_path.name,
        "chars count=%d" % len(GLYPHS),
    ]
    for index, glyph in enumerate(GLYPHS):
        column, row = index % columns, index // columns
        scrolls.append(
            "char id=%d x=%d y=%d width=%d height=%d xoffset=0 yoffset=0 xadvance=%d "
            "page=0 chnl=15"
            % (
                ord(glyph),
                column * cell_width,
                row * cell_height,
                cell_width,
                cell_height,
                GLYPH_ADVANCE,
            )
        )
    path = atlas_path.with_suffix(".fnt")
    path.write_text("\n".join(scrolls) + "\n", encoding="utf-8")
    print(path)
    return path


def crop_grid(source: Image.Image, layout: dict, out: pathlib.Path) -> int:
    """按固定网格等分，每格缩放到统一尺寸后按行优先拼回一张图集。"""
    columns, rows = layout["grid"]
    cell_width, cell_height = layout["cell"]
    file_name, size = layout["files"][0]
    width, height = source.size
    out.mkdir(parents=True, exist_ok=True)
    atlas = Image.new("RGBA", size, (0, 0, 0, 0))
    for row in range(rows):
        for column in range(columns):
            index = row * columns + column
            left = round(width * column / columns)
            right = round(width * (column + 1) / columns)
            top = round(height * row / rows)
            bottom = round(height * (row + 1) / rows)
            cell = source.crop((left, top, right, bottom)).resize(
                (cell_width, cell_height), Image.Resampling.LANCZOS
            )
            atlas.alpha_composite(cell, (column * cell_width, row * cell_height))
            print(f"cell {index} <- ({left},{top})-({right},{bottom})")
    path = out / file_name
    atlas.save(path)
    print(f"{path} {atlas.size[0]}x{atlas.size[1]}")
    write_bmfont(path, size, layout)
    return 0


def crop_packs(source: Image.Image, layout: dict, out: pathlib.Path, inset: int) -> int:
    """按行分资源包、按列分槽位等分，落到各包自己的 HUD 目录。

    `packs`（图标与边框）与 `plates`（底板四件）共用这条路径：行数取 `rows`、
    列数取 `columns`，每格按 alpha 收紧后缩放到登记尺寸。
    """
    rows = layout["rows"]
    columns = layout["columns"]
    width, height = source.size
    for row_index, relative in enumerate(rows):
        target = out / relative
        target.mkdir(parents=True, exist_ok=True)
        for column_index, (file_name, size) in enumerate(columns):
            left = round(width * column_index / len(columns))
            right = round(width * (column_index + 1) / len(columns))
            top = round(height * row_index / len(rows))
            bottom = round(height * (row_index + 1) / len(rows))
            trimmed = trim_alpha(source.crop((left, top, right, bottom)))
            if layout.get("square"):
                trimmed = pad_square(trimmed)
            if inset > 0:
                cell_width, cell_height = trimmed.size
                apply_inset = min(inset, cell_width // 2 - 1, cell_height // 2 - 1)
                if apply_inset > 0:
                    trimmed = trimmed.crop(
                        (apply_inset, apply_inset, cell_width - apply_inset, cell_height - apply_inset)
                    )
            resized = trimmed.resize(size, Image.Resampling.LANCZOS)
            path = target / file_name
            path.parent.mkdir(parents=True, exist_ok=True)
            resized.save(path)
            print(f"{path} {resized.size[0]}x{resized.size[1]}")
    return 0


def crop_combo(source: Image.Image, layout: dict, out: pathlib.Path) -> int:
    """按固定网格裁单包合并图：每格 alpha 收紧后缩放到登记尺寸，空格跳过。"""
    columns, rows = layout["grid"]
    width, height = source.size
    out.mkdir(parents=True, exist_ok=True)
    for index, (file_name, size) in enumerate(layout["files"]):
        if file_name is None:
            continue
        row, column = divmod(index, columns)
        left = round(width * column / columns)
        right = round(width * (column + 1) / columns)
        top = round(height * row / rows)
        bottom = round(height * (row + 1) / rows)
        trimmed = trim_alpha(source.crop((left, top, right, bottom)))
        resized = trimmed.resize(size, Image.Resampling.LANCZOS)
        path = out / file_name
        resized.save(path)
        print(f"{path} {resized.size[0]}x{resized.size[1]}")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sheet", required=True, type=pathlib.Path)
    parser.add_argument("--kind", required=True, choices=sorted(LAYOUTS))
    parser.add_argument("--out", required=True, type=pathlib.Path)
    parser.add_argument(
        "--inset",
        type=int,
        default=0,
        help="缩放前额外内收的像素，用于去掉拼图边缘的绿色残留",
    )
    args = parser.parse_args()

    layout = LAYOUTS[args.kind]
    source = key_green(Image.open(args.sheet))
    if layout["cells"][0] == "grid":
        return crop_grid(source, layout, args.out)
    if layout["cells"][0] == "packs":
        return crop_packs(source, layout, args.out, args.inset)
    if layout["cells"][0] == "combo":
        return crop_combo(source, layout, args.out)
    cells = split_cells(source, layout["cells"][0])
    if len(cells) != len(layout["files"]):
        parser.error(f"{args.kind} 需要 {len(layout['files'])} 个切块，实际 {len(cells)}")
    args.out.mkdir(parents=True, exist_ok=True)
    for cell, (file_name, size) in zip(cells, layout["files"]):
        trimmed = trim_alpha(cell)
        if args.inset > 0:
            width, height = trimmed.size
            inset = min(args.inset, width // 2 - 1, height // 2 - 1)
            if inset > 0:
                trimmed = trimmed.crop((inset, inset, width - inset, height - inset))
        resized = trimmed.resize(size, Image.Resampling.LANCZOS)
        path = args.out / file_name
        resized.save(path)
        print(f"{path} {resized.size[0]}x{resized.size[1]}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
