//! 纯 Rust 前向：主干 + 候选自注意力 + 两层动作头 + 价值头。
//!
//! 与训练侧保持同一套张量命名与计算顺序，推理不依赖任何 ML 运行时。
//!
//! 当前结构（权重版本 6）：
//! 1. 主干把观测压成 `hidden` 维；
//! 2. 价值头在主干前 `card_emb` 维加上观测英雄的 `hero.emb` 向量（无英雄为
//!    零向量），使估值能学到英雄与阵容的配合；
//! 3. 每个候选由「实体/目标/技能/英雄嵌入 + 数值特征 + 主干」构成 token；
//! 4. 一层多头自注意力让候选互相看见（1 层 `ATTN_HEADS` 头，残差连接）；
//! 5. 动作头分两层：类别头（主干 → 16 个类别 logit）与组内头（attended token → 标量）；
//!    候选 logit = `log softmax(类别) + log softmax(组内 over k)`，两个 softmax 都只在
//!    本批出现的候选上归一，因此 `softmax(logits)` 就是「先选类别、再选组内候选」的联合分布。
//!
//! 训练侧用同一表达式算 `log p` 与策略损失，两层头与平坦 softmax 不会漂移。

use crate::ModelError;
use crate::config::ModelConfig;
use crate::weights::Weights;
use ai_core::{ActionFeatures, Observation};

/// 候选自注意力的头数；`hidden` 必须能被它整除。
pub const ATTN_HEADS: usize = 4;
/// 层归一化的稳定项，与训练侧 `LayerNorm` 的默认值一致。
pub const LAYER_NORM_EPS: f32 = 1e-5;

/// 一次前向的完整读数。
#[derive(Debug, Clone, PartialEq)]
pub struct Scores {
    /// 每个候选的层级 log 概率；`softmax(logits)` 即候选的联合概率。
    pub logits: Vec<f32>,
    /// 16 个动作类别的 logit（由主干决定，与候选无关）。
    pub kind_logits: Vec<f32>,
    /// 每个候选所属类别下标；选英雄整批时为空。
    pub groups: Vec<u8>,
    /// 每个候选的组内 logit；选英雄整批时为空。
    pub group_logits: Vec<f32>,
    /// 状态价值。
    pub value: f32,
}

/// 前向一次：返回每个候选动作的 logit 与状态价值。
///
/// 调用方只把合法候选传进来，因此不需要额外掩码。
pub fn forward(
    weights: &Weights,
    cfg: &ModelConfig,
    obs: &Observation,
    features: &[ActionFeatures],
) -> Result<(Vec<f32>, f32), ModelError> {
    let scores = forward_scored(weights, cfg, obs, features)?;
    Ok((scores.logits, scores.value))
}

/// 前向一次并返回两层动作头的分解读数，供训练损失使用。
pub fn forward_scored(
    weights: &Weights,
    cfg: &ModelConfig,
    obs: &Observation,
    features: &[ActionFeatures],
) -> Result<Scores, ModelError> {
    let obs_vec = obs.to_vec();
    if obs_vec.len() != cfg.obs_dim {
        return Err(ModelError::Shape(format!(
            "观测长度 {} 与配置 {} 不符",
            obs_vec.len(),
            cfg.obs_dim
        )));
    }
    let trunk = trunk(weights, cfg, &obs_vec)?;
    let value = value(weights, cfg, &trunk, obs.hero)?;

    // 选英雄整批走独立头（设计 D2），与训练侧的分派规则一致。
    if ai_core::features::is_hero_choice_batch(features) {
        let heroes: Vec<i32> = features
            .iter()
            .map(|feature| hero_index(obs, feature))
            .collect();
        return Ok(Scores {
            logits: hero_head_scores(weights, cfg, &trunk, &heroes)?,
            kind_logits: Vec::new(),
            groups: Vec::new(),
            group_logits: Vec::new(),
            value,
        });
    }

    let kind_logits = kind_head(weights, cfg, &trunk)?;
    if features.is_empty() {
        return Ok(Scores {
            logits: Vec::new(),
            kind_logits,
            groups: Vec::new(),
            group_logits: Vec::new(),
            value,
        });
    }

    let tokens = candidate_tokens(weights, cfg, obs, &trunk, features)?;
    let attended = candidate_attention(weights, cfg, &tokens)?;
    let group_logits = group_head(weights, cfg, &attended)?;
    let groups: Vec<u8> = features.iter().map(|feature| feature.kind).collect();
    let logits = hierarchical_logits(&kind_logits, &group_logits, &groups);
    Ok(Scores {
        logits,
        kind_logits,
        groups,
        group_logits,
        value,
    })
}

