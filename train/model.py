"""训练侧 MLX 模型：参数名与计算顺序逐段镜像 `server/crates/ai-model`。

结构(与 Rust `forward.rs` 的 v3/v5 前向一致)：

1. 主干把观测压成 `hidden` 维(每层线性 + ReLU);
2. 价值头：主干前 `card_emb` 维加上观测英雄的 `hero.emb` 向量(无英雄为零),
   再经一层隐藏层 + ReLU 输出标量,使估值能学到英雄与阵容的配合;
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
#: 批量层级归一用的掩码值。必须是有限值：全 False 的类别行若喂 -inf,
#: logsumexp 反向的 softmax 会得到 NaN,再被上游 0 乘成 NaN 梯度。
_MASKED_LOGIT = -1e30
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
        super().__init__()
        self.emb: mx.array = mx.random.normal((1, dim)) * 0.02


class _Attn(Module):
    """单层多头自注意力：预归一化 + 残差,键名 `attn.*` 与 Rust 对齐。"""

    def __init__(self, hidden: int) -> None:
        super().__init__()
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

    def batched(self, tokens: mx.array) -> mx.array:
        """`[B, c, H]` 的逐行自注意力; 同一行内 c 个候选互相关注。

        桶内每行候选数相同, 因此不需要掩码, 计算顺序与 `__call__` 的单决策
        注意力一致。
        """
        batch, count, hidden = (int(size) for size in tokens.shape)
        if count == 0:
            return tokens
        head_dim = hidden // ATTN_HEADS
        scale = 1.0 / float(np.sqrt(head_dim))
        normed = self.ln(tokens)
        queries = self.q(normed).reshape((batch, count, ATTN_HEADS, head_dim)).transpose(
            0, 2, 1, 3
        )
        keys = self.k(normed).reshape((batch, count, ATTN_HEADS, head_dim)).transpose(
            0, 2, 1, 3
        )
        values = self.v(normed).reshape((batch, count, ATTN_HEADS, head_dim)).transpose(
            0, 2, 1, 3
        )
        scores = (queries @ keys.transpose(0, 1, 3, 2)) * scale
        weights = mx.softmax(scores, axis=-1)
        context = (weights @ values).transpose(0, 2, 1, 3).reshape(
            (batch, count, hidden)
        )
        return tokens + self.o(context)


class Policy(Module):
    """策略网络;属性名直接决定参数张量名,不要重命名。"""

    def __init__(self, cfg: ModelConfig) -> None:
        super().__init__()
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
        self.trunk_norm: list[LayerNorm] = [
            LayerNorm(cfg.hidden) for _ in range(cfg.layers)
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
        value = self._value(trunk, obs)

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
        for layer, norm in zip(self.trunk, self.trunk_norm, strict=True):
            current = layer(current)
            current = norm(current)
            current = mx.maximum(current, 0.0)
        return current

    def _value(self, trunk: mx.array, obs: mx.array) -> mx.array:
        """`(1,)` 价值;英雄向量从观测第 4 位解码后进价值头。"""
        hero = _obs_hero(obs).reshape((1,))
        hero_embedding = _embedding(self.hero.emb, hero, "hero.emb")[0]
        return self._value_from_input(trunk, hero_embedding)

    def _value_batched(self, trunk: mx.array, obs: mx.array) -> mx.array:
        """`(batch,)` 价值;逐行解码观测英雄,与 `_value` 同权同序。"""
        hero_embedding = _embedding(
            self.hero.emb, _obs_hero_batched(obs), "hero.emb"
        )
        return self._value_from_input(trunk, hero_embedding)

    def _value_from_input(
        self, trunk: mx.array, hero_embedding: mx.array
    ) -> mx.array:
        injected = _inject_hero(trunk, hero_embedding)
        hidden = mx.maximum(self.value[0](injected), 0.0)
        return self.value[1](hidden).reshape((-1,))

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
        return self.group[1](hidden).reshape(attended.shape[:-1])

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

    def _hero_scores_batched(self, trunk: mx.array, heroes: mx.array) -> mx.array:
        """`[B, c]` 英雄候选打分; 尾维展开成 token, 与单决策英雄头同权。"""
        batch, count = (int(size) for size in heroes.shape)
        inputs = mx.concatenate(
            [
                _embedding(self.hero.emb, heroes, "hero.emb"),
                mx.broadcast_to(trunk[:, None, :], (batch, count, int(trunk.shape[-1]))),
            ],
            axis=2,
        )
        hidden = mx.maximum(self.hero_head[0](inputs), 0.0)
        return self.hero_head[1](hidden).reshape((batch, count))

    def _candidate_tokens_batched(
        self,
        trunk: mx.array,
        features: mx.array,
        cards: mx.array,
        heroes: mx.array,
        skills: mx.array,
        targets: mx.array,
    ) -> mx.array:
        """`[B, c, H]` 候选 token; 与单决策 `_candidate_tokens` 同权。"""
        batch, count = (int(size) for size in cards.shape)
        inputs = mx.concatenate(
            [
                _embedding(self.card.emb, cards, "card.emb"),
                _embedding(self.hero.emb, heroes, "hero.emb"),
                _embedding(self.skill.emb, skills, "skill.emb"),
                _embedding(self.card.emb, targets, "card.emb"),
                features,
                mx.broadcast_to(
                    trunk[:, None, :], (batch, count, int(trunk.shape[-1]))
                ),
            ],
            axis=2,
        )
        return mx.maximum(self.cand[0](inputs), 0.0)

    def score_batch(
        self,
        obs: mx.array,
        features: mx.array,
        cards: mx.array,
        heroes: mx.array,
        skills: mx.array,
        targets: mx.array,
        kinds: mx.array,
        offsets: mx.array,
        actions: mx.array,
        temperature: float = 1.0,
    ) -> tuple[mx.array, mx.array, mx.array]:
        """一次给整批 `[N, M]` 决策打分, 返回 `logps`、熵与价值各 `[N]`。

        `temperature` 与采样端共用: 小于 1 时按 `softmax(logits / T)` 计算
        log 概率与熵, 保证 PPO 的重要性采样比率对应真实的采样分布.

        按每行有效候选数 `c_i = offsets[i+1] - offsets[i]` 分桶：同一桶内所有行
        恰好 `c` 个有效候选, 所以不需要 padding 与注意力掩码, 注意力语义与
        单决策 `__call__` 完全一致。直接 padding 到 `[N, M]` 会构造
        `[N, 4, M, M]` 的注意力, 生产容量 `N=4500, M=256` 时不可接受。
        """
        cfg = self.cfg
        if obs.ndim != 2 or int(obs.shape[1]) != cfg.obs_dim:
            raise ValueError(f"观测形状 {tuple(obs.shape)} 应为 (N, {cfg.obs_dim})")
        decisions = int(obs.shape[0])
        counts = np.diff(np.asarray(offsets, dtype=np.int64))
        if counts.shape != (decisions,):
            raise ValueError(f"offsets 应给出 {decisions} 个候选数, 实际 {counts.shape}")
        if np.any(counts < 0):
            raise ValueError("offsets 必须单调不减")
        actions_np = np.asarray(actions, dtype=np.int64)
        if actions_np.shape != (decisions,):
            raise ValueError(f"actions 形状 {actions_np.shape} 应为 ({decisions},)")

        trunk_all = self._trunk(obs)
        values = self._value_batched(trunk_all, obs)
        if decisions == 0:
            empty = mx.zeros((0,), dtype=mx.float32)
            return empty, empty, values

        parts: list[tuple[np.ndarray, mx.array, mx.array]] = []
        for raw_count in np.unique(counts):
            count = int(raw_count)
            if count == 0:
                continue
            rows = np.nonzero(counts == count)[0]
            rows_mx = mx.array(rows, dtype=mx.int32)
            obs_b = mx.take(obs, rows_mx, axis=0)
            trunk_b = mx.take(trunk_all, rows_mx, axis=0)
            features_b = mx.take(features, rows_mx, axis=0)[:, :count, :]
            cards_b = mx.take(cards, rows_mx, axis=0)[:, :count]
            skills_b = mx.take(skills, rows_mx, axis=0)[:, :count]
            targets_b = mx.take(targets, rows_mx, axis=0)[:, :count]
            kinds_b = mx.take(kinds, rows_mx, axis=0)[:, :count].astype(mx.int32)
            heroes_b = _resolve_heroes_batched(
                obs_b, mx.take(heroes, rows_mx, axis=0)[:, :count]
            )
            chosen = mx.array(actions_np[rows], dtype=mx.int32)

            kinds_np = np.asarray(kinds_b)
            if np.any(kinds_np < 0):
                raise ValueError("有效候选前缀里出现负 kind")
            hero_rows = np.all(kinds_np == PICK_HERO_KIND, axis=1)
            logp_all, entropies_b = self._score_bucket(
                trunk_b,
                features_b,
                cards_b,
                heroes_b,
                skills_b,
                targets_b,
                kinds_b,
                hero_rows,
                temperature,
            )
            logps_b = mx.take_along_axis(
                logp_all, chosen[:, None], axis=1
            ).reshape((-1,))
            parts.append((rows, logps_b, entropies_b))

        zero_rows = np.nonzero(counts == 0)[0]
        if zero_rows.size:
            zeros = mx.zeros((len(zero_rows),), dtype=mx.float32)
            parts.append((zero_rows, zeros, zeros))

        rows_all = np.concatenate([rows for rows, _, _ in parts])
        logps_all = mx.concatenate([logps for _, logps, _ in parts])
        entropies_all = mx.concatenate([entropies for _, _, entropies in parts])
        order = np.argsort(rows_all)
        if not np.array_equal(rows_all[order], np.arange(decisions)):
            raise ValueError("批次分桶没有覆盖全部决策")
        index = mx.array(order, dtype=mx.int32)
        return (
            mx.take(logps_all, index, axis=0),
            mx.take(entropies_all, index, axis=0),
            values,
        )

    def bucket_logits(
        self,
        obs: mx.array,
        features: mx.array,
        cards: mx.array,
        heroes: mx.array,
        skills: mx.array,
        targets: mx.array,
        kinds: mx.array,
        temperature: float = 1.0,
    ) -> mx.array:
        """同一候选数的一批决策, 返回每行全部候选的 log 概率 `[B, c]`。

        评估需要 argmax 与类别命中率, `score_batch` 只回传教师动作的 logp;
        这里复用同一分桶前向, 直接给出整行 log 概率。
        """
        cfg = self.cfg
        if obs.ndim != 2 or int(obs.shape[1]) != cfg.obs_dim:
            raise ValueError(f"观测形状 {tuple(obs.shape)} 应为 (N, {cfg.obs_dim})")
        if cards.ndim != 2:
            raise ValueError(f"候选下标应为二维, 实际 {tuple(cards.shape)}")
        kinds = kinds.astype(mx.int32)
        kinds_np = np.asarray(kinds)
        if np.any(kinds_np < 0):
            raise ValueError("有效候选前缀里出现负 kind")
        trunk = self._trunk(obs)
        heroes = _resolve_heroes_batched(obs, heroes)
        hero_rows = np.all(kinds_np == PICK_HERO_KIND, axis=1)
        logp_all, _ = self._score_bucket(
            trunk,
            features,
            cards,
            heroes,
            skills,
            targets,
            kinds,
            hero_rows,
            temperature,
        )
        return logp_all

    def _score_bucket(
        self,
        trunk: mx.array,
        features: mx.array,
        cards: mx.array,
        heroes: mx.array,
        skills: mx.array,
        targets: mx.array,
        kinds: mx.array,
        hero_rows: np.ndarray,
        temperature: float = 1.0,
    ) -> tuple[mx.array, mx.array]:
        """一个同候选数的桶：逐行选英雄头或普通头, 返回整行 logp `[B, c]` 与熵 `[B]`。

        温度在归一化之前作用: 类别 logits 与组内 logits 同时除以 `T`, 等价于
        对最终候选 logits 缩放; 熵也按同一温度口径计算.
        """
        scale = 1.0 / temperature if temperature > 0.0 else 1.0
        if bool(np.all(hero_rows)):
            scores = self._hero_scores_batched(trunk, heroes)
            if scale != 1.0:
                scores = scores * scale
            logp_all = _log_softmax_rows(scores)
            entropies = -mx.sum(mx.exp(logp_all) * logp_all, axis=1)
        elif not bool(np.any(hero_rows)):
            tokens = self._candidate_tokens_batched(
                trunk, features, cards, heroes, skills, targets
            )
            group_logits = self._group_scores(self.attn.batched(tokens))
            kind_logits = self.kind(trunk)
            if scale != 1.0:
                kind_logits = kind_logits * scale
                group_logits = group_logits * scale
            logp_all = _hierarchical_logits_batched(kind_logits, group_logits, kinds)
            entropies = _hierarchical_entropy_batched(kind_logits, group_logits, kinds)
        else:
            tokens = self._candidate_tokens_batched(
                trunk, features, cards, heroes, skills, targets
            )
            group_logits = self._group_scores(self.attn.batched(tokens))
            kind_logits = self.kind(trunk)
            if scale != 1.0:
                kind_logits = kind_logits * scale
                group_logits = group_logits * scale
            normal_logp = _hierarchical_logits_batched(kind_logits, group_logits, kinds)
            normal_entropy = _hierarchical_entropy_batched(
                kind_logits, group_logits, kinds
            )
            hero_scores = self._hero_scores_batched(trunk, heroes)
            if scale != 1.0:
                hero_scores = hero_scores * scale
            hero_logp = _log_softmax_rows(hero_scores)
            hero_entropy = -mx.sum(mx.exp(hero_logp) * hero_logp, axis=1)
            mask = mx.array(hero_rows)
            logp_all = mx.where(mask[:, None], hero_logp, normal_logp)
            entropies = mx.where(mask, hero_entropy, normal_entropy)
        return logp_all, entropies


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


def _obs_hero(obs: mx.array) -> mx.array:
    """观测向量里的英雄下标; `(hero + 1) / 64` 可精确还原,未选英雄为 -1。"""
    encoded = obs[_OBS_HERO_POSITION]
    return mx.where(
        encoded > 0.0,
        mx.round(encoded * _HERO_INDEX_DIVISOR) - 1.0,
        mx.array(-1.0, dtype=mx.float32),
    ).astype(mx.int32)


def _obs_hero_batched(obs_rows: mx.array) -> mx.array:
    """`[B]` 英雄下标; 逐行按 `obs[3]` 解码。"""
    encoded = obs_rows[:, _OBS_HERO_POSITION]
    return mx.where(
        encoded > 0.0,
        mx.round(encoded * _HERO_INDEX_DIVISOR) - 1.0,
        mx.array(-1.0, dtype=mx.float32),
    ).astype(mx.int32)


def _resolve_heroes(obs: mx.array, heroes: mx.array) -> mx.array:
    """负英雄下标回落到 `obs.hero`,与 Rust `hero_index` 一致。"""
    fallback = mx.broadcast_to(_obs_hero(obs), heroes.astype(mx.int32).shape)
    return mx.where(heroes >= 0, heroes.astype(mx.int32), fallback).astype(mx.int32)


def _resolve_heroes_batched(obs_rows: mx.array, heroes: mx.array) -> mx.array:
    """`[B, c]` 英雄下标; 负值逐行回落到该行 `obs.hero`。"""
    fallback = mx.broadcast_to(_obs_hero_batched(obs_rows)[:, None], heroes.shape)
    return mx.where(heroes >= 0, heroes.astype(mx.int32), fallback).astype(mx.int32)


def _inject_hero(trunk: mx.array, hero_embedding: mx.array) -> mx.array:
    """把英雄嵌入加到主干的前 `card_emb` 维。

    张量布局保持 `value.0.weight` 为 `hidden x hidden`,因此 Rust 侧的局部
    权重与 golden 夹具不用改形状。英雄不存在时 `_embedding` 返回零向量,
    注入即恒等。
    """
    hidden = int(trunk.shape[-1])
    width = min(hidden, int(hero_embedding.shape[-1]))
    if width == 0:
        return trunk
    hero_slice = hero_embedding[..., :width]
    if width == hidden:
        return trunk + hero_slice
    padding = mx.zeros((*trunk.shape[:-1], hidden - width), dtype=trunk.dtype)
    return trunk + mx.concatenate([hero_slice, padding], axis=-1)


def _log_softmax_rows(values: mx.array) -> mx.array:
    """按最后一维做 log-softmax; 先减最大值, 饱和 logits 不溢出。"""
    shifted = values - mx.max(values, axis=-1, keepdims=True)
    return shifted - mx.log(mx.sum(mx.exp(shifted), axis=-1, keepdims=True))


def _hierarchical_logits_batched(
    kind_logits: mx.array, group_logits: mx.array, kinds: mx.array
) -> mx.array:
    """`[B, c]` 的层级 log 概率; 逐行只在本行出现的类别上归一。

    与单决策 `hierarchical_logits` 同口径：类别项只在出现的组上做
    logsumexp, 组内项只在同组兄弟上做 logsumexp。
    """
    batch, count = (int(size) for size in group_logits.shape)
    slots = mx.arange(ACTION_KIND_SLOTS, dtype=mx.int32)
    present = mx.any(kinds[:, :, None] == slots[None, None, :], axis=1)
    any_present = mx.any(present, axis=1)
    kind_lse = mx.logsumexp(mx.where(present, kind_logits, _MASKED_LOGIT), axis=1)
    kind_lse = mx.where(any_present, kind_lse, mx.zeros_like(kind_lse))

    group_lse = mx.zeros((batch, count), dtype=mx.float32)
    for kind in range(ACTION_KIND_SLOTS):
        mask = kinds == kind
        lse = mx.logsumexp(mx.where(mask, group_logits, _MASKED_LOGIT), axis=1)
        lse = mx.where(mx.any(mask, axis=1), lse, mx.zeros_like(lse))
        group_lse = mx.where(mask, lse[:, None], group_lse)

    safe_kinds = mx.maximum(kinds, 0)
    kind_of = mx.take_along_axis(kind_logits, safe_kinds, axis=1)
    logits = kind_of - kind_lse[:, None] + group_logits - group_lse
    return mx.where(kinds >= 0, logits, mx.zeros_like(logits))


def _hierarchical_entropy_batched(
    kind_logits: mx.array, group_logits: mx.array, kinds: mx.array
) -> mx.array:
    """`[B]` 的层级分布熵：`H(kind) + Σ_k p_k · H(group | kind=k)`。"""
    batch = int(group_logits.shape[0])
    slots = mx.arange(ACTION_KIND_SLOTS, dtype=mx.int32)
    present = mx.any(kinds[:, :, None] == slots[None, None, :], axis=1)
    any_present = mx.any(present, axis=1)
    kind_lse = mx.logsumexp(mx.where(present, kind_logits, _MASKED_LOGIT), axis=1)
    kind_lse = mx.where(any_present, kind_lse, mx.zeros_like(kind_lse))
    kind_logp = mx.where(
        present,
        kind_logits - kind_lse[:, None],
        mx.zeros_like(kind_logits),
    )
    probabilities_kind = mx.where(present, mx.exp(kind_logp), mx.zeros_like(kind_logp))
    entropy_kind = -mx.sum(probabilities_kind * kind_logp, axis=1)

    entropy_group = mx.zeros((batch,), dtype=mx.float32)
    for kind in range(ACTION_KIND_SLOTS):
        mask = kinds == kind
        lse = mx.logsumexp(mx.where(mask, group_logits, _MASKED_LOGIT), axis=1)
        lse = mx.where(mx.any(mask, axis=1), lse, mx.zeros_like(lse))
        group_logp = group_logits - lse[:, None]
        group_logp = mx.where(mask, group_logp, mx.zeros_like(group_logp))
        probabilities_group = mx.exp(group_logp)
        term = mx.where(
            mask, probabilities_group * group_logp, mx.zeros_like(group_logp)
        )
        entropy_group = entropy_group + probabilities_kind[:, kind] * (
            -mx.sum(term, axis=1)
        )
    return entropy_kind + entropy_group


def _embedding(table: mx.array, indices: mx.array, name: str) -> mx.array:
    """按最末维取嵌入; 负下标返回全零向量(Rust `embedding`)。

    支持一维 `[c]` 与二维 `[B, c]` 下标：结果分别为 `[c, dim]` / `[B, c, dim]`。
    """
    indices = indices.astype(mx.int32)
    shape = tuple(int(size) for size in indices.shape)
    dim = int(table.shape[1])
    if indices.size == 0:
        return mx.zeros((*shape, dim), dtype=table.dtype)
    safe = mx.maximum(indices, 0)
    largest = cast(int, mx.max(safe).item())
    if largest >= int(table.shape[0]):
        raise ValueError(f"嵌入表 {name} 只有 {int(table.shape[0])} 行,索引 {largest} 越界")
    rows = table[safe]
    mask = (indices >= 0)[..., None]
    return mx.where(mask, rows, mx.zeros((1,), dtype=table.dtype))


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
        mlx_utils.tree_flatten(model.parameters()),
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
        dict(mlx_utils.tree_flatten(model.parameters())),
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
