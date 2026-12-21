"""构筑指引挖掘测试."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from train.build_guide import (
    GUIDE_SCHEMA,
    BoardRecord,
    build_guide,
    catalog_hash,
    load_cards,
    mine_cores,
)


def _cards(path: Path) -> Path:
    data = [
        {"id": "a", "card_type": "minion", "level": 1},
        {"id": "b", "card_type": "minion", "level": 3},
        {"id": "c", "card_type": "minion", "level": 6},
        {"id": "spell", "card_type": "effect", "level": 2},
    ]
    path.write_text(json.dumps(data), encoding="utf-8")
    return path


def _game(
    *,
    placement: int,
    cards: list[str],
    truncated: bool = False,
) -> dict[str, object]:
    board = [
        {"position": index, "card_id": card_id, "attack": 2, "health": 3}
        for index, card_id in enumerate(cards)
    ]
    return {
        "truncated": truncated,
        "seats": [
            {"seat": 0, "placement": placement, "board": board},
            {"seat": 1, "placement": 8, "board": [{"card_id": "a", "attack": 1, "health": 1}]},
        ],
    }


def test_load_cards_and_catalog_hash(tmp_path: Path) -> None:
    cards = load_cards(_cards(tmp_path / "cards.json"))
    assert cards["a"].level == 1
    assert cards["spell"].minion is False
    assert len(catalog_hash(tmp_path / "cards.json")) == 16


def test_mine_cores_ranks_and_carries_levels(tmp_path: Path) -> None:
    cards = load_cards(_cards(tmp_path / "cards.json"))
    boards = [
        BoardRecord(cards=frozenset({"a", "b", "c"}), placement=1, power=30),
        BoardRecord(cards=frozenset({"a", "b"}), placement=1, power=20),
        BoardRecord(cards=frozenset({"a", "b"}), placement=2, power=10),
        BoardRecord(cards=frozenset({"a", "c"}), placement=3, power=12),
    ]
    cores = mine_cores(boards, cards, min_support=2, max_core=3, limit=5)
    by_cards = {tuple(card["card_id"] for card in core["cards"]): core for core in cores}
    assert core_levels(by_cards[("a", "b")]) == [1, 3]
    assert by_cards[("a", "b")]["support"] == 3
    assert by_cards[("a", "b")]["mean_placement"] == 1.3333
    assert by_cards[("a", "b")]["win_rate"] == 0.6667
    # 三条 core 里最高支持度且名次最好的核心排在前面
    assert cores[0]["cards"] == [
        {"card_id": "a", "level": 1},
        {"card_id": "b", "level": 3},
    ]


def core_levels(core: dict[str, Any]) -> list[int]:
    return [int(card["level"]) for card in core["cards"]]


def test_build_guide_filters_truncated_and_top_n(tmp_path: Path) -> None:
    cards = _cards(tmp_path / "cards.json")
    rows = [
        _game(placement=1, cards=["a", "b"]),
        _game(placement=2, cards=["a", "b"]),
        _game(placement=3, cards=["a", "b"]),
        _game(placement=1, cards=["a", "b"], truncated=True),
        _game(placement=1, cards=["spell"]),
    ]
    path = tmp_path / "games.jsonl"
    path.write_text("\n".join(json.dumps(row) for row in rows) + "\n", encoding="utf-8")
    guide = build_guide([path], cards, min_support=2, max_core=2, limit=5, top_n=2)
    assert guide["schema"] == GUIDE_SCHEMA
    assert guide["boards"] == 2
    assert len(guide["cores"]) == 1
    assert [card["card_id"] for card in guide["cores"][0]["cards"]] == ["a", "b"]
    assert guide["cores"][0]["support"] == 2