/// 只要状态价值：棋盘估值的单棋盘强度 `s(board, hero)` 与 critic 初始化都走这里。
///
/// 只用主干预价值头，不读取任何嵌入表。
pub fn board_value(
    weights: &Weights,
    cfg: &ModelConfig,
    obs: &Observation,
) -> Result<f32, ModelError> {
    let obs_vec = obs.to_vec();
    if obs_vec.len() != cfg.obs_dim {
        return Err(ModelError::Shape(format!(
            "观测长度 {} 与配置 {} 不符",
            obs_vec.len(),
            cfg.obs_dim
        )));
    }
    let trunk = trunk(weights, cfg, &obs_vec)?;
    value(weights, cfg, &trunk, obs.hero)
}

/// 选英雄专用头：对每个候选英雄打分。
///
/// 与通用候选头分开参数（设计 D2=A），输入为英雄嵌入与主干的拼接。
pub fn forward_hero(
    weights: &Weights,
    cfg: &ModelConfig,
    obs: &Observation,
    heroes: &[i32],
) -> Result<Vec<f32>, ModelError> {
    let trunk = trunk(weights, cfg, &obs.to_vec())?;
    hero_head_scores(weights, cfg, &trunk, heroes)
}

/// 每个候选的 token：四路嵌入 + 数值特征 + 主干。
pub(crate) fn candidate_tokens(
    weights: &Weights,
    cfg: &ModelConfig,
    obs: &Observation,
    trunk: &[f32],
    features: &[ActionFeatures],
) -> Result<Vec<Vec<f32>>, ModelError> {
    let card_table = tensor(weights, "card.emb")?;
    let hero_table = tensor(weights, "hero.emb")?;
    let skill_table = tensor(weights, "skill.emb")?;
    let emb = cfg.card_emb;
    let weight = tensor(weights, "cand.0.weight")?;
    let bias = tensor(weights, "cand.0.bias")?;
    let inner = cfg.candidate_token();
    expect_len(weight, cfg.hidden * inner, "cand.0.weight")?;
    expect_len(bias, cfg.hidden, "cand.0.bias")?;

    let mut inputs = Vec::with_capacity(features.len() * inner);
    for feature in features {
        let start = inputs.len();
        inputs.extend(embedding(card_table, emb, feature.card, "card.emb")?);
        inputs.extend(embedding(
            hero_table,
            emb,
            hero_index(obs, feature),
            "hero.emb",
        )?);
        inputs.extend(embedding(skill_table, emb, feature.skill, "skill.emb")?);
        inputs.extend(embedding(card_table, emb, feature.target_card, "card.emb")?);
        inputs.extend_from_slice(&feature.values);
        inputs.extend_from_slice(trunk);
        debug_assert_eq!(inputs.len() - start, inner);
    }
    // 行主序 `count × inner` 一次算完，再按 `hidden` 切行做 ReLU。
    let flat = matmul_rows(weight, bias, cfg.hidden, inner, &inputs, features.len());
    Ok(flat
        .chunks(cfg.hidden)
        .map(|row| row.iter().map(|value| value.max(0.0)).collect())
        .collect())
}

