//! 离线 golden 夹具：固定权重、观测与候选，供 Rust/Python 前向数值对照。
//!
//! `golden-export` 写出三个文件：
//!
//! - `fixture.safetensors`：`ai_model::Weights::save` 写出的 37 个张量与
//!   schema/weights 版本 metadata；
//! - `fixture.json`：`cfg`、扁平观测 `obs`、结构化观测 `observation`、
//!   通用批次的二维候选特征 `features`、四路嵌入索引（`cards`/`heroes`/
//!   `skills`/`targets`）与 `kinds`；另有 `hero` 嵌套批次（全 `kind=14`），
//!   复用同一 `obs`，字段同上。Python 只读扁平形态，Rust 测试用结构化形态
//!   还原 `Observation` 并断言两者一致；
//! - `expected.json`：Rust 前向结果（`producer = "rust"`）；由
//!   `train/gen_golden.py` 用 MLX 重算后覆盖，并写 `producer = "mlx"`。
//!
//! 所有数值来自固定种子的线性同余生成器，不读时钟、不依赖环境与随机源：
//! `fixture.json` 逐字节一致，`fixture.safetensors` 的 37 个张量逐位一致。
//! 后者的 metadata 键顺序由 `Weights::save` 内部的 HashMap 决定，跨进程可能
//! 不同，但加载后的权重完全相同。

use std::fs;
use std::path::Path;

use ai_core::features::is_hero_choice_batch;
use ai_core::{Ability, Action, ActionFeatures, HeroPower, Observation, Slot};
use ai_model::{ModelConfig, Weights, forward_scored};
use serde::Serialize;

/// 夹具权重文件名。
pub const FIXTURE_WEIGHTS: &str = "fixture.safetensors";
/// 夹具输入文件名。
pub const FIXTURE_JSON: &str = "fixture.json";
/// 期望值文件名。
pub const EXPECTED_JSON: &str = "expected.json";

/// 夹具卡牌嵌入表条目数。
pub const CARD_COUNT: usize = 40;
/// 夹具英雄嵌入表条目数。
pub const HERO_COUNT: usize = 20;
/// 夹具技能嵌入表条目数。
pub const SKILL_COUNT: usize = 12;

/// 夹具网络结构：两层主干、32 宽、8 维嵌入；观测宽度取 `ai_core::OBS_DIM`。
pub fn fixture_config() -> ModelConfig {
    ModelConfig {
        obs_dim: ai_core::OBS_DIM,
        card_emb: 8,
        hidden: 32,
        layers: 2,
    }
}

/// 线性同余生成器：32 位状态、高 24 位映射到 `[0, 1)`。
///
/// 只用于夹具造数，不进入生产路径；24 位尾数能被 f32 精确表示，
/// 因此同一个种子在任何平台上生成的值完全一致。
struct Lcg {
    state: u32,
}

impl Lcg {
    fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    fn next_u32(&mut self) -> u32 {
        self.state = self
            .state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.state
    }

    /// `[0, 1)` 均匀分布。
    fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }

    /// `(-scale, scale)` 均匀分布。
    fn symmetric(&mut self, scale: f32) -> f32 {
        (self.unit() * 2.0 - 1.0) * scale
    }

    fn fill(&mut self, len: usize, scale: f32) -> Vec<f32> {
        (0..len).map(|_| self.symmetric(scale)).collect()
    }
}

