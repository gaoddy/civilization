"""PPO 损失与稳定性措施(R17-R19、R21 的 Python 侧部分)。

训练与采样解耦：Rust 采样并算好 GAE/GRPO 优势后,把一批决策写进共享内存;
本模块只消费这一批输入,跑 `epochs` 次前向/反传/步进,返回指标与新权重。

批次输入契约(Task 8/9 的共享内存 `read_batch` 必须按此对齐)
=================================================================

字段固定如下;`N` 是决策数、`M` 是每决策候选容量(`m_cap`)：

====================  ==================  =======  ==========================================
字段                  形状                dtype    语义
====================  ==================  =======  ==========================================
``obs``               ``[N, obs_dim]``    f32      每条决策的观测向量(观测行)
``features``          ``[N, M, 42]``      f32      候选数值特征;行内有效槽位见 ``offsets``
``cards``             ``[N, M]``          i32      候选卡牌嵌入下标;无效槽位 -1
``heroes``            ``[N, M]``          i32      候选英雄嵌入下标;无效槽位 -1
``skills``            ``[N, M]``          i32      候选技能嵌入下标;无效槽位 -1
``targets``           ``[N, M]``          i32      候选目标卡牌嵌入下标;无效槽位 -1
``kinds``             ``[N, M]``          i32      动作类别(0-15,选英雄为 14);无效槽位 -1
``offsets``           ``[N+1]``           i32      ``offsets[0] = 0``,单调不减;
                                                     ``count_i = offsets[i+1] - offsets[i]``
                                                     是该决策的有效候选数,
                                                     ``offsets[N]`` 是整批有效候选总数
``actions``           ``[N]``             i32      该决策在**组内**候选列表中的下标;
                                                     ``count_i == 0`` 时写 -1
``logps``             ``[N]``             f32      采样时动作的对数概率(``log π_old``)
``values``            ``[N]``             f32      采样时 critic 给出的状态价值
``advantages``        ``[N]``             f32      原始优势(GAE/GRPO);本模块每批归一化一次
``returns``           ``[N]``             f32      价值目标(GAE 的 λ-回报)
====================  ==================  =======  ==========================================

**动作下标语义**：``actions[i]`` 是决策 ``i`` 自己候选列表里的组内下标,不是整批
候选的全局下标。这与 Rust ``ai-train::ppo::Batch.actions`` 一致(文档为「动作在
``candidates[i]`` 中的下标」,``validate`` 用 ``action >= candidates.len()`` 拒绝越界;
``chunk_terms`` 也按该行内下标 gather)。有效候选因此在行内是
``features[i, 0:count_i]``,``actions[i]`` 落在 ``[0, count_i)``。

一行内 ``0:count_i`` 是有效候选,其余槽位由 `kinds == -1` 标记为 padding;本模块
只读取有效前缀,不会把 padding 送进模型。

Task 8 的共享内存按设计 §5.2 存**扁平候选列**(``cand_* [M]`` + ``offsets [N+1]``);
Task 9 的 ``read_batch`` 要按 ``offsets`` 把扁平列切成 N 段、每段补齐到
``M = max(count_i)`` 后填进本契约的 ``[N, M]`` 行(padding 槽写 ``kinds=-1``)。
本模块只消费补齐后的 ``[N, M]`` 视图。

层级 logits 复用 `train.model.hierarchical_logits`(选英雄整批则由策略的独立头
打分后做一次 log-softmax),Python 不重算 GAE、不重算优势的时序结构。

熵口径(R14/R18)
===============

`update` 的 `initial_entropy` 参数是**初始熵奖励系数**(训练起点的 `cfg.entropy`,
默认 0.01),不是观测熵。两个量不要混用：

- `entropy_target`：熵奖励系数的**下限**,`max(entropy_floor_ratio * initial_entropy,
  cfg.entropy)`,默认即 `>= 0.001`;`cfg.entropy` 是编排侧退火后的系数。
- `entropy_coef`：本步**实际使用**的系数,当前等于 `entropy_target`(下限已包含
  退火值),分开命名只为日志里能区分「下限」与「实际值」。
- `entropy`：本步**实测**平均观测熵,单位为 nats。R18 的「低于 5% 连续 3 次」
  比较的是观测熵,基准 H0 是首轮实测熵,由 `EntropyGuard` 自己记录。

失败路径(非有限梯度或损失)不做参数更新,数值指标写 `None`(JSON null),
Task 13 可直接 `json.dumps`,不会产生 `NaN`/`Infinity` 这类非标准 JSON。
"""

