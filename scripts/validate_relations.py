#!/usr/bin/env python3
"""校验商店协同关系表与当前卡表一致。

检查项：
- `schema_version` 受支持；
- `catalog_hash` 与卡牌、英雄、技能 id 的 FNV-1a 指纹一致；
- 卡牌-卡牌、卡牌-英雄的所有 id 都存在于当前目录，相关性在 0..10；
- 卡牌-卡牌不包含自引用。

用法：python3 scripts/validate_relations.py
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "server" / "data" / "current"
RELATIONS = DATA / "relations.json"
SUPPORTED_SCHEMA = 1
FNV_OFFSET = 0xCBF29CE484222325
FNV_PRIME = 0x100000001B3


def catalog_hash(cards: list[dict], heroes: list[dict], skills: list[dict]) -> str:
    """与 ai_core::catalog_hash 同口径：卡牌 id、英雄 id、全部技能 id 的 FNV-1a。"""

    value = FNV_OFFSET

    def feed(raw: str) -> None:
        nonlocal value
        for byte in raw.encode("utf-8"):
            value ^= byte
            value = (value * FNV_PRIME) & 0xFFFFFFFFFFFFFFFF
        value ^= 0xFF
        value = (value * FNV_PRIME) & 0xFFFFFFFFFFFFFFFF

    for card in sorted(cards, key=lambda item: item["id"]):
        feed(card["id"])
    for hero in sorted(heroes, key=lambda item: item["id"]):
        feed(hero["id"])
    for skill in sorted(skills, key=lambda item: item["id"]):
        feed(skill["id"])
    return f"{value:016x}"


def load(path: Path):
    with path.open(encoding="utf-8") as handle:
        return json.load(handle)


def fail(message: str) -> None:
    print(f"relations.json: {message}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    cards = load(DATA / "cards.json")
    heroes = load(DATA / "heroes.json")
    skills = load(DATA / "skills.json")
    relations = load(RELATIONS)

    if relations.get("schema_version") != SUPPORTED_SCHEMA:
        fail(f"不支持的 schema_version {relations.get('schema_version')}")

    expected = catalog_hash(cards, heroes, skills)
    actual = relations.get("catalog_hash")
    if actual != expected:
        fail(f"catalog_hash 不匹配：表为 {actual}，当前卡表为 {expected}；请重跑 make ai-relations")

    card_ids = {card["id"] for card in cards}
    hero_ids = {hero["id"] for hero in heroes}

    def check_rows(table: str, rows: dict, allowed_targets: set[str]) -> int:
        count = 0
        for card_id, row in rows.items():
            if card_id not in card_ids:
                fail(f"{table} 的卡牌 id {card_id} 不在卡表中")
            for target, relevance in row.items():
                if table == "card_card" and target == card_id:
                    fail(f"{table} 出现自引用 {card_id}")
                if target not in allowed_targets:
                    fail(f"{table}.{card_id} 的目标 {target} 不在卡表中")
                if not isinstance(relevance, int) or not 0 <= relevance <= 10:
                    fail(f"{table}.{card_id}.{target} 的相关性 {relevance!r} 超出 0..10")
                count += 1
        return count

    card_count = check_rows("card_card", relations.get("card_card", {}), card_ids)
    hero_count = check_rows("card_hero", relations.get("card_hero", {}), hero_ids)

    print(
        "relations.json: OK "
        f"({len(relations.get('card_card', {}))} 张卡、{card_count} 条卡-卡关系；"
        f"{len(relations.get('card_hero', {}))} 张卡、{hero_count} 条卡-英雄关系)"
    )


if __name__ == "__main__":
    main()