/// 用线性同余生成器造一组可复现权重；张量名与形状取自模型配置。
pub fn fixture_weights(cfg: &ModelConfig) -> Weights {
    let mut lcg = Lcg::new(0x5eed_1a7e);
    let mut weights = Weights {
        tensors: Default::default(),
        card_count: CARD_COUNT,
        hero_count: HERO_COUNT,
        skill_count: SKILL_COUNT,
    };
    let hidden = cfg.hidden;
    let token = cfg.candidate_token();

    weights.set("card.emb", lcg.fill(CARD_COUNT * cfg.card_emb, 0.5));
    weights.set("hero.emb", lcg.fill(HERO_COUNT * cfg.card_emb, 0.5));
    weights.set("skill.emb", lcg.fill(SKILL_COUNT * cfg.card_emb, 0.5));

    let mut input = cfg.obs_dim;
    for layer in 0..cfg.layers {
        weights.set(
            &format!("trunk.{layer}.weight"),
            lcg.fill(hidden * input, 0.5),
        );
        weights.set(&format!("trunk.{layer}.bias"), lcg.fill(hidden, 0.1));
        // 主干层后的 LayerNorm：缩放围绕 1.0、偏置接近 0。按下标取确定值而不走 lcg，
        // 后面各张量的随机序列不受影响。
        let norm_scale: Vec<f32> = (0..hidden)
            .map(|index| 1.0 + ((index % 7) as f32 - 3.0) * 0.02)
            .collect();
        let norm_shift: Vec<f32> = (0..hidden)
            .map(|index| ((index % 5) as f32 - 2.0) * 0.01)
            .collect();
        weights.set(&format!("trunk_norm.{layer}.weight"), norm_scale);
        weights.set(&format!("trunk_norm.{layer}.bias"), norm_shift);
        input = hidden;
    }

    weights.set("cand.0.weight", lcg.fill(hidden * token, 0.5));
    weights.set("cand.0.bias", lcg.fill(hidden, 0.1));

    for name in ["q", "k", "v", "o"] {
        weights.set(
            &format!("attn.{name}.weight"),
            lcg.fill(hidden * hidden, 0.5),
        );
        weights.set(&format!("attn.{name}.bias"), lcg.fill(hidden, 0.1));
    }
    // 层归一化的缩放量围绕 1.0，偏置接近 0，避免夹具直接归零候选 token。
    let norm_weight: Vec<f32> = (0..hidden).map(|_| 1.0 + lcg.symmetric(0.1)).collect();
    weights.set("attn.ln.weight", norm_weight);
    weights.set("attn.ln.bias", lcg.fill(hidden, 0.05));

    weights.set(
        "kind.weight",
        lcg.fill(ai_core::ACTION_KIND_SLOTS * hidden, 0.5),
    );
    weights.set("kind.bias", lcg.fill(ai_core::ACTION_KIND_SLOTS, 0.1));

    weights.set("group.0.weight", lcg.fill(hidden * hidden, 0.5));
    weights.set("group.0.bias", lcg.fill(hidden, 0.1));
    weights.set("group.1.weight", lcg.fill(hidden, 0.5));
    weights.set("group.1.bias", lcg.fill(1, 0.1));

    weights.set("value.0.weight", lcg.fill(hidden * hidden, 0.5));
    weights.set("value.0.bias", lcg.fill(hidden, 0.1));
    weights.set("value.1.weight", lcg.fill(hidden, 0.5));
    weights.set("value.1.bias", lcg.fill(1, 0.1));

    let hero_inner = cfg.card_emb + hidden;
    weights.set("hero_head.0.weight", lcg.fill(hidden * hero_inner, 0.5));
    weights.set("hero_head.0.bias", lcg.fill(hidden, 0.1));
    weights.set("hero_head.1.weight", lcg.fill(hidden, 0.5));
    weights.set("hero_head.1.bias", lcg.fill(1, 0.1));

    weights
}