/// 一层多头自注意力：残差连接，预归一化。
///
/// 所有候选互相关注（候选本来就是同一状态下的合法动作，不需要掩码）。
pub(crate) fn candidate_attention(
    weights: &Weights,
    cfg: &ModelConfig,
    tokens: &[Vec<f32>],
) -> Result<Vec<Vec<f32>>, ModelError> {
    let hidden = cfg.hidden;
    if !hidden.is_multiple_of(ATTN_HEADS) {
        return Err(ModelError::Shape(format!(
            "隐藏宽度 {hidden} 不能被注意力头数 {ATTN_HEADS} 整除"
        )));
    }
    let head_dim = hidden / ATTN_HEADS;
    let scale = 1.0 / (head_dim as f32).sqrt();
    let query_weight = tensor(weights, "attn.q.weight")?;
    let query_bias = tensor(weights, "attn.q.bias")?;
    let key_weight = tensor(weights, "attn.k.weight")?;
    let key_bias = tensor(weights, "attn.k.bias")?;
    let value_weight = tensor(weights, "attn.v.weight")?;
    let value_bias = tensor(weights, "attn.v.bias")?;
    let out_weight = tensor(weights, "attn.o.weight")?;
    let out_bias = tensor(weights, "attn.o.bias")?;
    let norm_weight = tensor(weights, "attn.ln.weight")?;
    let norm_bias = tensor(weights, "attn.ln.bias")?;
    for (data, name) in [
        (query_weight, "attn.q.weight"),
        (key_weight, "attn.k.weight"),
        (value_weight, "attn.v.weight"),
        (out_weight, "attn.o.weight"),
    ] {
        expect_len(data, hidden * hidden, name)?;
    }
    for (data, name) in [
        (query_bias, "attn.q.bias"),
        (key_bias, "attn.k.bias"),
        (value_bias, "attn.v.bias"),
        (out_bias, "attn.o.bias"),
        (norm_weight, "attn.ln.weight"),
        (norm_bias, "attn.ln.bias"),
    ] {
        expect_len(data, hidden, name)?;
    }

    let normed: Vec<Vec<f32>> = tokens
        .iter()
        .map(|token| layer_norm(token, norm_weight, norm_bias))
        .collect();
    let queries: Vec<Vec<f32>> = normed
        .iter()
        .map(|x| linear(query_weight, query_bias, x, hidden, hidden))
        .collect();
    let keys: Vec<Vec<f32>> = normed
        .iter()
        .map(|x| linear(key_weight, key_bias, x, hidden, hidden))
        .collect();
    let values: Vec<Vec<f32>> = normed
        .iter()
        .map(|x| linear(value_weight, value_bias, x, hidden, hidden))
        .collect();

    let mut attended = Vec::with_capacity(tokens.len());
    for (position, token) in tokens.iter().enumerate() {
        let mut context = vec![0.0; hidden];
        for head in 0..ATTN_HEADS {
            let range = head * head_dim..(head + 1) * head_dim;
            let mut scores: Vec<f32> = keys
                .iter()
                .map(|key| dot(&queries[position][range.clone()], &key[range.clone()]) * scale)
                .collect();
            softmax_in_place(&mut scores);
            for (source, weight) in scores.iter().enumerate() {
                for (offset, value) in values[source][range.clone()].iter().enumerate() {
                    context[range.start + offset] += weight * value;
                }
            }
        }
        let projected = linear(out_weight, out_bias, &context, hidden, hidden);
        attended.push(
            token
                .iter()
                .zip(&projected)
                .map(|(residual, update)| residual + update)
                .collect(),
        );
    }
    Ok(attended)
}

