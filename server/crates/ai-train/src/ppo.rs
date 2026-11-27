//! PPO：GAE、优势归一化、clip、熵奖励与动作掩码。
//!
//! 动作打分与推理侧（`ai_model`）同构：主干 + 价值头 + per-candidate 头，
//! 张量命名一致，训练得到的权重可直接被推理侧加载。
//! 训练与采样解耦：采样侧用 [`Batch`] 记录决策，[`train_step`] 只消费批次。

use ai_core::{ACTION_FEATURE_DIM, ActionFeatures, OBS_DIM, Observation};
use ai_model::{ModelConfig, Weights};
use candle_core::{D, DType, Device, Tensor};
use candle_nn::{AdamW, Linear, Module, Optimizer, ParamsAdamW, VarBuilder, VarMap, ops::softmax};

use crate::device::{train_device, train_dtype};
use crate::model::{extract_weights, seed_weights};
use crate::random_policy::RandomPolicy;

/// 价值损失权重；计划未把它放进配置，这里固定。
pub const VALUE_COEF: f32 = 0.5;

/// 训练目标。
///
/// `Ppo` 用 GAE 优势；`Grpo` 用组内相对优势（同一开局的多个座位轨迹成组），
/// 由训练循环把组内优势写进 `Batch::objective`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Objective {
    #[default]
    Ppo,
    Grpo,
}

impl Objective {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "ppo" => Some(Self::Ppo),
            "grpo" => Some(Self::Grpo),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ppo => "ppo",
            Self::Grpo => "grpo",
        }
    }
}

/// PPO 超参数。
#[derive(Debug, Clone)]
pub struct PpoConfig {
    pub gamma: f32,
    pub lambda: f32,
    pub clip: f32,
    pub lr: f32,
    pub entropy: f32,
    pub epochs: usize,
    /// 价值裁剪半径；`0` 表示不裁剪。
    pub value_clip: f32,
    /// 优势口径。
    pub objective: Objective,
}

impl Default for PpoConfig {
    fn default() -> Self {
        Self {
            gamma: 0.99,
            lambda: 0.95,
            clip: 0.2,
            lr: 3e-4,
            entropy: 0.01,
            epochs: 4,
            value_clip: 0.2,
            objective: Objective::Ppo,
        }
    }
}

/// 一次 `train_step` 的指标。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub policy_loss: f32,
    pub value_loss: f32,
    pub entropy: f32,
    pub clip_fraction: f32,
}

/// 一批决策：每条记录当次观测、候选动作与采样时的对数概率。
#[derive(Debug, Clone, PartialEq)]
pub struct Batch {
    pub obs: Vec<Observation>,
    /// 动作在 `candidates[i]` 中的下标。
    pub actions: Vec<usize>,
    /// 与 `candidates[i]` 等长；`false` 表示该候选不可选。
    pub masks: Vec<Vec<bool>>,
    /// 采样时的对数概率，用于 importance ratio。
    pub logps: Vec<f32>,
    pub values: Vec<f32>,
    pub rewards: Vec<f32>,
    pub dones: Vec<bool>,
    /// 每次决策的候选特征；训练侧按这份列表逐个打分。
    pub candidates: Vec<Vec<ActionFeatures>>,
    /// 外部给定的优势与价值目标；`None` 表示按 GAE 现算。
    ///
    /// 训练循环按「一条轨迹」分别算好再拼进整轮批次，这样既保留每条轨迹
    /// 独立的 GAE/组内优势，又能合并成一次 `train_step`。
    pub objective: Option<BatchObjective>,
}

/// 一批决策的外部优势与价值目标，长度与 `Batch` 等长。
#[derive(Debug, Clone, PartialEq)]
pub struct BatchObjective {
    pub advantages: Vec<f32>,
    pub returns: Vec<f32>,
}

/// λ=1 的价值目标（蒙特卡洛回报），GRPO 用。
pub fn monte_carlo_returns(batch: &Batch, cfg: &PpoConfig) -> Vec<f32> {
    gae_objective(
        batch,
        &PpoConfig {
            lambda: 1.0,
            ..cfg.clone()
        },
    )
    .returns
}

/// 按轨迹算 GAE 优势与 λ-回报（不归一化）。
pub fn gae_objective(batch: &Batch, cfg: &PpoConfig) -> BatchObjective {
    let advantages = gae(&batch.values, &batch.rewards, &batch.dones, cfg);
    let returns = advantages
        .iter()
        .zip(&batch.values)
        .map(|(advantage, value)| advantage + value)
        .collect();
    BatchObjective {
        advantages,
        returns,
    }
}

impl Batch {
    pub fn len(&self) -> usize {
        self.obs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.obs.is_empty()
    }
}

/// 层归一化的基础算子实现。
///
/// candle 0.11 的 Metal 后端没有接线 `layer-norm`，这里用均值/方差/sqrt 组合，
/// 与 `candle_nn::LayerNorm`（总体方差）和推理侧 `ai_model` 的实现数学等价。
struct Norm {
    weight: Tensor,
    bias: Tensor,
}

impl Norm {
    fn forward(&self, x: &Tensor) -> candle_core::Result<Tensor> {
        let mean = x.mean_keepdim(D::Minus1)?;
        let centered = x.broadcast_sub(&mean)?;
        let variance = centered.sqr()?.mean_keepdim(D::Minus1)?;
        let normed = centered.broadcast_div(&(variance + 1e-5)?.sqrt()?)?;
        normed
            .broadcast_mul(&self.weight)?
            .broadcast_add(&self.bias)
    }
}

/// 训练侧策略网络：主干 + 价值头 + 候选头 + 三张嵌入表。
pub struct TrainModel {
    var_map: VarMap,
    optimizer: Option<AdamW>,
    trunk: Vec<Linear>,
    value_hidden: Linear,
    value_out: Linear,
    candidate_hidden: Linear,
    attn_ln: Norm,
    attn_q: Linear,
    attn_k: Linear,
    attn_v: Linear,
    attn_o: Linear,
    kind: Linear,
    group_hidden: Linear,
    group_out: Linear,
    hero_head_hidden: Linear,
    hero_head_out: Linear,
    card: Tensor,
    hero: Tensor,
    skill: Tensor,
    device: Device,
    dtype: DType,
    cfg: ModelConfig,
    card_count: usize,
    hero_count: usize,
    skill_count: usize,
}

