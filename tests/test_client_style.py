#!/usr/bin/env python3
"""跨设备一致性样式约束：页面入口、控件工厂、颜色 / 字体 / 间距令牌。"""

import collections
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
CLIENT = ROOT / "client"

PAGES = (
    "pages/login/login.gd",
    "pages/lobby/lobby.gd",
    "pages/room/room.gd",
    "pages/game/game.gd",
    "pages/result/result.gd",
    "pages/gallery/gallery.gd",
    "pages/account/account.gd",
    "pages/profile/profile.gd",
    "pages/leaderboard/leaderboard.gd",
)

SKIP_PREFIXES = ("generated/", "tests/")
COLOR_LITERAL = re.compile(r"\bColor\(")
CONTROL_NEW = re.compile(r"\b(?:Button|Label|LineEdit)\.new\(\)")
FONT_LITERAL = re.compile(
    r'add_theme_font_size_override\(\s*"font_size"\s*,\s*\d+\s*\)'
    r"|UIControls\.label\([^()\n]*,\s*\d+\s*[,)]"
)
SPACING_LITERAL = re.compile(
    r'add_theme_constant_override\(\s*"(?:separation|margin_[a-z]+)"\s*,\s*\d+\s*\)'
)


def client_sources():
    """客户端全部 GDScript，跳过生成物与测试夹具。"""
    for path in sorted(CLIENT.rglob("*.gd")):
        relative = path.relative_to(CLIENT).as_posix()
        if relative.startswith(SKIP_PREFIXES):
            continue
        yield path, relative


INDENT_SPACES = re.compile(r"^ +\S")


def gdscript_sources():
    """客户端全部 GDScript，跳过第三方 addons、生成物与测试夹具。"""
    for path, relative in client_sources():
        if relative.startswith("addons/"):
            continue
        yield path, relative


def code_lines(text):
    """逐行给出 `(行号, 行内容)`，跳过三引号字符串内部（其缩进属于内容）。"""
    in_multi = False
    delim = ""
    for number, line in enumerate(text.splitlines(), 1):
        if in_multi:
            if delim in line:
                in_multi = False
            continue
        stripped = line.lstrip()
        for quote in ('"""', "'''"):
            if stripped.startswith(quote) and quote not in stripped[3:]:
                in_multi, delim = True, quote
                break
        yield number, line


def function_body(lines, name):
    """取 `func <name>(...)` 的函数体行，缩进回到顶格即结束。"""
    start = None
    for index, line in enumerate(lines):
        if re.match(rf"^func {re.escape(name)}\(", line):
            start = index + 1
            break
    if start is None:
        return []
    body = []
    for line in lines[start:]:
        if line.strip() and not line[:1].isspace():
            break
        body.append(line)
    return body


def first_statement(lines):
    for line in lines:
        stripped = line.strip()
        if stripped and not stripped.startswith("#"):
            return stripped
    return ""


STYLED_BUTTON_CALL = "UIControls.styled_button("

# 页面入口允许直接构造的引擎类型：只含 Node、计时 / 补间与 Control 容器族。
# 其余类型必须来自已注册的 class_name 组件；展示区块不得在内联入口拼装。
PAGE_ENTRY_ALLOW = frozenset(
    {
        "Node",
        "Timer",
        "Tween",
        "Control",
        "Container",
        "BoxContainer",
        "VBoxContainer",
        "HBoxContainer",
        "MarginContainer",
        "CenterContainer",
        "ScrollContainer",
        "GridContainer",
        "FlowContainer",
        "HFlowContainer",
        "VFlowContainer",
        "SplitContainer",
        "HSplitContainer",
        "VSplitContainer",
        "AspectRatioContainer",
        "TabContainer",
    }
)
DISPLAY_BLOCK_NEW = re.compile(
    r"\b(?:PanelContainer|Label|Button|LineEdit|TextureRect|RichTextLabel)\.new\s*\("
)
PAGE_ENTRY_NEW = re.compile(r"\b([A-Z]\w*)\.new\s*\(")
THEME_OVERRIDE = re.compile(r"add_theme_|\bStyleBoxFlat\b")
BASELINE = ROOT / "tests" / "ui_componentization_baseline.txt"


