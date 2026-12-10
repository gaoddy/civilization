import csv, io, pathlib, re, sys, unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import gen_card_data, gen_text, i18n_terms, validate_docs

TEXT_DIR = ROOT / "client" / "text"
DEFAULT_LOCALE = "zh-Hans"
DEFAULT_CSV = TEXT_DIR / f"{DEFAULT_LOCALE}.csv"
_CJK = re.compile(r"[一-鿿]")
_PLACEHOLDER = re.compile(r"%(?:s|d|%)")
_LOCALE_CODE = re.compile(r"^[a-z]{2}(?:-[A-Z][a-z]+)?$")
# Godot 导入时把 locale 标准化：BCP 47 的 `zh-Hans` 变成 `zh_Hans`。
TRANSLATIONS = (
    "res://text/zh-Hans.zh_Hans.translation",
    "res://text/en.en.translation",
)


def _keys(text):
    rows = list(csv.reader(io.StringIO(text)))
    return [row[0] for row in rows[1:]]


def _entries(path):
    rows = list(csv.reader(path.read_text(encoding="utf-8").splitlines()))
    return {row[0]: row[1] for row in rows[1:]}


def _locale_files():
    return gen_text.locale_paths(ROOT)


def _strip_comment(line):
    """去掉字符串外的 `#` 注释，保留引号内与转义后的井号。"""
    quote = None
    escaped = False
    for index, char in enumerate(line):
        if quote is not None:
            if escaped:
                escaped = False
            elif char == "\\":
                escaped = True
            elif char == quote:
                quote = None
        elif char in ("'", '"'):
            quote = char
        elif char == "#":
            return line[:index]
    return line


def _string_literals(line):
    """依次扫描单引号、双引号与转义，返回该行的字符串字面量内容。"""
    literals = []
    quote = None
    escaped = False
    start = 0
    for index, char in enumerate(line):
        if quote is not None:
            if escaped:
                escaped = False
            elif char == "\\":
                escaped = True
            elif char == quote:
                literals.append(line[start:index])
                quote = None
        elif char in ("'", '"'):
            quote = char
            start = index + 1
    return literals


