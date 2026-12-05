"""教师演示二进制容器(`demos.bin`)的读取与校验. 格式 v2, 列式。

格式由 Rust `ai-train teacher-demos` 写出, 全部小端：

- 136 字节固定头: magic `CIVDEMO\\0`、格式版本、flags、观测/特征宽度、
  动作类别槽位、决策数、候选总数、元数据长度、九个区块偏移、数据 CRC 与
  头部 CRC。
- 元数据 JSON(`strategy_version`、`catalog_hash`、`producer`、`episodes`),
  补齐到 8 字节对齐。
- 列式区块, 每块按 8 字节对齐、顺序固定：
  - `obs`: `f32[decisions * obs_dim]`
  - `offsets`: `u64[decisions+1]`, 候选累计起点
  - `chosen`: `u32[decisions]`
  - `features`: `f32[candidates * feature_dim]`
  - `cards/heroes/skills/targets/kinds`: `i32[candidates]`

读取用 `np.memmap` + `np.frombuffer`, 不逐条建对象; 损坏头部、版本不符、
CRC 不符、区块长度不符与下标越界一律报错. v1 文件直接拒绝, 需重新生成.
"""

from __future__ import annotations

import json
import struct
import sys
import zlib
from collections.abc import Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, cast

import numpy as np
import numpy.typing as npt

MAGIC = b"CIVDEMO\0"
FORMAT_VERSION = 2
HEADER_LEN = 136
#: `flags` 的 bit0：演示是在特征消融口径下采集的。
FLAG_ABLATE_FEATURES = 1
KNOWN_FLAGS = FLAG_ABLATE_FEATURES
#: 单个文件体积上限, 挡住损坏头部触发的巨量映射。
MAX_FILE_BYTES = 16 << 30
#: 维度合理性上限。
MAX_DIMENSION = 4096
MAX_KIND_SLOTS = 64
#: 索引数组的字段名。
INDEX_NAMES = ("cards", "heroes", "skills", "targets", "kinds")

_HEADER = struct.Struct("<8s5I12Q3I")
_COUNT_SLOT = struct.Struct("<I")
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
    """一份已校验的列式教师演示。"""

    #: `(samples, obs_dim)` 的观测矩阵。
    obs: npt.NDArray[np.float32]
    #: `(samples+1,)` 的候选累计起点, 首元素为 0。
    candidate_offsets: npt.NDArray[np.int64]
    #: 每条决策的教师动作下标。
    chosen: npt.NDArray[np.int64]
    #: `(candidates, feature_dim)` 的候选特征。
    features: npt.NDArray[np.float32]
    cards: npt.NDArray[np.int32]
    heroes: npt.NDArray[np.int32]
    skills: npt.NDArray[np.int32]
    targets: npt.NDArray[np.int32]
    kinds: npt.NDArray[np.int32]
    strategy_version: str
    #: 卡表哈希; 与 init 权重的 metadata 不一致时说明演示已过期。
    catalog_hash: str = ""
    producer: str = ""
    flags: int = 0
    #: 保持 mmap 或原始字节存活, 不参与比较。
    _backing: Any = field(default=None, repr=False, compare=False)

    @property
    def samples(self) -> int:
        return int(self.obs.shape[0])

    @property
    def obs_dim(self) -> int:
        return int(self.obs.shape[1])

    @property
    def feature_dim(self) -> int:
        return int(self.features.shape[1])

    @property
    def candidates(self) -> int:
        return int(self.features.shape[0])

    @property
    def counts(self) -> npt.NDArray[np.int64]:
        return np.diff(self.candidate_offsets)

    @property
    def ablated(self) -> bool:
        return bool(self.flags & FLAG_ABLATE_FEATURES)

    def candidate_slice(self, index: int) -> slice:
        start = int(self.candidate_offsets[index])
        end = int(self.candidate_offsets[index + 1])
        return slice(start, end)

    def features_at(self, index: int) -> npt.NDArray[np.float32]:
        return self.features[self.candidate_slice(index)]

    def index_at(self, name: str, index: int) -> npt.NDArray[np.int32]:
        values = getattr(self, name)
        return values[self.candidate_slice(index)]


