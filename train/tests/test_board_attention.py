"""臂 B：从观测里切出棋盘槽位 token。"""

from __future__ import annotations

import mlx.core as mx
import numpy as np

from train.board_attention import (
    ABILITY_START,
    BOARD_SLOTS,
    BOARD_START,
    KEYWORD_START,
    TOKEN_DIM,
    board_tokens,
)

OBS_DIM = 560


def test_offsets_match_observation_layout() -> None:
    assert (BOARD_START, KEYWORD_START, ABILITY_START) == (198, 385, 525)
    assert BOARD_SLOTS == 7
    assert TOKEN_DIM == 11 + 19 + 4


def test_board_tokens_slice_each_slot_from_three_segments() -> None:
    obs = np.arange(2 * OBS_DIM, dtype=np.float32).reshape(2, OBS_DIM)
    tokens = np.array(board_tokens(mx.array(obs)))
    assert tokens.shape == (2, 7, 34)
    slot = 3
    expected = np.concatenate(
        [
            obs[1, BOARD_START + slot * 11 : BOARD_START + (slot + 1) * 11],
            obs[1, KEYWORD_START + slot * 19 : KEYWORD_START + (slot + 1) * 19],
            obs[1, ABILITY_START + slot * 4 : ABILITY_START + (slot + 1) * 4],
        ]
    )
    np.testing.assert_array_equal(tokens[1, slot], expected)


def test_board_value_shape_and_position_sensitivity() -> None:
    from train.board_attention import BoardAttentionValue

    mx.random.seed(0)
    model = BoardAttentionValue(obs_dim=OBS_DIM, hidden=16)
    rng = np.random.default_rng(0)
    obs = rng.normal(size=(3, OBS_DIM)).astype(np.float32)
    value = model(mx.array(obs))
    assert value.shape == (3,)

    # 交换第 0、1 个棋盘槽位(三段同步交换),价值应随站位改变。
    swapped = obs.copy()
    for start, width in ((BOARD_START, 11), (KEYWORD_START, 19), (ABILITY_START, 4)):
        first = swapped[:, start : start + width].copy()
        swapped[:, start : start + width] = swapped[:, start + width : start + 2 * width]
        swapped[:, start + width : start + 2 * width] = first
    other = model(mx.array(swapped))
    assert not np.allclose(np.array(value), np.array(other), atol=1e-6)
