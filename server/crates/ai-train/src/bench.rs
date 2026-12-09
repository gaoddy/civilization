//! `ai-train bench`：固定夹具上的编码 / 前向 / 候选构造微基准。
//!
//! 只做计时，不改任何生产路径。夹具与 `ai-core` 的 `encoding.rs` 同思路：
//! 用真实卡表开一局 8 人对局，取座位 0 的第一回合招募视图。
//!
//! 四个数字的定义：
//! - `encode_us`：`Encoder::encode(&SeatView, &History)` 一次调用的平均耗时；
//!   观测向量化 `Observation::to_vec()` 单独计，诊断走 stderr。
//! - `forward_us`：`ai_model::forward_scored` 的完整前向（含内部每轮新建的
//!   候选 token 缓冲、`to_vec`、主干、自注意力与动作头）。
//! - `forward_reuse_us`：候选 token 的全量构造（嵌入 + 数值特征 + 主干拼装，
//!   再做 `cand.0` 批量投影 + ReLU）写进预分配输入/输出缓冲的平均耗时。投影是
//!   本地标量实现（不改 `ai-model`、不新增依赖），与生产 sgemm 的归约顺序不同，
//!   因此只表示「候选构造」的量级，不能与 `forward_us` 直接相减。
//! - `candidates`：前向使用的候选数量。
//!
//! 计时一律用 `std::time::Instant`，每项先预热 [`WARMUP`] 次。

use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;

use ai_core::{
    Action, ActionFeatures, CardFacts, CardIndex, Encoder, History, OBS_DIM, Observation,
};
use ai_model::{ModelConfig, Weights, forward_scored};
use rule_engine::data::Catalog;
use rule_engine::engine::Engine;
use rule_engine::legal::legal_actions;
use rule_engine::playstyles;
use rule_engine::state::{GameState, Seat};
use rule_engine::view::{SeatView, view};
use serde::Serialize;

/// 前向固定使用的候选数：与简报一致，取前 7 个合法动作；不足时循环补齐。
const CANDIDATES: usize = 7;
/// 每个测量项的最少预热次数。
const WARMUP: usize = 100;

/// 小模型宽度：`hidden` 必须能被 `ai_model::ATTN_HEADS` 整除。
const HIDDEN: usize = 32;
const CARD_EMB: usize = 8;
const LAYERS: usize = 2;

/// 微基准结果；序列化成一行 JSON。
#[derive(Serialize)]
pub struct BenchOutput {
    pub encode_us: f64,
    pub forward_us: f64,
    pub forward_reuse_us: f64,
    pub candidates: usize,
}

/// 固定夹具：开局后的座位 0 观测、候选动作特征与一份小模型权重。
struct Fixture {
    seat_view: SeatView,
    history: History,
    obs: Observation,
    features: Vec<ActionFeatures>,
    weights: Weights,
    cfg: ModelConfig,
    encoder: Encoder,
}

pub fn run(iters: usize) -> Result<BenchOutput, String> {
    if iters == 0 {
        return Err("--iters 必须大于 0".to_string());
    }
    let Fixture {
        seat_view,
        history,
        obs,
        features,
        weights,
        cfg,
        encoder,
    } = fixture()?;

    let encode_us = measure(iters, || {
        black_box(encoder.encode(&seat_view, &history));
    });
    let to_vec_us = measure(iters, || {
        black_box(obs.to_vec());
    });
    let forward_us = measure(iters, || {
        black_box(forward_scored(&weights, &cfg, &obs, &features).expect("前向"));
    });

    // 候选 token 全量构造复用预分配缓冲：主干只需算一次，输入/输出缓冲一次给足。
    let trunk = trunk(&weights, &cfg, &obs);
    let inner = cfg.candidate_token();
    let mut inputs = Vec::with_capacity(features.len() * inner);
    let mut tokens = Vec::with_capacity(features.len() * HIDDEN);
    let forward_reuse_us = measure(iters, || {
        build_candidate_tokens(
            &weights,
            &cfg,
            &obs,
            &features,
            &trunk,
            &mut inputs,
            &mut tokens,
        );
        black_box(tokens.as_slice());
    });

    eprintln!(
        "bench：iters={iters}，候选={}，obs_dim={OBS_DIM}，hidden={HIDDEN}，emb={CARD_EMB}，layers={LAYERS}，to_vec={to_vec_us:.3}us；forward_reuse 含拼装+cand.0 标量投影+ReLU，不含主干/注意力/动作头，不能与 forward_us 直接相减",
        features.len()
    );

    Ok(BenchOutput {
        encode_us,
        forward_us,
        forward_reuse_us,
        candidates: features.len(),
    })
}