impl TrainModel {
    pub fn new(
        cfg: &ModelConfig,
        card_count: usize,
        hero_count: usize,
        skill_count: usize,
        seed: u64,
    ) -> candle_core::Result<Self> {
        Self::new_on(
            train_device()?,
            train_dtype()?,
            cfg,
            card_count,
            hero_count,
            skill_count,
            seed,
        )
    }

    /// 在指定设备与精度上建模型；采样模型固定用 CPU + f32，不受训练设置影响。
    ///
    /// 非 f32 精度只支持 Metal：CPU 上 f16 算子可用但明显更慢（手工 norm 约 12 倍），
    /// 且取标量前必须先转 f32，不作为训练路径开放。
    pub fn new_on(
        device: Device,
        dtype: DType,
        cfg: &ModelConfig,
        card_count: usize,
        hero_count: usize,
        skill_count: usize,
        seed: u64,
    ) -> candle_core::Result<Self> {
        if dtype != DType::F32 && device.is_cpu() {
            return Err(candle_core::Error::Msg(format!(
                "训练精度 {dtype:?} 只支持 Metal 设备；CPU 请用 f32"
            )));
        }
        let var_map = VarMap::new();
        let vb = VarBuilder::from_varmap(&var_map, dtype, &device);
        build_layers(vb, cfg, card_count, hero_count, skill_count)?;
        seed_weights(&var_map, seed, &device)?;
        let vb = VarBuilder::from_varmap(&var_map, dtype, &device);
        let layers = build_layers(vb, cfg, card_count, hero_count, skill_count)?;
        Ok(Self {
            var_map,
            optimizer: None,
            trunk: layers.trunk,
            value_hidden: layers.value_hidden,
            value_out: layers.value_out,
            candidate_hidden: layers.candidate_hidden,
            attn_ln: layers.attn_ln,
            attn_q: layers.attn_q,
            attn_k: layers.attn_k,
            attn_v: layers.attn_v,
            attn_o: layers.attn_o,
            kind: layers.kind,
            group_hidden: layers.group_hidden,
            group_out: layers.group_out,
            hero_head_hidden: layers.hero_head_hidden,
            hero_head_out: layers.hero_head_out,
            card: layers.card,
            hero: layers.hero,
            skill: layers.skill,
            device,
            dtype,
            cfg: *cfg,
            card_count,
            hero_count,
            skill_count,
        })
    }

    /// 用权重文件里同名同形状的张量覆盖当前变量；其余张量保持不动。
    ///
    /// 用于把 C0 的主干与价值头、或上一个检查点的策略参数带进新网络。
    /// 返回实际覆盖的张量数；形状不同的张量报错，避免静默半初始化。
    pub fn load_matching(&mut self, weights: &Weights) -> candle_core::Result<usize> {
        self.load_matching_filtered(weights, |_| true)
    }

    /// 同 [`TrainModel::load_matching`]，但只覆盖 `keep` 认可的张量名。
    ///
    /// C0 只提供价值头，装载时必须按名字过滤，否则同名的随机主干会把演员的
    /// 主干覆盖掉。
    pub fn load_matching_filtered<F>(
        &mut self,
        weights: &Weights,
        keep: F,
    ) -> candle_core::Result<usize>
    where
        F: Fn(&str) -> bool,
    {
        let device = self.device.clone();
        let mut loaded = 0usize;
        {
            let mut data = self.var_map.data().lock().expect("VarMap 锁");
            for (name, values) in &weights.tensors {
                if !keep(name) {
                    continue;
                }
                let Some(var) = data.get_mut(name) else {
                    continue;
                };
                let dims = var.as_tensor().dims().to_vec();
                if var.as_tensor().elem_count() != values.len() {
                    return Err(candle_core::Error::Msg(format!(
                        "张量 {name} 形状 {dims:?} 与权重 {} 个元素不符",
                        values.len()
                    )));
                }
                // 权重文件恒为 f32；训练精度非 f32 时装入前转成变量自身的 dtype。
                var.set(&Tensor::from_vec(values.clone(), dims, &device)?.to_dtype(var.dtype())?)?;
                loaded += 1;
            }
        }
        self.rebuild()?;
        Ok(loaded)
    }

    /// 变量被原地修改后重建模块引用（`Linear` 持有的是旧存储的克隆）。
    fn rebuild(&mut self) -> candle_core::Result<()> {
        let device = self.device.clone();
        let vb = VarBuilder::from_varmap(&self.var_map, self.dtype, &device);
        let layers = build_layers(
            vb,
            &self.cfg,
            self.card_count,
            self.hero_count,
            self.skill_count,
        )?;
        self.trunk = layers.trunk;
        self.value_hidden = layers.value_hidden;
        self.value_out = layers.value_out;
        self.candidate_hidden = layers.candidate_hidden;
        self.attn_ln = layers.attn_ln;
        self.attn_q = layers.attn_q;
        self.attn_k = layers.attn_k;
        self.attn_v = layers.attn_v;
        self.attn_o = layers.attn_o;
        self.kind = layers.kind;
        self.group_hidden = layers.group_hidden;
        self.group_out = layers.group_out;
        self.hero_head_hidden = layers.hero_head_hidden;
        self.hero_head_out = layers.hero_head_out;
        self.card = layers.card;
        self.hero = layers.hero;
        self.skill = layers.skill;
        Ok(())
    }

    pub fn config(&self) -> &ModelConfig {
        &self.cfg
    }

    /// 模型所在设备。
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// 导出为推理侧权重。
    pub fn weights(&self) -> Result<Weights, candle_core::Error> {
        let mut weights = extract_weights(&self.var_map)?;
        weights.card_count = self.card_count;
        weights.hero_count = self.hero_count;
        weights.skill_count = self.skill_count;
        Ok(weights)
    }

