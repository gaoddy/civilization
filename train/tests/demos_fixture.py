"""测试夹具：按 `demos.bin` v2 列式规格拼装二进制文件。

生产写入器只有 Rust 侧; 这里不复制其校验逻辑, 只负责把给定字段按格式
打包, 并提供区块改写助手, 便于读取测试与损坏样本构造。
"""

from __future__ import annotations

import json
import struct
import zlib
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

import numpy as np

MAGIC = b"CIVDEMO\0"
FORMAT_VERSION = 2
HEADER_LEN = 136
INDEX_KEYS = ("cards", "heroes", "skills", "targets", "kinds")
#: 固定头里各区块偏移字段的字节位置。
SECTION_FIELDS = {
    "obs": 52,
    "offsets": 60,
    "chosen": 68,
    "features": 76,
    "cards": 84,
    "heroes": 92,
    "skills": 100,
    "targets": 108,
    "kinds": 116,
}
_HEADER = struct.Struct("<8s5I12Q3I")
_METADATA_LEN = struct.Struct("<Q")


def write_demos(
    path: Path,
    rows: Sequence[Mapping[str, Any]],
    *,
    strategy_version: str | None = None,
    catalog_hash: str = "test-catalog",
    producer: str = "pytest",
    flags: int = 0,
    episodes: int | None = None,
    obs_dim: int | None = None,
    feature_dim: int | None = None,
    kind_slots: int = 16,
) -> bytes:
    """把演示行写成 v2 列式文件并返回原始字节。"""
    metadata = json.dumps(
        {
            "strategy_version": strategy_version
            if strategy_version is not None
            else str(rows[0]["strategy_version"]),
            "catalog_hash": catalog_hash,
            "producer": producer,
            "episodes": len(rows) if episodes is None else episodes,
        },
        ensure_ascii=False,
    ).encode("utf-8")

    observations: list[np.ndarray] = []
    feature_parts: list[np.ndarray] = []
    index_parts: dict[str, list[np.ndarray]] = {
        key: [] for key in INDEX_KEYS
    }
    counts: list[int] = []
    chosen: list[int] = []
    for row in rows:
        observation = np.asarray(row["obs"], dtype="<f4").reshape(-1)
        features = np.asarray(row["features"], dtype="<f4")
        if features.ndim == 1:
            features = features.reshape(1, -1)
        observations.append(observation)
        feature_parts.append(features)
        counts.append(int(features.shape[0]))
        chosen.append(int(row["chosen"]))
        for key in INDEX_KEYS:
            index_parts[key].append(np.asarray(row[key], dtype="<i4").reshape(-1))
        if obs_dim is None:
            obs_dim = int(observation.shape[0])
        if feature_dim is None:
            feature_dim = int(features.shape[1])

    obs_dim = obs_dim or 1
    feature_dim = feature_dim or 1
    decisions = len(rows)
    candidates = int(sum(counts))
    obs = (
        np.stack(observations).astype("<f4", copy=False)
        if observations
        else np.zeros((0, obs_dim), dtype="<f4")
    )
    offsets = np.concatenate(
        [np.zeros(1, dtype="<u8"), np.cumsum(counts, dtype="<u8")]
    )
    chosen_array = np.asarray(chosen, dtype="<u4")
    features = (
        np.concatenate(feature_parts).astype("<f4", copy=False)
        if feature_parts
        else np.zeros((0, feature_dim), dtype="<f4")
    )
    index_arrays = {
        key: (
            np.concatenate(index_parts[key]).astype("<i4", copy=False)
            if index_parts[key]
            else np.zeros(0, dtype="<i4")
        )
        for key in INDEX_KEYS
    }

    sections: list[tuple[str, bytes]] = [
        ("obs", obs.tobytes()),
        ("offsets", offsets.tobytes()),
        ("chosen", chosen_array.tobytes()),
        ("features", features.tobytes()),
    ] + [(key, index_arrays[key].tobytes()) for key in INDEX_KEYS]

    metadata_end = HEADER_LEN + len(metadata)
    header_len = _align8(metadata_end)
    body = bytearray()
    cursor = header_len
    positions: dict[str, int] = {}
    for name, raw in sections:
        positions[name] = cursor
        body += raw
        cursor += len(raw)
        padding = _align8(cursor) - cursor
        body += b"\0" * padding
        cursor += padding

    data_crc = zlib.crc32(body) & 0xFFFFFFFF
    header = _pack_header(
        flags=flags,
        obs_dim=obs_dim,
        feature_dim=feature_dim,
        kind_slots=kind_slots,
        decisions=decisions,
        candidates=candidates,
        metadata_len=len(metadata),
        positions=positions,
        data_crc=data_crc,
        metadata=metadata,
    )
    data = header + metadata + b"\0" * (header_len - metadata_end) + bytes(body)
    path.write_bytes(data)
    return data


def section_offset(data: bytes | bytearray, name: str) -> int:
    """读取某区块在文件中的起始偏移。"""
    return int(struct.unpack_from("<Q", data, SECTION_FIELDS[name])[0])


def reseal_header(data: bytes) -> bytes:
    """重算头部 CRC; 用于手改头部字段后的样本。"""
    buffer = bytearray(data)
    _reseal_header(buffer)
    return bytes(buffer)


def patch_section(
    data: bytes, name: str, byte_index: int, raw: bytes
) -> bytes:
    """改写区块内一段字节并重算数据与头部 CRC。

    用于构造“CRC 正确但语义非法”的样本; 区块长度不变。
    """
    buffer = bytearray(data)
    start = section_offset(buffer, name) + byte_index
    buffer[start : start + len(raw)] = raw
    obs_offset = section_offset(buffer, "obs")
    struct.pack_into("<I", buffer, 124, zlib.crc32(bytes(buffer[obs_offset:])) & 0xFFFFFFFF)
    _reseal_header(buffer)
    return bytes(buffer)


def _pack_header(
    *,
    flags: int,
    obs_dim: int,
    feature_dim: int,
    kind_slots: int,
    decisions: int,
    candidates: int,
    metadata_len: int,
    positions: Mapping[str, int],
    data_crc: int,
    metadata: bytes,
) -> bytes:
    def pack(header_crc: int) -> bytes:
        return _HEADER.pack(
            MAGIC,
            FORMAT_VERSION,
            flags,
            obs_dim,
            feature_dim,
            kind_slots,
            decisions,
            candidates,
            metadata_len,
            positions["obs"],
            positions["offsets"],
            positions["chosen"],
            positions["features"],
            positions["cards"],
            positions["heroes"],
            positions["skills"],
            positions["targets"],
            positions["kinds"],
            data_crc,
            header_crc,
            0,
        )

    header = pack(0)
    return pack(_header_crc(header, metadata))


def _reseal_header(buffer: bytearray) -> None:
    (metadata_len,) = _METADATA_LEN.unpack_from(buffer, 44)
    metadata = bytes(buffer[HEADER_LEN : HEADER_LEN + int(metadata_len)])
    struct.pack_into("<I", buffer, 128, _header_crc(bytes(buffer), metadata))


def _header_crc(header: bytes, metadata: bytes) -> int:
    crc = zlib.crc32(header[0:128])
    crc = zlib.crc32(header[132:HEADER_LEN], crc)
    crc = zlib.crc32(metadata, crc)
    return crc & 0xFFFFFFFF


def _align8(value: int) -> int:
    return (value + 7) & ~7