/// 每项先预热 `WARMUP` 次，再连续跑 `iters` 次取单次平均微秒。
fn measure(iters: usize, mut f: impl FnMut()) -> f64 {
    for _ in 0..WARMUP {
        f();
    }
    let start = Instant::now();
    for _ in 0..iters {
        f();
    }
    start.elapsed().as_secs_f64() * 1e6 / iters as f64
}

fn fixture() -> Result<Fixture, String> {
    let catalog = catalog();
    let index = CardIndex::build(&catalog);
    let facts = CardFacts::build(&catalog);
    let (engine, mut state) = Engine::new(catalog.clone(), [7; 32], playstyles::draw(7));
    let heroes: BTreeMap<Seat, String> = catalog
        .heroes
        .values()
        .take(8)
        .enumerate()
        .map(|(seat, hero)| (seat as Seat, hero.id.clone()))
        .collect();
    engine
        .start_game(&mut state, &heroes)
        .map_err(|error| format!("开局失败：{error}"))?;

    let seat_view = view(&engine, &state, 0).ok_or("座位 0 视图不存在")?;
    let history = History::new();
    let encoder = Encoder::new(index.clone(), facts.clone());
    let obs = encoder.encode(&seat_view, &history);
    let features = candidate_features(&engine, &state, &index, &facts);

    let cfg = ModelConfig {
        obs_dim: OBS_DIM,
        card_emb: CARD_EMB,
        hidden: HIDDEN,
        layers: LAYERS,
    };
    let weights = sample_weights(&index);

    Ok(Fixture {
        seat_view,
        history,
        obs,
        features,
        weights,
        cfg,
        encoder,
    })
}

/// 座位 0 的前 [`CANDIDATES`] 个合法动作特征；不足时循环补齐，保证固定批量。
fn candidate_features(
    engine: &Engine,
    state: &GameState,
    index: &CardIndex,
    facts: &CardFacts,
) -> Vec<ActionFeatures> {
    let actions: Vec<Action> = legal_actions(engine, state, 0)
        .iter()
        .filter_map(Action::from_intent)
        .take(CANDIDATES)
        .collect();
    let real: Vec<ActionFeatures> = actions
        .iter()
        .map(|action| ActionFeatures::from_action(action, state, 0, index, engine, facts))
        .collect();
    if real.is_empty() {
        return real;
    }
    let mut features = real.clone();
    while features.len() < CANDIDATES {
        let position = features.len() % real.len();
        features.push(real[position]);
    }
    features
}