    /// 批量前向：`obs` 为 `[batch, OBS_DIM]`，`offsets` 长 `batch + 1`。
    ///
    /// 返回每个候选的 logit（扁平、按决策顺序）与每个决策的状态价值。
    /// `heroes` 是每个决策的座位英雄索引，与 `obs` 的行一一对应。
    ///
    /// 不能从观测向量里反读：英雄在观测里是归一化后的特征，不是索引。
    ///
    /// 实现按「候选数分块 + 补 padding」一次算完整块，不再逐决策启动小算子；
    /// 训练热路径用 [`TrainModel::chunk_terms`] 直接拿块内 log 概率，不经过这里的扁平化。
    pub fn forward(
        &self,
        obs: &Tensor,
        heroes: &[i32],
        candidates: &[ActionFeatures],
        offsets: &[usize],
    ) -> candle_core::Result<(Tensor, Tensor)> {
        let batch = obs.dims()[0];
        if offsets.len() != batch + 1 || offsets[batch] != candidates.len() {
            return Err(candle_core::Error::Msg(format!(
                "候选分段与批次不符：batch {batch}、offsets {offsets:?}、候选 {}",
                candidates.len()
            )));
        }
        if heroes.len() != batch {
            return Err(candle_core::Error::Msg(format!(
                "英雄列表长度 {} 与批次 {batch} 不符",
                heroes.len()
            )));
        }
        let device = obs.device();
        let (hidden, value) = self.trunk_value(obs)?;
        let value = value.to_dtype(DType::F32)?;

        let total = candidates.len();
        if total == 0 {
            let logits = Tensor::zeros(0, DType::F32, device)?;
            return Ok((logits, value));
        }

        let counts: Vec<usize> = (0..batch)
            .map(|decision| offsets[decision + 1] - offsets[decision])
            .collect();
        let hero_flags = hero_flags(&counts, candidates, offsets);
        let chunks = plan_chunks(&counts, &hero_flags);

        let mut pieces = Vec::with_capacity(chunks.len());
        for chunk in &chunks {
            let hidden_chunk = hidden.narrow(0, chunk.first, chunk.len)?;
            let logits = self.chunk_logits(&hidden_chunk, candidates, offsets, chunk, heroes)?;
            let mut positions = Vec::new();
            for local in 0..chunk.len {
                let decision = chunk.first + local;
                for slot in 0..counts[decision] {
                    positions.push((local * chunk.max_c + slot) as i64);
                }
            }
            if positions.is_empty() {
                continue;
            }
            let flat = logits.flatten_all()?;
            let length = positions.len();
            let positions = Tensor::from_vec(positions, length, device)?;
            pieces.push(flat.index_select(&positions, 0)?);
        }
        let logits = if pieces.is_empty() {
            Tensor::zeros(0, DType::F32, device)?
        } else {
            Tensor::cat(&pieces, 0)?.to_dtype(DType::F32)?
        };
        Ok((logits, value))
    }

    /// 主干与价值头；返回 `[batch, hidden]` 与 `[batch]`。
    fn trunk_value(&self, obs: &Tensor) -> candle_core::Result<(Tensor, Tensor)> {
        // 外部观测恒为 f32；训练精度非 f32 时在这里转一次，之后全程按模型精度算。
        let mut hidden = if obs.dtype() == self.dtype {
            obs.clone()
        } else {
            obs.to_dtype(self.dtype)?
        };
        for layer in &self.trunk {
            hidden = layer.forward(&hidden)?.relu()?;
        }
        let value = self
            .value_out
            .forward(&self.value_hidden.forward(&hidden)?.relu()?)?;
        Ok((hidden, value.squeeze(1)?))
    }

