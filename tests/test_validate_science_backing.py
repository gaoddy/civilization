import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "scripts"))

import validate_docs as vd  # noqa: E402


VALID = """## 出处

一句可查证的来源。

## 科普背书

**描述**：一种真实对象。

**定义**：学科内的严谨定义。

**科学意义**：在学科中的位置。

**科学价值**：对后续研究的价值。

**对人类的意义**：对社会的影响。

**相关小故事**：一件可查证的具体事件。

**风险**：无明显文化或法律风险。
"""


class ScienceBackingTest(unittest.TestCase):
    def test_valid_section_passes(self):
        self.assertEqual(vd.science_backing_errors(VALID), [])

    def test_missing_section_fails(self):
        self.assertTrue(vd.science_backing_errors("## 出处\n\n一句来源。"))

    def test_empty_label_fails(self):
        broken = VALID.replace("**定义**：学科内的严谨定义。", "**定义**：")
        errors = vd.science_backing_errors(broken)
        self.assertIn("「定义」内容为空", errors)

    def test_wrong_order_fails(self):
        broken = VALID.replace("**描述**：一种真实对象。", "**占位**：一种真实对象。")
        self.assertTrue(vd.science_backing_errors(broken))

    def test_missing_label_fails(self):
        broken = VALID.replace("**科学价值**：对后续研究的价值。\n\n", "")
        self.assertTrue(vd.science_backing_errors(broken))

    def test_section_before_source_fails(self):
        broken = VALID.replace("## 出处\n\n一句可查证的来源。\n\n", "")
        broken = broken + "\n## 出处\n\n一句可查证的来源。\n"
        self.assertTrue(vd.science_backing_errors(broken))

    def test_duplicate_section_fails(self):
        broken = VALID + "\n## 科普背书\n\n**描述**：重复的一节。\n"
        self.assertTrue(vd.science_backing_errors(broken))


class ScienceBackingScopeTest(unittest.TestCase):
    RAW = [
        {"era": "feudal", "_file": "a.md"},
        {"era": "modern", "_file": "b.md"},
    ]

    def test_unknown_era_fails(self):
        docs, errors = vd.science_backing_scope(self.RAW, {"modren"})
        self.assertEqual(docs, [])
        self.assertTrue(errors)

    def test_none_sentinel_skips(self):
        self.assertEqual(vd.science_backing_scope(self.RAW, {"__none__"}), ([], []))

    def test_known_era_filters(self):
        docs, errors = vd.science_backing_scope(self.RAW, {"modern"})
        self.assertEqual([doc["_file"] for doc in docs], ["b.md"])
        self.assertEqual(errors, [])


if __name__ == "__main__":
    unittest.main()