/// 以目录索引的条目数建一份确定性的小模型权重。
///
/// 值域按 `1/√fan_in` 缩放，保证前向输出有限；`rng` 只用于生成，不依赖外部依赖。
fn sample_weights(index: &CardIndex) -> Weights {
    let (cards, heroes, skills) = (index.card_count(), index.hero_count(), index.skill_count());
    let inner = 4 * CARD_EMB + ai_core::ACTION_FEATURE_DIM + HIDDEN;
    let mut weights = Weights {
        card_count: cards,
        hero_count: heroes,
        skill_count: skills,
        ..Weights::default()
    };
    let mut rng = 0x9e37_79b9_7f4a_7c15u64;
    let mut set = |weights: &mut Weights, name: &str, len: usize, fan_in: usize| {
        set_tensor(weights, &mut rng, name, len, fan_in);
    };

    set(&mut weights, "card.emb", cards * CARD_EMB, CARD_EMB);
    set(&mut weights, "hero.emb", heroes * CARD_EMB, CARD_EMB);
    set(&mut weights, "skill.emb", skills * CARD_EMB, CARD_EMB);

    set(&mut weights, "trunk.0.weight", HIDDEN * OBS_DIM, OBS_DIM);
    set(&mut weights, "trunk.0.bias", HIDDEN, OBS_DIM);
    for layer in 1..LAYERS {
        set(
            &mut weights,
            &format!("trunk.{layer}.weight"),
            HIDDEN * HIDDEN,
            HIDDEN,
        );
        set(&mut weights, &format!("trunk.{layer}.bias"), HIDDEN, HIDDEN);
    }
    for layer in 0..LAYERS {
        set(
            &mut weights,
            &format!("trunk_norm.{layer}.weight"),
            HIDDEN,
            1,
        );
        set(&mut weights, &format!("trunk_norm.{layer}.bias"), HIDDEN, 1);
    }

    set(&mut weights, "value.0.weight", HIDDEN * HIDDEN, HIDDEN);
    set(&mut weights, "value.0.bias", HIDDEN, HIDDEN);
    set(&mut weights, "value.1.weight", HIDDEN, HIDDEN);
    set(&mut weights, "value.1.bias", 1, HIDDEN);

    set(&mut weights, "cand.0.weight", HIDDEN * inner, inner);
    set(&mut weights, "cand.0.bias", HIDDEN, inner);

    for name in ["attn.q", "attn.k", "attn.v", "attn.o"] {
        set(
            &mut weights,
            &format!("{name}.weight"),
            HIDDEN * HIDDEN,
            HIDDEN,
        );
        set(&mut weights, &format!("{name}.bias"), HIDDEN, HIDDEN);
    }
    set(&mut weights, "attn.ln.weight", HIDDEN, 1);
    set(&mut weights, "attn.ln.bias", HIDDEN, 1);

    let kinds = ai_core::ACTION_KIND_SLOTS;
    set(&mut weights, "kind.weight", kinds * HIDDEN, HIDDEN);
    set(&mut weights, "kind.bias", kinds, HIDDEN);

    set(&mut weights, "group.0.weight", HIDDEN * HIDDEN, HIDDEN);
    set(&mut weights, "group.0.bias", HIDDEN, HIDDEN);
    set(&mut weights, "group.1.weight", HIDDEN, HIDDEN);
    set(&mut weights, "group.1.bias", 1, HIDDEN);

    let hero_inner = CARD_EMB + HIDDEN;
    set(
        &mut weights,
        "hero_head.0.weight",
        HIDDEN * hero_inner,
        hero_inner,
    );
    set(&mut weights, "hero_head.0.bias", HIDDEN, HIDDEN);
    set(&mut weights, "hero_head.1.weight", HIDDEN, HIDDEN);
    set(&mut weights, "hero_head.1.bias", 1, HIDDEN);

    weights
}

fn set_tensor(weights: &mut Weights, rng: &mut u64, name: &str, len: usize, fan_in: usize) {
    let bound = 1.0 / (fan_in.max(1) as f32).sqrt();
    let data: Vec<f32> = (0..len)
        .map(|_| {
            *rng = (*rng)
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let unit = ((*rng >> 40) as f32) / ((1u64 << 24) as f32);
            (unit * 2.0 - 1.0) * bound
        })
        .collect();
    weights.set(name, data);
}

/// 与 `ai_model` 的主干同义：`layers` 个「线性 + LayerNorm + ReLU」，只为候选构造提供输入。
fn trunk(weights: &Weights, cfg: &ModelConfig, obs: &Observation) -> Vec<f32> {
    let mut current = obs.to_vec();
    let mut width = cfg.obs_dim;
    for layer in 0..cfg.layers {
        let weight = weights
            .get(&format!("trunk.{layer}.weight"))
            .expect("主干权重");
        let bias = weights
            .get(&format!("trunk.{layer}.bias"))
            .expect("主干偏置");
        let mut next = Vec::with_capacity(cfg.hidden);
        for (row, bias) in bias.iter().enumerate().take(cfg.hidden) {
            let start = row * width;
            let sum: f32 = weight[start..start + width]
                .iter()
                .zip(&current)
                .map(|(weight, value)| weight * value)
                .sum();
            next.push(sum + bias);
        }
        let gamma = weights
            .get(&format!("trunk_norm.{layer}.weight"))
            .expect("主干归一化缩放");
        let beta = weights
            .get(&format!("trunk_norm.{layer}.bias"))
            .expect("主干归一化偏置");
        let count = next.len() as f32;
        let mean = next.iter().sum::<f32>() / count;
        let variance = next.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / count;
        let scale = 1.0 / (variance + 1e-5).sqrt();
        current = next
            .iter()
            .enumerate()
            .map(|(index, v)| ((v - mean) * scale * gamma[index] + beta[index]).max(0.0))
            .collect();
        width = cfg.hidden;
    }
    current
}