/// 类别头：主干 → 16 个类别 logit。
pub(crate) fn kind_head(
    weights: &Weights,
    cfg: &ModelConfig,
    trunk: &[f32],
) -> Result<Vec<f32>, ModelError> {
    let slots = ai_core::ACTION_KIND_SLOTS;
    let weight = tensor(weights, "kind.weight")?;
    let bias = tensor(weights, "kind.bias")?;
    expect_len(weight, slots * cfg.hidden, "kind.weight")?;
    expect_len(bias, slots, "kind.bias")?;
    Ok(linear(weight, bias, trunk, slots, cfg.hidden))
}

/// 层级 log 概率：`log p(候选) = log softmax(类别) + log softmax(组内)`。
///
/// 两个 softmax 都只在**本批出现的候选**上归一：候选集就是全部合法动作，
/// 没出现的类别或在某个类别里没出现的候选，概率质量本来就是 0。
/// 这样 `softmax(logits)` 恰好等于「先选类别、再选组内候选」的联合分布，
/// 训练侧用同一表达式算 `log p`，两侧不会漂移。
pub(crate) fn hierarchical_logits(
    kind_logits: &[f32],
    group_logits: &[f32],
    groups: &[u8],
) -> Vec<f32> {
    let mut present = Vec::new();
    for group in groups {
        let group = usize::from(*group);
        if !present.contains(&group) {
            present.push(group);
        }
    }
    let kind_lse = log_sum_exp(present.iter().map(|group| kind_logits[*group]));
    groups
        .iter()
        .enumerate()
        .map(|(position, group)| {
            let group = usize::from(*group);
            let group_lse = log_sum_exp(
                groups
                    .iter()
                    .zip(group_logits)
                    .filter(|(sibling, _)| usize::from(**sibling) == group)
                    .map(|(_, logit)| *logit),
            );
            kind_logits[group] - kind_lse + (group_logits[position] - group_lse)
        })
        .collect()
}

fn log_sum_exp(values: impl Iterator<Item = f32>) -> f32 {
    let values: Vec<f32> = values.collect();
    let max = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if !max.is_finite() {
        return max;
    }
    let total: f32 = values.iter().map(|value| (value - max).exp()).sum();
    max + total.ln()
}

/// 组内头：attended token → 一层隐藏层 → 标量。
pub(crate) fn group_head(
    weights: &Weights,
    cfg: &ModelConfig,
    attended: &[Vec<f32>],
) -> Result<Vec<f32>, ModelError> {
    let hidden = cfg.hidden;
    let weight = tensor(weights, "group.0.weight")?;
    let bias = tensor(weights, "group.0.bias")?;
    let out_weight = tensor(weights, "group.1.weight")?;
    let out_bias = tensor(weights, "group.1.bias")?;
    expect_len(weight, hidden * hidden, "group.0.weight")?;
    expect_len(bias, hidden, "group.0.bias")?;
    expect_len(out_weight, hidden, "group.1.weight")?;
    expect_len(out_bias, 1, "group.1.bias")?;
    let count = attended.len();
    let mut inputs = Vec::with_capacity(count * hidden);
    for token in attended {
        debug_assert_eq!(token.len(), hidden);
        inputs.extend_from_slice(token);
    }
    let layer = matmul_rows(weight, bias, hidden, hidden, &inputs, count);
    let layer: Vec<f32> = layer.into_iter().map(|value| value.max(0.0)).collect();
    Ok(matmul_rows(out_weight, out_bias, 1, hidden, &layer, count))
}