from __future__ import annotations

import math
import time
from dataclasses import dataclass, replace
from typing import Any, cast

import mlx.core as mx
import mlx.optimizers as optim
import mlx.utils as mlx_utils
import numpy as np
from mlx.nn.utils import value_and_grad

from train.model import PICK_HERO_KIND, Policy

#: 候选数值特征宽度(`ai_core::ACTION_FEATURE_DIM`)。
FEATURE_DIM = 42
#: 价值损失权重;与 Rust `ai_train::ppo::VALUE_COEF` 一致,计划不放进配置。
VALUE_COEF = 0.5
#: R18 告警阈值：观测熵低于初始熵的这个比例。
ENTROPY_ALERT_RATIO = 0.05
#: R18 连续低熵告警所需的更新次数。
ENTROPY_ALERT_STREAK = 3
#: `update` 的返回指标;失败/跳过路径未测量的数值项为 `None`(JSON null)。
UpdateResult = dict[str, float | bool | None]


@dataclass(frozen=True)
class PpoConfig:
    """一次 PPO 更新的超参数;字段与 Rust `PpoConfig` 对齐并补稳定性项。"""

    clip: float = 0.2
    value_clip: float = 0.2
    #: 编排侧按进度退火后的熵奖励系数;Task 13 每轮传入。
    entropy: float = 0.01
    #: R18：熵奖励系数下限 = 初始系数 x 该比例(默认 0.01 x 0.1 = 0.001)。
    entropy_floor_ratio: float = 0.1
    #: R18：观测熵(nats)低于首轮实测熵 H0 的这个比例视为低熵;连续 3 次告警。
    entropy_alert_ratio: float = ENTROPY_ALERT_RATIO
    lr: float = 3e-4
    epochs: int = 4
    #: R17：全局梯度范数裁剪阈值;`<= 0` 表示不裁剪。
    grad_clip: float = 0.5
    #: R19：一次更新的决策数低于该值直接跳过参数更新。
    min_update_decisions: int = 512


@dataclass(frozen=True)
class PpoBatch:
    """一批决策;字段形状与语义见模块文档。"""

    obs: mx.array
    features: mx.array
    cards: mx.array
    heroes: mx.array
    skills: mx.array
    targets: mx.array
    kinds: mx.array
    offsets: mx.array
    actions: mx.array
    logps: mx.array
    values: mx.array
    advantages: mx.array
    returns: mx.array


@dataclass
class EntropyGuard:
    """跨更新累计**观测熵**(单位 nats)的低熵次数;R18 的「连续 3 次」不能靠单次返回判定。

    首轮 `observe` 把实测平均熵记为基准 H0(不参与告警),之后把观测熵与
    `alert_ratio * H0` 比较。基准由 guard 自己记录,调用方不需要另传初始观测熵。
    Task 9/13 在训练循环里持有一个实例,每次 `update` 复用;不传时 `update`
    本次新建一个,只能记录单次状态。
    """

    entropy_baseline: float | None = None
    alert_ratio: float = ENTROPY_ALERT_RATIO
    low_streak: int = 0
    alarm: bool = False

    def observe(self, entropy: float) -> bool:
        """记录一次实测观测熵(nats),返回是否已达到连续低熵告警。"""
        if self.entropy_baseline is None:
            self.entropy_baseline = entropy
            self.low_streak = 0
            self.alarm = False
            return False
        if entropy < self.alert_ratio * self.entropy_baseline:
            self.low_streak += 1
        else:
            self.low_streak = 0
        self.alarm = self.low_streak >= ENTROPY_ALERT_STREAK
        return self.alarm


