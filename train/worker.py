"""Python 训练 worker：UDS 控制协议、共享内存批次读取与 MLX PPO 更新。

与 Rust `ai_train::bridge` 的契约
==================================

- 传输：Unix domain socket,每条消息是「4 字节小端长度 + UTF-8 JSON」。
- 消息：`hello`(Rust → Python)、`ready`、`train`、`done`、`error`
  (后四者按方向收发)、`stop`。
- 批次：`run_dir/batch.bin` 三缓冲(槽位 `round % 3`),单槽布局与
  `server/crates/ai-train/src/batch.rs` 完全一致(固定 32 字节头部 + 定长行候选列,
  索引 ``i * m_cap + j``)。
- 权重：每轮把**推理布局**(张量名不带 `model.` 前缀)的完整 safetensors 写到
  `run_dir/weights.safetensors`,Rust `Weights::load` 直接读取。
- 检查点：每 N 轮把带 `model.` / `optimizer.` 前缀的检查点写到
  `run_dir/checkpoint.safetensors`;metadata `step` 是训练轮次,`optimizer.step`
  是更新次数,两者分开记录。若 `train` 消息带 `episodes_done`,检查点 metadata
  同时记下这份局数,续训据此把进度回退到检查点位置补跑中间差额。
- `ready` 回报 `step`(恢复到的训练轮次)、`optimizer_step`(恢复到的 AdamW
  更新次数)与 `episodes_done`(检查点记载的已完成局数;旧检查点没有该键时为
  `null`);Rust 用后者初始化 LR/熵退火进度,续训不会从 0 重启。

Round 语义
==========

`train.round` 必须严格递增。`done.step` 原样回传训练轮次,`metrics.optimizer_step`
给出 AdamW 已应用的更新次数。续训是否允许由 Rust 侧显式控制(`--resume`)：
本 worker 发现检查点就优先恢复,这是续训的唯一入口,默认路径下 Rust 会先拒绝
已有检查点的运行目录。
"""

from __future__ import annotations

import argparse
import contextlib
import json
import math
import mmap
import socket
import struct
import sys
import traceback
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any, cast

import mlx.core as mx
import mlx.optimizers as optim
import mlx.utils as mlx_utils
import numpy as np

from train import versions
from train.checkpoint import (
    SCHEMA_VERSION,
    WEIGHTS_VERSION,
    load_checkpoint,
    save_checkpoint,
)
from train.metrics import append_update, update_row
from train.model import (
    ACTION_KIND_SLOTS,
    ModelConfig,
    Policy,
    load_safetensors,
    save_safetensors,
)
from train.ppo import FEATURE_DIM, EntropyGuard, PpoBatch, PpoConfig, update

#: 批次头部字节数(与 `ai_train::batch::HEADER_LEN` 一致)。
HEADER_LEN = 32
#: 批次布局版本(与 `ai_train::batch::LAYOUT_VERSION` 一致)。
LAYOUT_VERSION = 1
#: 批次魔数;必须按常量比较,不能硬编码小端字节串。
MAGIC = 0x4349_5642_4154_4348
#: 控制帧上限;控制消息都是小对象。
MAX_FRAME_BYTES = 1 << 20
#: 控制 socket 文件名。
SOCKET_FILE = "worker.sock"
#: 批次文件名(三缓冲共用)。
BATCH_FILE = "batch.bin"
#: 推理布局权重文件名。
WEIGHTS_FILE = "weights.safetensors"
#: 检查点文件名。
CHECKPOINT_FILE = "checkpoint.safetensors"
#: R21/R25 指标文件;本进程是唯一写入者。
METRICS_FILE = "metrics.jsonl"
#: 握手给出的初始权重文件名(可选)。
INIT_WEIGHTS_FILE = "init.safetensors"
#: 经济动作类别下限参考策略权重文件名;`hello.kl_coef > 0` 时由 Rust 写入。
REFERENCE_WEIGHTS_FILE = "reference.safetensors"
#: 缺省检查点频率(轮)。
DEFAULT_CHECKPOINT_EVERY = 20


