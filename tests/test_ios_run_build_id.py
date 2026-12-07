#!/usr/bin/env python3
"""iOS 真机运行构建号测试：导出与安装必须共用同一次构建号计算。

`make run-ios-*` 若在导出前与导出后各算一次构建号，导出期间 HEAD 前移就会让
安装步骤去找另一个目录；这里用 `make -n` 固定这两个步骤的契约。
"""

import os
import pathlib
import subprocess
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
CLEARED = ("CLIENT_IOS_BUILD_ID",)


class IosRunBuildIdTest(unittest.TestCase):
    def _run_make(self, args):
        """清掉调用方可能残留的构建号覆盖后运行 make，避免父 shell 干扰断言。"""
        env = dict(os.environ)
        for name in CLEARED:
            env.pop(name, None)
        return subprocess.run(
            ["make", "-n", *args],
            cwd=ROOT,
            env=env,
            capture_output=True,
            text=True,
            check=False,
            stdin=subprocess.DEVNULL,
        )

    def test_run_reuses_export_build_id(self):
        """安装步骤使用导出那一次的构建号，而不是重新计算。"""
        proc = self._run_make(["run-ios-ipad-dev"])
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        output = proc.stdout
        self.assertIn('CLIENT_IOS_BUILD_ID="$id"', output)
        self.assertIn(
            "/ios/$id/build/Build/Products/Release-iphoneos/Civilization.app",
            output,
        )

    def test_export_accepts_caller_build_id(self):
        """导出目标的构建号可由调用方指定，供 run 步骤透传。"""
        proc = self._run_make(
            ["client-export", "PLATFORM=ios", "ENV=dev", "CLIENT_IOS_BUILD_ID=abc1234-dev"]
        )
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertIn("${CLIENT_IOS_BUILD_ID:-", proc.stdout)


if __name__ == "__main__":
    unittest.main()
