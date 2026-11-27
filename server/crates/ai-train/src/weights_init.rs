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

/// 把 `source` 中与 `target` 同名且等长的张量复制过去；返回复制的张量数。
///
/// 只用于 C1 从 C0 热启动这类「有则覆盖、无则跳过」的场景；严格装载用
/// `train_c2::load_actor` / `load_critic`。
pub fn copy_matching(target: &mut Weights, source: &Weights) -> usize {
    let mut copied = 0;
    for (name, values) in &source.tensors {
        if let Some(existing) = target.tensors.get(name)
            && existing.len() == values.len()
        {
            target.tensors.insert(name.clone(), values.clone());
            copied += 1;
        }
    }
    copied
}