/// 英雄头本体：输入为「英雄嵌入 + 主干」，逐候选打分。
pub(crate) fn hero_head_scores(
    weights: &Weights,
    cfg: &ModelConfig,
    trunk: &[f32],
    heroes: &[i32],
) -> Result<Vec<f32>, ModelError> {
    let table = tensor(weights, "hero.emb")?;
    let inner = cfg.card_emb + cfg.hidden;
    let weight = tensor(weights, "hero_head.0.weight")?;
    let bias = tensor(weights, "hero_head.0.bias")?;
    let out_weight = tensor(weights, "hero_head.1.weight")?;
    let out_bias = tensor(weights, "hero_head.1.bias")?;
    expect_len(weight, cfg.hidden * inner, "hero_head.0.weight")?;
    expect_len(bias, cfg.hidden, "hero_head.0.bias")?;
    expect_len(out_weight, cfg.hidden, "hero_head.1.weight")?;
    expect_len(out_bias, 1, "hero_head.1.bias")?;

    let count = heroes.len();
    let mut inputs = Vec::with_capacity(count * inner);
    for hero in heroes {
        let start = inputs.len();
        inputs.extend(embedding(table, cfg.card_emb, *hero, "hero.emb")?);
        inputs.extend_from_slice(trunk);
        debug_assert_eq!(inputs.len() - start, inner);
    }
    let layer = matmul_rows(weight, bias, cfg.hidden, inner, &inputs, count);
    let layer: Vec<f32> = layer.into_iter().map(|value| value.max(0.0)).collect();
    Ok(matmul_rows(
        out_weight, out_bias, 1, cfg.hidden, &layer, count,
    ))
}

/// 主干：`layers` 个「线性 + ReLU」隐藏层。
pub(crate) fn trunk(
    weights: &Weights,
    cfg: &ModelConfig,
    obs: &[f32],
) -> Result<Vec<f32>, ModelError> {
    if cfg.layers == 0 {
        return Err(ModelError::Shape("主干至少一层".to_string()));
    }
    let mut current = obs.to_vec();
    let mut width = cfg.obs_dim;
    for layer in 0..cfg.layers {
        let weight = tensor(weights, &format!("trunk.{layer}.weight"))?;
        let bias = tensor(weights, &format!("trunk.{layer}.bias"))?;
        let gamma = tensor(weights, &format!("trunk_norm.{layer}.weight"))?;
        let beta = tensor(weights, &format!("trunk_norm.{layer}.bias"))?;
        expect_len(weight, cfg.hidden * width, "trunk.weight")?;
        expect_len(bias, cfg.hidden, "trunk.bias")?;
        expect_len(gamma, cfg.hidden, "trunk_norm.weight")?;
        expect_len(beta, cfg.hidden, "trunk_norm.bias")?;

        // Linear -> LayerNorm -> ReLU
        current = linear(weight, bias, &current, cfg.hidden, width);
        current = layer_norm(&current, gamma, beta);
        current = current.into_iter().map(|v| v.max(0.0)).collect();
        width = cfg.hidden;
    }
    Ok(current)
}

/// 价值头：一层隐藏层输出标量。
///
/// 英雄嵌入加到主干的前 `card_emb` 维再进第一层；`value.0.weight` 仍是
/// `hidden × hidden`，因此张量布局不变。英雄为负或权重里没有 `hero.emb`
/// 时按零向量处理（`ai-train` 的塑形测试只造主干与价值头）。
pub(crate) fn value(
    weights: &Weights,
    cfg: &ModelConfig,
    trunk: &[f32],
    hero: i32,
) -> Result<f32, ModelError> {
    let weight = tensor(weights, "value.0.weight")?;
    let bias = tensor(weights, "value.0.bias")?;
    expect_len(weight, cfg.hidden * cfg.hidden, "value.0.weight")?;
    expect_len(bias, cfg.hidden, "value.0.bias")?;
    let mut input = trunk.to_vec();
    if hero >= 0
        && let Some(table) = weights.get("hero.emb")
    {
        let hero_embedding = embedding(table, cfg.card_emb, hero, "hero.emb")?;
        let width = cfg.card_emb.min(cfg.hidden);
        for (slot, value) in input.iter_mut().zip(hero_embedding).take(width) {
            *slot += value;
        }
    }
    let hidden = relu_layer(weight, bias, &input, cfg.hidden, cfg.hidden);
    let out_weight = tensor(weights, "value.1.weight")?;
    let out_bias = tensor(weights, "value.1.bias")?;
    expect_len(out_weight, cfg.hidden, "value.1.weight")?;
    expect_len(out_bias, 1, "value.1.bias")?;
    Ok(dot(&hidden, out_weight) + out_bias[0])
}

