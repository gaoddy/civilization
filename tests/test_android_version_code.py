#!/usr/bin/env python3
"""Android versionCode 读写测试：show / next / commit 与缺失字段。"""

import contextlib
import io
import pathlib
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "android_version_code.py"
sys.path.insert(0, str(ROOT / "scripts"))

import android_version_code  # noqa: E402

PRESETS = """\
[preset.4]
name="Android"

[preset.4.options]

architectures/arm64-v8a=true
version/code=2
version/name="0.2"
package/unique_name="com.civilization.banner"

[preset.5]
name="Android AAB"

[preset.5.options]

architectures/arm64-v8a=true
version/code=2
version/name="0.2"
package/unique_name="com.civilization.banner"
"""


class AndroidVersionCodeTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.presets = pathlib.Path(self.tmp.name) / "export_presets.cfg"
        self.presets.write_text(PRESETS, encoding="utf-8")

    def _run(self, *args):
        stdout = io.StringIO()
        stderr = io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = android_version_code.main(
                [*args, "--presets", str(self.presets)]
            )
        return code, stdout.getvalue(), stderr.getvalue()

    def test_show_prints_current_codes(self):
        code, stdout, _ = self._run("show")
        self.assertEqual(code, 0)
        self.assertEqual(stdout.strip(), "2,2")

    def test_next_prints_max_plus_one(self):
        code, stdout, _ = self._run("next")
        self.assertEqual(code, 0)
        self.assertEqual(stdout.strip(), "3")

    def test_commit_rewrites_all_codes_and_keeps_other_lines(self):
        code, _, _ = self._run("commit", "--code", "4")
        self.assertEqual(code, 0)
        expected = PRESETS.replace("version/code=2", "version/code=4")
        self.assertEqual(self.presets.read_text(encoding="utf-8"), expected)
        self.assertEqual(
            [line for line in self.presets.read_text(encoding="utf-8").splitlines() if line.startswith("version/code=")],
            ["version/code=4", "version/code=4"],
        )

    def test_show_warns_when_codes_differ(self):
        text = PRESETS.replace("version/code=2", "version/code=3", 1)
        self.presets.write_text(text, encoding="utf-8")
        code, stdout, stderr = self._run("show")
        self.assertEqual(code, 0)
        self.assertEqual(stdout.strip(), "3,2")
        self.assertIn("不一致", stderr)

    def test_missing_version_code_exits_nonzero(self):
        self.presets.write_text(
            '[preset.4]\nname="Android"\n\n[preset.4.options]\nversion/name="0.2"\n',
            encoding="utf-8",
        )
        result = subprocess.run(
            [sys.executable, str(SCRIPT), "show", "--presets", str(self.presets)],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("version/code", result.stderr)

    def test_commit_rejects_invalid_code_and_leaves_file_unchanged(self):
        for invalid in ("0", "-3", "abc", "007"):
            with self.subTest(code=invalid):
                result = subprocess.run(
                    [
                        sys.executable,
                        str(SCRIPT),
                        "commit",
                        "--code",
                        invalid,
                        "--presets",
                        str(self.presets),
                    ],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("versionCode 必须是正整数", result.stderr)
                self.assertEqual(self.presets.read_text(encoding="utf-8"), PRESETS)


if __name__ == "__main__":
    unittest.main()
