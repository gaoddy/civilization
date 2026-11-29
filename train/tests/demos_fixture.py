"""测试夹具：按 `demos.bin` 规格拼装二进制文件。

生产写入器只有 Rust 侧; 这里不复制其校验逻辑, 只负责把给定字段按格式
打包, 便于 Python 读取测试与损坏样本构造。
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
FORMAT_VERSION = 1
HEADER_LEN = 72
INDEX_KEYS = ("cards", "heroes", "skills", "targets", "kinds")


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
    """把演示行写成文件并返回原始字节。"""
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

    payload = bytearray()
    candidates = 0
    for row in rows:
        features = np.asarray(row["features"], dtype="<f4")
        count = int(features.shape[0]) if features.ndim == 2 else 0
        observation = np.asarray(row["obs"], dtype="<f4")
        if obs_dim is None:
            obs_dim = int(observation.shape[0])
        if feature_dim is None:
            feature_dim = int(features.shape[1]) if features.ndim == 2 else 0
        payload += struct.pack("<II", count, int(row["chosen"]))
        payload += observation.tobytes()
        payload += features.tobytes()
        for key in INDEX_KEYS:
            payload += np.asarray(row[key], dtype="<i4").tobytes()
        candidates += count

    if obs_dim is None or feature_dim is None:
        obs_dim = obs_dim or 1
        feature_dim = feature_dim or 1

    metadata_end = HEADER_LEN + len(metadata)
    header_len = (metadata_end + 7) & ~7
    header = bytearray(HEADER_LEN)
    header[0:8] = MAGIC
    struct.pack_into(
        "<8I",
        header,
        8,
        FORMAT_VERSION,
        flags,
        obs_dim,
        feature_dim,
        kind_slots,
        len(rows),
        candidates,
        len(metadata),
    )
    struct.pack_into("<Q", header, 40, len(payload))
    struct.pack_into("<Q", header, 48, len(payload))
    struct.pack_into("<I", header, 56, zlib.crc32(payload) & 0xFFFFFFFF)
    crc = zlib.crc32(header[0:60])
    crc = zlib.crc32(header[64:72], crc)
    crc = zlib.crc32(metadata, crc)
    struct.pack_into("<I", header, 60, crc & 0xFFFFFFFF)
    data = bytes(header) + metadata + b"\0" * (header_len - metadata_end) + bytes(payload)
    path.write_bytes(data)
    return data


def rewrite_payload(
    data: bytes, offset: int, payload: bytes
) -> bytes:
    """替换载荷内一段字节并重算两级 CRC; 用于构造语义非法的合法 CRC 样本。"""
    header_len = (HEADER_LEN + struct.unpack_from("<I", data, 36)[0] + 7) & ~7
    payload_bytes = bytearray(data[header_len:])
    payload_bytes[offset : offset + len(payload)] = payload
    header = bytearray(data[:header_len])
    metadata_len = struct.unpack_from("<I", data, 36)[0]
    struct.pack_into("<Q", header, 40, len(payload_bytes))
    struct.pack_into("<Q", header, 48, len(payload_bytes))
    struct.pack_into("<I", header, 56, zlib.crc32(payload_bytes) & 0xFFFFFFFF)
    crc = zlib.crc32(header[0:60])
    crc = zlib.crc32(header[64:72], crc)
    crc = zlib.crc32(header[HEADER_LEN : HEADER_LEN + metadata_len], crc)
    struct.pack_into("<I", header, 60, crc & 0xFFFFFFFF)
    return bytes(header) + bytes(payload_bytes)