    /// 一个块的候选 logit：`[chunk.len, max_c]`，无效 padding 位置为有限值 0。
    ///
    /// 块内所有决策同属「选英雄」或「普通招募」一种模式，因此不需要跨模式回填。
    fn chunk_logits(
        &self,
        hidden: &Tensor,
        candidates: &[ActionFeatures],
        offsets: &[usize],
        chunk: &Chunk,
        heroes: &[i32],
    ) -> candle_core::Result<Tensor> {
        let device = hidden.device();
        let mask_neg = self.mask_neg();
        let rows = chunk.len * chunk.max_c;
        let mut card_indices = Vec::with_capacity(rows);
        let mut hero_indices = Vec::with_capacity(rows);
        let mut skill_indices = Vec::with_capacity(rows);
        let mut target_indices = Vec::with_capacity(rows);
        let mut trunk_ids = Vec::with_capacity(rows);
        let mut kinds = Vec::with_capacity(rows);
        let mut valid: Vec<f32> = Vec::with_capacity(rows);
        let mut values = Vec::with_capacity(rows * ACTION_FEATURE_DIM);
        for local in 0..chunk.len {
            let decision = chunk.first + local;
            let start = offsets[decision];
            let end = offsets[decision + 1];
            let count = end - start;
            let fallback = if count > 0 {
                candidates[start]
            } else {
                ActionFeatures {
                    kind: 0,
                    card: -1,
                    target_card: -1,
                    skill: -1,
                    hero: -1,
                    values: [0.0; ACTION_FEATURE_DIM],
                }
            };
            for slot in 0..chunk.max_c {
                let present = slot < count;
                let feature = if present {
                    candidates[start + slot]
                } else {
                    fallback
                };
                card_indices.push(feature.card);
                hero_indices.push(if feature.hero >= 0 {
                    feature.hero
                } else {
                    heroes[decision]
                });
                skill_indices.push(feature.skill);
                target_indices.push(feature.target_card);
                trunk_ids.push(local as i64);
                kinds.push(usize::from(feature.kind) as i64);
                valid.push(if present { 1.0 } else { 0.0 });
                values.extend_from_slice(&feature.values);
            }
        }

        let card_rows = embed(&self.card, &card_indices, "card.emb")?;
        let hero_rows = embed(&self.hero, &hero_indices, "hero.emb")?;
        let skill_rows = embed(&self.skill, &skill_indices, "skill.emb")?;
        let target_rows = embed(&self.card, &target_indices, "card.emb")?;
        let values =
            Tensor::from_vec(values, (rows, ACTION_FEATURE_DIM), device)?.to_dtype(self.dtype)?;
        let trunk_ids = Tensor::from_vec(trunk_ids, rows, device)?;
        let trunk_rows = hidden.index_select(&trunk_ids, 0)?;
        let valid =
            Tensor::from_vec(valid, (chunk.len, chunk.max_c), device)?.to_dtype(self.dtype)?;

        if chunk.hero {
            let selected = Tensor::cat(&[hero_rows, trunk_rows], 1)?;
            let scored = self.hero_head_hidden.forward(&selected)?.relu()?;
            let logits = self
                .hero_head_out
                .forward(&scored)?
                .squeeze(1)?
                .reshape((chunk.len, chunk.max_c))?;
            return logits.broadcast_mul(&valid);
        }

        let input = Tensor::cat(
            &[
                card_rows,
                hero_rows,
                skill_rows,
                target_rows,
                values,
                trunk_rows.clone(),
            ],
            1,
        )?;
        let hidden_width = self.cfg.hidden;
        let tokens = self.candidate_hidden.forward(&input)?.relu()?.reshape((
            chunk.len,
            chunk.max_c,
            hidden_width,
        ))?;
        let heads = ai_model::ATTN_HEADS;
        let head_dim = hidden_width / heads;
        if head_dim == 0 {
            return Err(candle_core::Error::Msg(format!(
                "隐藏宽度 {hidden_width} 不能被注意力头数 {heads} 整除"
            )));
        }
        let normed = self.attn_ln.forward(&tokens)?;
        let split = |projected: Tensor| -> candle_core::Result<Tensor> {
            projected
                .reshape((chunk.len, chunk.max_c, heads, head_dim))?
                .transpose(1, 2)?
                .contiguous()
        };
        let query = split(self.attn_q.forward(&normed)?)?;
        let key = split(self.attn_k.forward(&normed)?)?;
        let projected_value = split(self.attn_v.forward(&normed)?)?;
        let scale = 1.0 / (head_dim as f64).sqrt();
        let scores = query.matmul(&key.transpose(2, 3)?)?.affine(scale, 0.0)?;
        // 只屏蔽无效 key：无效 query 行是同一决策合法候选的副本，键集合非空，softmax 不会全 −inf。
        // candle 的 softmax 按末维实现，这里展平成 `[len*heads, C, C]` 算完再还原。
        let mut key_mask = Vec::with_capacity(chunk.len * chunk.max_c);
        for local in 0..chunk.len {
            let count = offsets[chunk.first + local + 1] - offsets[chunk.first + local];
            for slot in 0..chunk.max_c {
                key_mask.push(if slot < count { 0.0 } else { mask_neg });
            }
        }
        let key_mask = Tensor::from_vec(key_mask, (chunk.len, 1, 1, chunk.max_c), device)?
            .to_dtype(self.dtype)?;
        let scored = scores.broadcast_add(&key_mask)?.reshape((
            chunk.len * heads,
            chunk.max_c,
            chunk.max_c,
        ))?;
        let weights = softmax(&scored, 2)?;
        let context = weights
            .reshape((chunk.len, heads, chunk.max_c, chunk.max_c))?
            .matmul(&projected_value)?
            .transpose(1, 2)?
            .contiguous()?
            .reshape((chunk.len, chunk.max_c, hidden_width))?;
        let attended = (&tokens + self.attn_o.forward(&context)?)?;
        let group_hidden = self.group_hidden.forward(&attended)?.relu()?;
        let group_logits = self
            .group_out
            .forward(&group_hidden)?
            .squeeze(1)?
            .reshape((chunk.len, chunk.max_c))?;

        let slots = ai_core::ACTION_KIND_SLOTS;
        let kind_logits = self.kind.forward(hidden)?;
        let mut presence = vec![0.0f32; chunk.len * slots];
        for local in 0..chunk.len {
            let count = offsets[chunk.first + local + 1] - offsets[chunk.first + local];
            for kind in 0..slots {
                let present =
                    (0..count).any(|slot| kinds[local * chunk.max_c + slot] as usize == kind);
                presence[local * slots + kind] = if present { 0.0 } else { mask_neg };
            }
        }
        let presence =
            Tensor::from_vec(presence, (chunk.len, slots), device)?.to_dtype(self.dtype)?;
        let kind_masked = kind_logits.broadcast_add(&presence)?;
        let kind_max = kind_masked.max_keepdim(1)?;
        let kind_sum = kind_masked
            .broadcast_sub(&kind_max)?
            .exp()?
            .sum_keepdim(1)?;
        let kind_lse = (kind_sum.log()? + kind_max)?;
        let kind_indices = Tensor::from_vec(kinds.clone(), (chunk.len, chunk.max_c), device)?;
        let kind_logp = kind_logits
            .gather(&kind_indices, 1)?
            .broadcast_sub(&kind_lse)?;

        // 组内 LSE：按 (决策, 类别) 分组求和。类别只有 16 个，用 one-hot 掩码避免
        // `[len, C, C]` 的二次方张量，也避开 Metal 上 1D scatter_add 的单线程退化。
        let mut offmask = vec![mask_neg; chunk.len * chunk.max_c * slots];
        for local in 0..chunk.len {
            let count = offsets[chunk.first + local + 1] - offsets[chunk.first + local];
            for slot in 0..count {
                let kind = kinds[local * chunk.max_c + slot] as usize;
                offmask[(local * chunk.max_c + slot) * slots + kind] = 0.0;
            }
        }
        let offmask = Tensor::from_vec(offmask, (chunk.len, chunk.max_c, slots), device)?
            .to_dtype(self.dtype)?;
        let group_masked = group_logits.unsqueeze(2)?.broadcast_add(&offmask)?;
        let group_max = group_masked.max_keepdim(1)?;
        let group_sum = group_masked
            .broadcast_sub(&group_max)?
            .exp()?
            .sum_keepdim(1)?;
        // 不存在的组 sum=0：加极小正数，避免 log(0) 的反向产生 NaN；这些组不会被 gather 命中。
        let group_lse = (group_sum.affine(1.0, self.group_eps())?.log()? + group_max)?;
        let group_lse = group_lse.reshape((chunk.len, slots))?;
        let group_lse = group_lse.gather(&kind_indices, 1)?;

        let logits = kind_logp.add(&group_logits)?.broadcast_sub(&group_lse)?;
        logits.broadcast_mul(&valid)
    }

