#!/usr/bin/env python3
"""validate_docs.py 的卡牌出处分节校验单元测试（标准库 unittest）。

运行：python3 -m unittest discover -s tests -v
"""

import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "scripts"))

import validate_docs as vd  # noqa: E402


class SourceSectionTest(unittest.TestCase):
    def test_missing_section_returns_none(self):
        self.assertIsNone(vd.source_section("# 卡\n\n## 效果\n\n无\n"))

    def test_section_returns_body(self):
        text = "# 卡\n\n## 效果\n\n无\n\n## 出处\n\n史实考据。\n"
        self.assertEqual(vd.source_section(text), "史实考据。")

    def test_empty_section_returns_empty_string(self):
        text = "# 卡\n\n## 出处\n\n## 其他\n\n内容\n"
        self.assertEqual(vd.source_section(text), "")

    def test_section_stops_at_next_heading(self):
        text = "## 出处\n\n考据一句。\n\n## 其他\n\n不应包含\n"
        self.assertEqual(vd.source_section(text), "考据一句。")


class AuraCoreTest(unittest.TestCase):
    def test_aura_core_requires_aura_skill(self):
        doc = {"id": "x", "card_type": "minion", "skills": ["plain-skill"], "aura_core": True}
        skill_map = {"plain-skill": {"effects": [{"trigger": "on_play"}]}}
        messages = vd.aura_core_errors(doc, skill_map)
        self.assertTrue(messages)

    def test_aura_core_absent_without_aura_skill_is_fine(self):
        doc = {"id": "x", "card_type": "minion", "skills": ["plain-skill"]}
        skill_map = {"plain-skill": {"effects": [{"trigger": "on_play"}]}}
        self.assertEqual(vd.aura_core_errors(doc, skill_map), [])

    def test_aura_skill_without_declaration_fails(self):
        doc = {"id": "x", "card_type": "minion", "skills": ["aura-skill"]}
        skill_map = {"aura-skill": {"effects": [{"trigger": "aura"}]}}
        self.assertTrue(vd.aura_core_errors(doc, skill_map))

    def test_conditional_aura_requires_declaration(self):
        doc = {"id": "x", "card_type": "minion", "skills": ["cond-skill"]}
        skill_map = {"cond-skill": {"effects": [{"trigger": "conditional_aura"}]}}
        self.assertTrue(vd.aura_core_errors(doc, skill_map))

    def test_declared_aura_core_with_aura_skill_is_fine(self):
        doc = {"id": "x", "card_type": "minion", "skills": ["aura-skill"], "aura_core": True}
        skill_map = {"aura-skill": {"effects": [{"trigger": "aura"}]}}
        self.assertEqual(vd.aura_core_errors(doc, skill_map), [])

    def test_aura_core_must_be_bool(self):
        doc = {"id": "x", "card_type": "minion", "skills": [], "aura_core": "yes"}
        self.assertTrue(vd.aura_core_errors(doc, {}))


if __name__ == "__main__":
    unittest.main()