@dataclass(frozen=True)
class BatchLayout:
    """单槽批次的容量与维度;偏移公式与 Rust `Layout::spans` 一致。"""

    n_cap: int
    m_cap: int
    obs_dim: int
    feature_dim: int
    kind_slots: int

    def spans(self) -> tuple[tuple[str, int, int], ...]:
        """按写入顺序返回 `(列名, 起始, 结束)`;首段是 32 字节头部。"""
        cursor = HEADER_LEN
        columns: list[tuple[str, int, int]] = [("header", 0, HEADER_LEN)]

        def take(name: str, length: int) -> None:
            nonlocal cursor
            start = (cursor + 3) & ~3
            end = start + length
            columns.append((name, start, end))
            cursor = end

        candidates = self.n_cap * self.m_cap
        take("obs", self.n_cap * self.obs_dim * 4)
        take("features", candidates * self.feature_dim * 4)
        take("logps", self.n_cap * 4)
        take("values", self.n_cap * 4)
        take("advantages", self.n_cap * 4)
        take("returns", self.n_cap * 4)
        take("cards", candidates * 4)
        take("heroes", candidates * 4)
        take("skills", candidates * 4)
        take("targets", candidates * 4)
        take("kinds", candidates * 4)
        take("offsets", (self.n_cap + 1) * 4)
        take("actions", self.n_cap * 4)
        take("masks", candidates)
        return tuple(columns)

    def byte_len(self) -> int:
        """单槽字节数：末列结束后向上补齐到 4 字节。"""
        masks_end = self.spans()[-1][2]
        return (masks_end + 3) & ~3


# ---------------------------------------------------------------------------
# 帧协议
# ---------------------------------------------------------------------------


def encode_frame(message: Mapping[str, Any]) -> bytes:
    """把一条消息编码成「4 字节小端长度 + JSON」帧。"""
    body = json.dumps(
        message,
        ensure_ascii=False,
        allow_nan=False,
        separators=(",", ":"),
    ).encode("utf-8")
    if not body:
        raise ValueError("控制消息不能为空")
    if len(body) > MAX_FRAME_BYTES:
        raise ValueError(f"控制帧 {len(body)} 字节超过上限 {MAX_FRAME_BYTES}")
    return struct.pack("<I", len(body)) + body


def decode_frame(data: bytes | bytearray) -> dict[str, Any]:
    """解析一个完整帧;帧长必须严格匹配且内容是 JSON 对象。"""
    if len(data) < 4:
        raise ValueError(f"控制帧短于 4 字节长度前缀：{len(data)} 字节")
    (length,) = struct.unpack("<I", data[:4])
    if length == 0:
        raise ValueError("控制帧长度为 0")
    if length > MAX_FRAME_BYTES:
        raise ValueError(f"控制帧 {length} 字节超过上限 {MAX_FRAME_BYTES}")
    payload = len(data) - 4
    if payload != length:
        raise ValueError(f"控制帧声明 {length} 字节,实际 {payload} 字节")
    value: Any = json.loads(data[4:].decode("utf-8"))
    if not isinstance(value, dict):
        raise ValueError("控制消息必须是 JSON 对象")
    return cast(dict[str, Any], value)


def _recv_exact(connection: socket.socket, count: int) -> bytes:
    chunks = bytearray()
    while len(chunks) < count:
        chunk = connection.recv(count - len(chunks))
        if not chunk:
            raise ConnectionError("训练控制连接已关闭")
        chunks.extend(chunk)
    return bytes(chunks)


def recv_frame(connection: socket.socket) -> dict[str, Any]:
    """从控制连接读一条完整帧。"""
    header = _recv_exact(connection, 4)
    (length,) = struct.unpack("<I", header)
    if length == 0 or length > MAX_FRAME_BYTES:
        raise ValueError(f"控制帧长度 {length} 不在 (0, {MAX_FRAME_BYTES}] 内")
    return decode_frame(header + _recv_exact(connection, length))


def send_frame(connection: socket.socket, message: Mapping[str, Any]) -> None:
    """向控制连接写一条完整帧。"""
    connection.sendall(encode_frame(message))


def serve(path: str | Path) -> socket.socket:
    """监听 UDS 路径并接受一个连接;返回已连接的 socket。"""
    socket_path = Path(path)
    socket_path.parent.mkdir(parents=True, exist_ok=True)
    socket_path.unlink(missing_ok=True)
    listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        listener.bind(str(socket_path))
        listener.listen(1)
        connection, _ = listener.accept()
    finally:
        listener.close()
    return connection


# ---------------------------------------------------------------------------
# 握手与批次读取
# ---------------------------------------------------------------------------


