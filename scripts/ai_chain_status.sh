#!/usr/bin/env bash
# 训练长链状态：一次输出会话、完成标记、最近阶段与日志末尾。
#
# 用法：ai_chain_status.sh [run-id]
# 省略 run-id 时取 output/ai-runs/<分支>/ 下最新的非 sweep 目录。
set -u

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
branch="$(git -C "$root" symbolic-ref --short -q HEAD 2>/dev/null || git -C "$root" rev-parse --short HEAD 2>/dev/null || echo local)"
branch="${branch//\//-}"
runs_root="$root/output/ai-runs/$branch"
run_id="${1:-}"

if [ -z "$run_id" ]; then
	run_id="$(ls -1 "$runs_root" 2>/dev/null | grep -v '^sweep-' | while read -r dir; do
		[ -d "$runs_root/$dir" ] && printf '%s %s\n' "$(stat -f '%m' "$runs_root/$dir" 2>/dev/null || echo 0)" "$dir"
	done | sort -rn | head -n 1 | cut -d' ' -f2-)"
fi

if [ -z "$run_id" ]; then
	echo "没有找到训练产物目录：$runs_root"
	exit 1
fi

run_dir="$runs_root/$run_id"
log="$root/output/logs/$branch/ai-all-$run_id.log"
session="ai-$branch-$run_id"

launchd_label="civ-ai-$branch-$run_id"

echo "产物：$run_dir"
if launchctl print "gui/$(id -u)/$launchd_label" >/dev/null 2>&1; then
	echo "会话：运行中（launchd ${launchd_label}）"
elif command -v tmux >/dev/null 2>&1 && tmux has-session -t "$session" 2>/dev/null; then
	echo "会话：运行中（${session}）"
else
	echo "会话：未运行（${session}）"
fi
if [ -f "$run_dir/chain.done" ]; then
	echo "状态：完成（$(head -n 2 "$run_dir/chain.done" | tail -n 1)）"
elif [ -f "$run_dir/chain.failed" ]; then
	echo "状态：失败（$(head -n 2 "$run_dir/chain.failed" | tail -n 1)）"
else
	echo "状态：未完成"
fi
[ -f "$run_dir/report.md" ] && echo "报告：$run_dir/report.md"

if [ -f "$log" ]; then
	echo "最近阶段："
	grep '^\[stage\]' "$log" | tail -n 5
	echo "日志末尾："
	tail -n 5 "$log"
else
	echo "日志：无（${log}）"
fi