# ---------------------------------------------------------------------------
# 纯 numpy 参考算子
# ---------------------------------------------------------------------------


def ratio_and_clip(
    new_logps: np.ndarray,
    old_logps: np.ndarray,
    advantages: np.ndarray,
    clip: float,
) -> tuple[np.ndarray, np.ndarray]:
    """重要性比率与裁剪后的比率;`advantages` 仅用于校验形状。

    “纯 numpy 参考”实现：测试用它对照 PPO 的 ratio 语义,训练热路径走 MLX。
    """
    ratio = np.exp(np.asarray(new_logps) - np.asarray(old_logps))
    if np.asarray(advantages).shape != ratio.shape:
        raise ValueError("优势形状与比率形状不符")
    clipped = np.clip(ratio, 1.0 - clip, 1.0 + clip)
    return ratio, clipped


def normalise_advantages(values: np.ndarray | list[float]) -> np.ndarray:
    """批次内标准化优势,与 Rust `normalise_advantages` 同口径。

    - 单元素批次原样返回(标准化会把唯一优势压成 0);
    - 标准差 < 1e-6 时只减均值;
    - 否则 `(value - mean) / std`(总体标准差,除以 n)。
    """
    array = np.asarray(values, dtype=np.float64)
    if array.size < 2:
        return array.copy()
    mean = array.mean()
    deviation = math.sqrt(float(((array - mean) ** 2).mean()))
    if deviation < 1e-6:
        return array - mean
    return (array - mean) / deviation


def entropy_target(cfg: PpoConfig, initial_entropy: float) -> float:
    """R18 熵奖励系数的下限：初始系数 x `entropy_floor_ratio`,且不低于退火值。

    `initial_entropy` 是**初始熵奖励系数**(训练起点的 `cfg.entropy`,默认 0.01),
    不是观测熵;`cfg.entropy` 是编排侧按进度退火后的系数(Task 13 每轮传入)。
    返回 `max(floor_ratio * initial_entropy, cfg.entropy)`,默认 `>= 0.001`。
    """
    return max(cfg.entropy_floor_ratio * initial_entropy, cfg.entropy)


# ---------------------------------------------------------------------------
# 前向与损失
# ---------------------------------------------------------------------------


def _log_softmax(values: mx.array) -> mx.array:
    """一维 log-softmax;减最大值后再 log,饱和 logits 也不会溢出。"""
    shifted = values - mx.max(values)
    return shifted - mx.log(mx.sum(mx.exp(shifted)))


def _entropy_from_logits(logits: mx.array) -> mx.array:
    """一维分布 `softmax(logits)` 的熵(nats)。"""
    logp = _log_softmax(logits)
    return -mx.sum(mx.exp(logp) * logp)


def _normal_entropy(
    kind_logits: mx.array, group_logits: mx.array, kinds: np.ndarray
) -> mx.array:
    """类别头与组内头分别计熵：`H(kind) + Σ_k p(kind=k) · H(group | kind=k)`。

    两项相加等于层级联合分布 `exp(logits)` 的熵;分开算便于与设计口径核对。
    """
    present = np.unique(kinds)
    logp_kind = _log_softmax(kind_logits[mx.array(present.astype(np.int32))])
    probabilities_kind = mx.exp(logp_kind)
    entropy_kind = -mx.sum(probabilities_kind * logp_kind)
    entropy_group = mx.array(0.0, dtype=mx.float32)
    for position, kind in enumerate(present):
        members = np.nonzero(kinds == kind)[0].astype(np.int32)
        logp_group = _log_softmax(group_logits[mx.array(members)])
        probabilities_group = mx.exp(logp_group)
        entropy_group = entropy_group + probabilities_kind[position] * (
            -mx.sum(probabilities_group * logp_group)
        )
    return entropy_kind + entropy_group


