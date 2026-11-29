#!/usr/bin/env python3
"""
生成七时代装饰纹样纹理
输出：512×512 PNG，白色图案 (#FFFFFF)，透明背景，RGBA 格式
"""

from PIL import Image, ImageDraw
import os
import math


def create_pattern_base():
    """创建 512×512 透明基底"""
    return Image.new('RGBA', (512, 512), (0, 0, 0, 0))


def draw_prehistoric_pattern(img):
    """史前社会：手印剪影、动物轮廓、波浪线"""
    draw = ImageDraw.Draw(img)
    white = (255, 255, 255, 180)

    # 手印剪影（简化为圆形 + 五指）
    for y in range(0, 512, 150):
        for x in range(0, 512, 150):
            draw.ellipse([x+20, y+40, x+80, y+100], fill=white)
            # 简化手指
            for i in range(5):
                fx = x + 30 + i * 10
                draw.ellipse([fx, y+10, fx+8, y+40], fill=white)

    # 波浪线
    for y in range(50, 512, 180):
        points = [(x, y + 20 * math.sin(x / 30)) for x in range(0, 512, 10)]
        draw.line(points, fill=white, width=3)


def draw_primitive_pattern(img):
    """原始社会：人字纹、回纹、三角形"""
    draw = ImageDraw.Draw(img)
    white = (255, 255, 255, 180)

    # 人字纹
    for y in range(0, 512, 40):
        for x in range(0, 512, 40):
            draw.line([(x, y+20), (x+20, y), (x+40, y+20)], fill=white, width=2)

    # 三角形散布
    for y in range(60, 512, 120):
        for x in range(60, 512, 120):
            draw.polygon([(x, y-15), (x-15, y+15), (x+15, y+15)], outline=white, width=2)


def draw_classical_pattern(img):
    """古典时代：希腊回形纹、月桂叶环"""
    draw = ImageDraw.Draw(img)
    white = (255, 255, 255, 180)

    # 回形纹（简化为方形螺旋）
    for y in range(0, 512, 100):
        for x in range(0, 512, 100):
            # 简化回纹为连续矩形
            draw.rectangle([x+10, y+10, x+40, y+40], outline=white, width=2)
            draw.rectangle([x+20, y+20, x+50, y+50], outline=white, width=2)

    # 月桂叶（简化为椭圆）
    for y in range(50, 512, 150):
        for x in range(50, 512, 150):
            for i in range(8):
                angle = i * 45
                rad = math.radians(angle)
                lx = x + 30 * math.cos(rad)
                ly = y + 30 * math.sin(rad)
                draw.ellipse([lx-5, ly-10, lx+5, ly+10], outline=white, width=1)


def draw_feudal_pattern(img):
    """封建社会：哥特尖拱 + 中式云纹 + 日式家纹混合"""
    draw = ImageDraw.Draw(img)
    white = (255, 255, 255, 180)

    # 哥特尖拱（简化为三角形顶）
    for y in range(0, 512, 120):
        for x in range(0, 512, 120):
            draw.polygon([(x+30, y), (x, y+60), (x+60, y+60)], outline=white, width=2)

    # 中式云纹（简化为S曲线）
    for y in range(60, 512, 150):
        for x in range(60, 512, 150):
            points = [(x+i*5, y+15*math.sin(i/3)) for i in range(20)]
            draw.line(points, fill=white, width=2)


def draw_industrial_pattern(img):
    """工业时代：齿轮、六角螺栓、平行线"""
    draw = ImageDraw.Draw(img)
    white = (255, 255, 255, 180)

    # 齿轮（简化为圆环 + 外齿）
    for y in range(80, 512, 160):
        for x in range(80, 512, 160):
            draw.ellipse([x-25, y-25, x+25, y+25], outline=white, width=3)
            # 齿
            for i in range(8):
                angle = i * 45
                rad = math.radians(angle)
                x1 = x + 25 * math.cos(rad)
                y1 = y + 25 * math.sin(rad)
                x2 = x + 35 * math.cos(rad)
                y2 = y + 35 * math.sin(rad)
                draw.line([(x1, y1), (x2, y2)], fill=white, width=3)

    # 平行线
    for y in range(0, 512, 20):
        draw.line([(0, y), (512, y)], fill=white, width=1)


def draw_modern_pattern(img):
    """现代社会：方正网格、流线型、放射线"""
    draw = ImageDraw.Draw(img)
    white = (255, 255, 255, 180)

    # 方正网格
    for i in range(0, 512, 64):
        draw.line([(i, 0), (i, 512)], fill=white, width=1)
        draw.line([(0, i), (512, i)], fill=white, width=1)

    # 放射线（从中心）
    cx, cy = 256, 256
    for angle in range(0, 360, 30):
        rad = math.radians(angle)
        x2 = cx + 200 * math.cos(rad)
        y2 = cy + 200 * math.sin(rad)
        draw.line([(cx, cy), (x2, y2)], fill=white, width=2)


def draw_future_pattern(img):
    """未来社会：六边形网格、粒子流、分形"""
    draw = ImageDraw.Draw(img)
    white = (255, 255, 255, 180)

    # 六边形网格
    hex_size = 40
    for row in range(-2, 15):
        for col in range(-2, 15):
            x = col * hex_size * 1.5
            y = row * hex_size * math.sqrt(3) + (col % 2) * hex_size * math.sqrt(3) / 2
            if 0 <= x < 512 and 0 <= y < 512:
                # 绘制六边形
                points = []
                for i in range(6):
                    angle = math.radians(60 * i)
                    px = x + hex_size * math.cos(angle)
                    py = y + hex_size * math.sin(angle)
                    points.append((px, py))
                draw.polygon(points, outline=white, width=1)

    # 粒子流（小圆点）
    for _ in range(50):
        import random
        random.seed(42 + _)
        x = random.randint(0, 512)
        y = random.randint(0, 512)
        draw.ellipse([x-2, y-2, x+2, y+2], fill=white)


def generate_all_patterns(output_dir):
    """生成全部七个时代的纹样"""
    os.makedirs(output_dir, exist_ok=True)

    patterns = [
        ("era_1_pattern.png", draw_prehistoric_pattern, "史前社会"),
        ("era_2_pattern.png", draw_primitive_pattern, "原始社会"),
        ("era_3_pattern.png", draw_classical_pattern, "古典时代"),
        ("era_4_pattern.png", draw_feudal_pattern, "封建社会"),
        ("era_5_pattern.png", draw_industrial_pattern, "工业时代"),
        ("era_6_pattern.png", draw_modern_pattern, "现代社会"),
        ("era_7_pattern.png", draw_future_pattern, "未来社会"),
    ]

    for filename, draw_func, era_name in patterns:
        img = create_pattern_base()
        draw_func(img)
        output_path = os.path.join(output_dir, filename)
        img.save(output_path, 'PNG')
        print(f"生成 {era_name} 纹样: {output_path}")


if __name__ == "__main__":
    output_dir = "client/assets/common/patterns"
    generate_all_patterns(output_dir)
    print(f"\n全部 7 个时代纹样已生成到 {output_dir}/")