def _int_field(message: Mapping[str, Any], key: str) -> int:
    value = message.get(key)
    if isinstance(value, bool) or not isinstance(value, int):
        raise ValueError(f"字段 {key} 应为整数,实际为 {value!r}")
    return value


def validate_hello(hello: Mapping[str, Any]) -> None:
    """校验握手版本、模型配置与批次容量;错误信息带双方版本。"""
    if hello.get("type") != "hello":
        raise ValueError(f"首条消息必须是 hello,实际为 {hello.get('type')!r}")
    layout_version = _int_field(hello, "layout_version")
    if layout_version != LAYOUT_VERSION:
        raise ValueError(
            f"layout_version 不符：hello 为 {layout_version},当前为 {LAYOUT_VERSION}"
        )
    schema_version = _int_field(hello, "schema_version")
    if schema_version != SCHEMA_VERSION:
        raise ValueError(
            f"schema_version 不符：hello 为 {schema_version},当前为 {SCHEMA_VERSION}"
        )
    weights_version = _int_field(hello, "weights_version")
    if weights_version != WEIGHTS_VERSION:
        raise ValueError(
            f"weights_version 不符：hello 为 {weights_version},当前为 {WEIGHTS_VERSION}"
        )
    kind_slots = _int_field(hello, "kind_slots")
    if kind_slots != ACTION_KIND_SLOTS:
        raise ValueError(
            f"kind_slots 不符：hello 为 {kind_slots},当前为 {ACTION_KIND_SLOTS}"
        )
    feature_dim = _int_field(hello, "feature_dim")
    if feature_dim != FEATURE_DIM:
        raise ValueError(
            f"feature_dim 不符：hello 为 {feature_dim},当前为 {FEATURE_DIM}"
        )
    for key in ("obs_dim", "n_cap", "m_cap", "hidden", "layers", "card_emb"):
        if _int_field(hello, key) <= 0:
            raise ValueError(f"hello {key} 必须为正")
    for key in ("card_count", "hero_count", "skill_count"):
        if _int_field(hello, key) <= 0:
            raise ValueError(f"hello {key} 必须为正")
    if _int_field(hello, "hidden") % 4 != 0:
        raise ValueError("hidden 必须能被注意力头数 4 整除")
    if not isinstance(hello.get("catalog_hash"), str) or not hello["catalog_hash"]:
        raise ValueError("hello catalog_hash 应为非空字符串")
    every = hello.get("checkpoint_every")
    if every is not None and (isinstance(every, bool) or not isinstance(every, int) or every <= 0):
        raise ValueError(f"checkpoint_every 必须为正整数,实际为 {every!r}")
    epochs = hello.get("epochs")
    if epochs is not None and (
        isinstance(epochs, bool) or not isinstance(epochs, int) or epochs <= 0
    ):
        raise ValueError(f"epochs 必须为正整数,实际为 {epochs!r}")
    for key in (
        "clip",
        "value_clip",
        "lr",
        "entropy",
        "entropy_floor_ratio",
        "grad_clip",
        "kl_coef",
    ):
        value = hello.get(key)
        if value is None:
            continue
        if isinstance(value, bool) or not isinstance(value, (int, float)):
            raise ValueError(f"{key} 必须是有限数值,实际为 {value!r}")
        if not math.isfinite(float(value)):
            raise ValueError(f"{key} 必须是有限数值,实际为 {value!r}")
        if float(value) < 0.0 or (key == "lr" and float(value) == 0.0):
            raise ValueError(f"{key} 必须为非负数(lr 为正),实际为 {value!r}")
    decisions = hello.get("min_update_decisions")
    if decisions is not None and (
        isinstance(decisions, bool) or not isinstance(decisions, int) or decisions <= 0
    ):
        raise ValueError(f"min_update_decisions 必须为正整数,实际为 {decisions!r}")


def _kl_coef(hello: Mapping[str, Any]) -> float:
    """读 `hello.kl_coef`;缺省 0 表示关闭参考策略经济动作类别下限。"""
    value = hello.get("kl_coef")
    if value is None:
        return 0.0
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError(f"kl_coef 必须是有限数值,实际为 {value!r}")
    number = float(value)
    if not math.isfinite(number) or number < 0.0:
        raise ValueError(f"kl_coef 必须是非负有限数值,实际为 {value!r}")
    return number


