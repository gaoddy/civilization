import json
import pathlib
import sys
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import gen_card_data

# 失去全部卡牌引用、但按「技能不删除」策略保留的技能。
ORPHAN_SKILLS = [
    "battlecry-all-friendly-plus-0-plus-1",
    "battlecry-friendly-plant-growth-once",
]


class SkillRetentionTest(unittest.TestCase):
    def test_orphan_skills_are_retained(self):
        """技能不删除：失去全部引用的技能仍留在技能库，供后续卡牌重新赋能。"""
        skills = json.loads(gen_card_data.build(ROOT)["skills.json"])
        ids = {skill["id"] for skill in skills}
        missing = [skill_id for skill_id in ORPHAN_SKILLS if skill_id not in ids]
        self.assertEqual(missing, [], f"保留技能缺失：{missing}")


if __name__ == "__main__":
    unittest.main()
