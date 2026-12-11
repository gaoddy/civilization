#!/usr/bin/env bash
# 长链 launchd 一次性投递：生成 LaunchAgent plist 并 bootstrap 到当前用户图形域。
#
# 用法：ai_chain_launch.sh <run-id> <make 目标> [VAR=VAL ...]
#       ai_chain_launch.sh --stop <run-id>
# 由 `make ai-chain-launch` / `make ai-chain-launch-stop` 调用；不直接面向用户。
#
# 不用 `launchctl submit`：submit 投递的作业退出后会被 launchd 反复重启（runs 持续增长），
# 同一 RUN_ID 会二刷并覆盖已完成产物。plist 显式 KeepAlive=false，只运行一次。
set -u

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
branch="$(git -C "$root" symbolic-ref --short -q HEAD 2>/dev/null || git -C "$root" rev-parse --short HEAD 2>/dev/null || echo local)"
branch="${branch//\//-}"
log_dir="$root/output/logs/$branch"
plist_dir="$root/output/launchd"
uid="$(id -u)"

usage() {
	echo "用法：ai_chain_launch.sh <run-id> <make 目标> [VAR=VAL ...]" >&2
	echo "      ai_chain_launch.sh --stop <run-id>" >&2
	exit 64
}

xml() { printf '%s' "$1" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g'; }

mode=run
if [ "${1:-}" = "--stop" ]; then
	mode=stop
	shift
fi
run_id="${1:-}"
[ -n "$run_id" ] || usage
shift
goal="${1:-}"
if [ "$mode" = run ] && [ -z "$goal" ]; then usage; fi
if [ "$mode" = run ]; then shift; fi

label="civ-ai-$branch-$run_id"
plist="$plist_dir/$label.plist"
log="$log_dir/ai-all-$run_id.log"

if [ "$mode" = stop ]; then
	if launchctl print "gui/$uid/$label" >/dev/null 2>&1; then
		launchctl bootout "gui/$uid/$label"
		echo "已停止：$label"
	else
		echo "未在运行：$label"
	fi
	exit 0
fi

if launchctl print "gui/$uid/$label" >/dev/null 2>&1; then
	echo "作业已加载：$label（先 make ai-chain-launch-stop RUN_ID=$run_id）" >&2
	exit 1
fi

mkdir -p "$log_dir" "$plist_dir"
{
	printf '<?xml version="1.0" encoding="UTF-8"?>\n'
	printf '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n'
	printf '<plist version="1.0">\n<dict>\n'
	printf '\t<key>Label</key><string>%s</string>\n' "$(xml "$label")"
	printf '\t<key>ProgramArguments</key>\n\t<array>\n'
	printf '\t\t<string>/bin/bash</string>\n'
	printf '\t\t<string>%s</string>\n' "$(xml "$root/scripts/ai_chain.sh")"
	printf '\t\t<string>%s</string>\n' "$(xml "$run_id")"
	printf '\t\t<string>%s</string>\n' "$(xml "$goal")"
	for kv in "$@"; do
		printf '\t\t<string>%s</string>\n' "$(xml "$kv")"
	done
	printf '\t</array>\n'
	printf '\t<key>EnvironmentVariables</key>\n\t<dict>\n'
	printf '\t\t<key>HOME</key><string>%s</string>\n' "$(xml "$HOME")"
	printf '\t\t<key>PATH</key><string>%s</string>\n' "$(xml "$PATH")"
	printf '\t</dict>\n'
	printf '\t<key>WorkingDirectory</key><string>%s</string>\n' "$(xml "$root")"
	printf '\t<key>RunAtLoad</key><true/>\n'
	printf '\t<key>KeepAlive</key><false/>\n'
	printf '\t<key>StandardOutPath</key><string>%s</string>\n' "$(xml "$log_dir/ai-all-$run_id.launchd.log")"
	printf '\t<key>StandardErrorPath</key><string>%s</string>\n' "$(xml "$log_dir/ai-all-$run_id.launchd.log")"
	printf '</dict>\n</plist>\n'
} >"$plist"

if ! launchctl bootstrap "gui/$uid" "$plist"; then
	echo "投递失败：$plist" >&2
	exit 1
fi

echo "已投递：$label"
echo "日志：$log"
echo "产物：$root/output/ai-runs/$branch/$run_id"
echo "状态：make ai-chain-status RUN_ID=$run_id"
echo "停止：make ai-chain-launch-stop RUN_ID=$run_id"
