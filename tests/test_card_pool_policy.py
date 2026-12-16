#!/usr/bin/env python3
"""启用子集配额、星级覆盖、单局池报告与英雄约束的单元测试。"""

import pathlib
import sys
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import validate_docs as vd  # noqa: E402


def card(cid, ctype, plays, pool=True, enabled=True, level=1):
    return {"id": cid, "card_type": ctype, "in_shop_pool": pool,
            "enabled": enabled, "level": level,
            "categories": [f"play:{play}" for play in plays]}


def hero(cid, plays, enabled=True, skills=()):
    return {"id": cid, "enabled": enabled, "skills": list(skills),
            "categories": [f"play:{play}" for play in plays]}


class PoolPolicyTest(unittest.TestCase):
    def setUp(self):
        self._limits = (
            vd.POOL_MINIONS_PER_PLAY_MAX,
            vd.POOL_EFFECTS_PER_PLAY_MAX,
            vd.POOL_MATCH_MIN,
            vd.POOL_MATCH_MAX,
            vd.HERO_ENABLED_COUNT,
            vd.HERO_GENERIC_MIN,
        )
        vd.POOL_MINIONS_PER_PLAY_MAX = 2
        vd.POOL_EFFECTS_PER_PLAY_MAX = 1
        vd.POOL_MATCH_MIN = 0
        vd.POOL_MATCH_MAX = 1000
        vd.HERO_ENABLED_COUNT = 0
        vd.HERO_GENERIC_MIN = 0

    def tearDown(self):
        (vd.POOL_MINIONS_PER_PLAY_MAX,
         vd.POOL_EFFECTS_PER_PLAY_MAX,
         vd.POOL_MATCH_MIN,
         vd.POOL_MATCH_MAX,
         vd.HERO_ENABLED_COUNT,
         vd.HERO_GENERIC_MIN) = self._limits

    def test_minion_cap_is_enforced_for_enabled_cards(self):
        minions = [card(f"m{i}", "minion", ["mammal"]) for i in range(3)]
        violations, _, _ = vd.pool_policy_report(minions, [], {})
        self.assertTrue(any("启用随从 3 张" in v for v in violations), violations)

    def test_disabled_or_non_pool_cards_are_ignored(self):
        minions = [
            card("a", "minion", ["mammal"]),
            card("b", "minion", ["mammal"], enabled=False),
            card("c", "minion", ["mammal"], pool=False),
        ]
        violations, _, summary = vd.pool_policy_report(minions, [], {})
        self.assertFalse(any("超过上限" in v for v in violations), violations)
        self.assertIn("启用 1 随从", summary)

    def test_effect_cap_is_enforced(self):
        effects = [card(f"e{i}", "effect", ["fish"]) for i in range(2)]
        violations, _, _ = vd.pool_policy_report(effects, [], {})
        self.assertTrue(any("启用效果牌 2 张" in v for v in violations), violations)

    def test_star_coverage_violation_is_reported(self):
        minions = [card(f"m{i}", "minion", ["mammal"], level=1) for i in range(1)]
        violations, _, _ = vd.pool_policy_report(minions, [], {})
        self.assertTrue(any("1 星启用随从最少" in v for v in violations), violations)

    def test_match_range_is_report_only(self):
        vd.POOL_MATCH_MIN = 100
        vd.POOL_MATCH_MAX = 200
        minions = [card("m", "minion", ["mammal"])]
        violations, notes, summary = vd.pool_policy_report(minions, [], {})
        self.assertFalse(any("单局池" in v for v in violations), violations)
        self.assertTrue(any("越出报告区间" in n for n in notes), notes)
        self.assertIn("任意 5 玩法单局池", summary)

    def test_hero_requirements(self):
        vd.HERO_ENABLED_COUNT = 2
        vd.HERO_GENERIC_MIN = 2
        skill_map = {
            "generic": {"id": "generic", "_rendered_effects": "Aura|ModifyStats|friendly:all|attack=1"},
            "plant": {"id": "plant", "_rendered_effects": "Aura|ModifyStats|friendly:all:playstyle=plant|attack=1"},
        }
        heroes = [
            hero("h1", ["plant"], skills=["plant"]),
            hero("h2", ["mammal"], skills=["generic"]),
        ]
        violations, _, summary = vd.pool_policy_report([], heroes, skill_map)
        self.assertTrue(any("通用英雄" in v for v in violations), violations)
        self.assertTrue(any("缺少玩法覆盖" in v for v in violations), violations)
        self.assertIn("启用英雄 2 张", summary)


if __name__ == "__main__":
    unittest.main()
