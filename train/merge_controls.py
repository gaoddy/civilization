"""合并多个种子的对照数据：拼接观测、偏移行号与组号,供一次排序训练使用。"""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import Any

#: 各源表头必须一致的字段;不一致说明数据口径不同、不能混训。
SAME_FIELDS = (
    "schema",
    "catalog_hash",
    "obs_dim",
    "schema_version",
    "weights_version",
    "card_count",
    "hero_count",
    "skill_count",
    "ablate_features",
)


def _read_lines(path: Path) -> list[str]:
    if not path.is_file():
        raise ValueError(f"缺少文件：{path}")
    return [line for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def merge_controls(sources: Sequence[Path], out: Path) -> None:
    """把 `sources` 各目录的 pairs/obs/controls 依次拼成 `out` 下的一份数据集。"""
    if not sources:
        raise ValueError("至少需要一个源目录")
    headers: list[dict[str, Any]] = []
    pair_rows: list[str] = []
    meta_rows: list[str] = []
    obs_parts: list[bytes] = []
    row_offset = 0
    group_offset = 0
    games = 0
    for source in sources:
        lines = _read_lines(source / "pairs.jsonl")
        header = json.loads(lines[0])
        if headers:
            for field in SAME_FIELDS:
                if header.get(field) != headers[0].get(field):
                    raise ValueError(
                        f"{source} 的 {field} 与首个源不一致："
                        f"{header.get(field)!r} != {headers[0].get(field)!r}"
                    )
        headers.append(header)
        rows = lines[1:]
        meta = _read_lines(source / "controls.jsonl")
        if len(rows) != len(meta) or len(rows) != int(header["pairs"]):
            raise ValueError(f"{source} 的行数与表头、controls.jsonl 不符")
        obs_bytes = (source / "obs.bin").read_bytes()
        if len(obs_bytes) != int(header["samples"]) * int(header["obs_dim"]) * 4:
            raise ValueError(f"{source} 的 obs.bin 字节数与表头不符")
        for row in rows:
            value = json.loads(row)
            value["obs_a"] += row_offset
            value["obs_b"] += row_offset
            pair_rows.append(json.dumps(value, ensure_ascii=False))
        max_group = -1
        for row in meta:
            value = json.loads(row)
            max_group = max(max_group, int(value["group"]))
            value["group"] = int(value["group"]) + group_offset
            meta_rows.append(json.dumps(value, ensure_ascii=False))
        obs_parts.append(obs_bytes)
        row_offset += int(header["samples"])
        group_offset += max_group + 1
        games += int(header.get("games", 0))

    merged = dict(headers[0])
    merged["pairs"] = len(pair_rows)
    merged["samples"] = len(pair_rows) * 2
    merged["games"] = games
    merged["strategy_version"] = "merged-" + "-".join(str(h.get("seed")) for h in headers)
    out.mkdir(parents=True, exist_ok=True)
    (out / "obs.bin").write_bytes(b"".join(obs_parts))
    (out / "controls.jsonl").write_text("\n".join(meta_rows) + "\n", encoding="utf-8")
    body = [json.dumps(merged, ensure_ascii=False), *pair_rows]
    (out / "pairs.jsonl").write_text("\n".join(body) + "\n", encoding="utf-8")


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="python -m train.merge_controls",
        description="合并多个种子的 control-pairs 产物。",
    )
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("sources", nargs="+", type=Path)
    args = parser.parse_args(argv)
    try:
        merge_controls(args.sources, args.out)
    except (OSError, ValueError) as error:
        print(f"错误：{error}", file=sys.stderr)
        return 1
    print(f"合并完成：{len(args.sources)} 个源 → {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
