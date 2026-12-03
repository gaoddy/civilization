#!/usr/bin/env python3
"""客户端边界断言：不引用规则实现，只通过服务端视图驱动界面。"""

import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
CLIENT = ROOT / "client"
FORBIDDEN = re.compile(r"rule[-_]engine|resolve_combat|start_game|cargo|server/data")


class ClientBoundaryTest(unittest.TestCase):
    def test_client_exists(self):
        self.assertTrue((CLIENT / "project.godot").is_file())

    def test_autoloads_declared(self):
        project = (CLIENT / "project.godot").read_text(encoding="utf-8")
        for name in ("GameStore", "Net", "CardDB", "Sfx"):
            self.assertRegex(project, rf"(?m)^{name}=\"")

    def test_sfx_default_assets_exist(self):
        audio = CLIENT / "assets" / "common" / "audio"
        for relative in (
            "sfx/reroll.wav",
            "sfx/freeze.wav",
            "sfx/unfreeze.wav",
            "sfx/shop_enter.wav",
            "sfx/combat_start.wav",
            "sfx/combat_end.wav",
            "cards/default/buy.wav",
            "cards/default/play.wav",
            "cards/default/attack.wav",
            "cards/default/death.wav",
        ):
            self.assertTrue((audio / relative).is_file(), f"缺少默认音效 {relative}")

    def test_insecure_tls_default_off(self):
        project = (CLIENT / "project.godot").read_text(encoding="utf-8")
        self.assertRegex(project, r"(?m)^allow_insecure_tls=false$")

    def test_ws_client_reads_tls_setting(self):
        source = (CLIENT / "autoload" / "ws_client.gd").read_text(encoding="utf-8")
        self.assertIn('ProjectSettings.get_setting("network/allow_insecure_tls"', source)
        self.assertIn("TLSOptions.client_unsafe()", source)

    def test_no_rule_engine_reference(self):
        offenders = []
        for path in sorted(CLIENT.rglob("*.gd")):
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if FORBIDDEN.search(line):
                    offenders.append(f"{path.relative_to(ROOT)}:{number}: {line.strip()}")
        self.assertEqual(offenders, [], "\n".join(offenders))

    def test_protocol_literals_use_generated_constants(self):
        """客户端发送协议时不得手写字面量，必须引用生成的 Protocol 常量。"""
        offenders = []
        for path in sorted(CLIENT.rglob("*.gd")):
            relative = path.relative_to(CLIENT).as_posix()
            if relative.startswith("generated/") or relative in ("tests/fixture.gd", "tests/ui_smoke.gd"):
                continue
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if re.search(r'Net\.send\("', line) or re.search(r'"kind"\s*:\s*"', line):
                    offenders.append(f"{path.relative_to(ROOT)}:{number}: {line.strip()}")
                if re.search(r"(?:\"|')(Lobby|Recruit|Combat|Settle|GameOver)(?:\"|')", line):
                    offenders.append(f"{path.relative_to(ROOT)}:{number}: {line.strip()}")
        self.assertEqual(offenders, [], "\n".join(offenders))


    def test_play_card_only_from_drag(self):
        """出牌只有拖拽一条路径：手牌没有点击回调，PlayCard 只在落点回调里构造。"""
        source = (CLIENT / "pages" / "game" / "game.gd").read_text(encoding="utf-8")
        self.assertNotIn("_on_play", source)
        # 棋盘落点、手牌落点共用 `_send_play_card`；三者之外不得构造 PlayCard。
        allowed = {"_on_board_dropped", "_on_hand_target_dropped", "_send_play_card"}
        owner = None
        offenders = []
        for number, line in enumerate(source.splitlines(), 1):
            match = re.match(r"^func (\w+)\(", line)
            if match:
                owner = match.group(1)
            if "INTENT_PLAY_CARD" in line and owner not in allowed:
                offenders.append(f"{number}: {line.strip()}（位于 {owner}）")
        self.assertEqual(offenders, [], "\n".join(offenders))

    def test_hand_card_has_no_click_callback(self):
        """HandCard 只提供拖拽数据，不接点击。"""
        source = (CLIENT / "pages" / "game" / "hand_card.gd").read_text(encoding="utf-8")
        self.assertNotIn("pressed.connect", source)
        self.assertIn("_get_drag_data", source)

    def test_headless_driver_consumes_target_pending(self):
        """无头驱动必须先按队首待选类型分派：目标待选发 ChooseTarget，不能一律当发现。"""
        source = (CLIENT / "tests" / "headless_game.gd").read_text(encoding="utf-8")
        self.assertIn('str(choices[0].get("kind", "")) == "target"', source)
        self.assertIn("Protocol.INTENT_CHOOSE_TARGET", source)
        act = source.split("func _act(", 1)[1].split("\nfunc ", 1)[0]
        target_branch = act.index("_choose_target")
        discover_branch = act.index("Protocol.INTENT_CHOOSE_DISCOVER")
        self.assertLess(target_branch, discover_branch, "目标待选分支必须先于发现分支")


LAYER_BASE = "ui/base/"
LAYER_BUSINESS = "ui/business/"
# 令牌与基础设施留在 ui/ 根，不参与三层依赖检查，豁免全局状态扫描。
# UINavigation 的错误码路由、UIWording 的错误文案都取自 GameStore 全局状态，故豁免。
INFRA_FILES = frozenset(
    {
        "ui/theme.gd",
        "ui/format.gd",
        "ui/wording.gd",
        "ui/navigation.gd",
        "ui/page_backgrounds.gd",
        "ui/art.gd",
    }
)


