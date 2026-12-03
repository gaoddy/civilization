"""教师演示二进制容器(`demos.bin`)的读取与校验。

格式由 Rust `ai-train teacher-demos` 写出, 全部小端：

- 72 字节固定头：magic `CIVDEMO\\0`、格式版本、flags、观测/特征宽度、
  动作类别槽位、决策数、候选总数、元数据长度、载荷长度、载荷 CRC32、
  头部 CRC32。
- 元数据 JSON(`strategy_version`、`catalog_hash`、`producer`、`episodes`), 
  补齐到 8 字节对齐。
- 每条记录：`count u32`、`chosen u32`、`obs f32[obs_dim]`、
  `features f32[count*feature_dim]`、`cards/heroes/skills/targets/kinds
  i32[count]`。

读取对 magic、版本、flags、维度、计数、CRC、截断与下标越界一律报错, 
不做宽松兼容; 旧 `demos.jsonl` 不受支持。
"""

from __future__ import annotations

import json
import struct
import sys
import zlib
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any, cast

import numpy as np
import numpy.typing as npt

MAGIC = b"CIVDEMO\0"
FORMAT_VERSION = 1
HEADER_LEN = 72
#: `flags` 的 bit0：演示是在特征消融口径下采集的。
FLAG_ABLATE_FEATURES = 1
KNOWN_FLAGS = FLAG_ABLATE_FEATURES
COMPRESSION_NONE = 0
COMPRESSION_ZLIB = 1
#: 解压后载荷上限, 挡住损坏头部触发的巨量分配。
MAX_PAYLOAD_LEN = 8 << 30
#: 维度合理性上限：挡住损坏头部触发的巨量分配。
MAX_DIMENSION = 4096
MAX_KIND_SLOTS = 64

_COUNT = struct.Struct("<II")
_METADATA_KEYS = ("strategy_version", "catalog_hash", "producer", "episodes")


@dataclass(frozen=True)
class DemoMetadata:
    """文件头里的元数据。"""

    strategy_version: str
    catalog_hash: str
    producer: str
    episodes: int


@dataclass(frozen=True)
class DemoDataset:
    """一份已校验的教师演示。"""

    #: `(samples, obs_dim)` 的观测矩阵。
    obs: npt.NDArray[np.float32]
    #: 每条决策的候选特征、形状 `(candidates, feature_dim)`。
    features: tuple[npt.NDArray[np.float32], ...]
    cards: tuple[npt.NDArray[np.int32], ...]
    heroes: tuple[npt.NDArray[np.int32], ...]
    skills: tuple[npt.NDArray[np.int32], ...]
    targets: tuple[npt.NDArray[np.int32], ...]
    kinds: tuple[npt.NDArray[np.int32], ...]
    #: 每条决策的教师动作下标。
    chosen: npt.NDArray[np.int64]
    strategy_version: str
    #: 卡表哈希; 与 init 权重的 metadata 不一致时说明演示已过期。
    catalog_hash: str = ""
    producer: str = ""
    flags: int = 0
    compression: int = COMPRESSION_NONE

    @property
    def samples(self) -> int:
        return int(self.obs.shape[0])

    @property
    def obs_dim(self) -> int:
        return int(self.obs.shape[1])

    @property
    def feature_dim(self) -> int:
        return int(self.features[0].shape[1]) if self.features else 0

    @property
    def ablated(self) -> bool:
        return bool(self.flags & FLAG_ABLATE_FEATURES)


def read_demos(
    path: str | Path,
    *,
    max_bytes: int | None = None,
    warn_bytes: int | None = None,
) -> DemoDataset:
    """读取并严格校验二进制演示文件。"""
    target = Path(path)
    size = target.stat().st_size
    if max_bytes is not None and size > max_bytes:
        raise ValueError(
            f"演示文件 {target} 体积 {size} 字节超过上限 {max_bytes}; 请压缩或分批生成"
        )
    if warn_bytes is not None and size > warn_bytes:
        print(
            f"警告：演示文件 {target} 体积 {size / (1024 * 1024):.1f} MB, "
            "已进入需要分批/压缩的规模",
            file=sys.stderr,
        )
    return parse(target.read_bytes(), source=str(target))


