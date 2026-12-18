#!/usr/bin/env python3
"""卡牌与服务端/客户端数据生成器测试：数量、展示费用、确定性与漂移检测。"""

import json
import pathlib
import re
import subprocess
import sys
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import gen_card_data  # noqa: E402
import gen_client_data  # noqa: E402
import validate_docs  # noqa: E402


class GenCardDataTest(unittest.TestCase):
    def test_counts_and_sorted_ids(self):
        data = json.loads(gen_card_data.build(ROOT)["cards.json"])
        self.assertEqual(sum(c["card_type"] == "minion" for c in data), 512)
        self.assertEqual([c["id"] for c in data], sorted(c["id"] for c in data))

    def test_skills_and_non_pool_cards(self):
        out = gen_card_data.build(ROOT)
        self.assertNotIn("tokens.json", out)
        skills_dir = ROOT / "docs/current/product/content/entities/skills"
        expected = sum(1 for path in skills_dir.glob("*.md") if path.name != "README.md")
        self.assertEqual(len(json.loads(out["skills.json"])), expected)
        cards = json.loads(out["cards.json"])
        non_pool = {c["id"] for c in cards if not c["in_shop_pool"]}
        self.assertLessEqual(
            {"hela-cell-token", "seedling", "synthetic-cell-token", "triple-reward"},
            non_pool)

    def test_skill_effects_are_structured(self):
        skills = json.loads(gen_card_data.build(ROOT)["skills.json"])
        skill = next(s for s in skills if s["id"] == "division-of-labor")
        self.assertIsInstance(skill["effects"], list)
        self.assertEqual(skill["effects"][0]["trigger"], "on_activate")
        self.assertEqual(skill["effects"][0]["selector"]["kind"], "side")

    def test_build_is_deterministic(self):
        self.assertEqual(gen_card_data.build(ROOT), gen_card_data.build(ROOT))

    def test_check_mode_detects_drift(self):
        self.assertEqual(subprocess.run([sys.executable, "scripts/gen_card_data.py", "--check"],
                         cwd=ROOT).returncode, 0)

    def test_card_entry_defaults_enabled_false(self):
        base = {"id": "x", "card_type": "minion", "taxon": "t", "level": 1,
                "era": "primitive", "attack": 1, "health": 1}
        self.assertIs(gen_card_data.card_entry(base)["enabled"], False)
        self.assertIs(
            gen_card_data.card_entry({**base, "enabled": True})["enabled"], True)
        hero = gen_card_data.hero_entry({"id": "x", "categories": []})
        self.assertIs(hero["enabled"], False)

    def test_card_entry_carries_aura_core(self):
        entry = gen_card_data.card_entry({
            "id": "x", "card_type": "minion", "taxon": "t", "level": 1,
            "era": "primitive", "attack": 1, "health": 1,
        })
        self.assertIs(entry["aura_core"], False)
        entry = gen_card_data.card_entry({
            "id": "y", "card_type": "minion", "taxon": "t", "level": 1,
            "era": "primitive", "attack": 1, "health": 1, "aura_core": True,
        })
        self.assertIs(entry["aura_core"], True)

    def test_card_entry_defaults_to_inventory(self):
        base = {"id": "x", "card_type": "minion", "taxon": "t", "level": 1,
                "era": "primitive", "attack": 1, "health": 1}
        self.assertIs(gen_card_data.card_entry(base)["in_shop_pool"], False)
        self.assertIs(
            gen_card_data.card_entry({**base, "in_shop_pool": True})["in_shop_pool"],
            True)

    def test_scientist_flag_follows_named_tier_a(self):
        out = gen_card_data.build(ROOT)
        cards = {card["id"]: card for card in json.loads(out["cards.json"])}
        heroes = json.loads(out["heroes.json"])
        named = {
            entry["id"]
            for entry in validate_docs.parse_named_cards()
            if entry["tier"] == "A"
        }
        self.assertEqual({card_id for card_id, card in cards.items() if card["scientist"]},
                         named)
        self.assertEqual({hero["id"] for hero in heroes if hero["scientist"]},
                         named & {hero["id"] for hero in heroes})
        self.assertTrue(cards["einstein"]["scientist"])
        self.assertFalse(cards["archer"]["scientist"])
        self.assertFalse(gen_card_data.card_entry({
            "id": "x", "card_type": "minion", "taxon": "t", "level": 1,
            "era": "primitive", "attack": 1, "health": 1,
        })["scientist"])

    def test_config_matches_economy_doc(self):
        cfg = json.loads(gen_card_data.build(ROOT)["config.json"])
        text = (ROOT / "docs/current/product/systems/economy-and-numbers.md").read_text()
        costs = [int(n) for n in re.findall(r"\| [^|]+ → [^|]+ \| (\d+) \|", text)]
        self.assertEqual(costs, [4, 5, 6, 7, 8, 9])
        self.assertEqual(cfg["era_costs"], costs)
        for row in cfg["shop_weights"]:
            self.assertEqual(len(row), 7)


