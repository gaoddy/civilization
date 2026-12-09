import pathlib
import re
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "scripts"))

import validate_docs as vd  # noqa: E402


VALID = """## 出处

一句可查证的来源。

## 科普背书

**描述**：一种真实对象。它是人类长期观察与记录的对象，相关记载见于多部典籍，并在不同地区形成各自的称呼与用法；这些记载为后来的系统研究提供了线索，也留下了名称演变的痕迹。

**定义**：学科内的严谨定义。该定义强调可观察的特征、形成条件与适用范围，并区分日常用语与学术术语，避免把比喻当作事实；定义会随研究进展修订，引用时应注明来源与版本。

**科学意义**：在学科中的位置。它连接了观察记录、分类体系与机制解释，为比较不同对象提供了共同尺度，也促使研究者检验旧假设并提出新的可验证问题。

**科学价值**：对后续研究的价值。

**对人类的意义**：对社会的影响。相关认识进入教育、生产与公共政策后，改变了人们的判断方式与日常实践，也提醒人们在应用时兼顾收益、成本与不确定性。

**相关小故事**：一件可查证的具体事件。这一事件常被科学史与教科书引用，用来说明概念如何从零散观察走向系统表述；不同史料对细节的记载略有差异。

**风险**：无明显文化或法律风险。
"""


class ScienceBackingPlacementTest(unittest.TestCase):
    def test_trailing_section_fails_when_required_last(self):
        text = VALID + "\n## 其他\n\n另一节内容。\n"
        errors = vd.science_backing_errors(text, require_source=False, require_last=True)
        self.assertTrue(any("末尾" in e for e in errors))

    def test_last_section_passes_when_required_last(self):
        errors = vd.science_backing_errors(VALID, require_source=False, require_last=True)
        self.assertEqual(errors, [])


class ScienceBackingTest(unittest.TestCase):
    def test_valid_section_passes(self):
        self.assertEqual(vd.science_backing_errors(VALID), [])

    def test_missing_section_fails(self):
        self.assertTrue(vd.science_backing_errors("## 出处\n\n一句来源。"))

    def test_empty_label_fails(self):
        broken = re.sub(r"(?m)^\*\*定义\*\*：.*$", "**定义**：", VALID)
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


class ScienceBackingKindsTest(unittest.TestCase):
    def test_era_alone_checks_all_kinds(self):
        self.assertEqual(
            vd.science_backing_kinds_for(set(), {"modern"}),
            {"cards", "heroes", "skills"},
        )

    def test_explicit_kinds_win(self):
        self.assertEqual(vd.science_backing_kinds_for({"skills"}, {"modern"}), {"skills"})

    def test_no_flags_checks_all_kinds(self):
        self.assertEqual(
            vd.science_backing_kinds_for(set(), set()),
            {"cards", "heroes", "skills"},
        )


def section(total):
    """构造七项合计 total 个汉字（含标签）的完整小节，另附出处。"""
    label_cjk = sum(len(label) for label in vd.SCIENCE_BACKING_LABELS)
    counts = [total - label_cjk - 6] + [1] * 6
    body = "\n\n".join(f"**{label}**：{'一' * count}"
                       for label, count in zip(vd.SCIENCE_BACKING_LABELS, counts))
    return f"## 出处\n\n一句可查证的来源。\n\n## 科普背书\n\n{body}\n"


class ScienceBackingLengthTest(unittest.TestCase):
    def test_short_section_fails(self):
        errors = vd.science_backing_errors(section(299))
        self.assertTrue(any("300" in e for e in errors), errors)

    def test_long_section_fails(self):
        errors = vd.science_backing_errors(section(501))
        self.assertTrue(any("500" in e for e in errors), errors)

    def test_boundaries_pass(self):
        self.assertEqual(vd.science_backing_errors(section(300)), [])
        self.assertEqual(vd.science_backing_errors(section(500)), [])

    def test_skill_section_without_source_passes(self):
        text = section(300).replace("## 出处\n\n一句可查证的来源。\n\n", "")
        self.assertEqual(vd.science_backing_errors(text, require_source=False), [])

    def test_skill_section_without_source_fails_when_required(self):
        text = section(300).replace("## 出处\n\n一句可查证的来源。\n\n", "")
        self.assertTrue(vd.science_backing_errors(text))

    def test_section_before_source_fails(self):
        text = section(300)
        text = text.replace("## 出处\n\n一句可查证的来源。\n\n", "") + "\n## 出处\n\n来源。\n"
        self.assertTrue(vd.science_backing_errors(text))


class ScienceBackingDocsTest(unittest.TestCase):
    def test_skills_include_all(self):
        self.assertEqual(len(vd.science_backing_docs("skills")), 578)

    def test_heroes_count(self):
        self.assertEqual(len(vd.science_backing_docs("heroes")), vd.HERO_COUNT)


if __name__ == "__main__":
    unittest.main()
