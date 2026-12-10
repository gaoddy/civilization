#!/usr/bin/env python3
"""合并门禁改动路径 → 服务端测试 crate 的选择规则。"""

import importlib.util
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
_spec = importlib.util.spec_from_file_location(
    "select_changed_crates", ROOT / "scripts" / "select_changed_crates.py"
)
selection = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(selection)

SERVER = ROOT / "server"


def fake_packages():
    return {
        "protocol": {"dir": SERVER / "crates" / "protocol", "dependencies": set()},
        "rule-engine": {"dir": SERVER / "crates" / "rule-engine", "dependencies": set()},
        "ai-core": {"dir": SERVER / "crates" / "ai-core", "dependencies": {"rule-engine"}},
        "ai-model": {"dir": SERVER / "crates" / "ai-model", "dependencies": {"ai-core", "rule-engine"}},
        "bot-ai": {
            "dir": SERVER / "crates" / "bot-ai",
            "dependencies": {"ai-core", "ai-model", "rule-engine"},
        },
        "sim": {"dir": SERVER / "crates" / "sim", "dependencies": {"bot-ai", "protocol", "rule-engine"}},
        "room-service": {
            "dir": SERVER / "crates" / "room-service",
            "dependencies": {"ai-model", "bot-ai", "protocol", "rule-engine", "sim"},
        },
        "ai-train": {
            "dir": SERVER / "crates" / "ai-train",
            "dependencies": {"ai-core", "ai-model", "bot-ai", "rule-engine", "sim"},
        },
    }


class CrateForPathTests(unittest.TestCase):
    def setUp(self):
        self.packages = fake_packages()

    def crate(self, path):
        return selection.crate_for_path(path, self.packages)

    def test_path_inside_crate_directory_maps_to_crate(self):
        self.assertEqual("sim", self.crate("server/crates/sim/src/lib.rs"))
        self.assertEqual("room-service", self.crate("server/crates/room-service/tests/e2e.rs"))

    def test_card_data_and_workspace_manifest_force_full_run(self):
        self.assertEqual("--all", self.crate("server/data/current/cards.json"))
        self.assertEqual("--all", self.crate("server/Cargo.toml"))
        self.assertEqual("--all", self.crate("server/migrations/0001_init.sql"))

    def test_protocol_generated_code_maps_to_protocol_crate(self):
        self.assertEqual("protocol", self.crate("protocol/generated/protocol.rs"))
        self.assertEqual("protocol", self.crate("protocol/schema/v1/cards.schema.json"))

    def test_paths_outside_server_are_ignored(self):
        self.assertIsNone(self.crate("client/pages/login/login.tscn"))
        self.assertIsNone(self.crate("docs/current/product/content/README.md"))


class SelectCratesTests(unittest.TestCase):
    def setUp(self):
        self.packages = fake_packages()

    def test_no_relevant_changes_selects_nothing(self):
        self.assertEqual([], selection.select_crates(["client/pages/login/login.tscn"], self.packages))

    def test_any_full_run_change_wins(self):
        self.assertEqual("--all", selection.select_crates(["server/Cargo.lock"], self.packages))

    def test_change_selects_crate_and_dependents(self):
        self.assertEqual(
            ["bot-ai", "room-service", "rule-engine", "sim"],
            selection.select_crates(["server/crates/rule-engine/src/lib.rs"], self.packages),
        )

    def test_ai_crate_change_tests_its_dependents_only(self):
        self.assertEqual(
            ["bot-ai", "room-service", "sim"],
            selection.select_crates(["server/crates/ai-model/src/lib.rs"], self.packages),
        )


if __name__ == "__main__":
    unittest.main()
