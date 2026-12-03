import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "scripts"))

import validate_docs as vd  # noqa: E402


class SkillNameTest(unittest.TestCase):
    def test_missing_name_fails(self):
        errors = vd.skill_name_errors([{"id": "alpha", "name": ""}])
        self.assertTrue(any("alpha" in e and "name" in e for e in errors))

    def test_duplicate_name_fails(self):
        errors = vd.skill_name_errors([
            {"id": "alpha", "name": "推演"},
            {"id": "beta", "name": "推演"},
        ])
        self.assertTrue(any("推演" in e and "alpha" in e and "beta" in e for e in errors))

    def test_non_cjk_name_fails(self):
        errors = vd.skill_name_errors([{"id": "alpha", "name": "牛顿 law"}])
        self.assertTrue(any("alpha" in e for e in errors))

    def test_too_long_name_fails(self):
        errors = vd.skill_name_errors([{"id": "alpha", "name": "一二三四五六七"}])
        self.assertTrue(any("alpha" in e for e in errors))

    def test_valid_names_pass(self):
        errors = vd.skill_name_errors([
            {"id": "alpha", "name": "推演"},
            {"id": "beta", "name": "镭"},
        ])
        self.assertEqual(errors, [])


if __name__ == "__main__":
    unittest.main()
