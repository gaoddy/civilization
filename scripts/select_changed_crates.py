#!/usr/bin/env python3
"""合并门禁：按改动路径选择需要测试的服务端 crate。

改动 crate 的依赖方（反向依赖闭包）也一并选入，因为库改动会影响依赖它的测试。
无法定位到单个 crate 的改动（workspace 清单、数据文件等）输出 `--all`，由调用方跑全量。
AI crate 自身测试不参与合并门禁，始终从输出中剔除；但改动 AI crate 时，依赖它的
非 AI crate 仍会被选入。

用法：
    python3 scripts/select_changed_crates.py --base develop
    python3 scripts/select_changed_crates.py --changed "server/crates/sim/src/lib.rs"

输出：每行一个 crate 名；需要全量时输出 `--all`；无服务端相关改动时无输出。
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SERVER_DIR = ROOT / "server"
AI_CRATES = {"ai-core", "ai-model", "ai-train"}

# 命中这些路径时无法安全定位到单个 crate，直接全量测试。
FULL_PATTERNS = (
    "server/Cargo.toml",
    "server/Cargo.lock",
    "server/clippy.toml",
    "server/deny.toml",
    "server/rust-toolchain.toml",
)
FULL_PREFIXES = (
    # 卡牌数据被多个 crate 用 include_str! 内嵌，改数据等于改这些 crate 的编译输入。
    "server/data/",
    # 服务端 Python 测试与公共测试辅助不归属单个 crate。
    "server/tests/",
    "server/.ohmyrust/",
)

# 协议生成物被 server/crates/protocol 直接 include!。
PROTOCOL_PREFIXES = ("protocol/schema/", "protocol/generated/")


def _git(*args: str) -> str:
    result = subprocess.run(
        ["git", *args], cwd=ROOT, capture_output=True, text=True
    )
    if result.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)} 失败：{result.stderr.strip()}")
    return result.stdout


def collect_changed(base: str) -> list[str]:
    """采集分支相对基线、工作区与未跟踪的改动路径。"""
    paths: set[str] = set()
    paths.update(line for line in _git("diff", "--name-only", f"{base}...HEAD").splitlines() if line)
    paths.update(line for line in _git("diff", "--name-only", "HEAD").splitlines() if line)
    paths.update(line for line in _git("ls-files", "--others", "--exclude-standard").splitlines() if line)
    return sorted(paths)


def workspace_packages() -> dict[str, dict]:
    """读取 workspace 包的名称、清单目录与 workspace 内依赖。"""
    result = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=SERVER_DIR,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise RuntimeError(f"cargo metadata 失败：{result.stderr.strip()}")
    data = json.loads(result.stdout)
    packages: dict[str, dict] = {}
    for package in data["packages"]:
        manifest = Path(package["manifest_path"])
        packages[package["name"]] = {
            "dir": manifest.parent.resolve(),
            "dependencies": {dep["name"] for dep in package["dependencies"]},
        }
    return packages


def crate_for_path(path: str, packages: dict[str, dict]) -> str | None:
    """改动路径映射到 crate；`--all` 表示需要全量，None 表示与本模块无关。"""
    if path in FULL_PATTERNS or path.startswith(FULL_PREFIXES):
        return "--all"
    if path.startswith(PROTOCOL_PREFIXES):
        return "protocol" if "protocol" in packages else "--all"
    if not path.startswith("server/"):
        return None
    try:
        candidate = (ROOT / path).resolve()
    except OSError:
        return "--all"
    for name, package in packages.items():
        directory = package["dir"]
        if candidate == directory or directory in candidate.parents:
            return name
    # 位于 server/ 下但不属于任何 crate（迁移、脚本、配置等）。
    return "--all"


def reverse_closure(direct: set[str], packages: dict[str, dict]) -> set[str]:
    """加入直接改动 crate 的全部依赖方。"""
    selected = set(direct)
    changed = True
    while changed:
        changed = False
        for name, package in packages.items():
            if name in selected:
                continue
            if package["dependencies"] & selected:
                selected.add(name)
                changed = True
    return selected


def select_crates(changed_paths: list[str], packages: dict[str, dict]) -> list[str] | str:
    direct: set[str] = set()
    relevant = False
    for path in changed_paths:
        crate = crate_for_path(path, packages)
        if crate is None:
            continue
        if crate == "--all":
            return "--all"
        relevant = True
        direct.add(crate)
    if not relevant:
        return []
    selected = reverse_closure(direct, packages)
    return sorted(name for name in selected if name not in AI_CRATES)


def main() -> int:
    parser = argparse.ArgumentParser(description="按改动路径选择服务端测试 crate")
    parser.add_argument("--base", default="develop", help="对比基线分支")
    parser.add_argument(
        "--changed",
        help="直接给出改动路径（空格分隔），用于测试或诊断；省略时从 git 采集",
    )
    args = parser.parse_args()

    try:
        changed = (
            args.changed.split() if args.changed is not None else collect_changed(args.base)
        )
        result = select_crates(changed, workspace_packages())
    except (RuntimeError, json.JSONDecodeError) as error:
        print(f"select_changed_crates: {error}", file=sys.stderr)
        return 1

    if result == "--all":
        print("--all")
    elif isinstance(result, list):
        print("\n".join(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
