#!/usr/bin/env bash
# iOS 真机开发运行：把已导出的 .app 装到设备并启动。
# 产物路径由 make client-run PLATFORM=ios 按构建号传入 IOS_APP（output/client/build/ios/<构建号>/…）。
# 默认选第一台已连接的同类型设备；IOS_DEVICE_TYPE 取 iphone / ipad（默认 iphone），
# IOS_DEVICE 用设备名或 UDID 指定具体设备，IOS_LAUNCH=0 只安装不启动
# （设备锁屏时启动会失败，安装不受影响）。
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

APP="${IOS_APP:-}"
BUNDLE_ID=com.civilization.banner

case "${IOS_DEVICE_TYPE:-iphone}" in
  iphone) DEVICE_TYPE_NAME=iPhone ;;
  ipad) DEVICE_TYPE_NAME=iPad ;;
  *)
    echo "IOS_DEVICE_TYPE 只能是 iphone 或 ipad，收到：$IOS_DEVICE_TYPE" >&2
    exit 2
    ;;
esac

if [ -z "$APP" ]; then
  echo "缺少 IOS_APP：请用 make client-run PLATFORM=ios 或 make run-ios-<设备>-<环境> 运行" >&2
  exit 1
fi
if [ ! -d "$APP" ]; then
  echo "缺少 ${APP}，先执行 make run-ios-<设备>-<环境>（自动导出并安装），或 make export-ios-<环境>" >&2
  exit 1
fi

DEVICES_JSON=$(mktemp)
trap 'rm -f "$DEVICES_JSON"' EXIT
xcrun devicectl list devices --json-output "$DEVICES_JSON" >/dev/null

DEVICE=${IOS_DEVICE:-}
if [ -z "$DEVICE" ]; then
  # 设备选择在 scripts/ios_device.py：只选同类型真机，排除已启动的模拟器。
  SELECTED=$(/usr/bin/python3 "$SCRIPT_DIR/ios_device.py" "$DEVICES_JSON" "$DEVICE_TYPE_NAME") || SELECTED=""
  if [ -z "$SELECTED" ]; then
    echo "没有可用的 ${DEVICE_TYPE_NAME}：先接线并在 Xcode → Window → Devices and Simulators 中信任设备，" >&2
    echo "或用 IOS_DEVICE=<设备名|UDID> 指定。当前设备：" >&2
    xcrun devicectl list devices >&2
    exit 1
  fi
  # 输出为「UDID<TAB>设备名」；用 cut 取列，设备名可能含空格。
  DEVICE=$(printf '%s' "$SELECTED" | cut -f1)
  DEVICE_NAME=$(printf '%s' "$SELECTED" | cut -f2)
else
  DEVICE_NAME=$DEVICE
fi

echo "安装到 ${DEVICE_NAME}（${DEVICE}）"
xcrun devicectl device install app --device "$DEVICE" "$APP"

if [ "${IOS_LAUNCH:-1}" = "0" ]; then
  echo "已跳过启动（IOS_LAUNCH=0）"
else
  xcrun devicectl device process launch --device "$DEVICE" "$BUNDLE_ID"
fi