def load_reference_model(hello: Mapping[str, Any], run_dir: Path) -> Policy:
    """加载 KL 参考策略权重;结构必须与当前训练模型完全一致。"""
    config = ModelConfig(
        hidden=_int_field(hello, "hidden"),
        layers=_int_field(hello, "layers"),
        card_emb=_int_field(hello, "card_emb"),
        obs_dim=_int_field(hello, "obs_dim"),
        feature_dim=_int_field(hello, "feature_dim"),
    )
    mx.random.seed(0)
    model = Policy(config)
    model.card.emb = mx.zeros(
        (_int_field(hello, "card_count"), config.card_emb), dtype=mx.float32
    )
    model.hero.emb = mx.zeros(
        (_int_field(hello, "hero_count"), config.card_emb), dtype=mx.float32
    )
    model.skill.emb = mx.zeros(
        (_int_field(hello, "skill_count"), config.card_emb), dtype=mx.float32
    )
    path = run_dir / REFERENCE_WEIGHTS_FILE
    if not path.is_file():
        raise ValueError(f"kl_coef > 0 但缺少参考策略权重 {path}")
    load_safetensors(model, path)
    _check_embedding_counts(model, hello)
    return model


def _ppo_config(hello: Mapping[str, Any]) -> PpoConfig:
    """按 hello 的可选字段覆盖 PPO 超参数;缺省值来自 `PpoConfig`。"""
    config = PpoConfig()
    changes: dict[str, Any] = {}
    for key in (
        "clip",
        "value_clip",
        "lr",
        "entropy",
        "entropy_floor_ratio",
        "grad_clip",
    ):
        value = hello.get(key)
        if value is not None:
            changes[key] = float(value)
    config = replace(config, **changes)
    epochs = hello.get("epochs")
    if epochs is not None:
        config = replace(config, epochs=int(epochs))
    min_decisions = hello.get("min_update_decisions")
    if min_decisions is not None:
        config = replace(config, min_update_decisions=int(min_decisions))
    return config


def _round_overrides(
    config: PpoConfig, message: Mapping[str, Any]
) -> PpoConfig:
    """按本轮消息覆盖学习率与熵系数;缺省沿用 hello。"""
    overrides: dict[str, Any] = {}
    for key in ("lr", "entropy"):
        value = message.get(key)
        if value is None:
            continue
        if isinstance(value, bool) or not isinstance(value, (int, float)):
            raise ValueError(f"{key} 必须是有限数值,实际为 {value!r}")
        if not math.isfinite(float(value)):
            raise ValueError(f"{key} 必须是有限数值,实际为 {value!r}")
        if float(value) < 0.0 or (key == "lr" and float(value) == 0.0):
            raise ValueError(f"{key} 必须为非负数(lr 为正),实际为 {value!r}")
        overrides[key] = float(value)
    return replace(config, **overrides) if overrides else config


def _sample_temperature(message: Mapping[str, Any]) -> float:
    """本轮采样温度;缺省 1.0。必须与 Rust 侧采样用的温度一致。"""
    value = message.get("sample_temperature")
    if value is None:
        return 1.0
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError(f"sample_temperature 必须是数值,实际为 {value!r}")
    if not math.isfinite(float(value)) or float(value) <= 0.0:
        raise ValueError(f"sample_temperature 必须为正数,实际为 {value!r}")
    return float(value)


def _check_embedding_counts(model: Policy, hello: Mapping[str, Any]) -> None:
    """初始权重/检查点的嵌入行数必须与 hello 一致,避免自相矛盾的权重。"""
    for attribute, key in (
        ("card", "card_count"),
        ("hero", "hero_count"),
        ("skill", "skill_count"),
    ):
        expected = _int_field(hello, key)
        found = int(getattr(model, attribute).emb.shape[0])
        if found != expected:
            raise ValueError(
                f"{attribute} 嵌入表 {found} 行与 hello {key}={expected} 不符;"
                "检查 init.safetensors / checkpoint.safetensors 是否来自同一份目录"
            )


def _column(
    mapping: mmap.mmap,
    start: int,
    count: int,
    dtype: str,
) -> np.ndarray:
    # 复制出 mmap：numpy 视图会持有导出的缓冲指针,导致 mmap 无法关闭,
    # 也会让 mx.array 意外共享只读映射。单轮复制量在毫秒级预算内。
    if count == 0:
        return np.zeros(0, dtype=dtype)
    return np.frombuffer(mapping, dtype=dtype, count=count, offset=start).copy()