def _validate(batch: PpoBatch) -> None:
    """检查批次的形状与动作下标;错误信息带决策编号。"""
    decisions = int(batch.obs.shape[0])
    if batch.obs.ndim != 2:
        raise ValueError(f"obs 应为二维,实际形状 {tuple(batch.obs.shape)}")
    width = int(batch.features.shape[1]) if batch.features.ndim == 3 else 0
    if tuple(batch.features.shape) != (decisions, width, FEATURE_DIM):
        raise ValueError(
            f"features 形状 {tuple(batch.features.shape)} 应为 "
            f"({decisions}, M, {FEATURE_DIM})"
        )
    for name in ("cards", "heroes", "skills", "targets", "kinds"):
        shape = tuple(getattr(batch, name).shape)
        if shape != (decisions, width):
            raise ValueError(f"{name} 形状 {shape} 应为 ({decisions}, {width})")
    offsets = np.asarray(batch.offsets, dtype=np.int64)
    if offsets.shape != (decisions + 1,):
        raise ValueError(f"offsets 形状 {offsets.shape} 应为 ({decisions + 1},)")
    if offsets[0] != 0 or np.any(np.diff(offsets) < 0):
        raise ValueError("offsets 必须从 0 开始且单调不减")
    counts = np.diff(offsets)
    if np.any(counts > width):
        raise ValueError("offsets 给出的候选数超过每决策容量 M")
    actions = np.asarray(batch.actions, dtype=np.int64)
    if actions.shape != (decisions,):
        raise ValueError(f"actions 形状 {actions.shape} 应为 ({decisions},)")
    for decision, count in enumerate(counts):
        if count == 0:
            if actions[decision] != -1:
                raise ValueError(f"决策 {decision} 没有候选,actions 应为 -1")
        elif not 0 <= actions[decision] < count:
            raise ValueError(
                f"决策 {decision} 的动作 {actions[decision]} 不在组内 "
                f"[0, {count}) 范围内"
            )
    for name in ("logps", "values", "advantages", "returns"):
        shape = tuple(getattr(batch, name).shape)
        if shape != (decisions,):
            raise ValueError(f"{name} 形状 {shape} 应为 ({decisions},)")


def _evaluate(model: Policy, batch: PpoBatch) -> tuple[mx.array, mx.array, mx.array]:
    """逐决策前向,返回 `logp_new`、熵与价值,各 `[N]`。

    模型一次只吃一条决策;`actions` 是组内下标,因此取 ``logp[action]``。
    候选数为 0 的决策不参与策略项(`logp = 0`、熵 = 0),只保留价值项。
    """
    offsets = np.asarray(batch.offsets, dtype=np.int64)
    decisions = int(batch.obs.shape[0])
    logps: list[mx.array] = []
    entropies: list[mx.array] = []
    values: list[mx.array] = []
    for decision in range(decisions):
        start = int(offsets[decision])
        count = int(offsets[decision + 1]) - start
        scores = model(
            batch.obs[decision],
            batch.features[decision, :count],
            batch.cards[decision, :count],
            batch.heroes[decision, :count],
            batch.skills[decision, :count],
            batch.targets[decision, :count],
            batch.kinds[decision, :count],
        )
        values.append(scores["value"].reshape(()))
        if count == 0:
            logps.append(mx.array(0.0, dtype=mx.float32))
            entropies.append(mx.array(0.0, dtype=mx.float32))
            continue
        action = int(np.asarray(batch.actions[decision]))
        kinds = np.asarray(batch.kinds[decision, :count], dtype=np.int64)
        if bool(np.all(kinds == PICK_HERO_KIND)):
            # 选英雄整批：模型返回的是独立头的原始分数,这里做一次 log-softmax。
            logp_all = _log_softmax(scores["logits"])
            entropies.append(-mx.sum(mx.exp(logp_all) * logp_all))
        else:
            # 普通招募：模型返回层级 log 概率,可直接作为动作 logp。
            logp_all = scores["logits"]
            entropies.append(
                _normal_entropy(scores["kind_logits"], scores["group_logits"], kinds)
            )
        logps.append(logp_all[action])
    if not logps:
        empty = mx.zeros((0,), dtype=mx.float32)
        return empty, empty, empty
    return mx.stack(logps), mx.stack(entropies), mx.stack(values)