def parse(data: bytes, *, source: str = "<bytes>") -> DemoDataset:
    """从内存字节解析演示文件。"""
    if len(data) < HEADER_LEN:
        raise ValueError(f"{source} 只有 {len(data)} 字节, 不足固定头 {HEADER_LEN}")
    if data[0:8] != MAGIC:
        raise ValueError(f"{source} magic 不符, 不是教师演示二进制文件")
    version, flags, obs_dim, feature_dim, kind_slots, decisions, candidates, metadata_len = (
        struct.unpack_from("<8I", data, 8)
    )
    payload_len = struct.unpack_from("<Q", data, 40)[0]
    stored_len = struct.unpack_from("<Q", data, 48)[0]
    payload_crc = struct.unpack_from("<I", data, 56)[0]
    header_crc = struct.unpack_from("<I", data, 60)[0]
    compression = struct.unpack_from("<I", data, 64)[0]
    if version != FORMAT_VERSION:
        raise ValueError(f"{source} 格式版本 {version}, 当前只支持 {FORMAT_VERSION}")
    if flags & ~KNOWN_FLAGS:
        raise ValueError(f"{source} 含未知 flags 位：{flags:#x}")
    if payload_len > MAX_PAYLOAD_LEN:
        raise ValueError(f"{source} 载荷长度 {payload_len} 超过上限 {MAX_PAYLOAD_LEN}")
    if (
        obs_dim == 0
        or obs_dim > MAX_DIMENSION
        or feature_dim == 0
        or feature_dim > MAX_DIMENSION
        or kind_slots == 0
        or kind_slots > MAX_KIND_SLOTS
    ):
        raise ValueError(
            f"{source} 维度不合理：obs {obs_dim}、feature {feature_dim}、kind {kind_slots}"
        )

    metadata_end = HEADER_LEN + metadata_len
    if metadata_end > len(data):
        raise ValueError(f"{source} 元数据长度超出文件")
    header_len = _align8(metadata_end)
    if header_len > len(data):
        raise ValueError(f"{source} 头部对齐后超出文件")
    crc = zlib.crc32(data[0:60])
    crc = zlib.crc32(data[64:72], crc)
    crc = zlib.crc32(data[HEADER_LEN:metadata_end], crc)
    if crc & 0xFFFFFFFF != header_crc:
        raise ValueError(f"{source} 头部 CRC 不符")
    if any(data[metadata_end:header_len]):
        raise ValueError(f"{source} 头部对齐填充应为 0")
    if stored_len != len(data) - header_len:
        raise ValueError(
            f"{source} 载荷长度(存储){stored_len} 与文件剩余 "
            f"{len(data) - header_len} 不一致"
        )
    stored = data[header_len:]
    if compression == COMPRESSION_ZLIB:
        try:
            payload = zlib.decompress(stored)
        except zlib.error as error:
            raise ValueError(f"{source} 解压失败：{error}") from error
        if len(payload) != payload_len:
            raise ValueError(
                f"{source} 解压后长度 {len(payload)} 与头部声明 {payload_len} 不符"
            )
    elif compression == COMPRESSION_NONE:
        if stored_len != payload_len:
            raise ValueError(
                f"{source} 未压缩载荷长度 {stored_len} 与头部声明 {payload_len} 不符"
            )
        payload = stored
    else:
        raise ValueError(f"{source} 未知压缩方式：{compression}")
    if zlib.crc32(payload) & 0xFFFFFFFF != payload_crc:
        raise ValueError(f"{source} 载荷 CRC 不符")

    metadata = _parse_metadata(data[HEADER_LEN:metadata_end], source)
    record_min = 8 + obs_dim * 4 + feature_dim * 4 + 20
    if decisions * record_min > payload_len:
        raise ValueError(f"{source} 决策数 {decisions} 与载荷长度 {payload_len} 不符")
    if decisions == 0:
        raise ValueError(f"{source} 没有演示记录")

    offset = 0
    obs_rows: list[npt.NDArray[np.float32]] = []
    feature_rows: list[npt.NDArray[np.float32]] = []
    index_rows: tuple[list[npt.NDArray[np.int32]], ...] = ([], [], [], [], [])
    chosen: list[int] = []
    total_candidates = 0
    for index in range(decisions):
        _need(payload, offset, 8, source, index)
        count, chosen_value = _COUNT.unpack_from(payload, offset)
        offset += 8
        if count == 0:
            raise ValueError(f"{source} 第 {index} 条记录 count 为 0")
        if chosen_value >= count:
            raise ValueError(
                f"{source} 第 {index} 条记录 chosen {chosen_value} 越界({count})"
            )
        _need(payload, offset, obs_dim * 4, source, index)
        obs = np.frombuffer(payload, dtype="<f4", count=obs_dim, offset=offset).copy()
        offset += obs_dim * 4
        _need(payload, offset, count * feature_dim * 4, source, index)
        features = (
            np.frombuffer(
                payload, dtype="<f4", count=count * feature_dim, offset=offset
            )
            .copy()
            .reshape(count, feature_dim)
        )
        offset += count * feature_dim * 4
        arrays: list[npt.NDArray[np.int32]] = []
        for name, target_rows in zip(
            ("cards", "heroes", "skills", "targets", "kinds"), index_rows, strict=True
        ):
            _need(payload, offset, count * 4, source, index)
            values = np.frombuffer(
                payload, dtype="<i4", count=count, offset=offset
            ).copy()
            offset += count * 4
            if name == "kinds" and (
                np.any(values < 0) or np.any(values >= kind_slots)
            ):
                raise ValueError(f"{source} 第 {index} 条记录 kinds 超出 0..{kind_slots}")
            target_rows.append(values)
            arrays.append(values)
        if not bool(np.isfinite(obs).all()) or not bool(np.isfinite(features).all()):
            raise ValueError(f"{source} 第 {index} 条记录含非有限值")
        obs_rows.append(obs)
        feature_rows.append(features)
        chosen.append(int(chosen_value))
        total_candidates += int(count)

    if offset != len(payload):
        raise ValueError(
            f"{source} 解析到 {offset} 字节, 载荷共 {len(payload)} 字节：尾部有多余数据"
        )
    if total_candidates != candidates:
        raise ValueError(
            f"{source} 头部候选数 {candidates}, 记录累计 {total_candidates}"
        )

    cards, heroes, skills, targets, kinds = index_rows
    return DemoDataset(
        obs=np.stack(obs_rows),
        features=tuple(feature_rows),
        cards=tuple(cards),
        heroes=tuple(heroes),
        skills=tuple(skills),
        targets=tuple(targets),
        kinds=tuple(kinds),
        chosen=np.asarray(chosen, dtype=np.int64),
        strategy_version=metadata.strategy_version,
        catalog_hash=metadata.catalog_hash,
        producer=metadata.producer,
        flags=flags,
        compression=compression,
    )