def read_demos(
    path: str | Path,
    *,
    max_bytes: int | None = None,
    warn_bytes: int | None = None,
) -> DemoDataset:
    """用 mmap 读取并严格校验列式二进制演示文件。"""
    target = Path(path)
    size = target.stat().st_size
    if size < HEADER_LEN:
        raise ValueError(f"演示文件 {target} 只有 {size} 字节, 不足固定头 {HEADER_LEN}")
    if size > MAX_FILE_BYTES:
        raise ValueError(
            f"演示文件 {target} 体积 {size} 字节超过硬上限 {MAX_FILE_BYTES}"
        )
    if max_bytes is not None and size > max_bytes:
        raise ValueError(
            f"演示文件 {target} 体积 {size} 字节超过上限 {max_bytes}; "
            "请缩小分片或调整上限"
        )
    if warn_bytes is not None and size > warn_bytes:
        print(
            f"警告：演示文件 {target} 体积 {size / (1024 * 1024):.1f} MB, "
            "已进入需要更多内存的规模",
            file=sys.stderr,
        )
    buffer = np.memmap(target, dtype=np.uint8, mode="r")
    return _parse_buffer(buffer, source=str(target))


def parse(data: bytes, *, source: str = "<bytes>") -> DemoDataset:
    """从内存字节解析演示文件; 测试与工具直接复用."""
    return _parse_buffer(np.frombuffer(data, dtype=np.uint8), source=source)


