import re
import tomllib
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
CONFIG = ROOT / ".yongchun" / "worktree-merge-queue.toml"
MAKEFILES = [ROOT / "Makefile", *sorted((ROOT / "make").glob("*.mk"))]

MAKE_TARGET_RE = re.compile(r"\bmake\s+(?:-[A-Za-z]+\s+\S+\s+)*([A-Za-z0-9][A-Za-z0-9_.-]*)")
MAKE_CHDIR_RE = re.compile(r"\bmake\s+-C\s+(\S+)\s+([A-Za-z0-9][A-Za-z0-9_.-]*)")
TARGET_DEFINITION_RE = re.compile(r"^([A-Za-z0-9][A-Za-z0-9_.-]*):", re.MULTILINE)


def load_config():
    return tomllib.loads(CONFIG.read_text())


def makefile_targets():
    return {
        target
        for path in MAKEFILES
        for target in TARGET_DEFINITION_RE.findall(path.read_text())
    }


def make_targets_in(value):
    if isinstance(value, str):
        return MAKE_TARGET_RE.findall(value)
    if isinstance(value, list):
        return [target for item in value for target in MAKE_TARGET_RE.findall(item)]
    return []


def config_repo(config, name):
    return next(repo for repo in config["repos"] if repo["name"] == name)


def data_check_regexes():
    """读取合并门禁的路径分组正则；make 中 $$ 表示字面 $。"""
    text = (ROOT / "make" / "content.mk").read_text()
    patterns = {}
    for name in ("CONTENT", "ACHIEVEMENT", "TEXTURE", "TOOLING"):
        match = re.search(rf"^DATA_CHECK_{name}_REGEX \?= (.*)$", text, re.MULTILINE)
        if match is None:
            raise AssertionError(f"make/content.mk 缺少 DATA_CHECK_{name}_REGEX")
        patterns[name] = re.compile(match.group(1).replace("$$", "$"))
    return patterns