def ppo_loss(
    model: Policy, batch: PpoBatch, cfg: PpoConfig
) -> tuple[mx.array, dict[str, mx.array]]:
    """PPO 损失：策略裁剪 + 价值裁剪 + 熵奖励。

    优势在每次调用内按整批归一化一次(Task 8/9 应写入原始优势)。
    返回标量损失与可 eval 的指标张量。
    """
    _validate(batch)
    decisions = int(batch.obs.shape[0])
    if decisions == 0:
        zero = mx.array(0.0, dtype=mx.float32)
        return zero, {
            "loss": zero,
            "policy_loss": zero,
            "value_loss": zero,
            "entropy": zero,
            "clip_fraction": zero,
        }
    advantages = mx.array(
        normalise_advantages(np.asarray(batch.advantages, dtype=np.float64)),
        dtype=mx.float32,
    )
    new_logps, entropies, values = _evaluate(model, batch)
    old_logps = batch.logps.astype(mx.float32)
    old_values = batch.values.astype(mx.float32)
    returns = batch.returns.astype(mx.float32)

    ratio = mx.exp(new_logps - old_logps)
    clipped_ratio = mx.minimum(mx.maximum(ratio, 1.0 - cfg.clip), 1.0 + cfg.clip)
    policy_loss = -mx.mean(
        mx.minimum(ratio * advantages, clipped_ratio * advantages)
    )

    raw_value = (values - returns) * (values - returns)
    if cfg.value_clip > 0:
        delta = mx.minimum(
            mx.maximum(values - old_values, -cfg.value_clip), cfg.value_clip
        )
        clipped_value = (old_values + delta - returns) * (old_values + delta - returns)
        value_loss = mx.mean(mx.maximum(raw_value, clipped_value))
    else:
        value_loss = mx.mean(raw_value)

    entropy_mean = mx.mean(entropies)
    clip_fraction = mx.mean((mx.abs(ratio - 1.0) > cfg.clip).astype(mx.float32))
    loss = policy_loss + VALUE_COEF * value_loss - cfg.entropy * entropy_mean
    return loss, {
        "loss": loss,
        "policy_loss": policy_loss,
        "value_loss": value_loss,
        "entropy": entropy_mean,
        "clip_fraction": clip_fraction,
    }


def _loss_only(model: Policy, batch: PpoBatch, cfg: PpoConfig) -> mx.array:
    """`value_and_grad` 的标量目标。"""
    loss, _ = ppo_loss(model, batch, cfg)
    return loss


def _flat(tree: Any) -> list[mx.array]:
    flattened = cast(list[tuple[str, mx.array]], mlx_utils.tree_flatten(tree))
    return [array for _, array in flattened]


def _scalar(value: mx.array) -> float:
    """把 MLX 标量读回 Python float;类型转换集中在这里。"""
    return float(cast(float, value.item()))


def _finite_or_none(value: float) -> float | None:
    """JSON 安全读数：非有限值写成 `None`(`json.dumps` 不接受 NaN/Infinity)。"""
    return value if math.isfinite(value) else None


def global_grad_norm(grads: Any) -> mx.array:
    """梯度树所有叶子平方和的平方根(全局 L2 范数)。"""
    total = mx.array(0.0, dtype=mx.float32)
    for gradient in _flat(grads):
        total = total + mx.sum(gradient * gradient)
    return mx.sqrt(total)


def clip_gradients(grads: Any, clip: float) -> tuple[Any, mx.array, mx.array, bool]:
    """R17：按全局 L2 范数等比缩放梯度树。

    返回 `(缩放后的梯度树, 裁剪前范数, 裁剪后范数, 是否裁剪)`。裁剪后范数由
    **缩放后的梯度重新计算**,不是把 `clip` 直接当成范数写回;缩放前后向量严格
    成比例,方向不变。`clip <= 0` 表示不裁剪;范数为 0 时不缩放(避免除零)。
    """
    norm_before = global_grad_norm(grads)
    before_value = _scalar(norm_before)
    clipped = clip > 0 and before_value > clip and before_value > 0
    if clipped:
        scale = clip / norm_before
        grads = mlx_utils.tree_map(lambda gradient: gradient * scale, grads)
    norm_after = global_grad_norm(grads)
    return grads, norm_before, norm_after, clipped


