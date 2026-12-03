"""臂 B:棋盘自注意力的输入切片。

偏移与 Rust `ai-core/src/observe.rs::to_vec` 的布局一致(OBS_DIM=560):
棋盘槽位 7x11、关键词 7x19、能力 7x4,按槽位拼成 34 维 token。
"""

from __future__ import annotations

import mlx.core as mx
from mlx.nn.layers.base import Module
from mlx.nn.layers.linear import Linear

from train.model import _Attn

BOARD_SLOTS = 7
SLOT_FEATURES = 11
KEYWORD_FEATURES = 19
ABILITY_FEATURES = 4
TOKEN_DIM = SLOT_FEATURES + KEYWORD_FEATURES + ABILITY_FEATURES

BOARD_START = 198
KEYWORD_START = 385
ABILITY_START = 525


def _segment(obs: mx.array, start: int, width: int) -> mx.array:
    batch = int(obs.shape[0])
    return obs[:, start : start + BOARD_SLOTS * width].reshape((batch, BOARD_SLOTS, width))


def board_tokens(obs: mx.array) -> mx.array:
    """`(batch, obs_dim)` 观测切成 `(batch, 7, 34)` 的棋盘槽位 token。"""
    return mx.concatenate(
        [
            _segment(obs, BOARD_START, SLOT_FEATURES),
            _segment(obs, KEYWORD_START, KEYWORD_FEATURES),
            _segment(obs, ABILITY_START, ABILITY_FEATURES),
        ],
        axis=-1,
    )


class BoardAttentionValue(Module):
    """价值网络:全局观测主干 + 棋盘槽位自注意力分支(臂 B)。

    槽位 token 先线性投影并加位置嵌入,经一层预归一化自注意力后均值池化,
    与主干输出相加再进价值头;位置嵌入让模型能感知站位。
    """

    def __init__(self, obs_dim: int, hidden: int, layers: int = 2) -> None:
        super().__init__()  # type: ignore[no-untyped-call]
        self.trunk: list[Linear] = [
            Linear(obs_dim if layer == 0 else hidden, hidden) for layer in range(layers)
        ]
        self.embed: Linear = Linear(TOKEN_DIM, hidden)
        self.position: mx.array = mx.random.normal((BOARD_SLOTS, hidden)) * 0.02
        self.attn: _Attn = _Attn(hidden)
        self.value: list[Linear] = [Linear(hidden, hidden), Linear(hidden, 1)]

    def __call__(self, obs: mx.array) -> mx.array:
        current = obs
        for layer in self.trunk:
            current = mx.maximum(layer(current), 0.0)
        tokens = self.embed(board_tokens(obs)) + self.position
        pooled = mx.mean(self.attn.batched(tokens), axis=1)
        hidden = mx.maximum(self.value[0](current + pooled), 0.0)
        return self.value[1](hidden).reshape(-1)