/// `relu(W x + b)`；`weight` 为行主序 `rows × cols`。
fn relu_layer(weight: &[f32], bias: &[f32], x: &[f32], rows: usize, cols: usize) -> Vec<f32> {
    linear(weight, bias, x, rows, cols)
        .into_iter()
        .map(|value| value.max(0.0))
        .collect()
}

/// 批量 `W · Xᵀ + b`：`weight` 行主序 `rows × cols`，`inputs` 行主序 `count × cols`，
/// 输出行主序 `count × rows`。`count == 0` 或 `rows == 0` 时返回空向量。
fn matmul_rows(
    weight: &[f32],
    bias: &[f32],
    rows: usize,
    cols: usize,
    inputs: &[f32],
    count: usize,
) -> Vec<f32> {
    let mut out = vec![0.0f32; count * rows];
    if count == 0 {
        // 没有候选时不做任何指针运算，`weight` 的形状也随之无意义
        // （调用方仍可传空切片，见 `batched_matmul_handles_zero_candidates`）。
        return out;
    }
    // 必须用 release 也生效的断言：下方 `sgemm` 按这些长度做裸指针读写，
    // 形状不符会越界访问而不是 panic。`count == 0` 已在前面提前返回。
    assert_eq!(weight.len(), rows * cols, "weight 必须是 rows × cols");
    assert_eq!(inputs.len(), count * cols, "inputs 必须是 count × cols");
    assert!(bias.len() <= rows, "bias 长度不能超过 rows");

    if rows == 0 {
        return out;
    }
    // sgemm 计算 `C = alpha · A · B + beta · C`，这里 `m = count`、`k = cols`、`n = rows`：
    // - A = inputs，按行主序 `count × cols` 读取：`rsa = cols`、`csa = 1`；
    // - B = weight 的转置 `Wᵀ`（`cols × rows`）。weight 本身行主序 `rows × cols`，
    //   故以列主序解释（`rsb = 1`、`csb = cols`），即 `B[i][j] = weight[j * cols + i]`；
    // - C = out，按行主序 `count × rows` 写入：`rsc = rows`、`csc = 1`。
    // A 读 `0..count*cols`、B 读 `0..rows*cols`、C 写 `0..count*rows`，均落在各自切片内；
    // `out` 是独立分配，与 A/B 不别名，且 C 的行/列步长非零。
    // SAFETY: 上面的 assert 已校验长度与形状一致；rows > 0 保证 C 行步长非零，cols == 0 时 k = 0 不读取。
    unsafe {
        matrixmultiply::sgemm(
            count,
            cols,
            rows,
            1.0,
            inputs.as_ptr(),
            cols as isize,
            1,
            weight.as_ptr(),
            1,
            cols as isize,
            0.0,
            out.as_mut_ptr(),
            rows as isize,
            1,
        );
    }
    // 与 `linear` 一致：bias 短于 rows 时尾部不加偏置。
    for candidate in 0..count {
        let row = &mut out[candidate * rows..(candidate + 1) * rows];
        for (value, bias) in row.iter_mut().zip(bias) {
            *value += bias;
        }
    }
    out
}

/// `W x + b`；`weight` 为行主序 `rows × cols`。
fn linear(weight: &[f32], bias: &[f32], x: &[f32], rows: usize, cols: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(rows);
    for (row, bias) in bias.iter().enumerate().take(rows) {
        let start = row * cols;
        out.push(dot(&weight[start..start + cols], x) + bias);
    }
    out
}

