#!/usr/bin/env python3
"""生成服务端内嵌的展示文本 `server/data/current/client-text.json`。

内容 key（`card.<id>.name`、`card.<id>.introduction`、`skill.<id>.name`、
`skill.<id>.text`、`skill.<id>.text.golden`）从 `client/text/<locale>.csv`
提取；界面 key 不进服务端。输出结构：

    {"default_locale": "zh-Hans", "locales": {"zh-Hans": {key: 文本}}}

由 `make data` 在 `scripts/gen_text.py` 之后执行；`--check` 检测漂移。
"""

import argparse
import csv
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import gen_card_data  # noqa: E402
import gen_text  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
TEXT_DIR = ROOT / "client" / "text"
DEFAULT_OUTPUT = ROOT / "server" / "data" / "current"
FILE = "client-text.json"
DEFAULT_LOCALE = "zh-Hans"
CONTENT_PREFIXES = ("card.", "skill.")


def _content_keys(path):
    """读取一个语言表，只保留内容 key；保持原文件顺序。"""
    entries = {}
    with path.open(encoding="utf-8", newline="") as handle:
        rows = csv.reader(handle)
        header = next(rows, None)
        if header != ["keys", path.stem]:
            raise ValueError(f"{path}: 表头必须为 keys,{path.stem}，实为 {header!r}")
        for row in rows:
            if not row:
                continue
            if len(row) != 2:
                raise ValueError(f"{path}: 每行必须为两列，实为 {row!r}")
            key, value = row
            if key.startswith(CONTENT_PREFIXES):
                entries[key] = gen_text._unescape(value)
    return entries


def build(root=ROOT):
    """返回 `client-text.json` 的确定性文本。"""
    text_dir = pathlib.Path(root) / "client" / "text"
    paths = sorted(text_dir.glob("*.csv"))
    if not any(path.stem == DEFAULT_LOCALE for path in paths):
        raise ValueError(f"{text_dir}: 缺少默认语言文本表 {DEFAULT_LOCALE}.csv")
    locales = {path.stem: _content_keys(path) for path in paths}
    bundle = {"default_locale": DEFAULT_LOCALE, "locales": locales}
    return gen_card_data.dumps(bundle)


def check(output_dir=DEFAULT_OUTPUT):
    """比较当前生成结果与已提交数据；返回差异文件名列表。"""
    path = pathlib.Path(output_dir) / FILE
    data = build(ROOT)
    if not path.exists() or path.read_text(encoding="utf-8") != data:
        return [FILE]
    return []


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="检测生成数据是否漂移，有差异退出 1")
    parser.add_argument("--output", default=str(DEFAULT_OUTPUT), help="输出目录")
    args = parser.parse_args(argv)
    if args.check:
        drift = check(args.output)
        if drift:
            print(f"服务端文本漂移 {len(drift)} 个文件：{', '.join(drift)}")
            return 1
        print("服务端文本无漂移")
        return 0
    out = pathlib.Path(args.output)
    out.mkdir(parents=True, exist_ok=True)
    (out / FILE).write_text(build(ROOT), encoding="utf-8")
    print(f"已生成 {FILE} 到 {args.output}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
