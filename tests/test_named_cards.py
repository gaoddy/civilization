import pathlib
import sys
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import validate_docs as vd  # noqa: E402


class OrderedSignatureTest(unittest.TestCase):
    def test_signature_keeps_order(self):
        doc = {"skills": ["keyword-taunt", "battlecry-friendly-growth-once"]}
        self.assertEqual(vd.ordered_skill_signature(doc),
                         ("keyword-taunt", "battlecry-friendly-growth-once"))

    def test_signature_of_skillless_card_is_empty(self):
        self.assertEqual(vd.ordered_skill_signature({"skills": None}), ())


class NamedCardErrorsTest(unittest.TestCase):
    def test_missing_card_is_rejected(self):
        named = [{"id": "not-a-card", "tier": "A"}]
        errors = vd.named_card_errors(named, [])
        self.assertTrue(any("不存在" in e for e in errors), errors)

    def test_non_pool_card_is_rejected(self):
        named = [{"id": "amoeba-larva-token-1", "tier": "B"}]
        cards = [{"id": "amoeba-larva-token-1", "in_shop_pool": False, "skills": ["x"]}]
        errors = vd.named_card_errors(named, cards)
        self.assertTrue(any("进池" in e for e in errors), errors)

    def test_collision_with_generic_card_is_rejected(self):
        named = [{"id": "socrates", "tier": "A"}]
        cards = [
            {"id": "socrates", "in_shop_pool": True, "skills": ["same-skill"]},
            {"id": "cave-painter", "in_shop_pool": True, "skills": ["same-skill"]},
        ]
        errors = vd.named_card_errors(named, cards)
        self.assertTrue(any("cave-painter" in e for e in errors), errors)


if __name__ == "__main__":
    unittest.main()
