#!/usr/bin/env python3
"""把资源包数字图集改成单色遮罩，并把 BMFont 字号归一到中文字形高度。

数字图集原本自带材质色（暖骨、墨、朱红/金、大理石），叠在底板文字色上会
出现「白字 + 材质描边色」的双色。这里把 RGB 统一置白，只保留亮度作为 alpha
的明暗变化，运行时由 `Label.font_color` 统一着色。

BMFont 的 `size` 与 `lineHeight` 从 176 收到 163，`base` 保持 140：字形墨高
从约 0.795em 提到约 0.86em，与中文回退字体一致。

用法：
    uv run --with pillow --with numpy python scripts/restyle_pack_digits.py \
        --atlas client/assets/common/ui/hud/digits.png --mode shade
    --mode shade|ink：shade 适合浅字深底/深字浅底的正向浮雕；ink 适合墨色笔画。
"""

import argparse
import pathlib
import re

import numpy as np
from PIL import Image

# 归一后的 BMFont em 与基线：墨高约占 0.86em，和中文回退字体同高。
GLYPH_EM = 163
GLYPH_BASE = 140
# 明亮/深色区域的 alpha 下限：保留一点材质浮雕，小字号仍近似实心字。
ALPHA_FLOOR = 0.9


def monochrome(image: Image.Image, mode: str) -> Image.Image:
    """RGB 置白，alpha 按亮度做浮雕；`ink` 反向取暗部为实。"""
    rgba = np.array(image.convert("RGBA"), dtype=np.float32)
    alpha = rgba[..., 3] / 255.0
    luminance = rgba[..., :3].mean(axis=2) / 255.0
    weight = (1.0 - luminance) if mode == "ink" else luminance
    rgba[..., :3] = 255.0
    rgba[..., 3] = np.clip(
        alpha * (ALPHA_FLOOR + (1.0 - ALPHA_FLOOR) * weight), 0.0, 1.0
    ) * 255.0
    return Image.fromarray(rgba.astype(np.uint8), "RGBA")


def rewrite_bmfont(path: pathlib.Path) -> None:
    """把 .fnt 的 em、行高与基线改成归一后的值。"""
    text = path.read_text(encoding="utf-8")
    text = re.sub(r'(info face="[^"]*" size=)\d+', rf"\g<1>{GLYPH_EM}", text)
    text = re.sub(r"(common lineHeight=)\d+", rf"\g<1>{GLYPH_EM}", text)
    text = re.sub(r"(common lineHeight=\d+ base=)\d+", rf"\g<1>{GLYPH_BASE}", text)
    path.write_text(text, encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--atlas", required=True, type=pathlib.Path)
    parser.add_argument("--mode", required=True, choices=["shade", "ink"])
    args = parser.parse_args()

    if not args.atlas.exists():
        parser.error(f"找不到图集：{args.atlas}")
    image = Image.open(args.atlas)
    monochrome(image, args.mode).save(args.atlas)
    fnt = args.atlas.with_suffix(".fnt")
    if not fnt.exists():
        parser.error(f"找不到 BMFont 描述：{fnt}")
    rewrite_bmfont(fnt)
    print(f"{args.atlas} mode={args.mode} em={GLYPH_EM} base={GLYPH_BASE}")
    print(fnt)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