    /// 训练热路径：块内直接算 `[batch]` 的 log 概率、熵与价值。
    ///
    /// 逻辑等价于 `forward` 后再逐决策取动作 log 概率，但只对块内张量操作。
    #[allow(clippy::too_many_arguments)]
    fn chunk_terms(
        &self,
        obs: &Tensor,
        heroes: &[i32],
        candidates: &[ActionFeatures],
        offsets: &[usize],
        chunks: &[Chunk],
        batch: &Batch,
        device: &Device,
    ) -> candle_core::Result<(Tensor, Tensor, Tensor)> {
        let (hidden, value) = self.trunk_value(obs)?;
        let value = value.to_dtype(DType::F32)?;
        let mut logps = Vec::with_capacity(chunks.len());
        let mut entropies = Vec::with_capacity(chunks.len());
        for chunk in chunks {
            let hidden_chunk = hidden.narrow(0, chunk.first, chunk.len)?;
            // log 概率、熵与 PPO 目标统一在 f32 上算：这几步张量小，精度比吞吐重要；
            // 反传会穿过这条 cast 进入 f16 的注意力与主干。
            let logits = self
                .chunk_logits(&hidden_chunk, candidates, offsets, chunk, heroes)?
                .to_dtype(DType::F32)?;
            let mut penalty: Vec<f32> = Vec::with_capacity(chunk.len * chunk.max_c);
            let mut actions = Vec::with_capacity(chunk.len);
            for local in 0..chunk.len {
                let decision = chunk.first + local;
                let count = batch.candidates[decision].len();
                for slot in 0..chunk.max_c {
                    penalty.push(if slot < count && batch.masks[decision][slot] {
                        0.0
                    } else {
                        -1e9
                    });
                }
                actions.push(batch.actions[decision] as i64);
            }
            let penalty = Tensor::from_vec(penalty, (chunk.len, chunk.max_c), device)?;
            let log_soft = masked_log_softmax(&logits, &penalty)?;
            let actions = Tensor::from_vec(actions, (chunk.len, 1), device)?;
            logps.push(log_soft.gather(&actions, 1)?.squeeze(1)?);
            let probabilities = log_soft.exp()?;
            entropies.push(
                probabilities
                    .broadcast_mul(&log_soft)?
                    .sum_keepdim(1)?
                    .neg()?
                    .squeeze(1)?,
            );
        }
        let logps = Tensor::cat(&logps, 0)?;
        let entropies = Tensor::cat(&entropies, 0)?;
        Ok((logps, entropies, value))
    }

    /// 单条决策的 logit 与价值，供采样侧使用。
    pub fn logits(
        &self,
        obs: &Observation,
        candidates: &[ActionFeatures],
    ) -> candle_core::Result<(Vec<f32>, f32)> {
        let device = self.device.clone();
        let input = Tensor::from_vec(obs.to_vec(), (1, OBS_DIM), &device)?;
        let mut offsets = vec![0usize];
        offsets.push(candidates.len());
        let (logits, value) = self.forward(&input, &[obs.hero], candidates, &offsets)?;
        Ok((logits.to_vec1::<f32>()?, value.to_vec1::<f32>()?[0]))
    }
}

struct Layers {
    trunk: Vec<Linear>,
    value_hidden: Linear,
    value_out: Linear,
    candidate_hidden: Linear,
    attn_ln: Norm,
    attn_q: Linear,
    attn_k: Linear,
    attn_v: Linear,
    attn_o: Linear,
    kind: Linear,
    group_hidden: Linear,
    group_out: Linear,
    hero_head_hidden: Linear,
    hero_head_out: Linear,
    card: Tensor,
    hero: Tensor,
    skill: Tensor,
}

fn build_layers(
    vb: VarBuilder<'_>,
    cfg: &ModelConfig,
    card_count: usize,
    hero_count: usize,
    skill_count: usize,
) -> candle_core::Result<Layers> {
    let mut trunk = Vec::with_capacity(cfg.layers);
    let mut width = cfg.obs_dim;
    for layer in 0..cfg.layers {
        trunk.push(candle_nn::linear(
            width,
            cfg.hidden,
            vb.pp(format!("trunk.{layer}")),
        )?);
        width = cfg.hidden;
    }
    let value_hidden = candle_nn::linear(cfg.hidden, cfg.hidden, vb.pp("value.0"))?;
    let value_out = candle_nn::linear(cfg.hidden, 1, vb.pp("value.1"))?;
    let candidate_hidden = candle_nn::linear(cfg.candidate_token(), cfg.hidden, vb.pp("cand.0"))?;
    let attn_ln = Norm {
        weight: vb.get(cfg.hidden, "attn.ln.weight")?,
        bias: vb.get(cfg.hidden, "attn.ln.bias")?,
    };
    let attn_q = candle_nn::linear(cfg.hidden, cfg.hidden, vb.pp("attn.q"))?;
    let attn_k = candle_nn::linear(cfg.hidden, cfg.hidden, vb.pp("attn.k"))?;
    let attn_v = candle_nn::linear(cfg.hidden, cfg.hidden, vb.pp("attn.v"))?;
    let attn_o = candle_nn::linear(cfg.hidden, cfg.hidden, vb.pp("attn.o"))?;
    let kind = candle_nn::linear(cfg.hidden, ai_core::ACTION_KIND_SLOTS, vb.pp("kind"))?;
    let group_hidden = candle_nn::linear(cfg.hidden, cfg.hidden, vb.pp("group.0"))?;
    let group_out = candle_nn::linear(cfg.hidden, 1, vb.pp("group.1"))?;
    let hero_head_hidden =
        candle_nn::linear(cfg.card_emb + cfg.hidden, cfg.hidden, vb.pp("hero_head.0"))?;
    let hero_head_out = candle_nn::linear(cfg.hidden, 1, vb.pp("hero_head.1"))?;
    let card = vb.get((card_count, cfg.card_emb), "card.emb")?;
    let hero = vb.get((hero_count, cfg.card_emb), "hero.emb")?;
    let skill = vb.get((skill_count, cfg.card_emb), "skill.emb")?;
    Ok(Layers {
        trunk,
        value_hidden,
        value_out,
        candidate_hidden,
        attn_ln,
        attn_q,
        attn_k,
        attn_v,
        attn_o,
        kind,
        group_hidden,
        group_out,
        hero_head_hidden,
        hero_head_out,
        card,
        hero,
        skill,
    })
}

