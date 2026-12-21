"""从训练/评测逐局明细挖掘构筑指引 cores.

读取 `train-games.jsonl` / `eval-games.jsonl`, 取未截断对局中名次靠前座位的
终局棋盘, 按紧凑卡牌集合做频繁项集挖掘; 每条 core 带上随从等级(卡表 level)
与样本量/平均名次/吃鸡率, 写成训练可消费的 `build-guide.json`.
"""

from __future__ import annotations

import argparse
import json
from collections import Counter
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

#: `build-guide.json` 结构版本.
GUIDE_SCHEMA = 1


@dataclass(frozen=True)
class CardInfo:
    """卡表中构筑指引需要的字段."""

    card_id: str
    level: int
    minion: bool


@dataclass(frozen=True)
class BoardRecord:
    """一条候选终局棋盘: 去重随从 id 集合与名次/战力."""

    cards: frozenset[str]
    placement: int
    power: int


def load_cards(path: Path) -> dict[str, CardInfo]:
    """读取卡表 id -> 等级与是否随从."""
    raw = json.loads(path.read_text(encoding="utf-8"))
    cards: dict[str, CardInfo] = {}
    for entry in raw if isinstance(raw, list) else []:
        if not isinstance(entry, dict):
            continue
        card_id = entry.get("id")
        if not isinstance(card_id, str):
            continue
        level = entry.get("level")
        cards[card_id] = CardInfo(
            card_id=card_id,
            level=int(level) if isinstance(level, (int, float)) and level > 0 else 0,
            minion=entry.get("card_type") == "minion",
        )
    return cards


def catalog_hash(cards_path: Path) -> str:
    """与 Rust `train_orchestrator::catalog::current_catalog_hash` 同口径的指纹."""
    base = cards_path.parent

    def ids(name: str, *, sort_dedup: bool) -> list[str]:
        path = base / name
        if not path.is_file():
            return []
        data = json.loads(path.read_text(encoding="utf-8"))
        values = [
            entry["id"]
            for entry in data
            if isinstance(entry, dict) and isinstance(entry.get("id"), str)
        ]
        if sort_dedup:
            values = sorted(set(values))
        return values

    cards = ids("cards.json", sort_dedup=True)
    heroes = ids("heroes.json", sort_dedup=True)
    skills = ids("skills.json", sort_dedup=False)
    digest = 0xCBF29CE484222325
    mask = 0xFFFFFFFFFFFFFFFF
    for card_id in (*cards, *heroes, *skills):
        for byte in card_id.encode():
            digest ^= byte
            digest = (digest * 0x100000001B3) & mask
        digest ^= 0xFF
        digest = (digest * 0x100000001B3) & mask
    return f"{digest:016x}"


def load_boards(
    paths: Sequence[Path], cards: dict[str, CardInfo], top_n: int
) -> list[BoardRecord]:
    """收集名次 <= top_n 的未截断对局终局棋盘."""
    boards: list[BoardRecord] = []
    for path in paths:
        for line in path.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            try:
                game = json.loads(line)
            except json.JSONDecodeError:
                continue
            if not isinstance(game, dict) or game.get("truncated"):
                continue
            for seat in game.get("seats") or []:
                if not isinstance(seat, dict):
                    continue
                placement = seat.get("placement")
                if not isinstance(placement, int) or not (1 <= placement <= top_n):
                    continue
                card_ids: set[str] = set()
                power = 0
                for minion in seat.get("board") or []:
                    if not isinstance(minion, dict):
                        continue
                    card_id = minion.get("card_id")
                    if not isinstance(card_id, str):
                        continue
                    info = cards.get(card_id)
                    if info is None or not info.minion or info.level <= 0:
                        continue
                    card_ids.add(card_id)
                    power += int(minion.get("attack") or 0) + int(minion.get("health") or 0)
                if card_ids:
                    boards.append(
                        BoardRecord(
                            cards=frozenset(card_ids),
                            placement=placement,
                            power=power,
                        )
                    )
    return boards


def _item_masks(boards: Sequence[BoardRecord]) -> dict[str, int]:
    masks: dict[str, int] = {}
    for index, board in enumerate(boards):
        bit = 1 << index
        for card in board.cards:
            masks[card] = masks.get(card, 0) | bit
    return masks


def _support(mask: int) -> int:
    return mask.bit_count()


def _candidates(prev: list[tuple[str, ...]]) -> list[tuple[str, ...]]:
    """Apriori 连接: 仅合并前缀相同、末项不同的有序项集."""
    ordered = sorted(prev)
    out: list[tuple[str, ...]] = []
    for i, left in enumerate(ordered):
        for right in ordered[i + 1 :]:
            if left[:-1] != right[:-1]:
                continue
            out.append((*left, right[-1]))
    return out


def _mask_indices(mask: int) -> Iterable[int]:
    while mask:
        low = mask & -mask
        yield low.bit_length() - 1
        mask ^= low


