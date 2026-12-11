#!/usr/bin/env bash
# 长链训练后台入口：在 tmux 会话或 launchd 作业里运行 make 目标，日志与完成标记落到 output/。
#
# 用法：ai_chain.sh <run-id> <make 目标> [VAR=VAL ...]
# 由 `make ai-chain`（tmux）与 `make ai-chain-launch`（launchd）调用；不直接面向用户。
set -u

run_id="${1:?缺少 run-id}"
goal="${2:?缺少 make 目标}"
shift 2

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
branch="$(git -C "$root" symbolic-ref --short -q HEAD 2>/dev/null || git -C "$root" rev-parse --short HEAD 2>/dev/null || echo local)"
branch="${branch//\//-}"
log_dir="$root/output/logs/$branch"
run_dir="$root/output/ai-runs/$branch/$run_id"
log="$log_dir/ai-all-$run_id.log"

mkdir -p "$log_dir" "$run_dir"

# 同一 RUN_ID 不重复启动：完成标记说明这条链已经跑过，再启动只会覆盖产物；
# 运行锁挡住并发启动（launchd 重启、重复投递、手滑再跑一次）。
if [ "${FORCE:-0}" != "1" ]; then
	if [ -f "$run_dir/chain.done" ]; then
		echo "拒绝启动：$run_id 已完成（chain.done）；确实要重跑请加 FORCE=1" >&2
		exit 78
	fi
	if [ -f "$run_dir/chain.failed" ]; then
		echo "拒绝启动：$run_id 上次失败（chain.failed）；重跑请加 FORCE=1" >&2
		exit 78
	fi
fi

lock_dir="$log_dir/ai-all-$run_id.lock"
if ! mkdir "$lock_dir" 2>/dev/null; then
	holder="$(cat "$lock_dir/pid" 2>/dev/null || true)"
	if [ -n "$holder" ] && kill -0 "$holder" 2>/dev/null; then
		echo "拒绝启动：$run_id 已在运行（pid ${holder}）；要停止用 make ai-chain-launch-stop RUN_ID=$run_id 或 kill ${holder}" >&2
		exit 75
	fi
	rm -rf "$lock_dir"
	if ! mkdir "$lock_dir" 2>/dev/null; then
		echo "拒绝启动：无法获取运行锁 $lock_dir" >&2
		exit 75
	fi
fi
printf '%s\n' "$$" >"$lock_dir/pid"
trap 'rm -rf "$lock_dir"' EXIT

rm -f "$run_dir/chain.done" "$run_dir/chain.failed"

printf '[stage] %s 开始 %s\n' "$goal" "$(date '+%F %T')" >>"$log"
cd "$root" || exit 1
"${MAKE_BIN:-make}" "$goal" RUN_ID="$run_id" "$@" >>"$log" 2>&1
rc=$?
printf '[stage] %s 结束 %s 退出码 %s\n' "$goal" "$(date '+%F %T')" "$rc" >>"$log"

if [ "$rc" -eq 0 ]; then
	printf '退出码 0\n%s\n' "$(date '+%F %T')" >"$run_dir/chain.done"
else
	printf '退出码 %s\n%s\n' "$rc" "$(date '+%F %T')" >"$run_dir/chain.failed"
fi
exit "$rc"