/// 固定观测与 7 个候选特征（覆盖买卖/站位/打牌/结束与英雄技能）。
///
/// `features[2].hero = -1`：候选自身不带英雄时回落到观测英雄（5），
/// 用来同时验证 Rust `hero_index` 与 Python `_resolve_heroes` 的编码约定
/// `obs[3] = (hero + 1) / 64`；其余候选显式带英雄（含与观测不同的 3、7）。
pub fn fixture_case() -> (Observation, Vec<ActionFeatures>) {
    let mut obs = Observation {
        seat: 2,
        turn: 7,
        phase: 1,
        hero: 5,
        playstyles: 0b101,
        hp: 30,
        gold: 6,
        era: 4,
        opponent_seat: 6,
        opponent_era_pressure: 0.25,
        opponent_board_pressure: -0.5,
        ..Observation::default()
    };
    obs.shop[0] = slot(3, 2.0, 3.0, false);
    obs.shop[1] = slot(4, 4.0, 5.0, true);
    obs.shop[2] = slot(5, 1.0, 1.0, false);
    obs.shop_buyable = [1.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    obs.hand[0] = slot(8, 0.0, 0.0, false);
    obs.hand[1] = slot(9, 0.0, 0.0, false);
    obs.hand[2] = slot(10, 0.0, 0.0, true);
    obs.hand[3] = slot(11, 0.0, 0.0, false);
    obs.board[0] = slot(21, 6.0, 7.0, false);
    obs.board[1] = slot(22, 3.0, 9.0, true);
    obs.board[2] = slot(23, 5.0, 2.0, false);
    obs.board_keywords[0][2] = 1.0;
    obs.board_keywords[1][5] = 1.0;
    obs.board_keyword_layers[1][0] = 0.333;
    obs.hero_powers[0] = HeroPower {
        skill: 4,
        uses: 0.5,
        can_use: 1.0,
    };
    obs.hero_power_count = 1;
    obs.board_abilities[0] = Ability {
        has: 1.0,
        skill: 6,
        uses: 1.0,
        can_use: 0.0,
    };
    obs.discover[0] = 15;
    obs.target_candidates = 3;
    for (index, player) in obs.players.iter_mut().enumerate() {
        player.alive = f32::from(u8::from(index < 6));
        player.hp = 40.0 - index as f32 * 5.0;
        player.era = 1.0 + (index % 4) as f32;
        player.board_count = (index % 5) as f32;
        player.hero = if index < 6 { index as i32 } else { -1 };
        player.rank = (index as f32 + 1.0) / 8.0;
        player.last_board[0] = 10 + index as i32;
        player.last_board[1] = 20 + index as i32;
    }

    let mut lcg = Lcg::new(0x5eed_ca5e);
    // (kind, card, target_card, skill, hero)
    let specs: [(u8, i32, i32, i32, i32); 7] = [
        (0, 7, -1, -1, 5),   // Buy
        (1, 9, -1, -1, 3),   // Sell
        (6, 11, -1, -1, -1), // Rearrange：英雄走观测回落
        (6, 12, -1, -1, 3),  // Rearrange
        (5, 13, 21, -1, 5),  // PlayCard：带目标
        (9, -1, -1, 4, 7),   // HeroPower
        (4, -1, -1, -1, 5),  // End
    ];
    let features = specs
        .iter()
        .map(|&(kind, card, target_card, skill, hero)| {
            let mut values = [0.0f32; ai_core::ACTION_FEATURE_DIM];
            values[usize::from(kind)] = 1.0;
            for value in &mut values[ai_core::ACTION_KIND_SLOTS..] {
                *value = lcg.symmetric(0.5);
            }
            ActionFeatures {
                kind,
                card,
                target_card,
                skill,
                hero,
                values,
            }
        })
        .collect();
    (obs, features)
}

/// 选英雄整批：全 `kind=14`，复用 [`fixture_case`] 的观测。
///
/// 英雄下标覆盖 0、与观测英雄 5 不同的显式值，以及最后的 `-1`：它走
/// `hero_index` 回落，验证 Rust 与 Python 在英雄头路径上的回落约定一致。
/// 数值特征用独立种子生成，通用批次的夹具数值不受影响。
pub fn fixture_hero_case() -> Vec<ActionFeatures> {
    let mut lcg = Lcg::new(0x5eed_4e70);
    // (hero, card, target_card, skill)：选英雄候选没有实体、目标与技能。
    let specs: [(i32, i32, i32, i32); 6] = [
        (0, -1, -1, -1),
        (2, -1, -1, -1),
        (5, -1, -1, -1),
        (7, -1, -1, -1),
        (11, -1, -1, -1),
        (-1, -1, -1, -1),
    ];
    let features: Vec<ActionFeatures> = specs
        .iter()
        .map(|&(hero, card, target_card, skill)| {
            let mut values = [0.0f32; ai_core::ACTION_FEATURE_DIM];
            values[usize::from(Action::PICK_HERO_KIND)] = 1.0;
            for value in &mut values[ai_core::ACTION_KIND_SLOTS..] {
                *value = lcg.symmetric(0.5);
            }
            ActionFeatures {
                kind: Action::PICK_HERO_KIND,
                card,
                target_card,
                skill,
                hero,
                values,
            }
        })
        .collect();
    debug_assert!(is_hero_choice_batch(&features));
    features
}

fn slot(card: i32, attack: f32, health: f32, golden: bool) -> Slot {
    Slot {
        card,
        attack,
        health,
        golden: f32::from(u8::from(golden)),
        valid: 1.0,
        ..Slot::default()
    }
}

/// `fixture.json` 的落盘形态，字段与 `ai-model/tests/golden.rs` 的解析结构一一对应。
#[derive(Serialize)]
struct FixtureJson<'a> {
    cfg: &'a ModelConfig,
    obs: Vec<f32>,
    observation: &'a Observation,
    features: Vec<Vec<f32>>,
    cards: Vec<i32>,
    heroes: Vec<i32>,
    skills: Vec<i32>,
    targets: Vec<i32>,
    kinds: Vec<u8>,
    /// 选英雄整批，复用同一观测；全部 `kind = 14`。
    hero: HeroBatchJson,
    notes: &'static str,
}

