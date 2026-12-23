#!/usr/bin/env python3
"""客户端构建号与产物复用测试：dirty 标记、指纹变化、戳记比对。"""

import contextlib
import io
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import client_build  # noqa: E402


class ClientBuildTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = pathlib.Path(self.tmp.name)
        (self.root / "client").mkdir()
        (self.root / "client" / "app.txt").write_text("v1", encoding="utf-8")
        self._git("init", "-q")
        self._git("add", "client")
        self._git(
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-q",
            "-m",
            "init",
        )

    def _git(self, *args):
        subprocess.run(["git", *args], cwd=self.root, check=True, capture_output=True, text=True)

    def _run(self, argv):
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr), contextlib.redirect_stdout(io.StringIO()):
            code = client_build.main([*argv, "--root", str(self.root)])
        return code, stderr.getvalue()

    def _identity(self, env="dev", fmt=""):
        return client_build.build_id(self.root, env, ["client"], fmt)

    def _artifact(self, name="app.bin", content="artifact"):
        target = self.root / "out" / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding="utf-8")
        return str(target.relative_to(self.root))

    def _stamp_args(self, stamp, identity, artifact, server_url="", godot_version="4.7.2", android_version_code=0):
        return [
            "--stamp",
            str(stamp),
            "--platform",
            "ios",
            "--env",
            "dev",
            "--id",
            identity,
            "--watch",
            "client",
            "--artifact",
            artifact,
            "--server-url",
            server_url,
            "--godot-version",
            godot_version,
            "--android-version-code",
            str(android_version_code),
        ]

    def test_clean_id_has_commit_and_env(self):
        identity = self._identity()
        commit = client_build.git_value(["rev-parse", "--short", "HEAD"], self.root)
        self.assertTrue(identity.startswith(commit))
        self.assertTrue(identity.endswith("-dev"))
        self.assertNotIn("dirty", identity)

    def test_dirty_id_and_fingerprint_track_edits(self):
        clean_id = self._identity()
        _, clean_dirty = client_build.fingerprint(self.root, ["client"])
        self.assertFalse(clean_dirty)

        (self.root / "client" / "app.txt").write_text("v2", encoding="utf-8")
        dirty_id = self._identity()
        digest, dirty = client_build.fingerprint(self.root, ["client"])
        self.assertTrue(dirty)
        self.assertIn("dirty", dirty_id)
        self.assertNotEqual(dirty_id, clean_id)
        self.assertTrue(digest)

    def test_dirty_fingerprint_changes_after_second_edit(self):
        (self.root / "client" / "app.txt").write_text("v2", encoding="utf-8")
        first = client_build.fingerprint(self.root, ["client"])[0]
        (self.root / "client" / "app.txt").write_text("v3", encoding="utf-8")
        second = client_build.fingerprint(self.root, ["client"])[0]
        self.assertNotEqual(first, second)

    def test_aab_build_id_has_suffix(self):
        identity = self._identity(fmt="aab")
        self.assertTrue(identity.endswith("-aab"))
        self.assertTrue(identity.endswith("-dev-aab"))

    def test_android_version_code_appends_suffix_only_when_positive(self):
        base = client_build.build_id(self.root, "dev", ["client"], "aab", 0)
        tagged = client_build.build_id(self.root, "dev", ["client"], "aab", 3)
        self.assertEqual(base, self._identity(fmt="aab"))
        self.assertTrue(tagged.endswith("-vc3"))
        self.assertEqual(tagged, base + "-vc3")

    def test_reuse_tracks_android_version_code(self):
        identity = self._identity(fmt="aab")
        artifact = self._artifact()
        stamp = self.root / "output" / "stamps" / "android.json"
        args = self._stamp_args(stamp, identity, artifact, android_version_code=3)
        self.assertEqual(self._run(["stamp", *args])[0], 0)
        recorded = (self.root / "output" / "stamps" / "android.json").read_text(encoding="utf-8")
        self.assertIn('"android_version_code": 3', recorded)
        self.assertEqual(self._run(["reuse", *args])[0], 0)

        changed = self._stamp_args(stamp, identity, artifact, android_version_code=4)
        code, stderr = self._run(["reuse", *changed])
        self.assertEqual(code, 1)
        self.assertIn("android_version_code", stderr)

    def test_reuse_accepts_matching_stamp(self):
        identity = self._identity()
        artifact = self._artifact()
        stamp = self.root / "output" / "stamps" / "ios.json"
        args = self._stamp_args(stamp, identity, artifact)
        self.assertEqual(self._run(["stamp", *args])[0], 0)
        self.assertEqual(self._run(["reuse", *args])[0], 0)

    def test_reuse_rejects_missing_artifact(self):
        identity = self._identity()
        artifact = self._artifact()
        stamp = self.root / "output" / "stamps" / "ios.json"
        args = self._stamp_args(stamp, identity, artifact)
        self.assertEqual(self._run(["stamp", *args])[0], 0)
        (self.root / artifact).unlink()
        code, stderr = self._run(["reuse", *args])
        self.assertEqual(code, 1)
        self.assertIn("产物缺失", stderr)

    def test_reuse_rejects_changed_source_even_when_dirty(self):
        (self.root / "client" / "app.txt").write_text("v2", encoding="utf-8")
        identity = self._identity()
        artifact = self._artifact()
        stamp = self.root / "output" / "stamps" / "ios.json"
        args = self._stamp_args(stamp, identity, artifact)
        self.assertEqual(self._run(["stamp", *args])[0], 0)
        self.assertEqual(self._run(["reuse", *args])[0], 0)

        (self.root / "client" / "app.txt").write_text("v3", encoding="utf-8")
        code, stderr = self._run(["reuse", *args])
        self.assertEqual(code, 1)
        self.assertIn("fingerprint", stderr)

    def test_reuse_rejects_changed_config(self):
        identity = self._identity()
        artifact = self._artifact()
        stamp = self.root / "output" / "stamps" / "ios.json"
        self.assertEqual(self._run(["stamp", *self._stamp_args(stamp, identity, artifact)])[0], 0)
        code, stderr = self._run(
            ["reuse", *self._stamp_args(stamp, identity, artifact, server_url="wss://other.example/ws")]
        )
        self.assertEqual(code, 1)
        self.assertIn("server_url", stderr)

    def test_reuse_rejects_missing_stamp(self):
        code, stderr = self._run(
            ["reuse", *self._stamp_args(self.root / "output" / "stamps" / "none.json", self._identity(), self._artifact())]
        )
        self.assertEqual(code, 1)
        self.assertIn("缺少戳记", stderr)


    def _touch(self, relative, content="x"):
        target = self.root / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding="utf-8")
        return target

    def _write_stamp(self, name, platform, identity, fmt=""):
        target = self._touch(
            f"stamps/{name}",
            json.dumps({"platform": platform, "build_id": identity, "format": fmt}),
        )
        return target

    def _prune(self, platform, fmt="", keep="new-dev", output_dir="out"):
        return self._run(
            [
                "prune",
                "--platform",
                platform,
                "--format",
                fmt,
                "--id",
                keep,
                "--output-dir",
                output_dir,
                "--stamp-dir",
                "stamps",
                "--build-dir",
                "build",
            ]
        )

    def test_prune_keeps_only_current_platform_format(self):
        old_ipa = self._touch("out/Civilization-ios-old-dev.ipa")
        new_ipa = self._touch("out/Civilization-ios-new-dev.ipa")
        old_apk = self._touch("out/Civilization-android-old-dev.apk")
        old_idsig = self._touch("out/Civilization-android-old-dev.apk.idsig")
        old_aab = self._touch("out/Civilization-android-old-dev-aab.aab")
        old_stamp = self._write_stamp("ios-old.json", "ios", "old-dev")
        new_stamp = self._write_stamp("ios-new.json", "ios", "new-dev")
        old_android_stamp = self._write_stamp("android-old.json", "android", "old-dev", "apk")
        old_work = self._touch("build/ios/old-dev/Civilization.xcodeproj/project.pbxproj")
        new_work = self._touch("build/ios/new-dev/Civilization.xcodeproj/project.pbxproj")
        old_android_work = self._touch("build/android/old-dev/out.txt")

        code, _ = self._prune("ios")

        self.assertEqual(code, 0)
        self.assertFalse(old_ipa.exists())
        self.assertTrue(new_ipa.exists())
        self.assertFalse(old_stamp.exists())
        self.assertTrue(new_stamp.exists())
        self.assertFalse(old_work.exists())
        self.assertTrue(new_work.exists())
        self.assertTrue(old_apk.exists())
        self.assertTrue(old_idsig.exists())
        self.assertTrue(old_aab.exists())
        self.assertTrue(old_android_stamp.exists())
        self.assertTrue(old_android_work.exists())

    def test_prune_android_separates_apk_and_aab(self):
        old_apk = self._touch("out/Civilization-android-old-dev.apk")
        old_idsig = self._touch("out/Civilization-android-old-dev.apk.idsig")
        old_aab = self._touch("out/Civilization-android-old-dev-aab.aab")
        new_apk = self._touch("out/Civilization-android-new-dev.apk")
        old_apk_stamp = self._write_stamp("android-old-apk.json", "android", "old-dev", "apk")
        old_aab_stamp = self._write_stamp("android-old-aab.json", "android", "old-dev-aab", "aab")
        old_apk_work = self._touch("build/android/old-dev/out.txt")
        old_aab_work = self._touch("build/android/old-dev-aab/out.txt")

        code, _ = self._prune("android", fmt="apk", keep="new-dev")

        self.assertEqual(code, 0)
        self.assertFalse(old_apk.exists())
        self.assertFalse(old_idsig.exists())
        self.assertFalse(old_apk_stamp.exists())
        self.assertFalse(old_apk_work.exists())
        self.assertTrue(old_aab.exists())
        self.assertTrue(old_aab_stamp.exists())
        self.assertTrue(old_aab_work.exists())
        self.assertTrue(new_apk.exists())


if __name__ == "__main__":
    unittest.main()
