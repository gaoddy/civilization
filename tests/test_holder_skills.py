#!/usr/bin/env python3
"""容器技能校验单元测试（标准库 unittest）。

运行：python3 -m unittest tests.test_holder_skills -v
"""

import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "scripts"))

import validate_docs as vd  # noqa: E402


def minion(**overrides):
    card = {
        "id": "test-card",
        "card_type": "minion",
        "level": 5,
        "skills": ["holder", "form-a", "form-b"],
        "in_shop_pool": True,
        "taxon": "hominidae",
    }
    card.update(overrides)
    return card


SKILLS = {
    "holder": {"kind": "holder"},
    "form-a": {"keyword": "battlecry"},
    "form-b": {"keyword": "battlecry"},
}


class SkillCountTest(unittest.TestCase):
    def test_holder_does_not_use_skill_slot(self):
        skills = {**SKILLS, "form-c": {}}
        card = minion(skills=["holder", "form-a", "form-b", "form-c"])
        self.assertEqual(vd.skill_count_errors(card, skills), [])

    def test_four_held_skills_rejected_at_five_star(self):
        skills = {**SKILLS,
                  "form-c": {"keyword": "battlecry"},
                  "form-d": {"keyword": "battlecry"}}
        card = minion(skills=["holder", "form-a", "form-b", "form-c", "form-d"])
        errors = vd.skill_count_errors(card, skills)
        self.assertTrue(any("不含容器" in error for error in errors))

    def test_keyword_cap_still_counts_held_skills(self):
        skills = {**SKILLS,
                  "form-c": {"keyword": "battlecry"},
                  "form-d": {"keyword": "battlecry"}}
        card = minion(skills=["holder", "form-a", "form-b", "form-c", "form-d"])
        errors = vd.skill_count_errors(card, skills)
        self.assertTrue(any("登记关键词" in error for error in errors))


class HolderErrorsTest(unittest.TestCase):
    def test_valid_container(self):
        self.assertEqual(vd.holder_errors([minion()], SKILLS), [])

    def test_container_must_be_first(self):
        card = minion(skills=["form-a", "holder", "form-b"])
        errors = vd.holder_errors([card], SKILLS)
        self.assertTrue(any("最前" in error for error in errors))

    def test_at_least_two_held_skills(self):
        card = minion(skills=["holder", "form-a"])
        errors = vd.holder_errors([card], SKILLS)
        self.assertTrue(any("至少需要 2 个" in error for error in errors))

    def test_only_one_container(self):
        card = minion(skills=["holder", "holder", "form-a", "form-b"])
        errors = vd.holder_errors([card], SKILLS)
        self.assertTrue(any("最多 1 个" in error for error in errors))

    def test_container_only_on_minions(self):
        card = minion(card_type="effect", skills=["holder", "form-a", "form-b"])
        errors = vd.holder_errors([card], SKILLS)
        self.assertTrue(any("只允许随从卡" in error for error in errors))


if __name__ == "__main__":
    unittest.main()