def read_batch(
    path: str | Path,
    slot: int,
    hello: Mapping[str, Any],
    *,
    expected_round: int | None = None,
    expected_decisions: int | None = None,
    expected_candidates: int | None = None,
) -> PpoBatch:
    """读取 `slot` 号槽位并转成 `train.ppo.PpoBatch`。

    索引严格按 Task 8 的定长行布局 ``i * m_cap + j``,不按 offsets 扁平索引。
    头部维度、轮次与计数都可与 `train` 消息交叉校验,避免读到错槽。
    `slot` 由 Rust 侧按 `round % 3` 给出;槽位上限由批次文件长度决定,
    不在此写死槽位数量。
    """
    n_cap = _int_field(hello, "n_cap")
    m_cap = _int_field(hello, "m_cap")
    obs_dim = _int_field(hello, "obs_dim")
    feature_dim = _int_field(hello, "feature_dim")
    kind_slots = _int_field(hello, "kind_slots")
    if slot < 0:
        raise ValueError(f"批次 slot 必须是非负整数,实际为 {slot}")
    layout = BatchLayout(
        n_cap=n_cap,
        m_cap=m_cap,
        obs_dim=obs_dim,
        feature_dim=feature_dim,
        kind_slots=kind_slots,
    )
    spans = {name: (start, end) for name, start, end in layout.spans()}
    slot_len = layout.byte_len()
    target = Path(path)
    with (
        target.open("rb") as file,
        mmap.mmap(file.fileno(), 0, access=mmap.ACCESS_READ) as mapping,
    ):
        base = slot * slot_len
        if len(mapping) < base + slot_len:
            raise ValueError(
                f"批次文件 {len(mapping)} 字节不足 slot {slot} 所需的 {base + slot_len} 字节"
            )
        (
            magic,
            layout_version,
            header_kind_slots,
            round_no,
            n_decisions,
            n_candidates,
            header_obs_dim,
            header_feature_dim,
        ) = struct.unpack_from("<QHHIIIII", mapping, base)
        if magic != MAGIC:
            raise ValueError(f"批次 magic 不匹配：{magic:#018x}")
        if layout_version != LAYOUT_VERSION:
            raise ValueError(
                f"批次 layout_version 不符：文件为 {layout_version},当前为 {LAYOUT_VERSION}"
            )
        if header_kind_slots != kind_slots:
            raise ValueError(
                f"批次 kind_slots 不符：文件为 {header_kind_slots},hello 为 {kind_slots}"
            )
        if header_obs_dim != obs_dim:
            raise ValueError(
                f"批次 obs_dim 不符：文件为 {header_obs_dim},hello 为 {obs_dim}"
            )
        if header_feature_dim != feature_dim:
            raise ValueError(
                f"批次 feature_dim 不符：文件为 {header_feature_dim},hello 为 {feature_dim}"
            )
        if expected_round is not None and round_no != expected_round:
            raise ValueError(
                f"批次 round 不符：文件为 {round_no},train 消息为 {expected_round}"
            )
        if expected_decisions is not None and n_decisions != expected_decisions:
            raise ValueError(
                f"批次 n_decisions 不符：文件为 {n_decisions},train 消息为 {expected_decisions}"
            )
        if expected_candidates is not None and n_candidates != expected_candidates:
            raise ValueError(
                f"批次 n_candidates 不符：文件为 {n_candidates},"
                f"train 消息为 {expected_candidates}"
            )
        if n_decisions > n_cap:
            raise ValueError(f"批次 n_decisions={n_decisions} 超出容量 {n_cap}")
        if n_candidates > n_cap * m_cap:
            raise ValueError(f"批次 n_candidates={n_candidates} 超出容量 {n_cap * m_cap}")

        decisions = n_decisions
        obs = _column(mapping, base + spans["obs"][0], decisions * obs_dim, "<f4")
        features = _column(
            mapping,
            base + spans["features"][0],
            decisions * m_cap * feature_dim,
            "<f4",
        )
        logps = _column(mapping, base + spans["logps"][0], decisions, "<f4")
        values = _column(mapping, base + spans["values"][0], decisions, "<f4")
        advantages = _column(mapping, base + spans["advantages"][0], decisions, "<f4")
        returns = _column(mapping, base + spans["returns"][0], decisions, "<f4")
        cards = _column(mapping, base + spans["cards"][0], decisions * m_cap, "<i4")
        heroes = _column(mapping, base + spans["heroes"][0], decisions * m_cap, "<i4")
        skills = _column(mapping, base + spans["skills"][0], decisions * m_cap, "<i4")
        targets = _column(mapping, base + spans["targets"][0], decisions * m_cap, "<i4")
        kinds = _column(mapping, base + spans["kinds"][0], decisions * m_cap, "<i4")
        offsets = _column(mapping, base + spans["offsets"][0], decisions + 1, "<i4")
        actions = _column(mapping, base + spans["actions"][0], decisions, "<i4")
        masks = _column(mapping, base + spans["masks"][0], decisions * m_cap, "u1")

        if offsets.size != decisions + 1:
            raise ValueError("offsets 长度与决策数不符")
        if offsets[0] != 0 or np.any(np.diff(offsets) < 0):
            raise ValueError("offsets 必须从 0 开始且单调不减")
        counts = np.diff(offsets)
        if np.any(counts > m_cap):
            raise ValueError("offsets 给出的候选数超过每决策容量 m_cap")
        if int(offsets[-1]) != n_candidates:
            raise ValueError(
                f"offsets 末尾 {int(offsets[-1])} 与头部 n_candidates {n_candidates} 不符"
            )
        for decision, count in enumerate(counts):
            count = int(count)
            if count == 0:
                if int(actions[decision]) != -1:
                    raise ValueError(f"决策 {decision} 没有候选,actions 应为 -1")
            elif not 0 <= int(actions[decision]) < count:
                raise ValueError(
                    f"决策 {decision} 的动作 {int(actions[decision])} 不在组内 [0, {count})"
                )
            row = masks[decision * m_cap : (decision + 1) * m_cap]
            if not np.all(row[:count] == 1) or not np.all(row[count:] == 0):
                raise ValueError(f"决策 {decision} 的 masks 与 offsets 不一致")

        return PpoBatch(
            obs=mx.array(obs.reshape(decisions, obs_dim)),
            features=mx.array(features.reshape(decisions, m_cap, feature_dim)),
            cards=mx.array(cards.reshape(decisions, m_cap)),
            heroes=mx.array(heroes.reshape(decisions, m_cap)),
            skills=mx.array(skills.reshape(decisions, m_cap)),
            targets=mx.array(targets.reshape(decisions, m_cap)),
            kinds=mx.array(kinds.reshape(decisions, m_cap)),
            offsets=mx.array(offsets),
            actions=mx.array(actions),
            logps=mx.array(logps),
            values=mx.array(values),
            advantages=mx.array(advantages),
            returns=mx.array(returns),
        )