/// 嵌入查表：负索引取零向量，越界报错。
fn embed(table: &Tensor, indices: &[i32], name: &str) -> candle_core::Result<Tensor> {
    let device = table.device();
    let count = table.dims()[0];
    let mut clamped = Vec::with_capacity(indices.len());
    let mut present = Vec::with_capacity(indices.len());
    for &index in indices {
        if index < 0 {
            clamped.push(0i64);
            present.push(0f32);
        } else {
            let index = index as usize;
            if index >= count {
                return Err(candle_core::Error::Msg(format!(
                    "{name} 索引越界：{index}（表长 {count}）"
                )));
            }
            clamped.push(index as i64);
            present.push(1f32);
        }
    }
    let rows = table.index_select(&Tensor::from_vec(clamped, indices.len(), device)?, 0)?;
    // 存在性掩码跟随嵌入表精度：f16 表上不能乘 f32 掩码。
    let mask = Tensor::from_vec(present, (indices.len(), 1), device)?.to_dtype(table.dtype())?;
    rows.broadcast_mul(&mask)
}

/// 掩码 softmax：被屏蔽项严格为 0；全部屏蔽时全 0。
pub fn masked_probs(logits: &[f32], mask: &[bool]) -> Vec<f32> {
    assert_eq!(logits.len(), mask.len(), "logit 与掩码长度不符");
    let mut probs = vec![0.0f32; logits.len()];
    let mut max = f32::NEG_INFINITY;
    for (logit, valid) in logits.iter().zip(mask) {
        if *valid && *logit > max {
            max = *logit;
        }
    }
    if !max.is_finite() {
        return probs;
    }
    let mut total = 0.0f32;
    for (index, (logit, valid)) in logits.iter().zip(mask).enumerate() {
        if *valid {
            let value = (logit - max).exp();
            probs[index] = value;
            total += value;
        }
    }
    if total > 0.0 {
        for probability in &mut probs {
            *probability /= total;
        }
    }
    probs
}

/// 按概率采样一个下标；概率全 0 时退回 0。
pub fn sample_action(probs: &[f32], rng: &mut RandomPolicy) -> usize {
    let total: f32 = probs.iter().sum();
    if total <= 0.0 {
        return 0;
    }
    let point = (rng.below(1 << 24) as f32 / (1u64 << 24) as f32) * total;
    let mut accumulated = 0.0f32;
    for (index, probability) in probs.iter().enumerate() {
        accumulated += probability;
        if point < accumulated {
            return index;
        }
    }
    probs
        .iter()
        .rposition(|probability| *probability > 0.0)
        .unwrap_or(0)
}

/// 某个动作在掩码 softmax 下的对数概率。
pub fn log_prob(logits: &[f32], mask: &[bool], action: usize) -> f32 {
    let probs = masked_probs(logits, mask);
    probs[action].max(1e-12).ln()
}

/// 广义优势估计；`dones` 为真表示该步之后没有后续状态。
pub fn gae(values: &[f32], rewards: &[f32], dones: &[bool], cfg: &PpoConfig) -> Vec<f32> {
    let count = rewards.len();
    let mut advantages = vec![0.0f32; count];
    let mut carried = 0.0f32;
    for step in (0..count).rev() {
        let nonterminal = if dones.get(step).copied().unwrap_or(true) {
            0.0
        } else {
            1.0
        };
        let next_value = if step + 1 < count {
            values.get(step + 1).copied().unwrap_or(0.0) * nonterminal
        } else {
            0.0
        };
        let delta = rewards[step] + cfg.gamma * next_value - values[step];
        carried = delta + cfg.gamma * cfg.lambda * nonterminal * carried;
        advantages[step] = carried;
    }
    advantages
}

/// GRPO 的组内相对优势：`(回报 − 组均值) / 组标准差`。
///
/// 组内回报完全相同时优势为 0——没有可比较的差异就不该造出梯度。
pub fn grpo_advantages(returns: &[f32]) -> Vec<f32> {
    let count = returns.len();
    if count == 0 {
        return Vec::new();
    }
    let count_f = count as f32;
    let mean = returns.iter().sum::<f32>() / count_f;
    let variance = returns
        .iter()
        .map(|value| (value - mean) * (value - mean))
        .sum::<f32>()
        / count_f;
    let std = variance.sqrt();
    if std < 1e-6 {
        return vec![0.0; count];
    }
    returns.iter().map(|value| (value - mean) / std).collect()
}

