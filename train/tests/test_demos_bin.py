"""二进制教师演示读取：格式、CRC 与损坏样本拒绝。"""

from __future__ import annotations

import struct
import zlib
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from train.demos_bin import (
    COMPRESSION_ZLIB,
    FLAG_ABLATE_FEATURES,
    FORMAT_VERSION,
    HEADER_LEN,
    MAGIC,
    parse,
    read_demos,
)
from train.tests.demos_fixture import rewrite_payload, write_demos

OBS_DIM = 5
FEATURE_DIM = 3


def _row(index: int, *, chosen: int = 1, kinds: tuple[int, ...] = (0, 1)) -> dict[str, Any]:
    count = len(kinds)
    return {
        "obs": [float(index + position) for position in range(OBS_DIM)],
        "features": [[float(index), float(kind), 1.0] for kind in kinds],
        "cards": [index % 3 for _ in range(count)],
        "heroes": [-1 for _ in range(count)],
        "skills": [-1 for _ in range(count)],
        "targets": [-1 for _ in range(count)],
        "kinds": list(kinds),
        "chosen": chosen,
        "strategy_version": "demo-v",
    }


def _header_len(data: bytes) -> int:
    (metadata_len,) = struct.unpack_from("<I", data, 36)
    return (HEADER_LEN + int(metadata_len) + 7) & ~7


def test_reads_all_fields_and_metadata(tmp_path: Path) -> None:
    path = tmp_path / "demos.bin"
    write_demos(path, [_row(0), _row(1, chosen=0, kinds=(4,))])
    dataset = read_demos(path)

    assert dataset.samples == 2
    assert dataset.obs_dim == OBS_DIM
    assert dataset.feature_dim == FEATURE_DIM
    assert dataset.strategy_version == "demo-v"
    assert dataset.catalog_hash == "test-catalog"
    assert dataset.producer == "pytest"
    assert not dataset.ablated
    assert dataset.chosen.tolist() == [1, 0]
    assert dataset.kinds[1].tolist() == [4]
    np.testing.assert_allclose(dataset.obs[1], np.arange(1, 1 + OBS_DIM))


def test_ablation_flag_is_exposed(tmp_path: Path) -> None:
    path = tmp_path / "demos.bin"
    write_demos(path, [_row(0)], flags=FLAG_ABLATE_FEATURES)
    assert read_demos(path).ablated


def test_crc_matches_reference_vector() -> None:
    assert zlib.crc32(b"123456789") & 0xFFFFFFFF == 0xCBF4_3926


def test_rejects_bad_magic(tmp_path: Path) -> None:
    data = bytearray(write_demos(tmp_path / "demos.bin", [_row(0)]))
    assert data[:8] == MAGIC
    data[0] = ord("X")
    with pytest.raises(ValueError, match="magic"):
        parse(bytes(data))


def test_rejects_unknown_version(tmp_path: Path) -> None:
    data = bytearray(write_demos(tmp_path / "demos.bin", [_row(0)]))
    struct.pack_into("<I", data, 8, FORMAT_VERSION + 1)
    with pytest.raises(ValueError, match="版本"):
        parse(bytes(data))


def test_rejects_unknown_flags(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)], flags=2)
    with pytest.raises(ValueError, match="flags"):
        parse(data)


def test_rejects_header_crc_mismatch(tmp_path: Path) -> None:
    data = bytearray(write_demos(tmp_path / "demos.bin", [_row(0)]))
    data[HEADER_LEN] ^= 0xFF  # 元数据首字节, 落在头部 CRC 覆盖范围内。
    with pytest.raises(ValueError, match="头部 CRC"):
        parse(bytes(data))


def test_rejects_payload_crc_mismatch(tmp_path: Path) -> None:
    data = bytearray(write_demos(tmp_path / "demos.bin", [_row(0)]))
    data[-1] ^= 0xFF
    with pytest.raises(ValueError, match="载荷 CRC"):
        parse(bytes(data))


def test_rejects_trailing_bytes(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)]) + b"\0"
    with pytest.raises(ValueError, match="载荷长度"):
        parse(data)


def test_rejects_zero_count(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)])
    broken = rewrite_payload(data, 0, struct.pack("<I", 0))
    with pytest.raises(ValueError, match="count 为 0"):
        parse(broken)


def test_rejects_chosen_out_of_range(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)])
    broken = rewrite_payload(data, 4, struct.pack("<I", 2))
    with pytest.raises(ValueError, match="chosen"):
        parse(broken)


def test_rejects_kind_out_of_range(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)])
    count = 2
    kinds_offset = 8 + OBS_DIM * 4 + count * FEATURE_DIM * 4 + 4 * count * 4
    broken = rewrite_payload(data, kinds_offset, struct.pack("<i", 16))
    with pytest.raises(ValueError, match="kinds"):
        parse(broken)


def test_rejects_empty_record_set(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [], strategy_version="demo-v")
    with pytest.raises(ValueError, match="没有演示记录"):
        parse(data)


def test_rejects_truncated_record(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)])
    header_len = _header_len(data)
    # 载荷截到 70 字节：够 count/chosen/obs/features, 但读不完五个索引数组。
    broken = bytes(bytearray(data[: header_len + 70]))
    header = bytearray(broken[:header_len])
    payload = broken[header_len:]
    struct.pack_into("<Q", header, 40, len(payload))
    struct.pack_into("<Q", header, 48, len(payload))
    struct.pack_into("<I", header, 56, zlib.crc32(payload) & 0xFFFFFFFF)
    metadata_len = struct.unpack_from("<I", data, 36)[0]
    crc = zlib.crc32(header[0:60])
    crc = zlib.crc32(header[64:72], crc)
    crc = zlib.crc32(header[HEADER_LEN : HEADER_LEN + metadata_len], crc)
    struct.pack_into("<I", header, 60, crc & 0xFFFFFFFF)
    with pytest.raises(ValueError, match="截断"):
        parse(bytes(header) + payload)


def _reseal_header(header: bytearray, metadata_len: int) -> None:
    crc = zlib.crc32(header[0:60])
    crc = zlib.crc32(header[64:72], crc)
    crc = zlib.crc32(header[HEADER_LEN : HEADER_LEN + metadata_len], crc)
    struct.pack_into("<I", header, 60, crc & 0xFFFFFFFF)


def test_reads_zlib_payload(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0), _row(1)])
    header_len = _header_len(data)
    header = bytearray(data[:header_len])
    (metadata_len,) = struct.unpack_from("<I", header, 36)
    packed = zlib.compress(data[header_len:])
    struct.pack_into("<Q", header, 48, len(packed))
    struct.pack_into("<I", header, 64, COMPRESSION_ZLIB)
    _reseal_header(header, int(metadata_len))
    dataset = parse(bytes(header) + packed)
    assert dataset.samples == 2
    assert dataset.compression == COMPRESSION_ZLIB


def test_rejects_unknown_compression(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)])
    header_len = _header_len(data)
    header = bytearray(data[:header_len])
    (metadata_len,) = struct.unpack_from("<I", header, 36)
    struct.pack_into("<I", header, 64, 9)
    _reseal_header(header, int(metadata_len))
    with pytest.raises(ValueError, match="压缩方式"):
        parse(bytes(header) + data[header_len:])