# ---------------------------------------------------------------------------
# 模型、权重与检查点
# ---------------------------------------------------------------------------


def _embedding_table(rows: int, dim: int) -> mx.array:
    return (mx.random.normal((rows, dim)) * 0.02).astype(mx.float32)


def init_model(
    hello: Mapping[str, Any],
    run_dir: Path,
) -> tuple[Policy, optim.Optimizer, int, int | None]:
    """按 hello 构造模型;优先从检查点续训,其次加载初始权重。

    - `run_dir/checkpoint.safetensors` 存在时恢复模型、优化器状态与训练轮次,
      并返回检查点 metadata 记录的已完成局数(旧检查点没有该键时为 `None`);
    - 否则 `run_dir/init.safetensors` 存在时加载推理布局初始权重;
    - 都没有时用固定 seed 0 随机初始化,保证同一 hello 下可复现。
    """
    config = ModelConfig(
        hidden=_int_field(hello, "hidden"),
        layers=_int_field(hello, "layers"),
        card_emb=_int_field(hello, "card_emb"),
        obs_dim=_int_field(hello, "obs_dim"),
        feature_dim=_int_field(hello, "feature_dim"),
    )
    mx.random.seed(0)
    model = Policy(config)
    model.card.emb = _embedding_table(_int_field(hello, "card_count"), config.card_emb)
    model.hero.emb = _embedding_table(_int_field(hello, "hero_count"), config.card_emb)
    model.skill.emb = _embedding_table(_int_field(hello, "skill_count"), config.card_emb)
    optimizer: optim.Optimizer = optim.AdamW(learning_rate=PpoConfig().lr)

    checkpoint = run_dir / CHECKPOINT_FILE
    if checkpoint.is_file():
        state, optimizer_state, step, metadata = load_checkpoint(
            checkpoint,
            expected_weights_version=_int_field(hello, "weights_version"),
            expected_schema_version=_int_field(hello, "schema_version"),
        )
        model.update(mlx_utils.tree_unflatten(list(state.items())), strict=True)
        optimizer.state = optimizer_state
        return model, optimizer, step, _episodes_metadata(metadata)

    init_weights = run_dir / INIT_WEIGHTS_FILE
    if init_weights.is_file():
        load_safetensors(model, init_weights)
    return model, optimizer, 0, None