/// 候选 token 的全量构造，写入预分配的输入与输出缓冲。
///
/// 顺序与 `ai_model::candidate_tokens` 一致：先把「卡 / 英雄 / 技能 / 目标卡
/// 四路嵌入 + 数值特征 + 主干」拼成行主序输入矩阵，再用 `cand.0` 做批量投影
/// 并逐元素 ReLU。投影为本地标量实现，与生产 sgemm 的归约顺序不同。
fn build_candidate_tokens(
    weights: &Weights,
    cfg: &ModelConfig,
    obs: &Observation,
    features: &[ActionFeatures],
    trunk: &[f32],
    inputs: &mut Vec<f32>,
    tokens: &mut Vec<f32>,
) {
    fill_candidate_inputs(weights, cfg, obs, features, trunk, inputs);
    project_candidates(weights, cfg, inputs, tokens);
}

/// 把候选 token 的输入行写进已分配的缓冲，顺序与 `candidate_tokens` 一致：
/// 卡 / 英雄 / 技能 / 目标卡四路嵌入 + 数值特征 + 主干。
fn fill_candidate_inputs(
    weights: &Weights,
    cfg: &ModelConfig,
    obs: &Observation,
    features: &[ActionFeatures],
    trunk: &[f32],
    buffer: &mut Vec<f32>,
) {
    let card_table = weights.get("card.emb").expect("卡嵌入");
    let hero_table = weights.get("hero.emb").expect("英雄嵌入");
    let skill_table = weights.get("skill.emb").expect("技能嵌入");
    let emb = cfg.card_emb;

    buffer.clear();
    for feature in features {
        let hero = if feature.hero >= 0 {
            feature.hero
        } else {
            obs.hero
        };
        push_embedding(buffer, card_table, emb, feature.card);
        push_embedding(buffer, hero_table, emb, hero);
        push_embedding(buffer, skill_table, emb, feature.skill);
        push_embedding(buffer, card_table, emb, feature.target_card);
        buffer.extend_from_slice(&feature.values);
        buffer.extend_from_slice(trunk);
    }
}

/// `cand.0` 的批量投影 + ReLU，结果写进预分配输出缓冲。
///
/// 与 `ai_model::candidate_tokens` 的 `matmul_rows` 同义：
/// `token[i][j] = ReLU(Σ_k input[i][k] · weight[j][k] + bias[j])`。
fn project_candidates(weights: &Weights, cfg: &ModelConfig, inputs: &[f32], tokens: &mut Vec<f32>) {
    let weight = weights.get("cand.0.weight").expect("候选投影权重");
    let bias = weights.get("cand.0.bias").expect("候选投影偏置");
    let hidden = cfg.hidden;
    let inner = cfg.candidate_token();

    tokens.clear();
    for input in inputs.chunks_exact(inner) {
        for (row, bias) in bias.iter().enumerate().take(hidden) {
            let start = row * inner;
            let sum: f32 = weight[start..start + inner]
                .iter()
                .zip(input)
                .map(|(weight, value)| weight * value)
                .sum();
            tokens.push((sum + bias).max(0.0));
        }
    }
}

/// 追加一行嵌入；索引为负时写零向量，与 `ai_model::embedding` 一致。
fn push_embedding(buffer: &mut Vec<f32>, table: &[f32], dim: usize, index: i32) {
    if index < 0 {
        buffer.resize(buffer.len() + dim, 0.0);
        return;
    }
    let start = index as usize * dim;
    buffer.extend_from_slice(&table[start..start + dim]);
}

fn catalog() -> Catalog {
    Catalog::from_json(
        include_str!("../../../data/current/cards.json"),
        include_str!("../../../data/current/heroes.json"),
        include_str!("../../../data/current/skills.json"),
        include_str!("../../../data/current/config.json"),
        include_str!("../../../data/current/taxonomy.json"),
    )
    .expect("卡表")
}
