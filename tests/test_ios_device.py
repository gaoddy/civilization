#!/usr/bin/env python3
"""iOS 真机设备选择测试：模拟器不参与选择，真机按连接状态优先。"""

import contextlib
import io
import json
import pathlib
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import ios_device  # noqa: E402


def _device(udid, name, device_type="iPhone", state="connected", pairing="paired", reality="physical"):
    return {
        "identifier": udid,
        "properties": {
            "connection": {"state": state, "pairingState": pairing},
            "hardware": {"deviceType": device_type, "udid": udid, "reality": reality},
        },
        "deviceProperties": {"name": name},
    }


class SelectDeviceTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.path = pathlib.Path(self.tmp.name) / "devices.json"

    def _write(self, devices):
        self.path.write_text(json.dumps({"result": {"devices": devices}}), encoding="utf-8")

    def test_skips_connected_simulator_for_paired_physical_device(self):
        self._write(
            [
                _device("SIM-UDID", "Tradewind Preview", state="connected", reality="simulated"),
                _device("PHONE-UDID", "希卡之石", state="disconnected"),
            ]
        )

        self.assertEqual(ios_device.select_device(ios_device.load_devices(self.path), "iPhone"),
                         ("PHONE-UDID", "希卡之石"))

    def test_returns_none_when_only_simulator_matches(self):
        self._write([_device("SIM-UDID", "Tradewind Preview", reality="simulated")])

        self.assertIsNone(ios_device.select_device(ios_device.load_devices(self.path), "iPhone"))

    def test_prefers_connected_physical_over_paired_physical(self):
        self._write(
            [
                _device("PAIRED-UDID", "已配对", state="disconnected"),
                _device("CONNECTED-UDID", "已连接", state="connected"),
            ]
        )

        self.assertEqual(ios_device.select_device(ios_device.load_devices(self.path), "iPhone"),
                         ("CONNECTED-UDID", "已连接"))

    def test_skips_unavailable_and_mismatched_type(self):
        self._write(
            [
                _device("OFFLINE-UDID", "离线", state="unavailable"),
                _device("IPAD-UDID", "iPad 真机", device_type="iPad"),
            ]
        )

        self.assertIsNone(ios_device.select_device(ios_device.load_devices(self.path), "iPhone"))
        self.assertEqual(ios_device.select_device(ios_device.load_devices(self.path), "iPad"),
                         ("IPAD-UDID", "iPad 真机"))

    def test_main_prints_udid_and_name(self):
        self._write([_device("PHONE-UDID", "希卡之石", state="disconnected")])
        stdout = io.StringIO()

        with contextlib.redirect_stdout(stdout):
            code = ios_device.main(["ios_device.py", str(self.path), "iPhone"])

        self.assertEqual(code, 0)
        self.assertEqual(stdout.getvalue(), "PHONE-UDID\t希卡之石\n")

    def test_main_exits_one_without_candidates(self):
        self._write([])

        with contextlib.redirect_stdout(io.StringIO()):
            code = ios_device.main(["ios_device.py", str(self.path), "iPhone"])

        self.assertEqual(code, 1)


if __name__ == "__main__":
    unittest.main()
