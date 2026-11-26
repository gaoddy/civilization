import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / ".yongchun" / "scripts" / "merge_queue.py"
STAGES = "verified,root-merged"


class MergeQueueCliTests(unittest.TestCase):
    def run_cli(self, *args, expect_ok=True):
        handle, state_path = tempfile.mkstemp(suffix=".json")
        Path(state_path).unlink(missing_ok=True)
        self.addCleanup(Path(state_path).unlink, missing_ok=True)
        command = [
            sys.executable,
            str(SCRIPT),
            "--state-file",
            state_path,
            "--stages",
            STAGES,
            *args,
        ]
        result = subprocess.run(
            command,
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        if expect_ok and result.returncode != 0:
            self.fail(
                f"command failed: {' '.join(command)}\nstdout:\n{result.stdout}\nstderr:\n{result.stderr}"
            )
        if not expect_ok and result.returncode == 0:
            self.fail(f"command unexpectedly passed: {' '.join(command)}")
        return result, Path(state_path)

    def test_enqueue_creates_queued_item(self):
        result, state_file = self.run_cli("enqueue", "--branch", "feature/example")

        self.assertIn("enqueued", result.stdout)
        state = json.loads(state_file.read_text())
        self.assertEqual(1, len(state["items"]))
        self.assertEqual("feature/example", state["items"][0]["branch"])
        self.assertEqual("queued", state["items"][0]["status"])
        self.assertEqual("verified", state["items"][0]["stage"])

    def test_default_state_file_lives_under_output(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            repo = Path(temp_dir) / "repo"
            repo.mkdir()
            subprocess.run(["git", "init", "-q", str(repo)], check=True)
            result = subprocess.run(
                [sys.executable, str(SCRIPT), "--stages", STAGES, "status"],
                cwd=repo,
                capture_output=True,
                text=True,
                check=True,
            )
            expected = (repo / "output" / "merge-queue" / "state.json").resolve()
            self.assertIn(f"state_file={expected}", result.stdout)

    def test_claim_marks_head_item_active(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            state_file = Path(temp_dir) / "queue.json"
            common = [
                sys.executable,
                str(SCRIPT),
                "--state-file",
                str(state_file),
                "--stages",
                STAGES,
            ]
            subprocess.run(common + ["enqueue", "--branch", "feature/one"], cwd=ROOT, check=True)
            subprocess.run(common + ["enqueue", "--branch", "feature/two"], cwd=ROOT, check=True)

            claimed = subprocess.run(
                common + ["claim", "--branch", "feature/one"],
                cwd=ROOT,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(0, claimed.returncode, claimed.stderr)

            blocked = subprocess.run(
                common + ["claim", "--branch", "feature/two"],
                cwd=ROOT,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(0, blocked.returncode)

            state = json.loads(state_file.read_text())
            self.assertEqual("active", state["items"][0]["status"])
            self.assertEqual("queued", state["items"][1]["status"])

    def test_advance_updates_stage_in_order(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            state_file = Path(temp_dir) / "queue.json"
            common = [
                sys.executable,
                str(SCRIPT),
                "--state-file",
                str(state_file),
                "--stages",
                STAGES,
            ]
            subprocess.run(common + ["enqueue", "--branch", "feature/example"], cwd=ROOT, check=True)
            subprocess.run(common + ["claim", "--branch", "feature/example"], cwd=ROOT, check=True)

            advanced = subprocess.run(
                common + ["advance", "--branch", "feature/example", "--stage", "root-merged"],
                cwd=ROOT,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(0, advanced.returncode, advanced.stderr)

            state = json.loads(state_file.read_text())
            self.assertEqual("root-merged", state["items"][0]["stage"])

    def test_finish_requires_final_stage(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            state_file = Path(temp_dir) / "queue.json"
            common = [
                sys.executable,
                str(SCRIPT),
                "--state-file",
                str(state_file),
                "--stages",
                STAGES,
            ]
            subprocess.run(common + ["enqueue", "--branch", "feature/example"], cwd=ROOT, check=True)
            subprocess.run(common + ["claim", "--branch", "feature/example"], cwd=ROOT, check=True)

            denied = subprocess.run(
                common + ["finish", "--branch", "feature/example"],
                cwd=ROOT,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(0, denied.returncode)

            subprocess.run(common + ["mark-root-merged", "--branch", "feature/example"], cwd=ROOT, check=True)
            finished = subprocess.run(
                common + ["finish", "--branch", "feature/example"],
                cwd=ROOT,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(0, finished.returncode, finished.stderr)

            state = json.loads(state_file.read_text())
            self.assertEqual([], state["items"])

    def test_drop_removes_active_item(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            state_file = Path(temp_dir) / "queue.json"
            common = [
                sys.executable,
                str(SCRIPT),
                "--state-file",
                str(state_file),
                "--stages",
                STAGES,
            ]
            subprocess.run(common + ["enqueue", "--branch", "feature/example"], cwd=ROOT, check=True)
            subprocess.run(common + ["claim", "--branch", "feature/example"], cwd=ROOT, check=True)

            dropped = subprocess.run(
                common + ["drop", "--branch", "feature/example"],
                cwd=ROOT,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(0, dropped.returncode, dropped.stderr)

            state = json.loads(state_file.read_text())
            self.assertEqual([], state["items"])

    def make_release_repo(self, temp_dir):
        root = Path(temp_dir) / "repo"
        root.mkdir()
        subprocess.run(["git", "init", "-q", str(root)], check=True)
        subprocess.run(["git", "-C", str(root), "config", "user.email", "test@example.com"], check=True)
        subprocess.run(["git", "-C", str(root), "config", "user.name", "Test"], check=True)
        (root / "file").write_text("base\n")
        subprocess.run(["git", "-C", str(root), "add", "file"], check=True)
        subprocess.run(["git", "-C", str(root), "commit", "-qm", "base"], check=True)
        subprocess.run(["git", "-C", str(root), "branch", "-M", "develop"], check=True)
        base_sha = subprocess.check_output(["git", "-C", str(root), "rev-parse", "develop"], text=True).strip()
        branch = "feature/task"
        subprocess.run(["git", "-C", str(root), "worktree", "add", "-qb", branch, str(root / ".worktrees/task")], check=True)
        task = root / ".worktrees/task"
        (task / "file").write_text("task\n")
        subprocess.run(["git", "-C", str(task), "commit", "-qam", "task"], check=True)
        task_sha = subprocess.check_output(["git", "-C", str(task), "rev-parse", "HEAD"], text=True).strip()
        subprocess.run(["git", "-C", str(root), "merge", "--ff-only", task_sha], check=True, capture_output=True)
        return root, task, branch, base_sha, task_sha

    def run_release_cli(self, state_file, root, branch, commit, manifest, expect_ok=True, cwd=None):
        command = [sys.executable, str(SCRIPT), "--state-file", str(state_file), "--stages", STAGES,
                   "release-after-merge", "--branch", branch, "--commit", commit,
                   "--manifest", str(manifest), "--base-branch", "develop"]
        result = subprocess.run(command, cwd=cwd or root, capture_output=True, text=True)
        if expect_ok:
            self.assertEqual(0, result.returncode, result.stderr)
        else:
            self.assertNotEqual(0, result.returncode, result.stdout)
        return result

    def prepare_active_item(self, state_file, branch):
        common = [sys.executable, str(SCRIPT), "--state-file", str(state_file), "--stages", STAGES]
        subprocess.run(common + ["enqueue", "--branch", branch], check=True, capture_output=True)
        subprocess.run(common + ["claim", "--branch", branch], check=True, capture_output=True)

    def test_release_after_task_worktree_deleted(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            root, task, branch, base_sha, task_sha = self.make_release_repo(temp_dir)
            state_file = Path(temp_dir) / "queue.json"
            self.prepare_active_item(state_file, branch)
            manifest = Path(temp_dir) / "manifest.json"
            manifest.write_text(json.dumps({"version": 1, "id": "test", "status": "awaiting-release",
                                            "branch": branch, "base_branch": "develop",
                                            "repos": [{"name": "root", "source": str(root), "commit": task_sha}]}))
            subprocess.run(["git", "-C", str(root), "worktree", "remove", "--force", str(task)], check=True)
            result = self.run_release_cli(state_file, root, branch, task_sha, manifest)
            self.assertIn("released", result.stdout)
            self.assertEqual([], json.loads(state_file.read_text())["items"])

    def test_release_rejects_wrong_commit_manifest_and_live_worktree(self):
        for failure in ("commit", "manifest", "worktree"):
            with self.subTest(failure=failure), tempfile.TemporaryDirectory() as temp_dir:
                root, task, branch, base_sha, task_sha = self.make_release_repo(temp_dir)
                state_file = Path(temp_dir) / "queue.json"
                self.prepare_active_item(state_file, branch)
                manifest = Path(temp_dir) / "manifest.json"
                manifest_data = {"version": 1, "id": "test", "status": "awaiting-release",
                                 "branch": branch, "base_branch": "develop",
                                 "repos": [{"name": "root", "source": str(root), "commit": task_sha}]}
                manifest.write_text(json.dumps(manifest_data))
                cli_commit = task_sha
                expected = "task worktree still exists for branch: feature/task"
                if failure == "commit":
                    cli_commit = base_sha
                    expected = "manifest root commit does not match --commit"
                elif failure == "manifest":
                    manifest_data["base_branch"] = "main"
                    manifest.write_text(json.dumps(manifest_data))
                    expected = "manifest version, status, branch, or base_branch does not match arguments"
                else:
                    subprocess.run(["git", "-C", str(root), "merge", "--ff-only", task_sha], check=True, capture_output=True)
                result = self.run_release_cli(state_file, root, branch, cli_commit, manifest, expect_ok=False)
                self.assertIn(expected, result.stderr)

    def test_release_rejects_manifest_metadata_mismatch(self):
        for field, value in (
            ("version", 2),
            ("status", "ready"),
            ("branch", "feature/other"),
            ("base_branch", "main"),
        ):
            with self.subTest(field=field), tempfile.TemporaryDirectory() as temp_dir:
                root, task, branch, _, task_sha = self.make_release_repo(temp_dir)
                state_file = Path(temp_dir) / "queue.json"
                self.prepare_active_item(state_file, branch)
                manifest_data = {"version": 1, "id": "test", "status": "awaiting-release",
                                 "branch": branch, "base_branch": "develop",
                                 "repos": [{"name": "root", "source": str(root), "commit": task_sha}]}
                manifest_data[field] = value
                manifest = Path(temp_dir) / "manifest.json"
                manifest.write_text(json.dumps(manifest_data))
                subprocess.run(["git", "-C", str(root), "worktree", "remove", "--force", str(task)], check=True)
                result = self.run_release_cli(state_file, root, branch, task_sha, manifest, expect_ok=False)
                self.assertIn(
                    "manifest version, status, branch, or base_branch does not match arguments",
                    result.stderr,
                )
                self.assertEqual(1, len(json.loads(state_file.read_text())["items"]))

    def test_release_rejects_local_base_sha_mismatch(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            root, task, branch, base_sha, task_sha = self.make_release_repo(temp_dir)
            state_file = Path(temp_dir) / "queue.json"
            self.prepare_active_item(state_file, branch)
            manifest = Path(temp_dir) / "manifest.json"
            manifest.write_text(json.dumps({"version": 1, "id": "test", "status": "awaiting-release",
                                            "branch": branch, "base_branch": "develop",
                                            "repos": [{"name": "root", "source": str(root), "commit": task_sha}]}))
            subprocess.run(["git", "-C", str(root), "worktree", "remove", "--force", str(task)], check=True)
            subprocess.run(["git", "-C", str(root), "reset", "--hard", base_sha], check=True, capture_output=True)
            result = self.run_release_cli(state_file, root, branch, task_sha, manifest, expect_ok=False)
            self.assertIn("local base branch SHA does not match --commit", result.stderr)
            self.assertEqual(1, len(json.loads(state_file.read_text())["items"]))

    def test_release_rejects_non_active_queue_item_with_valid_manifest(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            root, task, branch, _, task_sha = self.make_release_repo(temp_dir)
            state_file = Path(temp_dir) / "queue.json"
            self.prepare_active_item(state_file, "feature/other")
            common = [sys.executable, str(SCRIPT), "--state-file", str(state_file), "--stages", STAGES]
            subprocess.run(common + ["enqueue", "--branch", branch], check=True, capture_output=True)
            manifest = Path(temp_dir) / "manifest.json"
            manifest.write_text(json.dumps({"version": 1, "id": "test", "status": "awaiting-release",
                                            "branch": branch, "base_branch": "develop",
                                            "repos": [{"name": "root", "source": str(root), "commit": task_sha}]}))
            subprocess.run(["git", "-C", str(root), "worktree", "remove", "--force", str(task)], check=True)
            result = self.run_release_cli(state_file, root, branch, task_sha, manifest, expect_ok=False)
            self.assertIn(f"branch is not active: {branch}", result.stderr)
            self.assertEqual("feature/other", json.loads(state_file.read_text())["items"][0]["branch"])

    def test_release_rejects_wrong_status_and_duplicate_root_repositories(self):
        for failure in ("status", "duplicate-root"):
            with self.subTest(failure=failure), tempfile.TemporaryDirectory() as temp_dir:
                root, task, branch, _, task_sha = self.make_release_repo(temp_dir)
                state_file = Path(temp_dir) / "queue.json"
                self.prepare_active_item(state_file, branch)
                root_repo = {"name": "root", "source": str(root), "commit": task_sha}
                repositories = [root_repo]
                status = "awaiting-release"
                if failure == "status":
                    status = "ready"
                else:
                    repositories.append(dict(root_repo))
                manifest = Path(temp_dir) / "manifest.json"
                manifest.write_text(json.dumps({"version": 1, "id": "test", "status": status,
                                                "branch": branch, "base_branch": "develop",
                                                "repos": repositories}))
                subprocess.run(["git", "-C", str(root), "worktree", "remove", "--force", str(task)], check=True)
                self.run_release_cli(state_file, root, branch, task_sha, manifest, expect_ok=False)

    def test_release_rejects_manifest_subdirectory_or_other_worktree(self):
        for source_kind in ("subdirectory", "other-worktree"):
            with self.subTest(source_kind=source_kind), tempfile.TemporaryDirectory() as temp_dir:
                root, task, branch, _, task_sha = self.make_release_repo(temp_dir)
                state_file = Path(temp_dir) / "queue.json"
                self.prepare_active_item(state_file, branch)
                subprocess.run(["git", "-C", str(root), "worktree", "remove", "--force", str(task)], check=True)
                if source_kind == "subdirectory":
                    source = root / "nested"
                    source.mkdir()
                    cwd = root
                else:
                    source = Path(temp_dir) / "other-worktree"
                    subprocess.run(["git", "-C", str(root), "worktree", "add", "-qb", "feature/otherbase", str(source)], check=True)
                    cwd = root
                manifest = Path(temp_dir) / "manifest.json"
                manifest.write_text(json.dumps({"version": 1, "id": "test", "status": "awaiting-release",
                                                "branch": branch, "base_branch": "develop",
                                                "repos": [{"name": "root", "source": str(source), "commit": task_sha}]}))
                self.run_release_cli(state_file, root, branch, task_sha, manifest, expect_ok=False, cwd=cwd)

    def test_concurrent_enqueue_is_preserved_by_release(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            root, task, branch, _, task_sha = self.make_release_repo(temp_dir)
            state_file = Path(temp_dir) / "queue.json"
            self.prepare_active_item(state_file, branch)
            manifest = Path(temp_dir) / "manifest.json"
            manifest.write_text(json.dumps({"version": 1, "id": "test", "status": "awaiting-release",
                                            "branch": branch, "base_branch": "develop",
                                            "repos": [{"name": "root", "source": str(root), "commit": task_sha}]}))
            subprocess.run(["git", "-C", str(root), "worktree", "remove", "--force", str(task)], check=True)
            enqueue = [sys.executable, str(SCRIPT), "--state-file", str(state_file), "--stages", STAGES,
                       "enqueue", "--branch", "feature/concurrent"]
            release = [sys.executable, str(SCRIPT), "--state-file", str(state_file), "--stages", STAGES,
                       "release-after-merge", "--branch", branch, "--commit", task_sha,
                       "--manifest", str(manifest), "--base-branch", "develop"]
            processes = [subprocess.Popen(command, cwd=root, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
                         for command in (enqueue, release)]
            results = [process.communicate(timeout=10) + (process.returncode,) for process in processes]
            self.assertEqual([0, 0], [result[2] for result in results], results)
            state = json.loads(state_file.read_text())
            self.assertEqual(["feature/concurrent"], [item["branch"] for item in state["items"]])


if __name__ == "__main__":
    unittest.main()