class TextTableTest(unittest.TestCase):
    def test_csv_header_and_unique_keys(self):
        rows = list(csv.reader(io.StringIO(gen_text.build(ROOT))))
        self.assertEqual(rows[0], ["keys", DEFAULT_LOCALE])
        keys = [row[0] for row in rows[1:]]
        self.assertEqual(keys, sorted(keys))
        self.assertEqual(len(keys), len(set(keys)))
        self.assertEqual([row for row in rows[1:] if not row[1]], [])

    def test_locale_files_have_matching_headers(self):
        paths = _locale_files()
        self.assertEqual(paths[0], DEFAULT_CSV)
        for path in paths:
            rows = list(csv.reader(io.StringIO(path.read_text(encoding="utf-8"))))
            self.assertEqual(rows[0], ["keys", path.stem], path.name)
            self.assertRegex(path.stem, _LOCALE_CODE, path.name)

    def test_content_keys_cover_cards_and_skills(self):
        keys = _keys(gen_text.build(ROOT))
        self.assertIn("card.adam-smith.name", keys)
        self.assertIn("skill.division-of-labor.text", keys)
        self.assertIn("card.seedling.name", keys)

    def test_generated_prefix_keys_are_replaced(self):
        existing = {"ui.test.only": "只用于测试", "card.old.name": "旧卡"}
        merged = gen_text.merge(existing, {"card.new.name": "新卡"})
        self.assertEqual(merged["ui.test.only"], "只用于测试")
        self.assertNotIn("card.old.name", merged)

    def test_unknown_prefix_is_rejected(self):
        with self.assertRaises(ValueError):
            gen_text.merge({"page.title": "标题"}, {})

    def test_each_locale_covers_interface_keys(self):
        """非默认语言必须覆盖默认语言的全部界面 key，且不夹带内容 key。"""
        default = _entries(DEFAULT_CSV)
        required = {key for key in default if key.startswith(gen_text.INTERFACE_PREFIXES)}
        for path in _locale_files():
            if path == DEFAULT_CSV:
                continue
            entries = _entries(path)
            self.assertEqual(set(entries), required, path.name)
            self.assertEqual(
                [key for key in entries if key.startswith(i18n_terms.CONTENT_PREFIXES)],
                [],
                path.name,
            )

    def test_english_values_have_no_cjk(self):
        en = _entries(TEXT_DIR / "en.csv")
        offenders = [
            key for key, value in en.items()
            if _CJK.search(value) and key != "ui.language.zh-Hans"
        ]
        self.assertEqual(offenders, [])

    def test_placeholders_match_default(self):
        default = _entries(DEFAULT_CSV)
        for path in _locale_files():
            if path == DEFAULT_CSV:
                continue
            for key, value in _entries(path).items():
                self.assertEqual(
                    sorted(_PLACEHOLDER.findall(default[key])),
                    sorted(_PLACEHOLDER.findall(value)),
                    f"{path.name}: {key}",
                )

    def test_translation_files_registered(self):
        project = (ROOT / "client" / "project.godot").read_text(encoding="utf-8")
        self.assertIn('locale/fallback="zh-Hans"', project)
        for path in TRANSLATIONS:
            self.assertIn(f'"{path}"', project)

    def test_no_cjk_runtime_literals(self):
        offenders = []
        for path in sorted((ROOT / "client").rglob("*.gd")):
            rel = path.relative_to(ROOT / "client").as_posix()
            if rel.startswith(("generated/", "tests/")):
                continue
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if re.search(r"\b(push_error|push_warning|print|printerr)\s*\(", line):
                    continue
                for literal in _string_literals(_strip_comment(line)):
                    if _CJK.search(literal):
                        offenders.append(f"{rel}:{number}: {literal}")
        self.assertEqual(offenders, [], "\n".join(offenders))

    def test_all_error_codes_have_text(self):
        protocol = (ROOT / "client" / "generated" / "protocol.gd").read_text(encoding="utf-8")
        codes = re.findall(r'^const ERROR_[A-Z0-9_]+ := "([A-Z0-9_]+)"$', protocol, re.M)
        keys = _keys(DEFAULT_CSV.read_text(encoding="utf-8"))
        self.assertEqual([f"error.{code}" for code in codes if f"error.{code}" not in keys], [])

    def test_server_error_ids_exist(self):
        keys = _keys(DEFAULT_CSV.read_text(encoding="utf-8"))
        missing = []
        for path in sorted((ROOT / "server" / "crates").rglob("*.rs")):
            for match in re.finditer(r'"(error\.[A-Za-z0-9_.]+)"', path.read_text(encoding="utf-8")):
                if match.group(1) not in keys:
                    missing.append(f"{path.name}: {match.group(1)}")
        self.assertEqual(missing, [])

    def test_csv_keys_are_ascii_ids(self):
        """文本表的 key 必须是不含 CJK 的 ASCII 标识，避免误把文案写进 key 列。"""
        for path in _locale_files():
            keys = _keys(path.read_text(encoding="utf-8"))
            offenders = [k for k in keys if _CJK.search(k) or not re.fullmatch(r"[A-Za-z0-9._-]+", k)]
            self.assertEqual(offenders, [], path.name)

    def test_tr_keys_exist(self):
        keys = set(_keys(DEFAULT_CSV.read_text(encoding="utf-8")))
        missing = []
        scanned_files = 0
        scanned_keys = 0
        for path in sorted((ROOT / "client").rglob("*.gd")):
            rel = path.relative_to(ROOT / "client").as_posix()
            if rel.startswith(("generated/", "tests/")):
                continue
            scanned_files += 1
            for line in path.read_text(encoding="utf-8").splitlines():
                found = re.findall(
                    r'\b(?:tr|TranslationServer\.translate)\(\s*"([^"]+)"',
                    _strip_comment(line),
                )
                scanned_keys += len(found)
                for key in found:
                    if "%" in key:
                        continue
                    if key not in keys:
                        missing.append(f"{rel}: {key}")
        # 防止格式变化（例如改用单引号或换行）后正则静默匹配不到而假通过。
        self.assertGreater(scanned_files, 0)
        self.assertGreater(scanned_keys, 0)
        self.assertEqual(missing, [])

    def test_every_enum_value_has_text(self):
        keys = set(_keys(DEFAULT_CSV.read_text(encoding="utf-8")))
        nodes, playstyles = validate_docs.parse_taxonomy()
        for group, values in (
            ("card_type", i18n_terms.CARD_TYPES),
            ("playstyle", [pid for pid, _ in playstyles]),
            ("taxon", list(nodes)),
            ("era", i18n_terms.ERAS),
            ("evolve", i18n_terms.EVOLVE_CHOICES),
            ("stat_layer", i18n_terms.STAT_LAYERS),
            ("keyword", i18n_terms.KEYWORD_BASES),
        ):
            for value in values:
                self.assertIn(f"enum.{group}.{value}", keys)
        labels = validate_docs.card_enum_labels(
            validate_docs.load("cards", ["id", "card_type", "taxon", "era"])
        )
        for slug in labels["subtype"]:
            self.assertIn(f"enum.subtype.{slug}", keys)

    def test_content_keys_cover_all_entities(self):
        keys = set(_keys(DEFAULT_CSV.read_text(encoding="utf-8")))
        content = ROOT / "docs/current/product/content"
        for doc in gen_card_data.load_docs(content, "cards"):
            self.assertIn(f"card.{doc['id']}.name", keys)
        for doc in gen_card_data.load_docs(content, "skills"):
            self.assertIn(f"skill.{doc['id']}.text", keys)

    def test_csv_has_no_literal_newlines(self):
        for path in _locale_files():
            raw = path.read_text(encoding="utf-8")
            self.assertTrue(raw.endswith("\n"), path.name)
            self.assertEqual(
                len(raw.splitlines()),
                len(list(csv.reader(io.StringIO(raw)))),
                path.name,
            )

    def test_generated_data_has_no_cjk(self):
        # achievements.json 的 name / condition / reward 由生成器原样保留，
        # 尚未迁到文本表，不在规则引擎数据的无 CJK 约束内。
        # client-text.json 是开发工具接口内嵌的展示文本包，按设计就是中文。
        text_free = {"achievements.json", "client-text.json"}
        for base in (ROOT / "server/data/current",):
            for path in sorted(base.glob("*.json")):
                if path.name in text_free:
                    continue
                self.assertIsNone(_CJK.search(path.read_text(encoding="utf-8")), path.name)
