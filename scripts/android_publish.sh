#!/usr/bin/env bash
# 把 Android 侧载 APK 发布到 satori 公网目录（https://civilization.satori.host/releases/android/）。
# 先上传到远端临时文件并校验 sha256，再原子改名，避免客户端下载到半截包或覆盖同名旧包时损坏。
set -euo pipefail

ARTIFACT="${1:-}"
if [ -z "$ARTIFACT" ] || [ ! -f "$ARTIFACT" ]; then
  echo "用法：scripts/android_publish.sh <apk 文件>" >&2
  exit 2
fi
case "$ARTIFACT" in
  *.apk) ;;
  *)
    echo "只发布 APK 侧载包，收到：$ARTIFACT" >&2
    exit 2
    ;;
esac

HOST="${ANDROID_PUBLISH_HOST:-root@satori.host}"
REMOTE_DIR="${ANDROID_PUBLISH_DIR:-/var/www/civilization.satori.host/releases/android}"
REMOTE_DIR="${REMOTE_DIR%/}"
PUBLIC_URL="${ANDROID_PUBLISH_URL:-https://civilization.satori.host/releases/android}"

name="$(basename "$ARTIFACT")"
remote_tmp="$REMOTE_DIR/.$name.tmp.$$"

cleanup() {
  ssh "$HOST" "rm -f '$remote_tmp'" >/dev/null 2>&1 || true
}

ssh "$HOST" "mkdir -p '$REMOTE_DIR'"
trap cleanup EXIT
scp -q "$ARTIFACT" "$HOST:$remote_tmp"

local_sum="$(shasum -a 256 "$ARTIFACT" | awk '{print $1}')"
remote_sum="$(ssh "$HOST" "sha256sum '$remote_tmp'" | awk '{print $1}')"
if [ "$local_sum" != "$remote_sum" ]; then
  echo "校验失败：远端临时文件 sha256 不一致（本地 $local_sum，远端 $remote_sum）" >&2
  exit 1
fi

ssh "$HOST" "mv -f '$remote_tmp' '$REMOTE_DIR/$name'"
trap - EXIT
echo "Android 包公网地址：$PUBLIC_URL/$name"