# ---------------------------------------------------------------------------
# 一次参数更新
# ---------------------------------------------------------------------------


def _update_result(
    *,
    skipped: bool,
    decision_count: int,
    nan_count: float,
    grad_norm: float | None,
    grad_norm_after: float | None,
    clipped: bool,
    loss: float | None,
    policy_loss: float | None,
    value_loss: float | None,
    clip_fraction: float | None,
    entropy: float | None,
    entropy_target: float,
    entropy_coef: float,
    guard: EntropyGuard,
) -> UpdateResult:
    """组装 `update` 的返回指标;统一键集合与 JSON 安全约定。"""
    return {
        "skipped": skipped,
        "decision_count": float(decision_count),
        "nan_count": nan_count,
        "grad_norm": grad_norm,
        "grad_norm_after": grad_norm_after,
        "clipped": clipped,
        "loss": loss,
        "policy_loss": policy_loss,
        "value_loss": value_loss,
        "clip_fraction": clip_fraction,
        "entropy": entropy,
        "entropy_target": entropy_target,
        "entropy_coef": entropy_coef,
        "entropy_low_streak": float(guard.low_streak),
        "entropy_alarm": guard.alarm,
    }


def update(
    model: Policy,
    optimizer: optim.Optimizer,
    batch: PpoBatch,
    cfg: PpoConfig,
    initial_entropy: float,
    guard: EntropyGuard | None = None,
    timings: dict[str, float] | None = None,
) -> UpdateResult:
    """跑 `cfg.epochs` 次 PPO 更新并返回指标(R14、R17-R19、R21)。

    `initial_entropy` 是**初始熵奖励系数**(训练起点的 `cfg.entropy`,默认 0.01),
    用来算系数下限 `entropy_target`;它不参与 R18 告警。告警比较的是实测观测熵
    (nats)与首轮基准 H0 的 `entropy_alert_ratio`,H0 由 `guard` 自己记录
    (不传则本次新建,只能记录单次状态)。

    `timings` 非 `None` 时(R28 profile)写入三段耗时,单位微秒:

    - `python_forward_us`：一次独立前向(纯 loss 图,`mx.eval` 后读钟);
    - `python_backward_us`：`value_and_grad` 的图 `mx.eval` 耗时;MLX 把前向与
      反传融在同一张图里,这一段是「前向 + 反传」,不要再与前一项相加当总时长;
    - `python_optimizer_us`：`optimizer.update` + 参数 `mx.eval`。

    稳定性顺序：
    1. R19：决策数不足 `min_update_decisions` 时立即返回,不碰模型/优化器;
    2. 反传后求全局梯度范数(R17),超过 `grad_clip` 等比缩放;
    3. 梯度或损失非有限时不步进,返回 `nan_count`(R21);该路径也不改学习率,
       数值指标写 `None`,保证可 JSON 序列化;
    4. 本步实测平均熵低于首轮基准的 `entropy_alert_ratio` 时累计,连续 3 次告警(R18)。

    `grad_norm` / `grad_norm_after` 取各 epoch 裁剪前 / 裁剪后**实测**范数的最大值;
    裁剪后范数由缩放后的梯度重新计算,不是把阈值直接写回。
    """
    if timings is not None:
        timings["python_forward_us"] = 0.0
        timings["python_backward_us"] = 0.0
        timings["python_optimizer_us"] = 0.0
    _validate(batch)
    decisions = int(batch.obs.shape[0])
    target = entropy_target(cfg, initial_entropy)
    monitor = guard if guard is not None else EntropyGuard()
    if decisions < cfg.min_update_decisions:
        return _update_result(
            skipped=True,
            decision_count=decisions,
            nan_count=0.0,
            grad_norm=0.0,
            grad_norm_after=0.0,
            clipped=False,
            loss=None,
            policy_loss=None,
            value_loss=None,
            clip_fraction=None,
            entropy=None,
            entropy_target=target,
            entropy_coef=target,
            guard=monitor,
        )

    effective = replace(cfg, entropy=target)
    if timings is not None:
        # 独立前向：只评估 loss 图,不含反传;MLX 惰性求值,必须 eval 后读钟。
        started = time.perf_counter()
        probe_loss, _ = ppo_loss(model, batch, effective)
        mx.eval(probe_loss)
        timings["python_forward_us"] += (time.perf_counter() - started) * 1e6
    loss_and_grad = value_and_grad(model, _loss_only)
    grad_norm = 0.0
    grad_norm_after = 0.0
    clipped_any = False
    nan_count = 0.0
    for _ in range(max(1, cfg.epochs)):
        backward_started = time.perf_counter()
        loss, grads = loss_and_grad(model, batch, effective)
        flat = _flat(grads)
        non_finite = [
            int(gradient.size) - mx.sum(mx.isfinite(gradient)) for gradient in flat
        ]
        mx.eval(loss, *non_finite)
        if timings is not None:
            timings["python_backward_us"] += (time.perf_counter() - backward_started) * 1e6
        loss_value = _scalar(loss)
        nan_count = float(sum(int(_scalar(count)) for count in non_finite))
        if not math.isfinite(loss_value):
            nan_count = max(nan_count, 1.0)
        if nan_count > 0:
            # 不步进、也不改学习率：优化器状态保持上一次成功更新的样子。
            return _update_result(
                skipped=True,
                decision_count=decisions,
                nan_count=nan_count,
                grad_norm=_finite_or_none(grad_norm),
                grad_norm_after=_finite_or_none(grad_norm_after),
                clipped=False,
                loss=None,
                policy_loss=None,
                value_loss=None,
                clip_fraction=None,
                entropy=None,
                entropy_target=target,
                entropy_coef=target,
                guard=monitor,
            )
        grads, norm_before, norm_after, clipped = clip_gradients(grads, cfg.grad_clip)
        mx.eval(norm_before, norm_after)
        epoch_norm = _scalar(norm_before)
        epoch_after = _scalar(norm_after)
        if not math.isfinite(epoch_norm) or not math.isfinite(epoch_after):
            nan_count = max(nan_count, 1.0)
            return _update_result(
                skipped=True,
                decision_count=decisions,
                nan_count=nan_count,
                grad_norm=_finite_or_none(grad_norm),
                grad_norm_after=_finite_or_none(grad_norm_after),
                clipped=False,
                loss=None,
                policy_loss=None,
                value_loss=None,
                clip_fraction=None,
                entropy=None,
                entropy_target=target,
                entropy_coef=target,
                guard=monitor,
            )
        grad_norm = max(grad_norm, epoch_norm)
        grad_norm_after = max(grad_norm_after, epoch_after)
        clipped_any = clipped_any or clipped
        optimizer.learning_rate = effective.lr
        optimizer_started = time.perf_counter()
        optimizer.update(model, grads)
        # 先同步参数再进入下一轮/读指标(计时与数值都以 eval 后为准)。
        mx.eval(loss, model.parameters())  # type: ignore[no-untyped-call]
        if timings is not None:
            timings["python_optimizer_us"] += (time.perf_counter() - optimizer_started) * 1e6

    final_loss, metrics = ppo_loss(model, batch, effective)
    mx.eval(final_loss, *metrics.values())
    entropy_value = _scalar(metrics["entropy"])
    monitor.observe(entropy_value)
    return _update_result(
        skipped=False,
        decision_count=decisions,
        nan_count=nan_count,
        grad_norm=_finite_or_none(grad_norm),
        grad_norm_after=_finite_or_none(grad_norm_after),
        clipped=clipped_any,
        loss=_finite_or_none(_scalar(final_loss)),
        policy_loss=_finite_or_none(_scalar(metrics["policy_loss"])),
        value_loss=_finite_or_none(_scalar(metrics["value_loss"])),
        clip_fraction=_finite_or_none(_scalar(metrics["clip_fraction"])),
        entropy=_finite_or_none(entropy_value),
        entropy_target=target,
        entropy_coef=target,
        guard=monitor,
    )