def _parse_buffer(
    buffer: npt.NDArray[np.uint8], *, source: str
) -> DemoDataset:
    size = int(buffer.size)
    if size < HEADER_LEN:
        raise ValueError(f"{source} 只有 {size} 字节, 不足固定头 {HEADER_LEN}")
    header = bytes(buffer[:HEADER_LEN])
    if header[0:8] != MAGIC:
        raise ValueError(f"{source} magic 不符, 不是教师演示二进制文件")
    (
        _magic,
        version,
        flags,
        obs_dim,
        feature_dim,
        kind_slots,
        decisions,
        candidates,
        metadata_len,
        obs_offset,
        offsets_offset,
        chosen_offset,
        features_offset,
        cards_offset,
        heroes_offset,
        skills_offset,
        targets_offset,
        kinds_offset,
        data_crc,
        header_crc,
        _reserved,
    ) = _HEADER.unpack(header)
    if version != FORMAT_VERSION:
        if version == 1:
            raise ValueError(
                f"{source} 是旧格式 v1, 当前只支持 v2; 请重新生成演示"
            )
        raise ValueError(f"{source} 格式版本 {version}, 当前只支持 {FORMAT_VERSION}")
    if flags & ~KNOWN_FLAGS:
        raise ValueError(f"{source} 含未知 flags 位：{flags:#x}")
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
    if decisions == 0:
        raise ValueError(f"{source} 没有演示记录")

    metadata_end = HEADER_LEN + metadata_len
    if metadata_end > size:
        raise ValueError(f"{source} 元数据长度超出文件")
    header_len = _align8(metadata_end)
    if header_len > size:
        raise ValueError(f"{source} 头部对齐后超出文件")
    crc = zlib.crc32(header[0:128])
    crc = zlib.crc32(header[132:HEADER_LEN], crc)
    crc = zlib.crc32(memoryview(buffer)[HEADER_LEN:metadata_end], crc)
    if crc & 0xFFFFFFFF != header_crc:
        raise ValueError(f"{source} 头部 CRC 不符")
    if any(memoryview(buffer)[metadata_end:header_len]):
        raise ValueError(f"{source} 头部对齐填充应为 0")
    metadata = _parse_metadata(
        bytes(buffer[HEADER_LEN:metadata_end]), source
    )

    obs_len = decisions * obs_dim * 4
    offsets_len = (decisions + 1) * 8
    chosen_len = decisions * 4
    features_len = candidates * feature_dim * 4
    index_len = candidates * 4
    data_start = header_len
    position = data_start
    for name, actual, length in (
        ("obs", obs_offset, obs_len),
        ("offsets", offsets_offset, offsets_len),
        ("chosen", chosen_offset, chosen_len),
        ("features", features_offset, features_len),
        ("cards", cards_offset, index_len),
        ("heroes", heroes_offset, index_len),
        ("skills", skills_offset, index_len),
        ("targets", targets_offset, index_len),
        ("kinds", kinds_offset, index_len),
    ):
        if actual != position:
            raise ValueError(
                f"{source} {name} 区块偏移 {actual}, 应为 {position}"
            )
        position = _align8(position + length)
    if position != size:
        raise ValueError(
            f"{source} 文件长度 {size} 与区块累计 {position} 不符：尾部有多余或截断数据"
        )
    if zlib.crc32(memoryview(buffer)[data_start:]) & 0xFFFFFFFF != data_crc:
        raise ValueError(f"{source} 数据 CRC 不符")

    obs = np.frombuffer(
        buffer, dtype="<f4", count=decisions * obs_dim, offset=obs_offset
    ).reshape(decisions, obs_dim)
    candidate_offsets = np.frombuffer(
        buffer, dtype="<u8", count=decisions + 1, offset=offsets_offset
    ).astype(np.int64, copy=True)
    chosen = np.frombuffer(
        buffer, dtype="<u4", count=decisions, offset=chosen_offset
    ).astype(np.int64, copy=True)
    features = np.frombuffer(
        buffer, dtype="<f4", count=candidates * feature_dim, offset=features_offset
    ).reshape(candidates, feature_dim)
    cards = np.frombuffer(buffer, dtype="<i4", count=candidates, offset=cards_offset)
    heroes = np.frombuffer(
        buffer, dtype="<i4", count=candidates, offset=heroes_offset
    )
    skills = np.frombuffer(
        buffer, dtype="<i4", count=candidates, offset=skills_offset
    )
    targets = np.frombuffer(
        buffer, dtype="<i4", count=candidates, offset=targets_offset
    )
    kinds = np.frombuffer(buffer, dtype="<i4", count=candidates, offset=kinds_offset)

    if candidate_offsets[0] != 0:
        raise ValueError(f"{source} 候选偏移首元素应为 0")
    counts = np.diff(candidate_offsets)
    if np.any(counts <= 0):
        raise ValueError(f"{source} 存在 count 为 0 或负的决策")
    if int(candidate_offsets[-1]) != candidates:
        raise ValueError(
            f"{source} 头部候选数 {candidates}, 偏移累计 {int(candidate_offsets[-1])}"
        )
    if np.any(chosen >= counts):
        raise ValueError(f"{source} 存在 chosen 越界")
    if np.any(kinds < 0) or np.any(kinds >= kind_slots):
        raise ValueError(f"{source} kinds 超出 0..{kind_slots}")
    if not bool(np.isfinite(obs).all()) or not bool(np.isfinite(features).all()):
        raise ValueError(f"{source} 观测或候选特征含非有限值")

    return DemoDataset(
        obs=obs,
        candidate_offsets=candidate_offsets,
        chosen=chosen,
        features=features,
        cards=cards,
        heroes=heroes,
        skills=skills,
        targets=targets,
        kinds=kinds,
        strategy_version=metadata.strategy_version,
        catalog_hash=metadata.catalog_hash,
        producer=metadata.producer,
        flags=flags,
        _backing=buffer,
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
    if len(parts) == 1:
        return first
    offsets_parts = [np.zeros(1, dtype=np.int64)]
    base = 0
    for part in parts:
        adjusted = part.candidate_offsets[1:].astype(np.int64, copy=True)
        adjusted += base
        offsets_parts.append(adjusted)
        base += int(part.candidate_offsets[-1])
    return DemoDataset(
        obs=np.concatenate([part.obs for part in parts]),
        candidate_offsets=np.concatenate(offsets_parts),
        chosen=np.concatenate([part.chosen for part in parts]),
        features=np.concatenate([part.features for part in parts]),
        cards=np.concatenate([part.cards for part in parts]),
        heroes=np.concatenate([part.heroes for part in parts]),
        skills=np.concatenate([part.skills for part in parts]),
        targets=np.concatenate([part.targets for part in parts]),
        kinds=np.concatenate([part.kinds for part in parts]),
        strategy_version="+".join(part.strategy_version for part in parts),
        catalog_hash=first.catalog_hash,
        producer=first.producer,
        flags=first.flags,
    )
