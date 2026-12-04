//! 纯 Rust 权重初始化：按 `ModelConfig` 生成完整张量集合。
//!
//! Python worker 只接受与自身模型张量集合完全一致的 `init.safetensors`，
//! 因此 Rust 侧必须能独立造出一份完整权重（而不是等 Python 随机初始化）。
//! 张量名与形状与 `ai-model` 的推理布局一致，生成过程只依赖种子。

use ai_core::{ACTION_KIND_SLOTS, OBS_DIM};
use ai_model::{ModelConfig, Weights};

/// 32 位线性同余生成器：只用于可复现初始化。
struct Lcg {
    state: u64,
}

impl Lcg {
    fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.state
    }

    /// `[0, 1)` 均匀分布。
    fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / 16_777_216.0
    }

    fn fill(&mut self, len: usize, bound: f32) -> Vec<f32> {
        (0..len)
            .map(|_| (self.unit() * 2.0 - 1.0) * bound)
            .collect()
    }
}

/// 按 `ModelConfig` 与目录计数生成一份完整、可复现的初始权重。
///
/// 每个张量在 `(-1/√fan_in, 1/√fan_in)` 上均匀取值（`fan_in` 为最后一维），
/// 与旧训练栈的种子初始化口径一致；嵌入表行数直接来自目录计数。
pub fn seeded_weights(
    cfg: &ModelConfig,
    card_count: usize,
    hero_count: usize,
    skill_count: usize,
    seed: u64,
) -> Weights {
    assert_eq!(cfg.obs_dim, OBS_DIM, "观测宽度必须与 ai-core 一致");
    let mut rng = Lcg::new(seed);
    let hidden = cfg.hidden;
    let mut weights = Weights {
        tensors: Default::default(),
        card_count,
        hero_count,
        skill_count,
    };

    let bound = |fan_in: usize| 1.0 / (fan_in.max(1) as f32).sqrt();
    weights.set(
        "card.emb",
        rng.fill(card_count * cfg.card_emb, bound(cfg.card_emb)),
    );
    weights.set(
        "hero.emb",
        rng.fill(hero_count * cfg.card_emb, bound(cfg.card_emb)),
    );
    weights.set(
        "skill.emb",
        rng.fill(skill_count * cfg.card_emb, bound(cfg.card_emb)),
    );

    let mut input = cfg.obs_dim;
    for layer in 0..cfg.layers {
        weights.set(
            &format!("trunk.{layer}.weight"),
            rng.fill(hidden * input, bound(input)),
        );
        weights.set(
            &format!("trunk.{layer}.bias"),
            rng.fill(hidden, bound(input)),
        );
        weights.set(
            &format!("trunk_norm.{layer}.weight"),
            rng.fill(hidden, bound(hidden)),
        );
        weights.set(
            &format!("trunk_norm.{layer}.bias"),
            rng.fill(hidden, bound(hidden)),
        );
        input = hidden;
    }

    let token = cfg.candidate_token();
    weights.set("cand.0.weight", rng.fill(hidden * token, bound(token)));
    weights.set("cand.0.bias", rng.fill(hidden, bound(token)));

    for name in ["q", "k", "v", "o"] {
        weights.set(
            &format!("attn.{name}.weight"),
            rng.fill(hidden * hidden, bound(hidden)),
        );
        weights.set(
            &format!("attn.{name}.bias"),
            rng.fill(hidden, bound(hidden)),
        );
    }
    weights.set("attn.ln.weight", rng.fill(hidden, bound(hidden)));
    weights.set("attn.ln.bias", rng.fill(hidden, bound(hidden)));

    weights.set(
        "kind.weight",
        rng.fill(ACTION_KIND_SLOTS * hidden, bound(hidden)),
    );
    weights.set("kind.bias", rng.fill(ACTION_KIND_SLOTS, bound(hidden)));

    weights.set("group.0.weight", rng.fill(hidden * hidden, bound(hidden)));
    weights.set("group.0.bias", rng.fill(hidden, bound(hidden)));
    weights.set("group.1.weight", rng.fill(hidden, bound(hidden)));
    weights.set("group.1.bias", rng.fill(1, bound(hidden)));

    weights.set("value.0.weight", rng.fill(hidden * hidden, bound(hidden)));
    weights.set("value.0.bias", rng.fill(hidden, bound(hidden)));
    weights.set("value.1.weight", rng.fill(hidden, bound(hidden)));
    weights.set("value.1.bias", rng.fill(1, bound(hidden)));

    let hero_inner = cfg.card_emb + hidden;
    weights.set(
        "hero_head.0.weight",
        rng.fill(hidden * hero_inner, bound(hero_inner)),
    );
    weights.set("hero_head.0.bias", rng.fill(hidden, bound(hero_inner)));
    weights.set("hero_head.1.weight", rng.fill(hidden, bound(hidden)));
    weights.set("hero_head.1.bias", rng.fill(1, bound(hidden)));

    weights
}

