#!/usr/bin/env python3
"""更新客户端构建配置 `client/generated/build_config.gd`。

配置文件随仓库提交，`SERVER_URLS` 是 local / dev / prod 三档的默认服务端地址；本脚本
只改写当前环境、当前地址与构建元数据，保留 `SERVER_URLS` 表不动。

三档用法：

- 编辑器运行、`local` 档与本地调试包不传参数，生成空地址，客户端按平台回落到本机调试地址；
- `make client-export ENV=dev|prod` / `make client-export PLATFORM=ios ENV=dev|prod` 要求地址非空：
  `dev` 传 `--require-url`，允许 `ws://` 局域网地址；`prod` 传 `--require-server`，必须是 `wss://`；
- `make client-export PLATFORM=steam` 传 `--require`，在地址之外还要求 `STEAM_APP_ID`。

地址取值：`SERVER_URL` 环境变量优先，缺省取 `SERVER_URLS` 表中当前环境的值。

除服务端地址外，配置里还写入构建环境与 git 版本，供产物与日志识别：

- `BUILD_ENV` 取同环境变量，缺省 `local`；`local` 调试包写 `local`，Steam 包写 `steam`；
- `GIT_COMMIT` / `GIT_DIRTY` 缺省由脚本读取 `git rev-parse` 与 `git status -- client`，
  可用同名环境变量覆盖；`build_config.gd` 自身的改写不计入 `GIT_DIRTY`；
- `BUILD_TIME` 缺省取生成时刻（UTC），批量构建时由 Make 传入同一时间戳。

`--print-url <环境>` 打印 `SERVER_URLS` 中该环境的默认地址，供 Make 读取默认值。
"""

from __future__ import annotations

import argparse
import ast
import datetime
import os
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
DEFAULT_OUTPUT = ROOT / "client" / "generated" / "build_config.gd"

SERVER_URLS_RE = re.compile(r"^const SERVER_URLS := (\{.*?^\})", re.MULTILINE | re.DOTALL)


def _git(args: list[str]) -> str:
    try:
        done = subprocess.run(
            ["git", *args], cwd=ROOT, capture_output=True, text=True, check=False
        )
    except FileNotFoundError:
        return ""
    return done.stdout if done.returncode == 0 else ""


def git_state() -> tuple[str, bool]:
    """返回（提交短号，工作区是否有未提交改动）；非 git 环境返回空提交。

    `build_config.gd` 是构建期改写目标，排除在脏判定外，否则一次构建就会把自己标记成脏。
    """
    commit = _git(["rev-parse", "--short", "HEAD"]).strip()
    status = _git(
        [
            "status",
            "--porcelain",
            "--untracked-files=normal",
            "--",
            "client",
            ":(exclude)client/generated/build_config.gd",
        ]
    )
    return commit, bool(status.strip())


def _utc_now() -> str:
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def _gd_string(value: str) -> str:
    return value.replace("\\", "\\\\").replace('"', '\\"')


def _parse_app_id(raw: str) -> int:
    try:
        value = int(raw)
    except ValueError:
        raise ValueError(f"STEAM_APP_ID 必须是正整数：{raw!r}") from None
    if value <= 0:
        raise ValueError(f"STEAM_APP_ID 必须是正整数：{raw!r}")
    return value


def read_source() -> str:
    try:
        return DEFAULT_OUTPUT.read_text(encoding="utf-8")
    except FileNotFoundError:
        raise ValueError(f"缺少构建配置：{DEFAULT_OUTPUT}") from None


def parse_server_urls(text: str) -> dict[str, str]:
    """解析提交版 `SERVER_URLS` 表；表缺失或格式不对时直接失败。"""
    match = SERVER_URLS_RE.search(text)
    if match is None:
        raise ValueError("build_config.gd 缺少 SERVER_URLS 表")
    try:
        raw = ast.literal_eval(match.group(1))
    except (SyntaxError, ValueError):
        raise ValueError("build_config.gd 的 SERVER_URLS 表无法解析") from None
    if not isinstance(raw, dict) or not all(
        isinstance(key, str) and isinstance(value, str) for key, value in raw.items()
    ):
        raise ValueError("build_config.gd 的 SERVER_URLS 必须是字符串到字符串的表")
    return raw


