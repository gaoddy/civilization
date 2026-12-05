"""二进制教师演示读取：格式、CRC 与损坏样本拒绝。"""

from __future__ import annotations

import struct
import zlib
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from train.demos_bin import (
    FLAG_ABLATE_FEATURES,
    FORMAT_VERSION,
    HEADER_LEN,
    MAGIC,
    parse,
    read_demos,
)
from train.tests.demos_fixture import (
    patch_section,
    reseal_header,
    section_offset,
    write_demos,
)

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
    (metadata_len,) = struct.unpack_from("<Q", data, 44)
    return (HEADER_LEN + int(metadata_len) + 7) & ~7


def test_reads_all_fields_and_metadata(tmp_path: Path) -> None:
    path = tmp_path / "demos.bin"
    write_demos(path, [_row(0), _row(1, chosen=0, kinds=(4,))])
    dataset = read_demos(path)

    assert dataset.samples == 2
    assert dataset.obs_dim == OBS_DIM
    assert dataset.feature_dim == FEATURE_DIM
    assert dataset.candidates == 3
    assert dataset.counts.tolist() == [2, 1]
    assert dataset.candidate_offsets.tolist() == [0, 2, 3]
    assert dataset.strategy_version == "demo-v"
    assert dataset.catalog_hash == "test-catalog"
    assert dataset.producer == "pytest"
    assert not dataset.ablated
    assert dataset.chosen.tolist() == [1, 0]
    assert dataset.index_at("kinds", 1).tolist() == [4]
    assert dataset.features_at(1).shape == (1, FEATURE_DIM)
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


def test_rejects_legacy_v1(tmp_path: Path) -> None:
    data = bytearray(write_demos(tmp_path / "demos.bin", [_row(0)]))
    struct.pack_into("<I", data, 8, 1)
    with pytest.raises(ValueError, match="旧格式 v1"):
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


def test_rejects_data_crc_mismatch(tmp_path: Path) -> None:
    data = bytearray(write_demos(tmp_path / "demos.bin", [_row(0)]))
    data[-1] ^= 0xFF
    with pytest.raises(ValueError, match="数据 CRC"):
        parse(bytes(data))


def test_rejects_trailing_bytes(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)]) + b"\0"
    with pytest.raises(ValueError, match="文件长度"):
        parse(data)


def test_rejects_truncated_file(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)])
    with pytest.raises(ValueError, match="文件长度"):
        parse(data[:-4])


def test_rejects_unaligned_section(tmp_path: Path) -> None:
    data = bytearray(write_demos(tmp_path / "demos.bin", [_row(0)]))
    struct.pack_into("<Q", data, 60, section_offset(bytes(data), "offsets") + 4)
    with pytest.raises(ValueError, match="区块偏移"):
        parse(reseal_header(bytes(data)))


def test_rejects_zero_count(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)])
    broken = patch_section(data, "offsets", 8, struct.pack("<Q", 0))
    with pytest.raises(ValueError, match="count 为 0"):
        parse(broken)


def test_rejects_chosen_out_of_range(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)])
    broken = patch_section(data, "chosen", 0, struct.pack("<I", 2))
    with pytest.raises(ValueError, match="chosen"):
        parse(broken)


def test_rejects_kind_out_of_range(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)])
    broken = patch_section(data, "kinds", 0, struct.pack("<i", 16))
    with pytest.raises(ValueError, match="kinds"):
        parse(broken)


def test_rejects_offsets_not_starting_at_zero(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)])
    broken = patch_section(data, "offsets", 0, struct.pack("<Q", 1))
    with pytest.raises(ValueError, match="首元素"):
        parse(broken)


def test_rejects_candidate_total_mismatch(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [_row(0)])
    broken = patch_section(data, "offsets", 8, struct.pack("<Q", 3))
    with pytest.raises(ValueError, match="偏移累计"):
        parse(broken)


def test_rejects_empty_record_set(tmp_path: Path) -> None:
    data = write_demos(tmp_path / "demos.bin", [], strategy_version="demo-v")
    with pytest.raises(ValueError, match="没有演示记录"):
        parse(data)
