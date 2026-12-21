"""UDS 控制协议与共享内存批次的跨语言契约测试。

字节布局以 `server/crates/ai-train/src/batch.rs` 与
`.superpowers/sdd/2026-11-27-ai-train-python-stack/task-8-report.md` §2 为准：
固定 32 字节头部 + 定长行候选列(索引 ``i * m_cap + j``),magic 按常量
``0x4349564241544348`` 校验。
"""

from __future__ import annotations

import struct
from pathlib import Path

import numpy as np
import pytest

from train.worker import (
    HEADER_LEN,
    LAYOUT_VERSION,
    MAGIC,
    BatchLayout,
    decode_frame,
    encode_frame,
    read_batch,
    validate_hello,
)

OBS_DIM = 3
FEATURE_DIM = 2
N_CAP = 2
M_CAP = 3
KIND_SLOTS = 16


def test_frame_round_trip():
    assert decode_frame(encode_frame({"type": "ready"})) == {"type": "ready"}


def test_frame_has_little_endian_length_prefix():
    data = encode_frame({"type": "hello", "obs_dim": 567})
    assert struct.unpack("<I", data[:4])[0] == len(data) - 4


def test_decode_frame_rejects_truncated_and_mismatched_lengths():
    with pytest.raises(ValueError):
        decode_frame(b"\x01\x00")
    with pytest.raises(ValueError):
        decode_frame(struct.pack("<I", 5) + b"{}")
    with pytest.raises(ValueError):
        decode_frame(encode_frame({"type": "ready"}) + b"x")
    with pytest.raises(ValueError):
        decode_frame(struct.pack("<I", 0))


def test_layout_matches_task_8_golden_spans():
    layout = BatchLayout(n_cap=4, m_cap=9, obs_dim=3, feature_dim=2, kind_slots=16)
    expected = [
        ("header", 0, 32),
        ("obs", 32, 80),
        ("features", 80, 368),
        ("logps", 368, 384),
        ("values", 384, 400),
        ("advantages", 400, 416),
        ("returns", 416, 432),
        ("cards", 432, 576),
        ("heroes", 576, 720),
        ("skills", 720, 864),
        ("targets", 864, 1008),
        ("kinds", 1008, 1152),
        ("offsets", 1152, 1172),
        ("actions", 1172, 1188),
        ("masks", 1188, 1224),
    ]
    assert layout.spans() == tuple(expected)
    assert layout.byte_len() == 1224
    assert HEADER_LEN == 32


def test_layout_aligns_masks_tail_to_four_bytes():
    layout = BatchLayout(n_cap=2, m_cap=3, obs_dim=3, feature_dim=2, kind_slots=16)
    masks_end = layout.spans()[-1][2]
    assert masks_end == 282
    assert layout.byte_len() == 284
    assert layout.byte_len() % 4 == 0


def test_production_layout_matches_rust_pin():
    """生产布局字节数必须与 Rust `trainer.rs` 的 pin 一致.

    对应 Rust 测试 `production_layout_size_is_pinned`: 单槽
    228_042_036 字节, 三缓冲 684_126_108 字节. 这里只用纯计算复算,
    不分配内存; 公式漂移(列宽, 容量, 对齐)都会在这里变红. 生产布局末列
    恰好 4 字节对齐, 非对齐特例由 `test_layout_aligns_masks_tail_to_four_bytes`
    覆盖.
    """
    layout = BatchLayout(
        n_cap=4500,
        m_cap=256,
        obs_dim=567,
        feature_dim=42,
        kind_slots=16,
    )
    assert layout.byte_len() == 228_042_036
    assert layout.byte_len() * 3 == 684_126_108
    assert layout.spans()[-1][2] % 4 == 0


def _hello() -> dict[str, object]:
    return {
        "type": "hello",
        "layout_version": LAYOUT_VERSION,
        "schema_version": 7,
        "weights_version": 7,
        "obs_dim": OBS_DIM,
        "feature_dim": FEATURE_DIM,
        "kind_slots": KIND_SLOTS,
        "hidden": 8,
        "layers": 1,
        "card_emb": 4,
        "catalog_hash": "test-catalog",
        "n_cap": N_CAP,
        "m_cap": M_CAP,
        "card_count": 4,
        "hero_count": 4,
        "skill_count": 4,
    }


def _production_hello() -> dict[str, object]:
    hello = _hello()
    hello.update({"obs_dim": 567, "feature_dim": 42, "hidden": 16, "card_emb": 8})
    return hello