class GenClientDataTest(unittest.TestCase):
    def _bundle(self):
        return json.loads(gen_client_data.build(ROOT)[gen_client_data.FILE])

    def test_card_and_skill_counts(self):
        bundle = self._bundle()
        cards = bundle["cards"]
        skills = bundle["skills"]
        self.assertEqual(len(skills), 623)
        self.assertEqual(len(cards), 348)
        heroes = bundle["heroes"]
        self.assertEqual(len(heroes), 32)
        self.assertEqual([hero["id"] for hero in heroes],
                         sorted(hero["id"] for hero in heroes))
        self.assertEqual([card["id"] for card in cards], sorted(card["id"] for card in cards))
        self.assertTrue(all("enabled" not in item for item in (*cards, *heroes)))

    def test_sections_match_server_tables(self):
        """下发内容与规则数据同源：只取启用项，cards 额外附展示费用，不下发 enabled。"""
        bundle = self._bundle()
        tables = gen_card_data.build(ROOT)

        def client_entry(entry):
            entry = dict(entry)
            entry.pop("enabled", None)
            return entry

        expected_heroes = [
            client_entry(hero) for hero in json.loads(tables["heroes.json"])
            if hero["enabled"]
        ]
        self.assertEqual(bundle["heroes"], expected_heroes)
        self.assertEqual(bundle["skills"], json.loads(tables["skills.json"]))
        self.assertEqual(bundle["taxonomy"], json.loads(tables["taxonomy.json"]))
        expected_cards = [
            {**client_entry(card), "display_cost": 3 if card["card_type"] == "minion"
             else card["cost"]}
            for card in json.loads(tables["cards.json"]) if card["enabled"]
        ]
        self.assertEqual(bundle["cards"], expected_cards)

    def test_version_is_content_hash(self):
        bundle = self._bundle()
        sections = {
            name: bundle[name]
            for name in (*gen_client_data.TABLE_SECTIONS, "avatars")
        }
        self.assertEqual(bundle["version"], gen_client_data.content_version(sections))
        self.assertRegex(bundle["version"], r"^[0-9a-f]{16}$")

    def test_display_cost(self):
        cards = self._bundle()["cards"]
        for card in cards:
            if card["card_type"] == "minion":
                self.assertEqual(card["display_cost"], 3, card["id"])
            else:
                self.assertIsInstance(card["display_cost"], int, card["id"])

    def test_client_content_only_contains_enabled_pool_cards(self):
        bundle = self._bundle()
        self.assertTrue(all(card["in_shop_pool"] for card in bundle["cards"]))
        for card in bundle["cards"]:
            if card["card_type"] == "minion":
                self.assertEqual(card["display_cost"], 3, card["id"])

    def test_build_is_deterministic(self):
        self.assertEqual(gen_client_data.build(ROOT), gen_client_data.build(ROOT))

    def test_check_mode_detects_drift(self):
        self.assertEqual(subprocess.run([sys.executable, "scripts/gen_client_data.py", "--check"],
                                        cwd=ROOT).returncode, 0)


if __name__ == "__main__":
    unittest.main()