def client_sources(prefix=""):
    """客户端 GDScript 源文件，跳过生成物与测试夹具。"""
    root = CLIENT / prefix
    if not root.is_dir():
        return
    for path in sorted(root.rglob("*.gd")):
        relative = path.relative_to(CLIENT).as_posix()
        if relative.startswith(("generated/", "tests/")):
            continue
        yield path, relative


def class_names(sources):
    names = set()
    for path, _ in sources:
        names.update(re.findall(r"(?m)^class_name\s+(\w+)", path.read_text(encoding="utf-8")))
    return names


def class_references(sources, names):
    """源文件中出现的类名引用；注释行不计。"""
    if not names:
        return []
    pattern = re.compile(r"\b(?:" + "|".join(sorted(re.escape(name) for name in names)) + r")\b")
    offenders = []
    for path, relative in sources:
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            code = line.split("#", 1)[0]
            if code.strip() and pattern.search(code):
                offenders.append(f"{relative}:{number}: {line.strip()}")
    return offenders


def global_state_references(sources):
    """组件直接引用 GameStore / Net. 的位置；注释行不计。"""
    offenders = []
    for path, relative in sources:
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            code = line.split("#", 1)[0]
            if re.search(r"\bGameStore\b|\bNet\.", code):
                offenders.append(f"{relative}:{number}: {line.strip()}")
    return offenders


class ClientLayeringTest(unittest.TestCase):
    """UI 三层组件结构：依赖只向下，组件不直接读全局连接状态。"""

    @unittest.skipUnless(
        (CLIENT / LAYER_BASE).is_dir(),
        f"{LAYER_BASE} 尚未创建；Task 3 搬目录后再启用层依赖检查",
    )
    def test_layer_dependencies(self):
        base_sources = list(client_sources(LAYER_BASE))
        business_sources = list(client_sources(LAYER_BUSINESS))
        page_sources = list(client_sources("pages/"))
        business_names = class_names(business_sources)
        page_names = class_names(page_sources)

        offenders = []
        offenders.extend(
            f"基础层引用上层类：{item}"
            for item in class_references(base_sources, business_names | page_names)
        )
        offenders.extend(
            f"业务层引用页面类：{item}"
            for item in class_references(business_sources, page_names)
        )
        offenders.extend(
            f"ui/ 非基础设施文件引用全局状态：{item}"
            for item in global_state_references(
                (path, relative)
                for path, relative in client_sources("ui/")
                if relative not in INFRA_FILES
            )
        )
        self.assertEqual(
            offenders,
            [],
            "UI 依赖只能向下，组件不得直连 GameStore/Net：\n" + "\n".join(offenders),
        )

    def test_one_class_name_per_file(self):
        offenders = []
        for path, relative in client_sources():
            names = re.findall(r"(?m)^class_name\s+(\w+)", path.read_text(encoding="utf-8"))
            if len(names) > 1:
                offenders.append(f"{relative}: {', '.join(names)}")
        self.assertEqual(
            offenders,
            [],
            "一个文件只能声明一个 class_name 组件：\n" + "\n".join(offenders),
        )


class ClientExportPackagingTest(unittest.TestCase):
    """导出分包边界：桌面包不带移动背景，移动包带 phone 与 pad。"""

    DESKTOP_PRESETS = ("macOS", "Steam", "macOS Local Debug")
    MOBILE_PRESETS = ("iOS", "Android", "Android AAB")

    def _exclude_filters(self):
        presets = {}
        current = None
        for line in (CLIENT / "export_presets.cfg").read_text(encoding="utf-8").splitlines():
            header = re.match(r"^\[preset\.(\d+)\]$", line)
            if header:
                current = {}
                presets[header.group(1)] = current
                continue
            if current is None:
                continue
            pair = re.match(r"^([a-z_]+)=(.*)$", line)
            if pair and pair.group(1) not in current:
                value = pair.group(2)
                current[pair.group(1)] = value[1:-1] if value.startswith('"') and value.endswith('"') else value
        return {
            entry["name"]: {s.strip() for s in entry.get("exclude_filter", "").split(",") if s.strip()}
            for entry in presets.values()
            if "name" in entry
        }

    def test_desktop_presets_exclude_mobile_backgrounds(self):
        filters = self._exclude_filters()
        for name in self.DESKTOP_PRESETS:
            self.assertIn(name, filters, f"缺少导出预设 {name}")
            self.assertIn("assets/phone/*", filters[name], name)
            self.assertIn("assets/pad/*", filters[name], name)
            self.assertNotIn("assets/desktop/*", filters[name], name)

    def test_mobile_presets_exclude_desktop_backgrounds(self):
        filters = self._exclude_filters()
        for name in self.MOBILE_PRESETS:
            self.assertIn(name, filters, f"缺少导出预设 {name}")
            self.assertIn("assets/desktop/*", filters[name], name)
            self.assertNotIn("assets/phone/*", filters[name], name)
            self.assertNotIn("assets/pad/*", filters[name], name)


if __name__ == "__main__":
    unittest.main()
