"""训练侧 MLX 模型：参数名与计算顺序逐段镜像 `server/crates/ai-model`。

结构(与 Rust `forward.rs` 的 v3/v5 前向一致)：

1. 主干把观测压成 `hidden` 维(每层线性 + ReLU);
2. 价值头：一层隐藏层 + ReLU,再输出标量;
3. 每个候选由「实体/英雄/技能/目标嵌入 + 数值特征 + 主干」拼成 token;
4. 一层 4 头自注意力(预归一化、残差连接,候选之间互相关注);
5. 组内头：attended token → 隐藏层 → 标量;类别头由主干直出 16 个 logit;
6. 候选 logit = `log softmax(类别 over 本批出现组) + log softmax(组内 over 同组兄弟)`。

参数张量名必须与 `ai-model` 的 safetensors 布局完全一致,否则权重交换会缺张量：
`card.emb`、`trunk.<i>.weight|bias`、`cand.0.*`、`attn.{ln,q,k,v,o}.*`、`kind.*`、
`group.<i>.*`、`value.<i>.*`、`hero_head.<i>.*`。
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import cast

import mlx.core as mx
import mlx.utils as mlx_utils
import numpy as np
from mlx.nn.layers.base import Module
from mlx.nn.layers.linear import Linear
from mlx.nn.layers.normalization import LayerNorm
from safetensors import safe_open
from safetensors.numpy import save_file

#: 候选自注意力的头数;`hidden` 必须能被它整除(Rust `ATTN_HEADS`)。
ATTN_HEADS = 4
#: 动作类别槽位数(Rust `ai_core::ACTION_KIND_SLOTS`)。
ACTION_KIND_SLOTS = 16
#: 选英雄整批的类别编号(Rust `Action::PICK_HERO_KIND`)。
PICK_HERO_KIND = 14
#: 层归一化的稳定项,与 Rust `LAYER_NORM_EPS` 一致。
LAYER_NORM_EPS = 1e-5
#: 观测向量中英雄下标的位置(`observe.rs::to_vec`：座位、回合、阶段、英雄)。
_OBS_HERO_POSITION = 3
#: 观测里英雄下标的编码分母：`(hero + 1) / 64`,未选英雄写 0。
_HERO_INDEX_DIVISOR = 64.0

#: 嵌入表张量名 → safetensors metadata 里的条目数键名(Rust `Weights`)。
_EMBEDDING_COUNT_METADATA = {
    "card.emb": "card_count",
    "hero.emb": "hero_count",
    "skill.emb": "skill_count",
}

ArrayLike = mx.array | Sequence[float] | Sequence[Sequence[float]] | np.ndarray
IndexLike = mx.array | Sequence[int] | np.ndarray


@dataclass(frozen=True)
class ModelConfig:
    """前向网络的结构参数;字段顺序固定,便于按位置或关键字构造。"""

    hidden: int
    layers: int
    card_emb: int
    obs_dim: int
    #: Rust `ModelConfig` 不含特征宽度(取 `ai_core::ACTION_FEATURE_DIM`),
    #: 夹具只带四字段时用当前 schema 的 42 兜底;权重形状不匹配会在加载时报错。
    feature_dim: int = 42

    @property
    def candidate_token(self) -> int:
        """候选 token 宽度：四路嵌入 + 数值特征 + 主干(Rust `candidate_token`)。"""
        return 4 * self.card_emb + self.feature_dim + self.hidden


class _Emb(Module):
    """嵌入表占位;真实条目数在 `load_safetensors` 时按 metadata 替换。"""

    def __init__(self, dim: int) -> None:
        super().__init__()  # type: ignore[no-untyped-call]
        self.emb: mx.array = mx.random.normal((1, dim)) * 0.02


class _Attn(Module):
    """单层多头自注意力：预归一化 + 残差,键名 `attn.*` 与 Rust 对齐。"""

    def __init__(self, hidden: int) -> None:
        super().__init__()  # type: ignore[no-untyped-call]
        self.ln: LayerNorm = LayerNorm(hidden, eps=LAYER_NORM_EPS)
        self.q: Linear = Linear(hidden, hidden)
        self.k: Linear = Linear(hidden, hidden)
        self.v: Linear = Linear(hidden, hidden)
        self.o: Linear = Linear(hidden, hidden)

    def __call__(self, tokens: mx.array) -> mx.array:
        hidden = int(tokens.shape[-1])
        if hidden % ATTN_HEADS != 0:
            raise ValueError(f"隐藏宽度 {hidden} 不能被注意力头数 {ATTN_HEADS} 整除")
        count = int(tokens.shape[0])
        if count == 0:
            return tokens
        head_dim = hidden // ATTN_HEADS
        scale = 1.0 / float(np.sqrt(head_dim))
        normed = self.ln(tokens)
        # Rust 按 hidden 的连续切片切头(head h 取 [h*d, (h+1)*d)),
        # reshape 后同一段下标仍在同一头。
        queries = self.q(normed).reshape((count, ATTN_HEADS, head_dim)).transpose(1, 0, 2)
        keys = self.k(normed).reshape((count, ATTN_HEADS, head_dim)).transpose(1, 0, 2)
        values = self.v(normed).reshape((count, ATTN_HEADS, head_dim)).transpose(1, 0, 2)
        scores = (queries @ keys.transpose(0, 2, 1)) * scale
        weights = mx.softmax(scores, axis=-1)
        context = (weights @ values).transpose(1, 0, 2).reshape((count, hidden))
        return tokens + self.o(context)


class Policy(Module):
    """策略网络;属性名直接决定参数张量名,不要重命名。"""

    def __init__(self, cfg: ModelConfig) -> None:
        super().__init__()  # type: ignore[no-untyped-call]
        if cfg.layers < 1:
            raise ValueError("主干至少一层")
        if cfg.hidden % ATTN_HEADS != 0:
            raise ValueError(f"隐藏宽度 {cfg.hidden} 不能被注意力头数 {ATTN_HEADS} 整除")
        self.cfg: ModelConfig = cfg
        self.card: _Emb = _Emb(cfg.card_emb)
        self.hero: _Emb = _Emb(cfg.card_emb)
        self.skill: _Emb = _Emb(cfg.card_emb)
        self.trunk: list[Linear] = [
            Linear(cfg.obs_dim if layer == 0 else cfg.hidden, cfg.hidden)
            for layer in range(cfg.layers)
        ]
        self.cand: list[Linear] = [Linear(cfg.candidate_token, cfg.hidden)]
        self.attn: _Attn = _Attn(cfg.hidden)
        self.kind: Linear = Linear(cfg.hidden, ACTION_KIND_SLOTS)
        self.group: list[Linear] = [Linear(cfg.hidden, cfg.hidden), Linear(cfg.hidden, 1)]
        self.value: list[Linear] = [Linear(cfg.hidden, cfg.hidden), Linear(cfg.hidden, 1)]
        self.hero_head: list[Linear] = [
            Linear(cfg.card_emb + cfg.hidden, cfg.hidden),
            Linear(cfg.hidden, 1),
        ]

    def __call__(
        self,
        obs: mx.array,
        features: mx.array,
        cards: mx.array,
        heroes: mx.array,
        skills: mx.array,
        targets: mx.array,
        kinds: mx.array,
    ) -> dict[str, mx.array]:
        cfg = self.cfg
        if tuple(obs.shape) != (cfg.obs_dim,):
            raise ValueError(f"观测长度 {tuple(obs.shape)} 与配置 {cfg.obs_dim} 不符")
        count = int(cards.size)
        for name, array in (
            ("heroes", heroes),
            ("skills", skills),
            ("targets", targets),
            ("kinds", kinds),
        ):
            if int(array.size) != count:
                raise ValueError(f"{name} 长度 {int(array.size)} 与候选数 {count} 不符")
        if int(features.size) != count * cfg.feature_dim:
            raise ValueError(
                f"特征形状 {tuple(features.shape)} 与候选数 {count} x {cfg.feature_dim} 不符"
            )
        kinds = kinds.astype(mx.int32)
        features = features.reshape((count, cfg.feature_dim))

        trunk = self._trunk(obs)
        value = self._value(trunk)

        # 选英雄整批走独立头(Rust `is_hero_choice_batch`)。
        if count > 0 and bool(mx.all(kinds == PICK_HERO_KIND).item()):
            empty = mx.zeros((0,), dtype=mx.float32)
            return {
                "logits": self._hero_scores(trunk, _resolve_heroes(obs, heroes)),
                "kind_logits": empty,
                "group_logits": empty,
                "value": value,
            }

        kind_logits = self.kind(trunk)
        if count == 0:
            return {
                "logits": mx.zeros((0,), dtype=mx.float32),
                "kind_logits": kind_logits,
                "group_logits": mx.zeros((0,), dtype=mx.float32),
                "value": value,
            }

        tokens = self._candidate_tokens(
            trunk, features, cards, _resolve_heroes(obs, heroes), skills, targets
        )
        group_logits = self._group_scores(self.attn(tokens))
        return {
            "logits": hierarchical_logits(kind_logits, group_logits, kinds),
            "kind_logits": kind_logits,
            "group_logits": group_logits,
            "value": value,
        }

    def _trunk(self, obs: mx.array) -> mx.array:
        current = obs
        for layer in self.trunk:
            current = mx.maximum(layer(current), 0.0)
        return current

    def _value(self, trunk: mx.array) -> mx.array:
        hidden = mx.maximum(self.value[0](trunk), 0.0)
        return self.value[1](hidden).reshape((1,))

    def _candidate_tokens(
        self,
        trunk: mx.array,
        features: mx.array,
        cards: mx.array,
        heroes: mx.array,
        skills: mx.array,
        targets: mx.array,
    ) -> mx.array:
        count = int(cards.size)
        inputs = mx.concatenate(
            [
                _embedding(self.card.emb, cards, "card.emb"),
                _embedding(self.hero.emb, heroes, "hero.emb"),
                _embedding(self.skill.emb, skills, "skill.emb"),
                _embedding(self.card.emb, targets, "card.emb"),
                features,
                mx.broadcast_to(trunk, (count, int(trunk.size))),
            ],
            axis=1,
        )
        return mx.maximum(self.cand[0](inputs), 0.0)

    def _group_scores(self, attended: mx.array) -> mx.array:
        hidden = mx.maximum(self.group[0](attended), 0.0)
        return self.group[1](hidden).reshape((-1,))

    def _hero_scores(self, trunk: mx.array, heroes: mx.array) -> mx.array:
        count = int(heroes.size)
        inputs = mx.concatenate(
            [
                _embedding(self.hero.emb, heroes, "hero.emb"),
                mx.broadcast_to(trunk, (count, int(trunk.size))),
            ],
            axis=1,
        )
        hidden = mx.maximum(self.hero_head[0](inputs), 0.0)
        return self.hero_head[1](hidden).reshape((count,))


def _to_mx(value: ArrayLike | IndexLike) -> mx.array:
    if isinstance(value, mx.array):
        return value
    if isinstance(value, np.ndarray):
        return mx.array(value.tolist())
    return mx.array(list(value))


def _as_array(value: ArrayLike, dtype: mx.Dtype = mx.float32) -> mx.array:
    return _to_mx(value).astype(dtype)


def _as_index(value: IndexLike) -> mx.array:
    return _to_mx(value).astype(mx.int32)


def _resolve_heroes(obs: mx.array, heroes: mx.array) -> mx.array:
    """负英雄下标回落到 `obs.hero`,与 Rust `hero_index` 一致。

    `obs` 向量第 4 位是 `(hero + 1) / 64`(未选英雄写 0),除以 64 是精确的
    二进制缩放,因此这里可无损还原原始下标。
    """
    heroes = heroes.astype(mx.int32)
    encoded = obs[_OBS_HERO_POSITION]
    from_obs = mx.where(
        encoded > 0.0,
        mx.round(encoded * _HERO_INDEX_DIVISOR) - 1.0,
        mx.array(-1.0, dtype=mx.float32),
    ).astype(mx.int32)
    fallback = mx.broadcast_to(from_obs, heroes.shape)
    return mx.where(heroes >= 0, heroes, fallback).astype(mx.int32)


def _embedding(table: mx.array, indices: mx.array, name: str) -> mx.array:
    """按行取嵌入;负下标返回全零向量(Rust `embedding`)。"""
    indices = indices.astype(mx.int32)
    count = int(indices.size)
    dim = int(table.shape[1])
    if count == 0:
        return mx.zeros((0, dim), dtype=table.dtype)
    safe = mx.maximum(indices, 0)
    largest = cast(int, mx.max(safe).item())
    if largest >= int(table.shape[0]):
        raise ValueError(f"嵌入表 {name} 只有 {int(table.shape[0])} 行,索引 {largest} 越界")
    rows = table[safe]
    mask = (indices >= 0).reshape((count, 1))
    return mx.where(mask, rows, mx.zeros((count, dim), dtype=table.dtype))


def forward_scored(
    model: Policy,
    obs: ArrayLike,
    features: ArrayLike,
    cards: IndexLike,
    heroes: IndexLike,
    skills: IndexLike,
    targets: IndexLike,
    kinds: IndexLike,
) -> dict[str, mx.array]:
    """一次前向的完整读数:`logits`、`kind_logits`、`group_logits`、`value`。

    `logits`/`group_logits` 形状为 `(候选数,)`;`kind_logits` 为 `(16,)`(选英雄
    整批时为空);`value` 固定 `(1,)`,便于逐决策堆叠。
    """
    return model(
        _as_array(obs),
        _as_array(features),
        _as_index(cards),
        _as_index(heroes),
        _as_index(skills),
        _as_index(targets),
        _as_index(kinds),
    )


def hierarchical_logits(
    kind_logits: mx.array, group_logits: mx.array, groups: mx.array
) -> mx.array:
    """层级 log 概率,与 Rust `hierarchical_logits` 同口径。

    两个 softmax 都只在本批出现的候选上归一：类别项只在出现的组上做
    logsumexp,组内项只在同组兄弟上做 logsumexp。
    """
    kind_logits = kind_logits.astype(mx.float32)
    group_logits = group_logits.astype(mx.float32)
    groups = groups.astype(mx.int32)
    count = int(groups.size)
    if count == 0:
        return mx.zeros((0,), dtype=mx.float32)
    slots = mx.arange(int(kind_logits.size), dtype=mx.int32)
    present = (groups.reshape((count, 1)) == slots.reshape((1, -1))).any(axis=0)
    kind_lse = mx.logsumexp(mx.where(present, kind_logits, -mx.inf))
    siblings = groups.reshape((count, 1)) == groups.reshape((1, count))
    group_lse = mx.logsumexp(
        mx.where(siblings, group_logits.reshape((1, count)), -mx.inf), axis=1
    )
    return kind_logits[groups] - kind_lse + group_logits - group_lse


def save_safetensors(
    model: Module,
    path: str | Path,
    metadata: Mapping[str, str] | None = None,
) -> None:
    """把参数写成一维 F32 safetensors,布局与 Rust `Weights` 相同。"""
    tensors: dict[str, np.ndarray] = {}
    flattened = cast(
        list[tuple[str, mx.array]],
        mlx_utils.tree_flatten(model.parameters()),  # type: ignore[no-untyped-call]
    )
    for name, array in flattened:
        data = np.asarray(array, dtype=np.float32).reshape(-1)
        if not bool(np.isfinite(data).all()):
            raise ValueError(f"张量 {name} 含非有限值,拒绝写入")
        tensors[name] = np.ascontiguousarray(data)
    target = Path(path)
    target.parent.mkdir(parents=True, exist_ok=True)
    save_file(tensors, str(target), metadata=dict(metadata) if metadata is not None else None)


def load_safetensors(model: Module, path: str | Path) -> None:
    """读取 Rust 导出的 safetensors,并把嵌入表替换成真实条目数。"""
    expected = cast(
        dict[str, mx.array],
        dict(mlx_utils.tree_flatten(model.parameters())),  # type: ignore[no-untyped-call]
    )
    loaded: dict[str, mx.array] = {}
    with safe_open(str(path), framework="numpy") as handle:
        metadata = handle.metadata() or {}
        keys = set(handle.keys())
        missing = sorted(set(expected) - keys)
        extra = sorted(keys - set(expected))
        if missing or extra:
            raise ValueError(f"权重文件 {path} 与模型张量不匹配：缺少 {missing},多出 {extra}")
        for name, current in expected.items():
            raw = handle.get_tensor(name)
            if raw.dtype != np.float32:
                raise ValueError(f"张量 {name} 类型 {raw.dtype} 不是 float32")
            flat = raw.reshape(-1)
            if not bool(np.isfinite(flat).all()):
                raise ValueError(f"张量 {name} 含非有限值")
            if name in _EMBEDDING_COUNT_METADATA:
                dim = int(current.shape[-1])
                count = _embedding_count(metadata, name, dim, int(flat.size))
                loaded[name] = mx.array(flat.reshape((count, dim)))
            else:
                expected_size = int(np.prod(current.shape))
                if int(flat.size) != expected_size:
                    raise ValueError(
                        f"张量 {name} 长度 {int(flat.size)} 与模型形状 "
                        f"{tuple(current.shape)} 不符"
                    )
                loaded[name] = mx.array(flat.reshape(tuple(current.shape)))
    model.update(mlx_utils.tree_unflatten(list(loaded.items())), strict=True)


def _embedding_count(
    metadata: Mapping[str, str], name: str, dim: int, size: int
) -> int:
    meta_key = _EMBEDDING_COUNT_METADATA[name]
    raw_count = metadata.get(meta_key)
    if raw_count is not None:
        try:
            count = int(raw_count)
        except ValueError as error:
            raise ValueError(f"metadata {meta_key}={raw_count} 不是整数") from error
        if count < 0 or count * dim != size:
            raise ValueError(
                f"张量 {name} 长度 {size} 与 metadata {meta_key}={count} x {dim} 不符"
            )
        return count
    if dim <= 0 or size % dim != 0:
        raise ValueError(f"张量 {name} 长度 {size} 不能被嵌入宽度 {dim} 整除")
    return size // dim
