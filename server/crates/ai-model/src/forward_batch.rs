//! 批量前向推理：一次处理多个决策的观测与候选。
//!
//! 与单样本 `forward` 共享主干与头部逻辑，只是在批量维度上并行计算。

use crate::ModelError;
use crate::config::ModelConfig;
use crate::forward::{
    candidate_attention, candidate_tokens, group_head, hierarchical_logits, kind_head, trunk, value,
};
use crate::weights::Weights;
use ai_core::{ActionFeatures, Observation};

/// 批量前向的单个决策输入。
#[derive(Debug, Clone)]
pub struct DecisionInput {
    pub obs: Observation,
    pub features: Vec<ActionFeatures>,
}

/// 批量前向的单个决策输出。
#[derive(Debug, Clone)]
pub struct DecisionOutput {
    pub logits: Vec<f32>,
    pub value: f32,
}

/// 批量前向推理：一次处理多个决策。
///
/// 每个决策有独立的观测与候选集，返回每个决策的 logits 与 value。
///
/// **注意**：当前实现仍为循环处理各决策，未实现真正的矩阵批量运算。
/// 要实现矩阵级批量需要：
/// 1. 将多个 obs 拼成 (B, obs_dim) 矩阵，一次矩阵乘
/// 2. 使用 BLAS/ndarray 等库进行真正的批量矩阵运算
/// 3. 或者通过 Python/MLX 传递批量张量
///
/// 根据 profiling 数据（Forward 只占 1.3%），批量推理优化收益极小。
/// 此函数保留作为接口，实际优化重点在流水线并行（消除 70% 的训练等待）。
pub fn forward_batch(
    weights: &Weights,
    cfg: &ModelConfig,
    decisions: &[DecisionInput],
) -> Result<Vec<DecisionOutput>, ModelError> {
    if decisions.is_empty() {
        return Ok(Vec::new());
    }

    // 阶段 1: 批量编码观测（当前循环实现，待优化为矩阵批量）
    let mut trunks = Vec::with_capacity(decisions.len());
    let mut values = Vec::with_capacity(decisions.len());

    for decision in decisions {
        let obs_vec = decision.obs.to_vec();
        if obs_vec.len() != cfg.obs_dim {
            return Err(ModelError::Shape(format!(
                "观测长度 {} 与配置 {} 不符",
                obs_vec.len(),
                cfg.obs_dim
            )));
        }
        let trunk_vec = trunk(weights, cfg, &obs_vec)?;
        let value_scalar = value(weights, cfg, &trunk_vec, decision.obs.hero)?;
        trunks.push(trunk_vec);
        values.push(value_scalar);
    }

    // 阶段 2: 批量处理候选
    let mut outputs = Vec::with_capacity(decisions.len());

    for (i, decision) in decisions.iter().enumerate() {
        let trunk_vec = &trunks[i];
        let value_scalar = values[i];

        // 选英雄整批走独立头
        if ai_core::features::is_hero_choice_batch(&decision.features) {
            let heroes: Vec<i32> = decision
                .features
                .iter()
                .map(|feature| crate::forward::hero_index(&decision.obs, feature))
                .collect();
            let logits = crate::forward::hero_head_scores(weights, cfg, trunk_vec, &heroes)?;
            outputs.push(DecisionOutput {
                logits,
                value: value_scalar,
            });
            continue;
        }

        let kind_logits = kind_head(weights, cfg, trunk_vec)?;

        if decision.features.is_empty() {
            outputs.push(DecisionOutput {
                logits: Vec::new(),
                value: value_scalar,
            });
            continue;
        }

        // 候选 token + 注意力 + 组内头
        let tokens = candidate_tokens(weights, cfg, &decision.obs, trunk_vec, &decision.features)?;
        let attended = candidate_attention(weights, cfg, &tokens)?;
        let group_logits = group_head(weights, cfg, &attended)?;
        let groups: Vec<u8> = decision.features.iter().map(|f| f.kind).collect();
        let logits = hierarchical_logits(&kind_logits, &group_logits, &groups);

        outputs.push(DecisionOutput {
            logits,
            value: value_scalar,
        });
    }

    Ok(outputs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forward::forward;
    use std::collections::BTreeMap;

    fn minimal_weights() -> Weights {
        let mut tensors = BTreeMap::new();
        let obs_dim = ai_core::OBS_DIM;
        let hidden = 16;
        let card_emb = 8;

        // trunk.0: obs_dim → hidden
        tensors.insert("trunk.0.weight".to_string(), vec![0.01; obs_dim * hidden]);
        tensors.insert("trunk.0.bias".to_string(), vec![0.0; hidden]);
        // trunk_norm.0: 主干每层之后的 LayerNorm，gamma=1、beta=0
        tensors.insert("trunk_norm.0.weight".to_string(), vec![1.0; hidden]);
        tensors.insert("trunk_norm.0.bias".to_string(), vec![0.0; hidden]);

        // value head: hidden → hidden → 1 (两层)
        tensors.insert("value.0.weight".to_string(), vec![0.01; hidden * hidden]);
        tensors.insert("value.0.bias".to_string(), vec![0.0; hidden]);
        tensors.insert("value.1.weight".to_string(), vec![0.01; hidden]);
        tensors.insert("value.1.bias".to_string(), vec![0.0]);

        // kind head: hidden → ACTION_KIND_SLOTS
        let kind_count = ai_core::ACTION_KIND_SLOTS;
        tensors.insert("kind.weight".to_string(), vec![0.01; hidden * kind_count]);
        tensors.insert("kind.bias".to_string(), vec![0.0; kind_count]);

        // candidate projection: candidate_token → hidden
        let raw_input = 4 * card_emb + ai_core::ACTION_FEATURE_DIM;
        let candidate_token = raw_input + hidden;
        tensors.insert(
            "cand.0.weight".to_string(),
            vec![0.01; hidden * candidate_token],
        );
        tensors.insert("cand.0.bias".to_string(), vec![0.0; hidden]);

        // attention Q/K/V/O: hidden × hidden
        tensors.insert("attn.q.weight".to_string(), vec![0.01; hidden * hidden]);
        tensors.insert("attn.q.bias".to_string(), vec![0.0; hidden]);
        tensors.insert("attn.k.weight".to_string(), vec![0.01; hidden * hidden]);
        tensors.insert("attn.k.bias".to_string(), vec![0.0; hidden]);
        tensors.insert("attn.v.weight".to_string(), vec![0.01; hidden * hidden]);
        tensors.insert("attn.v.bias".to_string(), vec![0.0; hidden]);
        tensors.insert("attn.o.weight".to_string(), vec![0.01; hidden * hidden]);
        tensors.insert("attn.o.bias".to_string(), vec![0.0; hidden]);

        // attention layer norm
        tensors.insert("attn.ln.weight".to_string(), vec![1.0; hidden]);
        tensors.insert("attn.ln.bias".to_string(), vec![0.0; hidden]);

        // group head: hidden → hidden → 1 (两层，输入是投影后的 hidden)
        tensors.insert("group.0.weight".to_string(), vec![0.01; hidden * hidden]);
        tensors.insert("group.0.bias".to_string(), vec![0.0; hidden]);
        tensors.insert("group.1.weight".to_string(), vec![0.01; hidden]);
        tensors.insert("group.1.bias".to_string(), vec![0.0]);

        // hero head: (card_emb + hidden) → hidden → 1 (两层)
        let hero_input = card_emb + hidden;
        tensors.insert(
            "hero_head.0.weight".to_string(),
            vec![0.01; hero_input * hidden],
        );
        tensors.insert("hero_head.0.bias".to_string(), vec![0.0; hidden]);
        tensors.insert("hero_head.1.weight".to_string(), vec![0.01; hidden]);
        tensors.insert("hero_head.1.bias".to_string(), vec![0.0]);

        // embeddings
        tensors.insert("card.emb".to_string(), vec![0.01; 100 * card_emb]);
        tensors.insert("hero.emb".to_string(), vec![0.01; 20 * card_emb]);
        tensors.insert("skill.emb".to_string(), vec![0.01; 50 * card_emb]);

        Weights {
            tensors,
            card_count: 100,
            hero_count: 20,
            skill_count: 50,
        }
    }

    #[test]
    fn batch_matches_single() {
        // 验证批量推理与单样本推理结果一致
        let weights = minimal_weights();
        let cfg = ModelConfig {
            obs_dim: ai_core::OBS_DIM,
            card_emb: 8,
            hidden: 16,
            layers: 1,
        };

        let obs1 = Observation::default();
        let obs2 = Observation::default();
        // 使用实际的 ActionFeatures 构造函数
        let action = ai_core::Action::End;
        let features1 = vec![ActionFeatures::of(&action)];
        let features2 = vec![ActionFeatures::of(&action)];

        // 单样本推理
        let (logits1_single, value1_single) = forward(&weights, &cfg, &obs1, &features1).unwrap();
        let (logits2_single, value2_single) = forward(&weights, &cfg, &obs2, &features2).unwrap();

        // 批量推理
        let decisions = vec![
            DecisionInput {
                obs: obs1,
                features: features1,
            },
            DecisionInput {
                obs: obs2,
                features: features2,
            },
        ];
        let batch_outputs = forward_batch(&weights, &cfg, &decisions).unwrap();

        // 验证结果一致
        assert_eq!(batch_outputs.len(), 2);
        assert_eq!(batch_outputs[0].logits, logits1_single);
        assert_eq!(batch_outputs[0].value, value1_single);
        assert_eq!(batch_outputs[1].logits, logits2_single);
        assert_eq!(batch_outputs[1].value, value2_single);
    }
}
