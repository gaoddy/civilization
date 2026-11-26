#!/usr/bin/env python3

from __future__ import annotations

import argparse
import fcntl
import json
import os
import subprocess
import sys
import tempfile
from contextlib import contextmanager
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import Any


STATE_RELATIVE_PATH = Path("output") / "merge-queue" / "state.json"


class QueueError(RuntimeError):
    pass


@dataclass
class QueueContext:
    state_file: Path
    stages: list[str]

    @property
    def final_stage(self) -> str:
        return self.stages[-1]


def utc_now() -> str:
    return datetime.now(UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z")


def main_checkout_root() -> Path:
    result = subprocess.run(
        ["git", "rev-parse", "--git-common-dir"],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        raise QueueError(f"failed to resolve git common dir: {result.stderr.strip()}")
    common = Path(result.stdout.strip()).expanduser()
    if not common.is_absolute():
        common = (Path.cwd() / common).resolve()
    return common.resolve().parent


def resolve_state_file(explicit: str | None) -> Path:
    if explicit:
        return Path(explicit).expanduser().resolve()
    return main_checkout_root() / STATE_RELATIVE_PATH


def load_state(path: Path) -> dict[str, Any]:
    if not path.exists():
        return {"version": 1, "items": []}
    raw = path.read_text().strip()
    if not raw:
        return {"version": 1, "items": []}
    data = json.loads(raw)
    data.setdefault("version", 1)
    data.setdefault("items", [])
    return data


def save_state(path: Path, state: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary = tempfile.mkstemp(prefix=f".{path.name}.", dir=path.parent)
    try:
        with os.fdopen(fd, "w") as stream:
            stream.write(json.dumps(state, indent=2, sort_keys=True) + "\n")
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, path)
    finally:
        Path(temporary).unlink(missing_ok=True)


@contextmanager
def state_lock(path: Path):
    path.parent.mkdir(parents=True, exist_ok=True)
    with (path.with_name(path.name + ".lock")).open("a") as lock_file:
        fcntl.flock(lock_file.fileno(), fcntl.LOCK_EX)
        try:
            yield
        finally:
            fcntl.flock(lock_file.fileno(), fcntl.LOCK_UN)


def git_output(root: Path, *args: str) -> str:
    result = subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True)
    if result.returncode:
        raise QueueError(f"git {' '.join(args)} failed: {result.stderr.strip()}")
    return result.stdout.strip()


def cmd_release_after_merge(context: QueueContext, args: argparse.Namespace) -> int:
    try:
        manifest = json.loads(Path(args.manifest).expanduser().read_text())
    except (OSError, json.JSONDecodeError) as error:
        raise QueueError(f"invalid manifest: {error}") from error
    roots = [repo for repo in manifest.get("repos", []) if repo.get("name") == "root"]
    if len(roots) != 1:
        raise QueueError("manifest must contain exactly one root repository")
    root_entry = roots[0]
    root = Path(root_entry.get("source", "")).expanduser()
    if not root.is_absolute():
        root = (Path.cwd() / root).resolve()
    if not root.is_dir():
        raise QueueError("manifest root path does not exist")
    if (manifest.get("version") != 1 or manifest.get("status") != "awaiting-release"
            or manifest.get("branch") != args.branch or manifest.get("base_branch") != args.base_branch):
        raise QueueError("manifest version, status, branch, or base_branch does not match arguments")
    if root_entry.get("commit") != args.commit:
        raise QueueError("manifest root commit does not match --commit")
    source_top = Path(git_output(root, "rev-parse", "--show-toplevel")).resolve()
    checkout_top = Path(git_output(Path.cwd(), "rev-parse", "--show-toplevel")).resolve()
    if root.resolve() != source_top or source_top != checkout_top:
        raise QueueError("manifest root source must match the current baseline checkout root")
    current_branch = git_output(Path.cwd(), "symbolic-ref", "--short", "HEAD")
    if current_branch != args.base_branch:
        raise QueueError(f"current checkout is on {current_branch}, expected {args.base_branch}")
    common = Path(git_output(root, "rev-parse", "--git-common-dir"))
    if not common.is_absolute():
        common = (root / common).resolve()
    queue_common = Path(git_output(Path.cwd(), "rev-parse", "--git-common-dir"))
    if not queue_common.is_absolute():
        queue_common = (Path.cwd() / queue_common).resolve()
    if common.resolve() != queue_common.resolve():
        raise QueueError("manifest root belongs to a different repository")
    actual_base = git_output(root, "rev-parse", args.base_branch)
    if actual_base != args.commit:
        raise QueueError("local base branch SHA does not match --commit")
    worktrees = git_output(root, "worktree", "list", "--porcelain")
    branch_marker = f"branch refs/heads/{args.branch}"
    if any(branch_marker in block.splitlines() for block in worktrees.split("\n\n")):
        raise QueueError(f"task worktree still exists for branch: {args.branch}")

    state = load_state(context.state_file)
    item = require_item(state, args.branch)
    current_active = active_item(state)
    if item["status"] != "active" or current_active is None or current_active["branch"] != args.branch:
        raise QueueError(f"branch is not active: {args.branch}")
    state["items"] = [queued_item for queued_item in state["items"] if queued_item["branch"] != args.branch]
    save_state(context.state_file, state)
    print(f"released after local merge: {args.branch} commit={args.commit}")
    return 0


def parse_stages(raw: str) -> list[str]:
    stages = [stage.strip() for stage in raw.split(",") if stage.strip()]
    if not stages:
        raise QueueError("at least one stage is required")
    return stages


def find_item(state: dict[str, Any], branch: str) -> dict[str, Any] | None:
    for item in state["items"]:
        if item["branch"] == branch:
            return item
    return None


def active_item(state: dict[str, Any]) -> dict[str, Any] | None:
    active_items = [item for item in state["items"] if item["status"] == "active"]
    if len(active_items) > 1:
        raise QueueError("queue state is invalid: multiple active items")
    return active_items[0] if active_items else None


def stage_index(context: QueueContext, stage: str) -> int:
    try:
        return context.stages.index(stage)
    except ValueError as error:
        raise QueueError(f"unknown stage: {stage}") from error


def require_item(state: dict[str, Any], branch: str) -> dict[str, Any]:
    item = find_item(state, branch)
    if item is None:
        raise QueueError(f"branch not found in queue: {branch}")
    return item


def cmd_status(context: QueueContext, _: argparse.Namespace) -> int:
    state = load_state(context.state_file)
    items = state["items"]
    print(f"state_file={context.state_file}")
    if not items:
        print("queue: empty")
        return 0

    current_active = active_item(state)
    if current_active is None:
        print("active: none")
    else:
        print(f"active: {current_active['branch']} stage={current_active['stage']}")

    for index, item in enumerate(items, start=1):
        print(f"{index}. {item['branch']} status={item['status']} stage={item['stage']}")
    return 0


def cmd_enqueue(context: QueueContext, args: argparse.Namespace) -> int:
    state = load_state(context.state_file)
    item = find_item(state, args.branch)
    if item is not None:
        print(f"already queued: {args.branch}")
        return 0

    state["items"].append(
        {
            "branch": args.branch,
            "status": "queued",
            "stage": context.stages[0],
            "enqueued_at": utc_now(),
            "claimed_at": None,
        }
    )
    save_state(context.state_file, state)
    print(f"enqueued: {args.branch}")
    return 0


def cmd_claim(context: QueueContext, args: argparse.Namespace) -> int:
    state = load_state(context.state_file)
    item = require_item(state, args.branch)
    current_active = active_item(state)

    if current_active is not None:
        if current_active["branch"] == args.branch:
            print(f"already active: {args.branch}")
            return 0
        raise QueueError(f"queue already claimed by: {current_active['branch']}")

    head = state["items"][0] if state["items"] else None
    if head is None or head["branch"] != args.branch:
        raise QueueError(f"branch is not at queue head: {args.branch}")

    item["status"] = "active"
    item["claimed_at"] = utc_now()
    save_state(context.state_file, state)
    print(f"claimed: {args.branch}")
    return 0


def cmd_require_active(context: QueueContext, args: argparse.Namespace) -> int:
    state = load_state(context.state_file)
    item = require_item(state, args.branch)
    if item["status"] != "active":
        raise QueueError(f"branch is not active: {args.branch}")
    print(f"active confirmed: {args.branch}")
    return 0


def cmd_require_stage(context: QueueContext, args: argparse.Namespace) -> int:
    state = load_state(context.state_file)
    item = require_item(state, args.branch)
    if item["stage"] != args.stage:
        raise QueueError(
            f"branch {args.branch} is at stage {item['stage']}, expected {args.stage}"
        )
    print(f"stage confirmed: {args.branch} -> {args.stage}")
    return 0


def advance_branch(context: QueueContext, branch: str, stage: str) -> int:
    state = load_state(context.state_file)
    item = require_item(state, branch)
    if item["status"] != "active":
        raise QueueError(f"branch is not active: {branch}")

    current_index = stage_index(context, item["stage"])
    target_index = stage_index(context, stage)
    if target_index < current_index:
        raise QueueError(
            f"cannot move branch {branch} backwards from {item['stage']} to {stage}"
        )

    item["stage"] = stage
    save_state(context.state_file, state)
    print(f"advanced: {branch} -> {stage}")
    return 0


def cmd_advance(context: QueueContext, args: argparse.Namespace) -> int:
    return advance_branch(context, args.branch, args.stage)


def cmd_mark_root_merged(context: QueueContext, args: argparse.Namespace) -> int:
    return advance_branch(context, args.branch, context.final_stage)


def cmd_root_merged_checklist(context: QueueContext, args: argparse.Namespace) -> int:
    state = load_state(context.state_file)
    item = require_item(state, args.branch)
    print(f"root-merged checklist for {args.branch}")
    print(f"- current stage: {item['stage']}")
    print("- confirm targeted verification completed")
    print("- queue release is local merge-only; push and deploy are independent")
    print("- confirm branch is ready to be marked root-merged")
    print(f"- final stage required before finish: {context.final_stage}")
    return 0


def cmd_finish(context: QueueContext, args: argparse.Namespace) -> int:
    state = load_state(context.state_file)
    item = require_item(state, args.branch)
    if item["status"] != "active":
        raise QueueError(f"branch is not active: {args.branch}")
    if item["stage"] != context.final_stage:
        raise QueueError(
            f"branch {args.branch} must reach final stage {context.final_stage} before finish"
        )

    state["items"] = [queued_item for queued_item in state["items"] if queued_item["branch"] != args.branch]
    save_state(context.state_file, state)
    print(f"finished: {args.branch}")
    return 0


def cmd_drop(context: QueueContext, args: argparse.Namespace) -> int:
    state = load_state(context.state_file)
    item = find_item(state, args.branch)
    if item is None:
        print(f"not queued: {args.branch}")
        return 0

    state["items"] = [queued_item for queued_item in state["items"] if queued_item["branch"] != args.branch]
    save_state(context.state_file, state)
    print(f"dropped: {args.branch}")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Single-user merge queue for shared worktrees")
    parser.add_argument("--state-file", help="override queue state file path")
    parser.add_argument("--stages", required=True, help="comma-separated ordered queue stages")

    subparsers = parser.add_subparsers(dest="command", required=True)

    subparsers.add_parser("status")

    for name in ("enqueue", "claim", "require-active", "mark-root-merged", "root-merged-checklist", "finish", "drop"):
        subparser = subparsers.add_parser(name)
        subparser.add_argument("--branch", required=True)

    require_stage = subparsers.add_parser("require-stage")
    require_stage.add_argument("--branch", required=True)
    require_stage.add_argument("--stage", required=True)

    advance = subparsers.add_parser("advance")
    advance.add_argument("--branch", required=True)
    advance.add_argument("--stage", required=True)

    release = subparsers.add_parser("release-after-merge")
    release.add_argument("--branch", required=True)
    release.add_argument("--commit", required=True)
    release.add_argument("--manifest", required=True)
    release.add_argument("--base-branch", required=True)

    return parser


COMMANDS = {
    "status": cmd_status,
    "enqueue": cmd_enqueue,
    "claim": cmd_claim,
    "require-active": cmd_require_active,
    "require-stage": cmd_require_stage,
    "advance": cmd_advance,
    "mark-root-merged": cmd_mark_root_merged,
    "root-merged-checklist": cmd_root_merged_checklist,
    "finish": cmd_finish,
    "drop": cmd_drop,
    "release-after-merge": cmd_release_after_merge,
}


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    try:
        context = QueueContext(
            state_file=resolve_state_file(args.state_file),
            stages=parse_stages(args.stages),
        )
        with state_lock(context.state_file):
            return COMMANDS[args.command](context, args)
    except QueueError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