def styled_button_arg_count(text, start):
    """数 `styled_button(` 之后第一层括号内的参数个数；括号不闭合时返回 None。"""
    depth = 1
    args = 1
    quote = ""
    index = start
    while index < len(text):
        char = text[index]
        if quote:
            if char == "\\":
                index += 2
                continue
            if char == quote:
                quote = ""
        elif char in ('"', "'"):
            quote = char
        elif char in "([{":
            depth += 1
        elif char in ")]}":
            depth -= 1
            if depth == 0:
                return args
        elif char == "," and depth == 1:
            args += 1
        index += 1
    return None


def client_class_names():
    """客户端已注册的 class_name 组件，页面入口只能构造这些或引擎容器。"""
    names = set()
    for path, _ in client_sources():
        names.update(re.findall(r"(?m)^class_name\s+(\w+)", path.read_text(encoding="utf-8")))
    return names


def display_block_offense(line, known_classes):
    """页面入口直接拼装展示区块的行为。"""
    if DISPLAY_BLOCK_NEW.search(line):
        return True
    for match in PAGE_ENTRY_NEW.finditer(line):
        type_name = match.group(1)
        if type_name in known_classes or type_name in PAGE_ENTRY_ALLOW:
            continue
        return True
    return False


def page_entry_offenses():
    """页面入口的组件化违规，返回 (检查名, 相对路径, 行号, 行内容) 列表。"""
    known_classes = client_class_names()
    offenses = []
    for relative in PAGES:
        entry = pathlib.PurePosixPath(relative)
        if entry.parent.name != entry.stem:
            continue
        path = CLIENT / relative
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            stripped = line.strip()
            if not stripped or stripped.startswith("#"):
                continue
            if THEME_OVERRIDE.search(line):
                offenses.append(
                    ("test_page_entries_have_no_theme_overrides", relative, number, stripped)
                )
            if display_block_offense(line, known_classes):
                offenses.append(
                    ("test_page_entries_build_no_display_blocks", relative, number, stripped)
                )
    return offenses


def baseline_entries():
    """基线白名单：`检查名|相对路径|行内容`，按出现次数计。"""
    entries = collections.Counter()
    if not BASELINE.is_file():
        return entries
    for raw in BASELINE.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if line and not line.startswith("#"):
            entries[line] += 1
    return entries


def residual_offenses(check):
    """扣除基线后仍违规的条目；基线按次数逐条消耗。"""
    baseline = baseline_entries()
    residual = []
    for name, relative, number, stripped in page_entry_offenses():
        if name != check:
            continue
        key = f"{name}|{relative}|{stripped}"
        if baseline[key] > 0:
            baseline[key] -= 1
        else:
            residual.append(f"{relative}:{number}: {stripped}")
    return residual


