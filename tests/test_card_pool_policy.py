#!/usr/bin/env python3
"""卡池配额与 5 玩法单局池规模报告的单元测试。"""

import pathlib
import sys
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import validate_docs as vd  # noqa: E402


def card(cid, ctype, plays, pool=True):
    return {"id": cid, "card_type": ctype, "in_shop_pool": pool,
            "categories": [f"play:{play}" for play in plays]}


class PoolPolicyTest(unittest.TestCase):
    def setUp(self):
        self._limits = (
            vd.POOL_MINIONS_PER_PLAY_MAX,
            vd.POOL_EFFECTS_PER_PLAY_MAX,
            vd.POOL_MATCH_MIN,
            vd.POOL_MATCH_MAX,
        )
        vd.POOL_MINIONS_PER_PLAY_MAX = 2
        vd.POOL_EFFECTS_PER_PLAY_MAX = 1
        vd.POOL_MATCH_MIN = 100
        vd.POOL_MATCH_MAX = 200

    def tearDown(self):
        (vd.POOL_MINIONS_PER_PLAY_MAX,
         vd.POOL_EFFECTS_PER_PLAY_MAX,
         vd.POOL_MATCH_MIN,
         vd.POOL_MATCH_MAX) = self._limits

    def test_minion_cap_is_enforced(self):
        minions = [card(f"m{i}", "minion", ["mammal"]) for i in range(3)]
        warnings, _ = vd.pool_policy_report(minions, [])
        self.assertTrue(any("进池随从 3 张" in w for w in warnings), warnings)

    def test_minion_cap_allows_limit(self):
        minions = [card(f"m{i}", "minion", ["mammal"]) for i in range(2)]
        warnings, _ = vd.pool_policy_report(minions, [])
        self.assertFalse(any("进池随从" in w for w in warnings), warnings)

    def test_effect_cap_is_enforced(self):
        effects = [card(f"e{i}", "effect", ["fish"]) for i in range(2)]
        warnings, _ = vd.pool_policy_report([], effects)
        self.assertTrue(any("进池效果牌 2 张" in w for w in warnings), warnings)

    def test_non_pool_cards_are_ignored(self):
        minions = [card(f"m{i}", "minion", ["mammal"], pool=False) for i in range(5)]
        warnings, summary = vd.pool_policy_report(minions, [])
        self.assertFalse(any("进池随从" in w for w in warnings), warnings)
        self.assertIn("进池 0 随从", summary)

    def test_match_range_is_reported(self):
        minions = [card("m", "minion", ["mammal"])]
        warnings, summary = vd.pool_policy_report(minions, [])
        self.assertTrue(any("越出目标" in w for w in warnings), warnings)
        self.assertIn("任意 5 玩法单局池", summary)

    def test_match_range_passes_inside_target(self):
        vd.POOL_MATCH_MIN = 0
        vd.POOL_MATCH_MAX = 500
        minions = [card("m", "minion", ["mammal"])]
        warnings, _ = vd.pool_policy_report(minions, [])
        self.assertFalse(any("越出目标" in w for w in warnings), warnings)


if __name__ == "__main__":
    unittest.main()