/// 用一批决策更新策略；自适应优化器的状态在模型上跨调用保留。
pub fn train_step(
    model: &mut TrainModel,
    batch: &Batch,
    cfg: &PpoConfig,
) -> candle_core::Result<Metrics> {
    validate(batch)?;
    if model.optimizer.is_none() {
        let optimizer = AdamW::new(
            model.var_map.all_vars(),
            ParamsAdamW {
                lr: f64::from(cfg.lr),
                ..ParamsAdamW::default()
            },
        )?;
        model.optimizer = Some(optimizer);
    } else if let Some(optimizer) = model.optimizer.as_mut() {
        // 学习率每次更新按调度重设；优化器状态（动量矩）跨更新保留。
        optimizer.set_learning_rate(f64::from(cfg.lr));
    }
    let device = model.device.clone();
    let count = batch.len();

    let (normalised, returns) = match &batch.objective {
        Some(objective) => {
            assert_eq!(objective.advantages.len(), count, "外部优势长度与批次不符");
            assert_eq!(objective.returns.len(), count, "价值目标长度与批次不符");
            (objective.advantages.clone(), objective.returns.clone())
        }
        None => {
            let objective = gae_objective(batch, cfg);
            (
                normalise_advantages(&objective.advantages),
                objective.returns,
            )
        }
    };
    let advantage_tensor = Tensor::from_vec(normalised.clone(), count, &device)?;
    let return_tensor = Tensor::from_vec(returns, count, &device)?;
    let old_logps = Tensor::from_vec(batch.logps.clone(), count, &device)?;

    let obs: Vec<f32> = batch.obs.iter().flat_map(Observation::to_vec).collect();
    let obs = Tensor::from_vec(obs, (count, OBS_DIM), &device)?;
    let mut candidates = Vec::new();
    let mut offsets = vec![0usize];
    for decisions in &batch.candidates {
        candidates.extend_from_slice(decisions);
        offsets.push(candidates.len());
    }

    let heroes: Vec<i32> = batch
        .obs
        .iter()
        .map(|observation| observation.hero)
        .collect();
    let counts: Vec<usize> = batch
        .candidates
        .iter()
        .map(|decisions| decisions.len())
        .collect();
    let flags = hero_flags(&counts, &candidates, &offsets);
    // 分块计划与 epoch 无关，循环外构一次；epoch 内只重复前向与反传。
    let chunks = plan_chunks(&counts, &flags);
    let mut metrics = Metrics {
        policy_loss: 0.0,
        value_loss: 0.0,
        entropy: 0.0,
        clip_fraction: 0.0,
    };
    for _ in 0..cfg.epochs.max(1) {
        let (logps, entropy, values) = model.chunk_terms(
            &obs,
            &heroes,
            &candidates,
            &offsets,
            &chunks,
            batch,
            &device,
        )?;
        let ratio = logps.broadcast_sub(&old_logps)?.exp()?;
        let clipped = ratio.clamp(f64::from(1.0 - cfg.clip), f64::from(1.0 + cfg.clip))?;
        let unclipped_objective = ratio.broadcast_mul(&advantage_tensor)?;
        let clipped_objective = clipped.broadcast_mul(&advantage_tensor)?;
        let objective = unclipped_objective.minimum(&clipped_objective)?;
        let policy_loss = objective.mean_all()?.neg()?;
        let old_values = Tensor::from_vec(batch.values.clone(), count, &device)?;
        let value_loss = value_loss_tensor(&values, &old_values, &return_tensor, cfg.value_clip)?;
        let entropy_mean = entropy.mean_all()?;
        let weighted_value = value_loss.affine(f64::from(VALUE_COEF), 0.0)?;
        let weighted_entropy = entropy_mean.affine(f64::from(cfg.entropy), 0.0)?;
        let loss = policy_loss
            .broadcast_add(&weighted_value)?
            .broadcast_sub(&weighted_entropy)?;
        let optimizer = model.optimizer.as_mut().expect("优化器已创建");
        optimizer.backward_step(&loss)?;

        let ratio_values = ratio.to_vec1::<f32>()?;
        metrics = Metrics {
            policy_loss: policy_loss.to_scalar::<f32>()?,
            value_loss: value_loss.to_scalar::<f32>()?,
            entropy: entropy_mean.to_scalar::<f32>()?,
            clip_fraction: ratio_values
                .iter()
                .filter(|value| (**value - 1.0).abs() > cfg.clip)
                .count() as f32
                / count as f32,
        };
    }
    Ok(metrics)
}

/// 采样线程数：`requested=0` 用可用并行度；不超过本批局数。
pub(crate) fn sample_threads(requested: usize, episodes: usize) -> usize {
    let base = if requested > 0 {
        requested
    } else {
        std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(1)
    };
    base.min(episodes).max(1)
}

/// 一个前向块的决策区间：`[first, first + len)`，块内统一补齐到 `max_c` 列。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Chunk {
    first: usize,
    len: usize,
    max_c: usize,
    /// 是否「选英雄」块：英雄块走独立头，不经过候选自注意力。
    hero: bool,
}

/// 单块候选行的上限预算（`len × max_c`）。
///
/// 真实候选数可达上百，全批共用全局 `max_c` 会按最大值补齐整批；按行预算切块
/// 把 padding 浪费和单次显存控制在常数级。
const CHUNK_ROW_BUDGET: usize = 4096;

/// 掩码用的有限大负数：避免 −inf 参与减法产生 NaN，也避免 log(0) 的反传。
const MASK_NEG: f32 = -1e30;

impl TrainModel {
    /// 训练精度；采样模型恒为 f32。
    pub fn dtype(&self) -> DType {
        self.dtype
    }

    /// 掩码用的有限大负数：f16 上限约 65504，`-1e30` 会溢出成 -inf。
    fn mask_neg(&self) -> f32 {
        if self.dtype == DType::F16 {
            -1e4
        } else {
            MASK_NEG
        }
    }

    /// 组内 LSE 的防 log(0) 极小数；f16 下 `1e-30` 下溢为 0。
    fn group_eps(&self) -> f64 {
        if self.dtype == DType::F16 {
            1e-2
        } else {
            1e-30
        }
    }
}

/// 每个决策是否「选英雄」。
fn hero_flags(counts: &[usize], candidates: &[ActionFeatures], offsets: &[usize]) -> Vec<bool> {
    counts
        .iter()
        .enumerate()
        .map(|(decision, count)| {
            *count > 0 && candidates[offsets[decision]].kind == ai_core::Action::PICK_HERO_KIND
        })
        .collect()
}

/// 把连续决策切成前向块：先按英雄/普通模式分组，再按行预算拆分。
fn plan_chunks(counts: &[usize], flags: &[bool]) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    let mut start = 0usize;
    while start < counts.len() {
        if counts[start] == 0 {
            start += 1;
            continue;
        }
        let hero = flags[start];
        let mut end = start;
        let mut max_c = 0usize;
        while end < counts.len() && counts[end] > 0 && flags[end] == hero {
            let next_max = max_c.max(counts[end]);
            if end > start && next_max * (end + 1 - start) > CHUNK_ROW_BUDGET {
                break;
            }
            max_c = next_max;
            end += 1;
        }
        chunks.push(Chunk {
            first: start,
            len: end - start,
            max_c,
            hero,
        });
        start = end;
    }
    chunks
}

/// 一段候选的掩码 log-softmax：`logits` 与 `penalty` 均为 `[n, C]`。
///
/// 被屏蔽项按 `−1e9` 惩罚，概率严格为 0；每行先减自己的最大值（detach）再算
/// logsumexp，logit 超过 `exp` 的 f32 上界时也不会溢出成 inf。
fn masked_log_softmax(logits: &Tensor, penalty: &Tensor) -> candle_core::Result<Tensor> {
    let masked = logits.broadcast_add(penalty)?;
    let max = masked.max_keepdim(1)?.detach();
    let shifted = masked.broadcast_sub(&max)?;
    let log_normaliser = shifted.exp()?.sum_keepdim(1)?.log()?;
    shifted.broadcast_sub(&log_normaliser)
}