/// 热启动复制失败：不允许静默半初始化。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyError {
    /// 同名张量长度不一致；通常是棋盘估值来自不同目录或模型宽度。
    Shape {
        /// 张量名。
        name: String,
        /// 目标模型要求的长度。
        expected: usize,
        /// 源权重的长度。
        found: usize,
    },
    /// 源权重与目标没有任何同名张量，热启动不会产生任何效果。
    Empty,
}

impl std::fmt::Display for CopyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Shape {
                name,
                expected,
                found,
            } => write!(
                formatter,
                "张量 {name} 长度 {found} 与目标模型 {expected} 不符：棋盘估值权重可能来自不同的目录或模型宽度"
            ),
            Self::Empty => write!(
                formatter,
                "源权重与目标没有任何同名张量，热启动未复制任何参数"
            ),
        }
    }
}

impl std::error::Error for CopyError {}

/// 把 `source` 中与 `target` 同名的张量复制过去；返回复制的张量数。
///
/// 只用于单座位构筑从棋盘估值热启动这类「有则覆盖」的场景：目标里不存在的名字跳过，
/// 同名但长度不符立即报错，避免主干/价值头照常复制、嵌入表静默跳过导致半随机
/// 初始化；一个张量都没复制时同样报错，说明热启动实际无效。先整体校验再复制，
/// 出错时目标保持原样。
pub fn copy_matching(target: &mut Weights, source: &Weights) -> Result<usize, CopyError> {
    let mut copied = 0;
    for (name, values) in &source.tensors {
        let Some(existing) = target.tensors.get(name) else {
            continue;
        };
        if existing.len() != values.len() {
            return Err(CopyError::Shape {
                name: name.clone(),
                expected: existing.len(),
                found: values.len(),
            });
        }
        copied += 1;
    }
    if copied == 0 {
        return Err(CopyError::Empty);
    }
    for (name, values) in &source.tensors {
        if target.tensors.contains_key(name) {
            target.tensors.insert(name.clone(), values.clone());
        }
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn weights(tensors: &[(&str, usize)]) -> Weights {
        Weights {
            tensors: tensors
                .iter()
                .map(|(name, len)| ((*name).to_string(), vec![0.0; *len]))
                .collect::<BTreeMap<_, _>>(),
            card_count: 1,
            hero_count: 1,
            skill_count: 1,
        }
    }

    /// 同名等长复制，目标独有的名字跳过；返回值就是复制数。
    #[test]
    fn copies_matching_names_and_skips_target_only_names() {
        let mut target = weights(&[("trunk.0.weight", 4), ("value.0.bias", 1)]);
        let source = weights(&[("trunk.0.weight", 4), ("card.emb", 3)]);
        let copied = copy_matching(&mut target, &source).expect("应复制成功");
        assert_eq!(copied, 1);
        assert_eq!(target.tensors["trunk.0.weight"], vec![0.0; 4]);
        assert!(
            !target.tensors.contains_key("card.emb"),
            "目标没有的名字应跳过"
        );
    }

    /// 同名但长度不同必须报错，且目标保持原样（不允许半初始化）。
    #[test]
    fn rejects_same_name_with_different_length() {
        let mut target = weights(&[("card.emb", 4)]);
        let source = weights(&[("card.emb", 6)]);
        let error = copy_matching(&mut target, &source).expect_err("长度不符必须报错");
        assert_eq!(
            error,
            CopyError::Shape {
                name: "card.emb".to_string(),
                expected: 4,
                found: 6,
            }
        );
        assert_eq!(
            target.tensors["card.emb"],
            vec![0.0; 4],
            "失败时目标不得被改写"
        );
    }

    /// 没有任何同名张量说明热启动实际无效，必须报错而不是静默返回 0。
    #[test]
    fn rejects_empty_overlap() {
        let mut target = weights(&[("trunk.0.weight", 4)]);
        let source = weights(&[("card.emb", 3)]);
        let error = copy_matching(&mut target, &source).expect_err("零复制必须报错");
        assert_eq!(error, CopyError::Empty);
    }
}
