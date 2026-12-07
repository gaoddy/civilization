#!/usr/bin/env bash
# 长链训练后台入口：在 tmux 会话里运行 make 目标，日志与完成标记落到 output/。
#
# 用法：ai_chain.sh <run-id> <make 目标> [VAR=VAL ...]
# 由 `make ai-chain` 调用；不直接面向用户。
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