def _episodes_metadata(metadata: Mapping[str, str]) -> int | None:
    """读检查点 metadata 的 `episodes_done`;旧检查点没有该键时返回 `None`。"""
    raw = metadata.get("episodes_done")
    if raw is None:
        return None
    try:
        value = int(raw)
    except ValueError as error:
        raise ValueError(f"检查点 metadata episodes_done={raw!r} 不是整数") from error
    if value < 0:
        raise ValueError(f"检查点 metadata episodes_done={raw!r} 不能为负")
    return value


def _optimizer_step(optimizer: optim.Optimizer) -> int:
    return int(np.asarray(cast(Any, optimizer).step).item())


def _metadata(hello: Mapping[str, Any], round_no: int) -> dict[str, str]:
    return {
        "schema_version": str(_int_field(hello, "schema_version")),
        "weights_version": str(_int_field(hello, "weights_version")),
        "card_count": str(_int_field(hello, "card_count")),
        "hero_count": str(_int_field(hello, "hero_count")),
        "skill_count": str(_int_field(hello, "skill_count")),
        "catalog_hash": cast(str, hello["catalog_hash"]),
        "round": str(round_no),
    }


def save_weights(
    model: Policy,
    run_dir: Path,
    hello: Mapping[str, Any],
    round_no: int,
) -> None:
    """写推理布局权重;Rust `Weights::load` 直接读取。"""
    save_safetensors(
        model,
        run_dir / WEIGHTS_FILE,
        _metadata(hello, round_no),
    )


def save_round_checkpoint(
    model: Policy,
    optimizer: optim.Optimizer,
    run_dir: Path,
    hello: Mapping[str, Any],
    round_no: int,
    every: int,
    *,
    episodes_done: int | None = None,
) -> None:
    """每 `every` 轮写一次检查点;`step` 是训练轮次,另记更新次数。

    `episodes_done` 是本轮更新时已完成的训练局数,写入 metadata 供续训
    把进度对齐到检查点;`None` 时不写该键(与旧检查点 metadata 形状一致)。

    round 0 不写:它发生在第一次更新之后,续训时仍会从 round 0 重放,
    没有恢复价值;周期检查点从第一个完整间隔开始。这样 `every` 取极大值
    (profile 关闭检查点)时也不会因为 `0 % 极大值 == 0` 误写一份。
    """
    if every <= 0 or round_no == 0 or round_no % every != 0:
        return
    metadata = _metadata(hello, round_no)
    metadata["optimizer_step"] = str(_optimizer_step(optimizer))
    if episodes_done is not None:
        metadata["episodes_done"] = str(episodes_done)
    save_checkpoint(
        model,
        optimizer,
        step=round_no,
        metadata=metadata,
        path=run_dir / CHECKPOINT_FILE,
    )


def _optional_episodes_done(message: Mapping[str, Any]) -> int | None:
    """读 `train` 消息的可选 `episodes_done`;缺失或 null 时返回 `None`。"""
    raw = message.get("episodes_done")
    if raw is None:
        return None
    if isinstance(raw, bool) or not isinstance(raw, int) or raw < 0:
        raise ValueError(f"train episodes_done 必须是非负整数,实际为 {raw!r}")
    return raw


def _checkpoint_every(hello: Mapping[str, Any], message: Mapping[str, Any]) -> int:
    override = message.get("checkpoint_every")
    if override is not None:
        if isinstance(override, bool) or not isinstance(override, int) or override <= 0:
            raise ValueError(f"checkpoint_every 必须为正整数,实际为 {override!r}")
        return int(override)
    every = hello.get("checkpoint_every")
    if every is None:
        return DEFAULT_CHECKPOINT_EVERY
    if isinstance(every, bool) or not isinstance(every, int) or every <= 0:
        raise ValueError(f"hello checkpoint_every 必须为正整数,实际为 {every!r}")
    return int(every)


# ---------------------------------------------------------------------------
# 服务循环
# ---------------------------------------------------------------------------