class ClientStyleTest(unittest.TestCase):
    def test_pages_call_safe_area_first(self):
        offenders = []
        for relative in PAGES:
            path = CLIENT / relative
            self.assertTrue(path.is_file(), f"缺少页面脚本 {relative}")
            body = function_body(path.read_text(encoding="utf-8").splitlines(), "_ready")
            statement = first_statement(body)
            # 允许页面同时传入自己的容器背景（对局页按设备档位选择分区图）。
            if not re.fullmatch(r"UILayout\.safe_area\(self(?:,\s*.+)?\)", statement):
                offenders.append(f"{relative}: {statement or '<空>'}")
        self.assertEqual(
            offenders,
            [],
            "页面 `_ready()` 第一句必须是 `UILayout.safe_area(self[, page_texture])`：\n"
            + "\n".join(offenders),
        )

    def test_colors_use_tokens(self):
        offenders = []
        for path, relative in client_sources():
            if relative == "ui/theme.gd":
                continue
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if COLOR_LITERAL.search(line):
                    offenders.append(f"{relative}:{number}: {line.strip()}")
        self.assertEqual(offenders, [], "颜色必须使用 color-* 令牌：\n" + "\n".join(offenders))

    def test_controls_use_factories(self):
        offenders = []
        for path, relative in client_sources():
            if relative == "ui/base/controls.gd":
                continue
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if CONTROL_NEW.search(line):
                    offenders.append(f"{relative}:{number}: {line.strip()}")
        self.assertEqual(
            offenders,
            [],
            "按钮 / 标签 / 输入框必须通过 UIControls 工厂创建：\n" + "\n".join(offenders),
        )

    def test_font_sizes_use_tokens(self):
        offenders = []
        for path, relative in client_sources():
            if relative == "ui/base/controls.gd":
                continue
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if FONT_LITERAL.search(line):
                    offenders.append(f"{relative}:{number}: {line.strip()}")
        self.assertEqual(offenders, [], "字体大小必须使用 font-* 令牌：\n" + "\n".join(offenders))

    def test_spacing_uses_tokens(self):
        offenders = []
        for path, relative in client_sources():
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if SPACING_LITERAL.search(line):
                    offenders.append(f"{relative}:{number}: {line.strip()}")
        self.assertEqual(offenders, [], "间距必须使用 space-* 令牌：\n" + "\n".join(offenders))

    def test_styled_buttons_pass_visual_height(self):
        offenders = []
        for path, relative in client_sources():
            if relative == "ui/base/controls.gd":
                continue
            text = path.read_text(encoding="utf-8")
            for match in re.finditer(re.escape(STYLED_BUTTON_CALL), text):
                args = styled_button_arg_count(text, match.end())
                if args is None or args < 3:
                    line = text.count("\n", 0, match.start()) + 1
                    offenders.append(f"{relative}:{line}")
        self.assertEqual(
            offenders,
            [],
            "UIControls.styled_button 必须显式传入视觉高度（第三参数）：\n" + "\n".join(offenders),
        )


    def test_page_entries_have_no_theme_overrides(self):
        residual = residual_offenses("test_page_entries_have_no_theme_overrides")
        self.assertEqual(
            residual,
            [],
            "页面入口不得直接写主题覆盖；样式拆进组件并走 UIControls / UITheme：\n"
            + "\n".join(residual),
        )

    def test_page_entries_build_no_display_blocks(self):
        residual = residual_offenses("test_page_entries_build_no_display_blocks")
        self.assertEqual(
            residual,
            [],
            "页面入口只做骨架与装配，展示区块必须拆成组件：\n" + "\n".join(residual),
        )

    def test_gdscript_uses_tab_indentation(self):
        offenders = []
        for path, relative in gdscript_sources():
            for number, line in code_lines(path.read_text(encoding="utf-8")):
                if INDENT_SPACES.match(line):
                    offenders.append(f"{relative}:{number}: {line.strip()[:60]}")
        self.assertEqual(
            offenders,
            [],
            "GDScript 缩进必须使用 Tab（见 .editorconfig）：\n" + "\n".join(offenders),
        )

    def test_editorconfig_declares_gdscript_tabs(self):
        text = (ROOT / ".editorconfig").read_text(encoding="utf-8")
        self.assertIn("[*.gd]", text)
        block = text.split("[*.gd]", 1)[1].split("\n[", 1)[0]
        self.assertIn("indent_style = tab", block)

    def test_componentization_baseline_has_no_stale_entries(self):
        current = collections.Counter(
            f"{name}|{relative}|{stripped}"
            for name, relative, _, stripped in page_entry_offenses()
        )
        stale = sorted((baseline_entries() - current).elements())
        self.assertEqual(
            stale,
            [],
            "基线白名单存在已失效条目，对应违规已消失，请删除：\n" + "\n".join(stale),
        )


if __name__ == "__main__":
    unittest.main()