def _parse_metadata(raw: bytes, source: str) -> DemoMetadata:
    try:
        value: Any = json.loads(raw)
    except json.JSONDecodeError as error:
        raise ValueError(f"{source} 元数据不是合法 JSON：{error}") from error
    if not isinstance(value, dict):
        raise ValueError(f"{source} 元数据应为 JSON 对象")
    fields = cast(dict[str, Any], value)
    for key in _METADATA_KEYS:
        if key not in fields:
            raise ValueError(f"{source} 元数据缺少 {key}")
    episodes = fields["episodes"]
    if isinstance(episodes, bool) or not isinstance(episodes, int) or episodes < 0:
        raise ValueError(f"{source} 元数据 episodes 应为非负整数")
    for key in ("strategy_version", "catalog_hash", "producer"):
        text = fields[key]
        if not isinstance(text, str) or not text:
            raise ValueError(f"{source} 元数据 {key} 应为非空字符串")
    return DemoMetadata(
        strategy_version=cast(str, fields["strategy_version"]),
        catalog_hash=cast(str, fields["catalog_hash"]),
        producer=cast(str, fields["producer"]),
        episodes=episodes,
    )


def _need(data: bytes, offset: int, size: int, source: str, index: int) -> None:
    if offset + size > len(data):
        raise ValueError(f"{source} 第 {index} 条记录在 {offset} 处截断")


def _align8(value: int) -> int:
    return (value + 7) & ~7


def concat_demos(parts: Sequence[DemoDataset]) -> DemoDataset:
    """按顺序拼接多份演示; 卡表、宽度、消融口径必须一致。"""
    if not parts:
        raise ValueError("至少需要一份演示")
    first = parts[0]
    for index, part in enumerate(parts[1:], start=1):
        if part.catalog_hash != first.catalog_hash:
            raise ValueError(
                f"第 {index} 份演示的 catalog_hash {part.catalog_hash!r} "
                f"与首份 {first.catalog_hash!r} 不一致"
            )
        if part.obs_dim != first.obs_dim or part.feature_dim != first.feature_dim:
            raise ValueError(f"第 {index} 份演示的观测或特征宽度与首份不一致")
        if part.flags != first.flags:
            raise ValueError(f"第 {index} 份演示的 flags 与首份不一致")
    return DemoDataset(
        obs=np.concatenate([part.obs for part in parts]),
        features=tuple(item for part in parts for item in part.features),
        cards=tuple(item for part in parts for item in part.cards),
        heroes=tuple(item for part in parts for item in part.heroes),
        skills=tuple(item for part in parts for item in part.skills),
        targets=tuple(item for part in parts for item in part.targets),
        kinds=tuple(item for part in parts for item in part.kinds),
        chosen=np.concatenate([part.chosen for part in parts]),
        strategy_version="+".join(part.strategy_version for part in parts),
        catalog_hash=first.catalog_hash,
        producer=first.producer,
        flags=first.flags,
        compression=first.compression,
    )
