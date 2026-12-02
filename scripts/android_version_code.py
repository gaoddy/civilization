#!/usr/bin/env python3
"""Android versionCode：读取、递增与写回 client/export_presets.cfg。

子命令：

- `show`：打印所有 `version/code`（逗号分隔），值不一致时在 stderr 警告；
- `next`：打印最大值 + 1，供发布流程选用新版本号；
- `commit --code N`：把所有 `version/code` 行改写为 N，原子写回。

`--presets PATH` 可指向任意预设文件，便于测试；默认 `client/export_presets.cfg`。
"""

from __future__ import annotations

import argparse
import os
import pathlib
import re
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
DEFAULT_PRESETS = ROOT / "client" / "export_presets.cfg"
PATTERN = re.compile(r"^version/code=(\d+)$", re.MULTILINE)


def codes_of(path: pathlib.Path) -> list[int]:
    text = path.read_text(encoding="utf-8")
    codes = [int(match.group(1)) for match in PATTERN.finditer(text)]
    if not codes:
        raise SystemExit("export_presets.cfg 中找不到 version/code")
    return codes


def commit(path: pathlib.Path, code: int) -> None:
    text = path.read_text(encoding="utf-8")
    if not PATTERN.search(text):
        raise SystemExit("export_presets.cfg 中找不到 version/code")
    updated = re.sub(PATTERN, f"version/code={code}", text)
    # 原子写：先写同目录临时文件，再 os.replace，避免中途失败留下半个文件。
    descriptor, temporary = tempfile.mkstemp(prefix=path.name + ".", dir=str(path.parent))
    try:
        with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
            handle.write(updated)
        os.chmod(temporary, path.stat().st_mode & 0o777)
        os.replace(temporary, path)
    except BaseException:
        try:
            os.unlink(temporary)
        except OSError:
            pass
        raise


def positive_code(raw: str) -> int:
    """versionCode 只接受正整数（`^[1-9][0-9]*$`）；0、负数、前导零与非数字都按参数错误处理。"""
    if not re.fullmatch(r"[1-9][0-9]*", raw):
        raise argparse.ArgumentTypeError(f"versionCode 必须是正整数：{raw!r}")
    return int(raw)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Android versionCode 读写")
    sub = parser.add_subparsers(dest="command", required=True)

    def add_command(name: str, description: str) -> argparse.ArgumentParser:
        target = sub.add_parser(name, help=description)
        target.add_argument(
            "--presets",
            type=pathlib.Path,
            default=DEFAULT_PRESETS,
            help="导出预设文件路径",
        )
        return target

    add_command("show", "打印当前 version/code")
    add_command("next", "打印下一个 version/code")
    commit_parser = add_command("commit", "写回新的 version/code")
    commit_parser.add_argument("--code", required=True, type=positive_code, help="要写入的 versionCode（正整数）")

    args = parser.parse_args(argv)

    if args.command == "show":
        codes = codes_of(args.presets)
        print(",".join(str(code) for code in codes))
        if len(set(codes)) > 1:
            print(f"警告：version/code 不一致：{', '.join(str(code) for code in codes)}", file=sys.stderr)
        return 0

    if args.command == "next":
        print(max(codes_of(args.presets)) + 1)
        return 0

    commit(args.presets, args.code)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
