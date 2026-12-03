import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "scripts"))

import validate_docs as vd  # noqa: E402


VALID = """## 科普背书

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
        self.assertTrue(vd.science_backing_errors(broken))

    def test_wrong_order_fails(self):
        broken = VALID.replace("**描述**：一种真实对象。", "**占位**：一种真实对象。")
        self.assertTrue(vd.science_backing_errors(broken))

    def test_missing_label_fails(self):
        broken = VALID.replace("**科学价值**：对后续研究的价值。\n\n", "")
        self.assertTrue(vd.science_backing_errors(broken))


if __name__ == "__main__":
    unittest.main()