/// 层归一化：总体方差、`LAYER_NORM_EPS` 稳定项，再乘缩放加偏置。
fn layer_norm(x: &[f32], weight: &[f32], bias: &[f32]) -> Vec<f32> {
    let count = x.len() as f32;
    let mean = x.iter().sum::<f32>() / count;
    let variance = x
        .iter()
        .map(|value| (value - mean) * (value - mean))
        .sum::<f32>()
        / count;
    let denominator = (variance + LAYER_NORM_EPS).sqrt();
    x.iter()
        .enumerate()
        .map(|(index, value)| (value - mean) / denominator * weight[index] + bias[index])
        .collect()
}

fn softmax_in_place(values: &mut [f32]) {
    let max = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut total = 0.0;
    for value in values.iter_mut() {
        *value = (*value - max).exp();
        total += *value;
    }
    for value in values.iter_mut() {
        *value /= total;
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn tensor<'a>(weights: &'a Weights, name: &str) -> Result<&'a [f32], ModelError> {
    weights
        .get(name)
        .ok_or_else(|| ModelError::MissingTensor(name.to_string()))
}

fn expect_len(data: &[f32], expected: usize, name: &str) -> Result<(), ModelError> {
    if data.len() != expected {
        return Err(ModelError::Shape(format!(
            "{name} 长度 {} 与期望 {expected} 不符",
            data.len()
        )));
    }
    Ok(())
}

fn embedding(table: &[f32], dim: usize, index: i32, name: &str) -> Result<Vec<f32>, ModelError> {
    if index < 0 {
        return Ok(vec![0.0; dim]);
    }
    let start = index as usize * dim;
    if start + dim > table.len() {
        return Err(ModelError::Index {
            table: name.to_string(),
            index,
        });
    }
    Ok(table[start..start + dim].to_vec())
}

pub(crate) fn hero_index(obs: &Observation, feature: &ActionFeatures) -> i32 {
    if feature.hero >= 0 {
        feature.hero
    } else {
        obs.hero
    }
}

#[cfg(test)]
mod tests {
    use super::{linear, matmul_rows};

    /// 批量 GEMM 与标量参考实现的浮点归约顺序不同，用组合容差比较。
    fn assert_close(got: f32, want: f32) {
        assert!(
            (got - want).abs() <= 1e-5 + 1e-4 * want.abs(),
            "got {got} want {want}"
        );
    }

    #[test]
    fn batched_matmul_matches_scalar_reference() {
        let rows = 37;
        let cols = 53;
        let count = 11;
        let weight: Vec<f32> = (0..rows * cols)
            .map(|i| ((i * 17 % 101) as f32 - 50.0) / 50.0)
            .collect();
        let bias: Vec<f32> = (0..rows).map(|i| (i as f32) / 10.0).collect();
        let inputs: Vec<f32> = (0..count * cols)
            .map(|i| ((i * 29 % 97) as f32 - 48.0) / 48.0)
            .collect();
        let batched = matmul_rows(&weight, &bias, rows, cols, &inputs, count);
        assert_eq!(batched.len(), count * rows);
        for row in 0..count {
            let reference = linear(
                &weight,
                &bias,
                &inputs[row * cols..(row + 1) * cols],
                rows,
                cols,
            );
            for (got, want) in batched[row * rows..(row + 1) * rows].iter().zip(&reference) {
                assert_close(*got, *want);
            }
        }
    }

    #[test]
    fn batched_matmul_handles_zero_candidates() {
        assert!(matmul_rows(&[], &[], 4, 3, &[], 0).is_empty());
    }

    #[test]
    fn batched_matmul_handles_single_candidate() {
        let weight = vec![1.0, 2.0, 3.0, 4.0];
        let bias = vec![0.5, -0.5];
        let inputs = vec![1.0, 0.0];
        let batched = matmul_rows(&weight, &bias, 2, 2, &inputs, 1);
        assert_eq!(batched, vec![1.5, 2.5]);
    }

    #[test]
    fn batched_matmul_handles_zero_rows() {
        let inputs = vec![1.0, 2.0, 3.0, 4.0];
        assert!(matmul_rows(&[], &[], 0, 2, &inputs, 2).is_empty());
    }
}