def _write_batch_file(path: Path, round_no: int = 1, slots: int = 1) -> BatchLayout:
    layout = BatchLayout(
        n_cap=N_CAP,
        m_cap=M_CAP,
        obs_dim=OBS_DIM,
        feature_dim=FEATURE_DIM,
        kind_slots=KIND_SLOTS,
    )
    data = bytearray(layout.byte_len())
    spans = {name: (start, end) for name, start, end in layout.spans()}
    struct.pack_into(
        "<QHHIIIII",
        data,
        0,
        MAGIC,
        LAYOUT_VERSION,
        KIND_SLOTS,
        round_no,
        2,
        3,
        OBS_DIM,
        FEATURE_DIM,
    )

    def put(name: str, fmt: str, values: list[float] | list[int], offset: int = 0) -> None:
        start = spans[name][0] + offset
        struct.pack_into("<" + fmt * len(values), data, start, *values)

    put("obs", "f", [1.0, 2.0, 3.0, 4.0, 5.0, 6.0])
    features = [0.0] * (N_CAP * M_CAP * FEATURE_DIM)
    features[0:2] = [10.0, 11.0]  # i=0, j=0 -> flat 0
    features[6:8] = [20.0, 21.0]  # i=1, j=0 -> flat m_cap * feature_dim
    features[8:10] = [30.0, 31.0]  # i=1, j=1
    put("features", "f", features)
    put("logps", "f", [0.1, 0.2])
    put("values", "f", [1.1, 1.2])
    put("advantages", "f", [0.5, 0.6])
    put("returns", "f", [2.1, 2.2])

    for name, values in {
        "cards": [5, 7, 9],
        "heroes": [1, 2, 3],
        "skills": [2, 3, 4],
        "targets": [-1, 6, 7],
        "kinds": [0, 1, 2],
    }.items():
        column = [-1] * (N_CAP * M_CAP)
        column[0], column[M_CAP], column[M_CAP + 1] = values
        put(name, "i", column)

    put("offsets", "i", [0, 1, 3])
    put("actions", "i", [0, 1])
    masks = [0] * (N_CAP * M_CAP)
    masks[0], masks[M_CAP], masks[M_CAP + 1] = 1, 1, 1
    put("masks", "B", masks)

    path.write_bytes(bytes(data) * slots)
    return layout


def test_read_batch_reads_task_8_fixed_stride_rows(tmp_path):
    path = tmp_path / "batch.bin"
    _write_batch_file(path)
    batch = read_batch(
        path,
        0,
        _hello(),
        expected_round=1,
        expected_decisions=2,
        expected_candidates=3,
    )

    assert np.array(batch.obs).shape == (2, OBS_DIM)
    np.testing.assert_allclose(np.array(batch.obs), [[1, 2, 3], [4, 5, 6]])

    features = np.array(batch.features)
    assert features.shape == (2, M_CAP, FEATURE_DIM)
    np.testing.assert_allclose(features[0, 0], [10, 11])
    np.testing.assert_allclose(features[1, 0], [20, 21])
    np.testing.assert_allclose(features[1, 1], [30, 31])

    np.testing.assert_array_equal(np.array(batch.offsets), [0, 1, 3])
    np.testing.assert_array_equal(np.array(batch.actions), [0, 1])
    np.testing.assert_array_equal(np.array(batch.cards)[1], [7, 9, -1])
    np.testing.assert_array_equal(np.array(batch.kinds)[0], [0, -1, -1])
    np.testing.assert_allclose(np.array(batch.logps), [0.1, 0.2])
    np.testing.assert_allclose(np.array(batch.returns), [2.1, 2.2])


def test_read_batch_rejects_bad_magic(tmp_path):
    path = tmp_path / "batch.bin"
    _write_batch_file(path)
    data = bytearray(path.read_bytes())
    data[0] ^= 0xFF
    path.write_bytes(bytes(data))
    with pytest.raises(ValueError, match="magic"):
        read_batch(path, 0, _hello())


def test_read_batch_rejects_round_and_count_mismatch(tmp_path):
    path = tmp_path / "batch.bin"
    _write_batch_file(path)
    with pytest.raises(ValueError, match="round"):
        read_batch(path, 0, _hello(), expected_round=2)
    with pytest.raises(ValueError, match="n_decisions"):
        read_batch(path, 0, _hello(), expected_decisions=1)
    with pytest.raises(ValueError, match="n_candidates"):
        read_batch(path, 0, _hello(), expected_candidates=2)


def test_read_batch_reads_third_slot(tmp_path):
    """三缓冲下 Rust 侧使用 `round % 3`,slot 2 必须可读。"""
    path = tmp_path / "batch.bin"
    _write_batch_file(path, slots=3)
    batch = read_batch(path, 2, _hello(), expected_round=1)
    np.testing.assert_allclose(np.array(batch.returns), [2.1, 2.2])


def test_read_batch_rejects_slot_out_of_range(tmp_path):
    path = tmp_path / "batch.bin"
    _write_batch_file(path, slots=3)
    with pytest.raises(ValueError, match="slot"):
        read_batch(path, 3, _hello())


def test_validate_hello_accepts_production_layout():
    validate_hello(_production_hello())


def test_validate_hello_reports_both_schema_versions():
    hello = _production_hello()
    hello["schema_version"] = 999
    with pytest.raises(ValueError, match="schema_version") as info:
        validate_hello(hello)
    message = str(info.value)
    assert "999" in message
    assert "7" in message


def test_validate_hello_rejects_feature_width_not_42():
    hello = _production_hello()
    hello["feature_dim"] = 41
    with pytest.raises(ValueError, match="feature_dim"):
        validate_hello(hello)


def test_validate_hello_accepts_kl_coef_and_rejects_negative():
    hello = _production_hello()
    hello["kl_coef"] = 0.05
    validate_hello(hello)

    hello["kl_coef"] = -0.1
    with pytest.raises(ValueError, match="kl_coef"):
        validate_hello(hello)