def run(run_dir: Path, socket_path: Path | None = None) -> int:
    """服务一轮或多轮训练,直到收到 `stop`;异常时向 Rust 回 `error` 并退出。"""
    if socket_path is None:
        socket_path = run_dir / SOCKET_FILE
    connection: socket.socket | None = None
    try:
        connection = serve(socket_path)
        hello = recv_frame(connection)
        validate_hello(hello)
        # 非续训运行必须丢掉旧指标,否则两条训练曲线的 round 会混在一起。
        metrics_path = run_dir / METRICS_FILE
        if not (run_dir / CHECKPOINT_FILE).is_file():
            metrics_path.unlink(missing_ok=True)
        model, optimizer, start_step, resume_episodes = init_model(hello, run_dir)
        _check_embedding_counts(model, hello)
        kl_coef = _kl_coef(hello)
        reference = (
            load_reference_model(hello, run_dir) if kl_coef > 0.0 else None
        )
        config = _ppo_config(hello)
        guard = EntropyGuard(alert_ratio=config.entropy_alert_ratio)
        initial_entropy = config.entropy
        # 启动即写一份推理权重:Rust 握手后直接读取,不必等第一轮提交。
        # 必须先落盘再回 ready,否则 Rust 收到 ready 时文件可能还不存在。
        save_weights(model, run_dir, hello, start_step)
        send_frame(
            connection,
            {
                "type": "ready",
                "step": start_step,
                "optimizer_step": _optimizer_step(optimizer),
                "episodes_done": resume_episodes,
            },
        )
        last_round: int | None = None
        while True:
            message = recv_frame(connection)
            kind = message.get("type")
            if kind == "stop":
                return 0
            if kind != "train":
                raise ValueError(f"未知控制消息类型 {kind!r}")
            round_no = _int_field(message, "round")
            slot = _int_field(message, "slot")
            if last_round is not None and round_no <= last_round:
                raise ValueError(f"轮次 {round_no} 非单调：上一轮为 {last_round}")
            batch = read_batch(
                run_dir / BATCH_FILE,
                slot,
                hello,
                expected_round=round_no,
                expected_decisions=_int_field(message, "n_decisions"),
                expected_candidates=_int_field(message, "n_candidates"),
            )
            round_config = _round_overrides(config, message)
            temperature = _sample_temperature(message)
            timing_requested = message.get("timing") is True
            timings: dict[str, float] | None = {} if timing_requested else None
            metrics = update(
                model,
                optimizer,
                batch,
                round_config,
                initial_entropy,
                guard,
                timings,
                temperature,
                reference=reference,
                kl_coef=kl_coef,
            )
            save_weights(model, run_dir, hello, round_no)
            save_round_checkpoint(
                model,
                optimizer,
                run_dir,
                hello,
                round_no,
                _checkpoint_every(hello, message),
                episodes_done=_optional_episodes_done(message),
            )
            stats = message.get("stats")
            if stats is not None and not isinstance(stats, Mapping):
                raise ValueError(f"stats 必须是 JSON 对象,实际为 {stats!r}")
            payload = dict(metrics)
            step = _optimizer_step(optimizer)
            payload["optimizer_step"] = float(step)
            if timings is not None:
                payload.update(timings)
            append_update(
                metrics_path,
                update_row(
                    round_no=round_no,
                    step=step,
                    lr=round_config.lr,
                    metrics=payload,
                    stats=cast(Mapping[str, Any] | None, stats),
                ),
            )
            send_frame(
                connection,
                {
                    "type": "done",
                    "round": round_no,
                    "step": round_no,
                    "metrics": payload,
                },
            )
            last_round = round_no
    except Exception as error:
        if connection is not None:
            with contextlib.suppress(OSError):
                send_frame(
                    connection,
                    {"type": "error", "message": f"{type(error).__name__}: {error}"},
                )
        raise
    finally:
        if connection is not None:
            connection.close()
        socket_path.unlink(missing_ok=True)


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="python -m train.worker",
        description="UDS 控制协议下的 MLX 训练 worker。",
    )
    parser.add_argument("--run-dir", required=True, type=Path, help="批次、权重与指标所在目录")
    parser.add_argument(
        "--socket",
        type=Path,
        help="控制 socket 路径;缺省为 <run-dir>/worker.sock",
    )
    args = parser.parse_args(argv)
    try:
        versions.expect_versions()
        return run(args.run_dir, args.socket)
    except Exception as error:
        traceback.print_exc()
        print(f"错误：{error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