/// `fixture.json.hero`：选英雄批次的输入；字段含义与顶层同名批次一致。
#[derive(Serialize)]
struct HeroBatchJson {
    features: Vec<Vec<f32>>,
    cards: Vec<i32>,
    heroes: Vec<i32>,
    skills: Vec<i32>,
    targets: Vec<i32>,
    kinds: Vec<u8>,
}

/// `expected.json` 的落盘形态：`value` 是标量（裁决 R12）。
#[derive(Serialize)]
struct ExpectedJson {
    logits: Vec<f32>,
    kind_logits: Vec<f32>,
    group_logits: Vec<f32>,
    value: f32,
    /// 选英雄批次的英雄头输出。
    hero_logits: Vec<f32>,
    /// 来源标记：Rust 导出写 `"rust"`，`train/gen_golden.py` 覆盖为 `"mlx"`。
    producer: &'static str,
}

const NOTES: &str = "features[2].hero = -1 按 obs[3] = (hero + 1) / 64 回落到观测英雄 5；\
features[1]/[3] 显式使用英雄 3，features[5] 显式使用英雄 7。hero 批次全部 kind=14，\
heroes 最后一个 -1 同样回落到观测英雄 5；该批次共享顶层 obs。";

/// 生成夹具并写入 `out`：Rust 前向结果先写入 `expected.json`，
/// 随后由 `train/gen_golden.py` 用 MLX 重算覆盖。
pub fn export(out: &Path) -> Result<(), String> {
    let cfg = fixture_config();
    let weights = fixture_weights(&cfg);
    let (obs, features) = fixture_case();
    let scores = forward_scored(&weights, &cfg, &obs, &features)
        .map_err(|error| format!("前向失败：{error}"))?;

    // 选英雄整批必须命中独立头：`kind_logits`/`group_logits` 为空、`logits`
    // 由 `hero_head.*` 产出。这里显式校验，避免夹具退化后静默走通用头。
    let hero_features = fixture_hero_case();
    let hero_scores = forward_scored(&weights, &cfg, &obs, &hero_features)
        .map_err(|error| format!("选英雄前向失败：{error}"))?;
    if !is_hero_choice_batch(&hero_features)
        || !hero_scores.kind_logits.is_empty()
        || !hero_scores.group_logits.is_empty()
    {
        return Err("选英雄批次未命中英雄头".to_string());
    }

    fs::create_dir_all(out).map_err(|error| format!("创建目录失败：{error}"))?;
    weights
        .save(&out.join(FIXTURE_WEIGHTS))
        .map_err(|error| format!("写入权重失败：{error}"))?;

    let fixture = FixtureJson {
        cfg: &cfg,
        obs: obs.to_vec(),
        observation: &obs,
        features: features
            .iter()
            .map(|feature| feature.values.to_vec())
            .collect(),
        cards: features.iter().map(|feature| feature.card).collect(),
        heroes: features.iter().map(|feature| feature.hero).collect(),
        skills: features.iter().map(|feature| feature.skill).collect(),
        targets: features.iter().map(|feature| feature.target_card).collect(),
        kinds: features.iter().map(|feature| feature.kind).collect(),
        hero: HeroBatchJson {
            features: hero_features
                .iter()
                .map(|feature| feature.values.to_vec())
                .collect(),
            cards: hero_features.iter().map(|feature| feature.card).collect(),
            heroes: hero_features.iter().map(|feature| feature.hero).collect(),
            skills: hero_features.iter().map(|feature| feature.skill).collect(),
            targets: hero_features
                .iter()
                .map(|feature| feature.target_card)
                .collect(),
            kinds: hero_features.iter().map(|feature| feature.kind).collect(),
        },
        notes: NOTES,
    };
    fs::write(
        out.join(FIXTURE_JSON),
        serde_json::to_vec_pretty(&fixture).map_err(|error| format!("序列化失败：{error}"))?,
    )
    .map_err(|error| format!("写入 {FIXTURE_JSON} 失败：{error}"))?;

    let expected = ExpectedJson {
        logits: scores.logits,
        kind_logits: scores.kind_logits,
        group_logits: scores.group_logits,
        value: scores.value,
        hero_logits: hero_scores.logits,
        producer: "rust",
    };
    fs::write(
        out.join(EXPECTED_JSON),
        serde_json::to_vec_pretty(&expected).map_err(|error| format!("序列化失败：{error}"))?,
    )
    .map_err(|error| format!("写入 {EXPECTED_JSON} 失败：{error}"))?;

    println!(
        "写入 golden 夹具到 {}：{} 个通用候选 + {} 个选英雄候选，value {:.6}",
        out.display(),
        expected.logits.len(),
        expected.hero_logits.len(),
        expected.value
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 同一个种子重复生成必须逐位一致；权重布局与夹具配置互相对得上。
    #[test]
    fn fixture_weights_are_deterministic_and_shaped_by_config() {
        let cfg = fixture_config();
        let first = fixture_weights(&cfg);
        let second = fixture_weights(&cfg);
        assert_eq!(first, second);
        // 29 个固定张量 + 每个主干层的 trunk 与 trunk_norm 各 weight/bias 共 4 个。
        assert_eq!(first.tensors.len(), 29 + 4 * cfg.layers);
        let len = |name: &str| first.get(name).map(|data| data.len());
        assert_eq!(len("trunk.0.weight"), Some(cfg.hidden * cfg.obs_dim));
        assert_eq!(
            len("cand.0.weight"),
            Some(cfg.hidden * cfg.candidate_token())
        );
        assert_eq!(
            len("hero_head.0.weight"),
            Some(cfg.hidden * (cfg.card_emb + cfg.hidden))
        );
    }

    /// 夹具的扁平观测就是 `Observation::to_vec` 的输出，英雄编码符合 `(hero+1)/64`。
    #[test]
    fn fixture_observation_uses_the_shared_encoding() {
        let (obs, features) = fixture_case();
        let flat = obs.to_vec();
        assert_eq!(flat.len(), ai_core::OBS_DIM);
        assert_eq!(flat[3], (5.0 + 1.0) / 64.0);
        assert_eq!(features.len(), 7);
        assert_eq!(features[2].hero, -1);
        assert!(features.iter().all(|feature| {
            feature.values.len() == ai_core::ACTION_FEATURE_DIM
                && feature.values[usize::from(feature.kind)] == 1.0
        }));
    }

    /// 选英雄批次整批 `kind=14`，含显式英雄与 `-1` 回落，且可复现。
    #[test]
    fn fixture_hero_batch_is_pick_hero_and_deterministic() {
        let heroes = fixture_hero_case();
        assert_eq!(heroes, fixture_hero_case());
        assert_eq!(heroes.len(), 6);
        assert!(is_hero_choice_batch(&heroes));
        assert!(heroes.iter().all(|feature| {
            feature.kind == Action::PICK_HERO_KIND
                && feature.values[usize::from(Action::PICK_HERO_KIND)] == 1.0
                && feature.values.len() == ai_core::ACTION_FEATURE_DIM
        }));
        assert_eq!(heroes.last().map(|feature| feature.hero), Some(-1));
        assert!(
            heroes
                .iter()
                .any(|feature| feature.hero >= 0 && feature.hero != 5),
            "选英雄批次必须包含与观测英雄不同的显式英雄"
        );
    }
}