def mine_cores(
    boards: Sequence[BoardRecord],
    cards: dict[str, CardInfo],
    *,
    min_support: int,
    max_core: int,
    limit: int,
    diversity: float = 0.75,
) -> list[dict[str, Any]]:
    """频繁项集挖掘, 按平均名次升序、支持度降序选出多样化 cores."""
    if not boards or min_support < 1 or max_core < 2 or limit < 1:
        return []
    masks = _item_masks(boards)
    items: list[tuple[str, ...]] = [
        (item,) for item, mask in masks.items() if _support(mask) >= min_support
    ]
    found: list[dict[str, Any]] = []
    prev = sorted(items)
    for size in range(2, max_core + 1):
        next_frequent: dict[tuple[str, ...], int] = {}
        for candidate in _candidates(prev):
            mask = masks[candidate[0]]
            for item in candidate[1:]:
                mask &= masks[item]
                if _support(mask) < min_support:
                    break
            if _support(mask) >= min_support:
                next_frequent[candidate] = mask
        if not next_frequent:
            break
        prev = sorted(next_frequent)
        for itemset, mask in next_frequent.items():
            indices = list(_mask_indices(mask))
            support = len(indices)
            mean_placement = sum(boards[i].placement for i in indices) / support
            win_rate = sum(1 for i in indices if boards[i].placement == 1) / support
            mean_power = sum(boards[i].power for i in indices) / support
            found.append(
                {
                    "cards": [
                        {"card_id": card, "level": cards[card].level}
                        for card in sorted(itemset)
                    ],
                    "size": size,
                    "support": support,
                    "mean_placement": round(mean_placement, 4),
                    "win_rate": round(win_rate, 4),
                    "mean_power": round(mean_power, 2),
                }
            )
    if not found:
        return []
    found.sort(
        key=lambda core: (
            core["mean_placement"],
            -core["support"],
            tuple(card["card_id"] for card in core["cards"]),
        )
    )
    selected: list[dict[str, Any]] = []
    selected_sets: list[set[str]] = []
    for core in found:
        current = {card["card_id"] for card in core["cards"]}
        if any(
            len(current & other) / len(current | other) > diversity
            for other in selected_sets
        ):
            continue
        selected.append(core)
        selected_sets.append(current)
        if len(selected) >= limit:
            break
    return selected


def build_guide(
    inputs: Sequence[Path],
    cards_path: Path,
    *,
    min_support: int = 10,
    max_core: int = 4,
    limit: int = 32,
    top_n: int = 4,
) -> dict[str, Any]:
    """生成构筑指引字典, 便于 CLI 与测试复用."""
    cards = load_cards(cards_path)
    boards = load_boards(inputs, cards, top_n)
    placement_counts = Counter(board.placement for board in boards)
    cores = mine_cores(
        boards,
        cards,
        min_support=min_support,
        max_core=max_core,
        limit=limit,
    )
    return {
        "schema": GUIDE_SCHEMA,
        "catalog_hash": catalog_hash(cards_path),
        "min_support": min_support,
        "max_core": max_core,
        "top_n": top_n,
        "source_files": [str(path) for path in inputs],
        "boards": len(boards),
        "placement_counts": {str(k): v for k, v in sorted(placement_counts.items())},
        "cores": cores,
    }


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="python -m train.build_guide",
        description="从逐局明细挖掘最强棋盘组合构筑指引",
    )
    parser.add_argument("inputs", nargs="+", type=Path, help="train-games.jsonl / eval-games.jsonl")
    parser.add_argument(
        "--cards",
        type=Path,
        default=Path("server/data/current/cards.json"),
        help="卡表路径(默认 server/data/current/cards.json)",
    )
    parser.add_argument("--out", type=Path, required=True, help="输出的 build-guide.json")
    parser.add_argument("--min-support", type=int, default=10, help="核心组合最少出现的棋盘数")
    parser.add_argument("--max-core", type=int, default=4, help="核心组合最多随从数")
    parser.add_argument("--limit", type=int, default=32, help="最多保留的核心组合数")
    parser.add_argument("--top-n", type=int, default=4, help="只统计名次 <= top_n 的座位")
    args = parser.parse_args(argv)
    if args.min_support < 1:
        parser.error("--min-support 必须 >= 1")
    if args.max_core < 2:
        parser.error("--max-core 必须 >= 2")
    guide = build_guide(
        args.inputs,
        args.cards,
        min_support=args.min_support,
        max_core=args.max_core,
        limit=args.limit,
        top_n=args.top_n,
    )
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps(guide, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(
        f"构筑指引: {len(guide['cores'])} 条核心组合, 来自 {guide['boards']} 个前 {args.top_n} 棋盘"
        f" (min_support={args.min_support}, max_core={args.max_core}) -> {args.out}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