class DeliveryConfigTests(unittest.TestCase):
    def setUp(self):
        self.config = load_config()
        self.targets = makefile_targets()

    def test_project_identity_and_stages(self):
        self.assertEqual("civilization", self.config["project"]["name"])
        self.assertEqual("develop", self.config["project"]["base_branch"])
        self.assertNotIn("branch_prefix", self.config["project"])
        self.assertTrue(self.config["queue"]["enabled"])
        self.assertEqual(["verified", "root-merged"], self.config["queue"]["stages"])

    def test_worktree_creation_uses_guard_script(self):
        create = self.config["worktree"]["create"]
        self.assertIn("worktree_create.sh", create)
        self.assertIn("{branch}", create)
        self.assertIn("{base_branch}", create)

    def test_queue_stages_match_makefile_default(self):
        match = re.search(
            r"^MERGE_QUEUE_STAGES \?= (.*)$",
            (ROOT / "make" / "deliver.mk").read_text(),
            re.MULTILINE,
        )
        self.assertIsNotNone(match)
        self.assertEqual(",".join(self.config["queue"]["stages"]), match.group(1).strip())

    def test_declared_commands_reference_existing_makefile_targets(self):
        for section in ("worktree", "queue", "delivery"):
            for key, value in self.config[section].items():
                for target in make_targets_in(value):
                    with self.subTest(section=section, key=key, target=target):
                        self.assertIn(target, self.targets)

    def test_repos_cover_module_paths_and_have_single_root(self):
        names = [repo["name"] for repo in self.config["repos"]]
        self.assertEqual(
            ["protocol", "server", "client", "content", "docs", "train", "admin", "root"],
            names,
        )
        roots = [repo for repo in self.config["repos"] if repo["role"] == "root"]
        self.assertEqual(1, len(roots))
        self.assertEqual(".", roots[0]["path"])
        self.assertTrue(roots[0]["merge_base"])
        self.assertFalse(roots[0]["push_base"])
        for repo in self.config["repos"]:
            with self.subTest(repo=repo["name"]):
                self.assertTrue((ROOT / repo["path"]).is_dir())
                self.assertFalse(repo.get("merge_base", False) and repo["role"] != "root")

    def test_root_verification_runs_deliver_test(self):
        root = next(repo for repo in self.config["repos"] if repo["role"] == "root")
        self.assertEqual(["make deliver-test"], root["verify"])
        self.assertIn("deliver-test", self.targets)

    def test_server_verification_skips_ai_crates(self):
        server = config_repo(self.config, "server")
        self.assertEqual(
            [
                "make -C .. server-test-if-changed",
                "make -C .. lint",
                "make -C .. rust-audit",
            ],
            server["verify"],
        )
        server_mk = (ROOT / "make" / "server.mk").read_text()
        for crate in ("ai-core", "ai-model", "ai-train"):
            with self.subTest(crate=crate):
                self.assertIn(f"--exclude {crate}", server_mk)
        self.assertIn("test-no-ai", self.targets)
        self.assertIn("rust-audit", self.targets)
        # 确定性测试已在 `cargo test -p sim` 内执行，合并门禁不再单独跑一次。
        self.assertNotIn("make -C .. sim-determinism", server["verify"])
        self.assertIn("server-test-if-changed", self.targets)

    def test_admin_verification_runs_admin_check(self):
        admin = config_repo(self.config, "admin")
        self.assertEqual(["make -C .. admin-check"], admin["verify"])
        self.assertIn("admin-check", self.targets)

    def test_client_verification_generates_wireframes_only_for_view_changes(self):
        client = next(repo for repo in self.config["repos"] if repo["name"] == "client")
        self.assertIn("make -C .. deliver-wireframes-if-view-changed", client["verify"])
        self.assertNotIn("make -C .. ui-wireframe-all", client["verify"])
        self.assertNotIn("make -C .. deliver-wireframes", client["verify"])
        self.assertIn("deliver-wireframes-if-view-changed", self.targets)
        self.assertIn("ui-wireframe-all", self.targets)
        self.assertIn("deliver-wireframes", self.targets)
        # 只有页面目录改动时按页面生成三档，共享视图改动才退回全量。
        deliver_mk = (ROOT / "make" / "deliver.mk").read_text()
        self.assertIn("WIREFRAME_SHARED_REGEX", deliver_mk)
        self.assertIn("ui-wireframe PAGES=", deliver_mk)
        self.assertIn("client/pages/", deliver_mk)

    def test_relative_make_targets_resolve_to_a_makefile(self):
        for repo in self.config["repos"]:
            for command in repo.get("verify", []):
                for match in MAKE_CHDIR_RE.finditer(command):
                    with self.subTest(repo=repo["name"], command=command):
                        workdir = (ROOT / repo["path"] / match.group(1)).resolve()
                        self.assertTrue(
                            (workdir / "Makefile").is_file(),
                            f"{workdir} 下没有 Makefile，{command} 无法执行",
                        )

    def test_content_and_docs_verification_use_conditional_data_check(self):
        self.assertEqual(
            ["make -C ../../../.. data-check-if-changed"], config_repo(self.config, "content")["verify"]
        )
        self.assertEqual(["make -C .. data-check-if-changed"], config_repo(self.config, "docs")["verify"])
        for target in (
            "data-check-if-changed",
            "data-check-content",
            "data-check-achievements",
            "data-check-textures",
        ):
            with self.subTest(target=target):
                self.assertIn(target, self.targets)

    def test_data_check_scope_regexes_cover_each_group(self):
        patterns = data_check_regexes()
        self.assertRegex("docs/current/product/content/entities/cards/alan-turing.md", patterns["CONTENT"])
        self.assertRegex("docs/current/product/systems/economy-and-numbers.md", patterns["CONTENT"])
        self.assertNotRegex("docs/versions/v0.2/product/content/achievements/steam.md", patterns["CONTENT"])
        self.assertNotRegex("docs/current/technical/client/client.md", patterns["CONTENT"])

        self.assertRegex("docs/versions/v0.2/product/content/achievements/steam.md", patterns["ACHIEVEMENT"])
        self.assertNotRegex("docs/current/product/content/entities/cards/alan-turing.md", patterns["ACHIEVEMENT"])

        self.assertRegex("client/ui/foo.gd", patterns["TEXTURE"])
        self.assertRegex("docs/current/technical/client/textures.md", patterns["TEXTURE"])
        self.assertRegex(
            "docs/current/technical/client/image-generation/requirements.md", patterns["TEXTURE"]
        )
        self.assertNotRegex("docs/current/technical/client/client.md", patterns["TEXTURE"])

        for path in ("Makefile", "make/content.mk", "scripts/gen_text.py", "scripts/run_parallel.py"):
            with self.subTest(path=path):
                self.assertRegex(path, patterns["TOOLING"])
        self.assertNotRegex("docs/current/product/content/entities/cards/alan-turing.md", patterns["TOOLING"])

    def test_client_check_and_check_gate_use_expected_data_check(self):
        client_text = (ROOT / "make" / "client.mk").read_text()
        self.assertIn('"$(MAKE) --no-print-directory data-check-if-changed"', client_text)
        self.assertNotIn('"$(MAKE) --no-print-directory data-check"', client_text)
        self.assertIn('"$(MAKE) --no-print-directory data-check"', (ROOT / "Makefile").read_text())


if __name__ == "__main__":
    unittest.main()
