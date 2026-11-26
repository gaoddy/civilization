import subprocess
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
DELIVER_MK = ROOT / "make" / "deliver.mk"


class WorktreeCleanTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self._tmp.name)
        self.git("init", "-b", "develop")
        self.git("config", "user.email", "test@example.com")
        self.git("config", "user.name", "Test")
        (self.repo / "README.md").write_text("base\n")
        self.git("add", "README.md")
        self.git("commit", "-m", "base")

    def tearDown(self):
        self._tmp.cleanup()

    def git(self, *args, cwd=None):
        return subprocess.run(
            ["git", *args],
            cwd=cwd or self.repo,
            check=True,
            capture_output=True,
            text=True,
        )

    def add_worktree(self, branch):
        self.git("worktree", "add", "-b", branch, f".worktrees/{branch.replace('/', '-')}", "develop")
        path = self.repo / ".worktrees" / branch.replace("/", "-")
        (path / f"{branch.replace('/', '-')}.txt").write_text(f"{branch}\n")
        self.git("add", ".", cwd=path)
        self.git("commit", "-m", f"{branch} work", cwd=path)
        return path

    def merge_into_develop(self, branch):
        self.git("merge", "--no-ff", "--no-edit", branch)

    def clean(self, branch):
        return subprocess.run(
            [
                "make",
                "-f",
                str(DELIVER_MK),
                "worktree-clean",
                f"BRANCH={branch}",
                "BASE=develop",
            ],
            cwd=self.repo,
            capture_output=True,
            text=True,
        )

    def registered_branches(self):
        listing = self.git("worktree", "list", "--porcelain").stdout
        return [
            line.removeprefix("branch ")
            for line in listing.splitlines()
            if line.startswith("branch ")
        ]

    def branch_exists(self, branch):
        return (
            subprocess.run(
                ["git", "show-ref", "--verify", "--quiet", f"refs/heads/{branch}"],
                cwd=self.repo,
            ).returncode
            == 0
        )

    def test_clean_does_not_match_branch_by_prefix(self):
        self.add_worktree("feature/foo-bar")
        self.merge_into_develop("feature/foo-bar")

        result = self.clean("feature/foo")

        self.assertEqual(0, result.returncode, result.stderr)
        self.assertIn("worktree not registered: feature/foo", result.stdout)
        self.assertIn("refs/heads/feature/foo-bar", self.registered_branches())
        self.assertTrue(self.branch_exists("feature/foo-bar"))

    def test_clean_removes_merged_task_worktree_and_branch(self):
        self.add_worktree("feature/merged")
        self.merge_into_develop("feature/merged")

        result = self.clean("feature/merged")

        self.assertEqual(0, result.returncode, result.stderr)
        self.assertNotIn("refs/heads/feature/merged", self.registered_branches())
        self.assertFalse(self.branch_exists("feature/merged"))

    def test_clean_keeps_unmerged_branch(self):
        self.add_worktree("feature/unmerged")

        result = self.clean("feature/unmerged")

        self.assertEqual(0, result.returncode, result.stderr)
        self.assertIn("not merged into develop", result.stdout)
        self.assertIn("refs/heads/feature/unmerged", self.registered_branches())
        self.assertTrue(self.branch_exists("feature/unmerged"))


if __name__ == "__main__":
    unittest.main()