fn validate(batch: &Batch) -> candle_core::Result<()> {
    let count = batch.len();
    for (name, length) in [
        ("actions", batch.actions.len()),
        ("masks", batch.masks.len()),
        ("logps", batch.logps.len()),
        ("values", batch.values.len()),
        ("rewards", batch.rewards.len()),
        ("dones", batch.dones.len()),
        ("candidates", batch.candidates.len()),
    ] {
        if length != count {
            return Err(candle_core::Error::Msg(format!(
                "批次字段 {name} 长度 {length} 与 obs {count} 不符"
            )));
        }
    }
    for decision in 0..count {
        let candidates = batch.candidates[decision].len();
        if batch.masks[decision].len() != candidates {
            return Err(candle_core::Error::Msg(format!(
                "决策 {decision} 掩码长度与候选数不符"
            )));
        }
        if !batch.masks[decision].iter().any(|valid| *valid) {
            return Err(candle_core::Error::Msg(format!(
                "决策 {decision} 没有可选择项"
            )));
        }
        if batch.actions[decision] >= candidates || !batch.masks[decision][batch.actions[decision]]
        {
            return Err(candle_core::Error::Msg(format!(
                "决策 {decision} 的动作 {} 不在可选范围内",
                batch.actions[decision]
            )));
        }
    }
    Ok(())
}

/// 批次内标准化优势；单条批次不标准化（标准化会把唯一优势压成 0）。
pub fn normalise_advantages(values: &[f32]) -> Vec<f32> {
    let count = values.len() as f32;
    if values.len() < 2 {
        return values.to_vec();
    }
    let mean = values.iter().sum::<f32>() / count;
    let variance = values
        .iter()
        .map(|value| (value - mean) * (value - mean))
        .sum::<f32>()
        / count;
    let deviation = variance.sqrt();
    if deviation < 1e-6 {
        values.iter().map(|value| value - mean).collect()
    } else {
        values
            .iter()
            .map(|value| (value - mean) / deviation)
            .collect()
    }
}

/// 学习率余弦退火：`progress` 从 0 到 1，从 `base` 降到 `base * floor_ratio`。
pub fn cosine_lr(base: f32, floor_ratio: f32, progress: f32) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    let floor = floor_ratio.clamp(0.0, 1.0);
    let ratio = floor + (1.0 - floor) * (0.5 + 0.5 * (std::f32::consts::PI * progress).cos());
    base * ratio
}

/// 熵系数线性退火：`progress` 从 0 到 1，从 `base` 降到 `final_coefficient`。
pub fn annealed_entropy(base: f32, final_coefficient: f32, progress: f32) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    base + (final_coefficient - base) * progress
}

/// 价值损失：PPO 的价值裁剪取「原始损失」与「裁剪后损失」中更大的一个。
///
/// `clip <= 0` 表示不裁剪。裁剪只惩罚「朝更差方向走得过远」的更新，
/// 让价值头不会一批之内被极端回报带飞。
pub fn value_loss_tensor(
    values: &Tensor,
    old_values: &Tensor,
    returns: &Tensor,
    clip: f32,
) -> candle_core::Result<Tensor> {
    let raw = values.broadcast_sub(returns)?.sqr()?;
    if clip <= 0.0 {
        return raw.mean_all()?.to_dtype(DType::F32);
    }
    let delta = values.broadcast_sub(old_values)?.clamp(-clip, clip)?;
    let clipped_values = old_values.broadcast_add(&delta)?;
    let clipped = clipped_values.broadcast_sub(returns)?.sqr()?;
    raw.maximum(&clipped)?.mean_all()?.to_dtype(DType::F32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn penalty(mask: &[bool]) -> Vec<f32> {
        mask.iter()
            .map(|valid| if *valid { 0.0 } else { -1e9 })
            .collect()
    }

    /// GRPO：优势是组内相对值（回报减组均值再除以组标准差），组均值本身不进梯度。
    #[test]
    fn grpo_advantage_uses_group_mean() {
        let advantages = grpo_advantages(&[1.0, 2.0, 3.0]);
        let sum: f32 = advantages.iter().sum();
        assert!(sum.abs() < 1e-5, "组内优势均值为 0，实际 {sum}");
        assert!(
            advantages[0] < 0.0 && advantages[2] > 0.0,
            "优势应按回报排序：{advantages:?}"
        );
        assert!(
            advantages[1].abs() < 1e-6,
            "居中样本优势为 0，实际 {}",
            advantages[1]
        );
        // 完全相同的一组没有可比较的差异，优势必须是 0，否则会凭空造出梯度。
        assert_eq!(grpo_advantages(&[2.0, 2.0, 2.0]), vec![0.0; 3]);
        assert!(grpo_advantages(&[]).is_empty());
    }

    #[test]
    fn masked_log_softmax_stays_finite_for_saturated_logits() {
        let device = Device::Cpu;
        // 200 超过 exp 的 f32 上界（约 88.7）：不减最大值时 exp(200) 即 inf，
        // log(inf) 也是 inf，整个 log-softmax 变成非有限值并污染梯度。
        let logits = Tensor::from_vec(vec![200.0f32, 199.0], (1, 2), &device).expect("logit");
        let penalty = Tensor::from_vec(penalty(&[true, true]), (1, 2), &device).expect("penalty");
        let log_soft = masked_log_softmax(&logits, &penalty).expect("掩码 log-softmax");
        let values = log_soft
            .flatten_all()
            .expect("展平")
            .to_vec1::<f32>()
            .expect("取值");
        assert!(
            values.iter().all(|value| value.is_finite()),
            "log 概率必须是有限值：{values:?}"
        );
        let total: f32 = values.iter().map(|value| value.exp()).sum();
        assert!((total - 1.0).abs() < 1e-5, "概率和应为 1，实际 {total}");
    }

    #[test]
    fn masked_log_softmax_zeroes_masked_candidates() {
        let device = Device::Cpu;
        let logits = Tensor::from_vec(vec![0.0f32, 1000.0], (1, 2), &device).expect("logit");
        let penalty = Tensor::from_vec(penalty(&[true, false]), (1, 2), &device).expect("penalty");
        let log_soft = masked_log_softmax(&logits, &penalty).expect("掩码 log-softmax");
        let values = log_soft
            .flatten_all()
            .expect("展平")
            .to_vec1::<f32>()
            .expect("取值");
        assert!(
            (values[0]).abs() < 1e-6,
            "唯一可选动作概率应为 1：{values:?}"
        );
        assert!(values[1] < -1e8, "被屏蔽项概率应为 0：{values:?}");
    }
}
