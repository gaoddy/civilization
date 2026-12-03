#!/usr/bin/env python3
"""从 devicectl 设备列表中选择同类型的可用真机。

ios_run.sh 用 `xcrun devicectl list devices --json-output` 拿到设备列表，再按
IOS_DEVICE_TYPE 选第一台可用设备。devicectl 的 State 列把可局域网访问的已配对
设备显示为 available (paired)，JSON 里对应 state=disconnected + pairingState=paired；
只有 state=unavailable 才不可用。优先选已建立连接的设备，其次选已配对可唤醒的设备。

输出为「UDID<TAB>设备名」；没有可用设备时退出码为 1。
"""

import json
import sys


def load_devices(path):
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)["result"]["devices"]


def select_device(devices, device_type):
    candidates = []

    for device in devices:
        properties = device.get("properties") or {}
        hardware = properties.get("hardware") or device.get("hardwareProperties") or {}
        connection = properties.get("connection") or device.get("connectionProperties") or {}
        if hardware.get("deviceType") != device_type:
            continue
        # 已启动的模拟器在 devicectl 里也是 connected（sameMachine），但它跑不了
        # iphoneos 设备包，启动必然 launchd spawn 失败；真机运行只认真机。
        if hardware.get("reality") == "simulated":
            continue
        state = connection.get("state") or connection.get("tunnelState") or ""
        if state == "unavailable":
            continue
        if connection.get("pairingState") not in (None, "paired"):
            continue
        udid = hardware.get("udid") or device.get("identifier")
        if not udid:
            continue
        name = (
            (device.get("deviceProperties") or {}).get("name")
            or hardware.get("marketingName")
            or udid
        )
        candidates.append((0 if state == "connected" else 1, udid, name))

    if not candidates:
        return None

    candidates.sort(key=lambda item: item[0])
    _, udid, name = candidates[0]
    return udid, name


def main(argv):
    if len(argv) != 3:
        print("用法：ios_device.py <devicectl-json> <iphone|ipad>", file=sys.stderr)
        return 2

    selected = select_device(load_devices(argv[1]), argv[2])
    if selected is None:
        return 1

    print("%s\t%s" % selected)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