def patch(text: str, name: str, rendered: str) -> str:
    """把 `const <name> := ...` 换成新值；锚点缺失说明提交版文件被改坏，直接失败。"""
    pattern = re.compile(rf"^const {re.escape(name)} := .*$", re.MULTILINE)
    if pattern.search(text) is None:
        raise ValueError(f"build_config.gd 缺少 const {name}")
    return pattern.sub(lambda _: f"const {name} := {rendered}", text, count=1)


def render(
    source: str,
    server_url: str,
    steam_app_id: int,
    build_env: str,
    git_commit: str,
    git_dirty: bool,
    build_time: str,
) -> str:
    text = source
    text = patch(text, "SERVER_URL", f'"{_gd_string(server_url)}"')
    text = patch(text, "STEAM_APP_ID", str(steam_app_id))
    text = patch(text, "BUILD_ENV", f'"{_gd_string(build_env)}"')
    text = patch(text, "GIT_COMMIT", f'"{_gd_string(git_commit)}"')
    text = patch(text, "GIT_DIRTY", "true" if git_dirty else "false")
    text = patch(text, "BUILD_TIME", f'"{_gd_string(build_time)}"')
    return text


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="更新 client/generated/build_config.gd")
    parser.add_argument(
        "--require",
        action="store_true",
        help="Steam 发布构建：地址与 STEAM_APP_ID 必须提供，且地址必须是 wss://",
    )
    parser.add_argument(
        "--require-url",
        action="store_true",
        help="dev 构建：地址必须提供，允许 ws:// 局域网地址",
    )
    parser.add_argument(
        "--require-server",
        action="store_true",
        help="prod 构建：地址必须提供且是 wss://，不要求 STEAM_APP_ID",
    )
    parser.add_argument(
        "--print-url",
        metavar="ENV",
        help="打印 SERVER_URLS 中该环境的默认地址后退出",
    )
    parser.add_argument("--output", type=pathlib.Path, default=DEFAULT_OUTPUT)
    args = parser.parse_args(argv)

    try:
        source = read_source()
        server_urls = parse_server_urls(source)

        if args.print_url is not None:
            print(server_urls.get(args.print_url, ""))
            return 0

        build_env = os.environ.get("BUILD_ENV", "").strip() or "local"
        configured_url = os.environ.get("SERVER_URL", "").strip()
        server_url = configured_url or server_urls.get(build_env, "")
        raw_app_id = os.environ.get("STEAM_APP_ID", "").strip()
        build_time = os.environ.get("BUILD_TIME", "").strip() or _utc_now()
        git_commit = os.environ.get("GIT_COMMIT", "").strip()
        raw_dirty = os.environ.get("GIT_DIRTY", "").strip()
        if not git_commit or raw_dirty == "":
            detected_commit, detected_dirty = git_state()
            git_commit = git_commit or detected_commit
            git_dirty = raw_dirty == "1" or (raw_dirty == "" and detected_dirty)
        else:
            git_dirty = raw_dirty == "1"

        if args.require or args.require_server or args.require_url:
            if not server_url:
                raise ValueError(f"dev/prod 构建需要 SERVER_URL 或 SERVER_URLS 中的 {build_env} 地址")
        if args.require or args.require_server:
            if not server_url.startswith("wss://"):
                raise ValueError(f"SERVER_URL 必须是 wss:// 地址：{server_url}")
        if args.require and not raw_app_id:
            raise ValueError("Steam 构建需要 STEAM_APP_ID")
        steam_app_id = _parse_app_id(raw_app_id) if raw_app_id else 0
    except ValueError as error:
        print(f"gen_build_config: {error}", file=sys.stderr)
        return 1

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(
        render(source, server_url, steam_app_id, build_env, git_commit, git_dirty, build_time),
        encoding="utf-8",
    )
    try:
        shown = args.output.relative_to(ROOT)
    except ValueError:
        shown = args.output
    print(f"已生成 {shown}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
