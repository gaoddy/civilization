//! Rust 前向与 Python（MLX）前向的 golden 对照。
//!
//! `server/crates/ai-model/tests/golden/` 由 `ai-train golden-export` 生成，
//! `expected.json` 由 `train/gen_golden.py` 用 MLX 重算覆盖。本测试只读文件，
//! 不依赖 Python/MLX：`make ai-test` 在任何环境都能跑。
//!
//! 容差按实测最大误差写死（见 `RTOL`/`ATOL`），掉进更大的偏差说明两侧实现
//! 已经分叉，不要放宽门禁掩盖问题。

use std::path::Path;

use ai_core::features::is_hero_choice_batch;
use ai_core::{Action, ActionFeatures, OBS_DIM, Observation};
use ai_model::{ModelConfig, Weights, forward_scored};
use serde::Deserialize;

/// 相对容差。
///
/// 2026-11-27 实测（Rust release vs MLX GPU）：`logits` 2.7e-6、`kind_logits`
/// 1.0e-6、`group_logits` 2.7e-6、`hero_logits` 6.0e-7、`value` 4.1e-7，
/// 均远低于 `ATOL + RTOL·|want|`；`hero_logits` 与 `value` 直接用 `SCALAR_ATOL`，
/// 比组合容差更严。
const RTOL: f32 = 1e-4;
/// 数组的绝对容差。
const ATOL: f32 = 1e-5;
/// 标量输出的纯绝对容差：`value`（实测 4.1e-7）与 `hero_logits`（实测 6.0e-7）。
const SCALAR_ATOL: f32 = 1e-5;

/// `fixture.json` 的解析结构，字段与 `ai_train::golden::FixtureJson` 一一对应。
#[derive(Deserialize)]
struct Fixture {
    cfg: ModelConfig,
    /// 扁平观测：`observation.to_vec()` 的逐位副本，Python 直接读它。
    obs: Vec<f32>,
    /// 结构化观测：Rust 侧据此还原 `Observation`。
    observation: Observation,
    features: Vec<Vec<f32>>,
    cards: Vec<i32>,
    heroes: Vec<i32>,
    skills: Vec<i32>,
    targets: Vec<i32>,
    kinds: Vec<u8>,
    /// 选英雄整批，复用顶层 `obs`。
    hero: HeroBatch,
}

/// `fixture.json.hero`：选英雄批次的输入，字段与通用批次同名。
#[derive(Deserialize)]
struct HeroBatch {
    features: Vec<Vec<f32>>,
    cards: Vec<i32>,
    heroes: Vec<i32>,
    skills: Vec<i32>,
    targets: Vec<i32>,
    kinds: Vec<u8>,
}

impl Fixture {
    fn action_features(&self) -> Vec<ActionFeatures> {
        action_features(
            "通用批次",
            &self.cards,
            &self.heroes,
            &self.skills,
            &self.targets,
            &self.kinds,
            &self.features,
        )
    }
}

impl HeroBatch {
    fn action_features(&self) -> Vec<ActionFeatures> {
        action_features(
            "选英雄批次",
            &self.cards,
            &self.heroes,
            &self.skills,
            &self.targets,
            &self.kinds,
            &self.features,
        )
    }
}

/// 把平铺字段重组为 `ActionFeatures`，并校验各列长度与候选数一致。
fn action_features(
    label: &str,
    cards: &[i32],
    heroes: &[i32],
    skills: &[i32],
    targets: &[i32],
    kinds: &[u8],
    features: &[Vec<f32>],
) -> Vec<ActionFeatures> {
    let count = cards.len();
    for (name, len) in [
        ("heroes", heroes.len()),
        ("skills", skills.len()),
        ("targets", targets.len()),
        ("kinds", kinds.len()),
        ("features", features.len()),
    ] {
        assert_eq!(len, count, "夹具 {label} {name} 长度与候选数 {count} 不符");
    }
    cards
        .iter()
        .zip(heroes)
        .zip(skills)
        .zip(targets)
        .zip(kinds)
        .zip(features)
        .map(
            |(((((card, hero), skill), target_card), kind), values)| ActionFeatures {
                kind: *kind,
                card: *card,
                target_card: *target_card,
                skill: *skill,
                hero: *hero,
                values: values
                    .as_slice()
                    .try_into()
                    .expect("候选特征宽度应为 ACTION_FEATURE_DIM"),
            },
        )
        .collect()
}

/// `expected.json` 的解析结构：`value` 是标量（裁决 R12）。
#[derive(Deserialize)]
struct Expected {
    logits: Vec<f32>,
    kind_logits: Vec<f32>,
    group_logits: Vec<f32>,
    value: f32,
    hero_logits: Vec<f32>,
    /// 必须是 `"mlx"`：只跑 golden-export 会把 `"rust"` 写回来，测试即失败。
    producer: String,
}

fn read<T: for<'de> Deserialize<'de>>(dir: &Path, name: &str) -> T {
    let path = dir.join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("读取 {} 失败：{error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("解析 {} 失败：{error}", path.display()))
}

fn assert_close(what: &str, index: usize, got: f32, want: f32) {
    let difference = (got - want).abs();
    let tolerance = ATOL + RTOL * want.abs();
    assert!(
        got.is_finite() && want.is_finite(),
        "{what}[{index}] 含非有限值：got {got}, want {want}"
    );
    assert!(
        difference <= tolerance,
        "{what}[{index}] 超差：got {got}, want {want}，差 {difference} > 容差 {tolerance}"
    );
}

/// 纯绝对容差比较：用于 `value` 与 `hero_logits` 这类标量/小向量输出。
fn assert_close_abs(what: &str, index: usize, got: f32, want: f32) {
    let difference = (got - want).abs();
    assert!(
        got.is_finite() && want.is_finite(),
        "{what}[{index}] 含非有限值：got {got}, want {want}"
    );
    assert!(
        difference <= SCALAR_ATOL,
        "{what}[{index}] 超差：got {got}, want {want}，差 {difference} > 容差 {SCALAR_ATOL}"
    );
}

#[test]
fn forward_matches_python_golden() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let weights = Weights::load(&dir.join("fixture.safetensors")).expect("夹具权重");
    let fixture: Fixture = read(&dir, "fixture.json");
    let expected: Expected = read(&dir, "expected.json");
    assert_eq!(
        expected.producer, "mlx",
        "expected.json 必须由 train/gen_golden.py 用 MLX 重算后覆盖"
    );

    // 夹具自洽：扁平观测与结构化观测必须逐位一致，英雄回落用例也在。
    assert_eq!(
        fixture.observation.to_vec(),
        fixture.obs,
        "fixture.json 的 obs 必须等于 observation.to_vec()"
    );
    assert_eq!(fixture.obs.len(), OBS_DIM);
    let features = fixture.action_features();
    assert_eq!(features.len(), 7, "夹具固定 7 个候选");
    assert!(
        features.iter().any(|feature| feature.hero < 0),
        "夹具必须覆盖「候选不带英雄、回落到观测英雄」的分支"
    );
    assert!(
        features
            .iter()
            .any(|feature| feature.hero >= 0 && feature.hero != fixture.observation.hero),
        "夹具必须覆盖显式候选英雄与观测英雄不同的分支"
    );

    let scores =
        forward_scored(&weights, &fixture.cfg, &fixture.observation, &features).expect("前向失败");

    assert_eq!(scores.logits.len(), expected.logits.len(), "logits 长度");
    assert_eq!(
        scores.kind_logits.len(),
        expected.kind_logits.len(),
        "kind_logits 长度"
    );
    assert_eq!(
        scores.group_logits.len(),
        expected.group_logits.len(),
        "group_logits 长度"
    );
    for (index, (got, want)) in scores.logits.iter().zip(&expected.logits).enumerate() {
        assert_close("logits", index, *got, *want);
    }
    for (index, (got, want)) in scores
        .kind_logits
        .iter()
        .zip(&expected.kind_logits)
        .enumerate()
    {
        assert_close("kind_logits", index, *got, *want);
    }
    for (index, (got, want)) in scores
        .group_logits
        .iter()
        .zip(&expected.group_logits)
        .enumerate()
    {
        assert_close("group_logits", index, *got, *want);
    }
    // Minor 1：`value` 是标量，用纯绝对容差比较，避免 RTOL 放宽一个已经很小的量。
    assert_close_abs("value", 0, scores.value, expected.value);

    // 选英雄整批必须命中 `hero_head.*` 独立头，输出与 MLX 的 `hero_logits` 对照。
    assert!(
        !fixture.hero.kinds.is_empty()
            && fixture
                .hero
                .kinds
                .iter()
                .all(|kind| *kind == Action::PICK_HERO_KIND),
        "hero 批次必须非空且全部 kind=14"
    );
    let hero_features = fixture.hero.action_features();
    assert!(
        is_hero_choice_batch(&hero_features),
        "hero 批次必须触发选英雄分派"
    );
    assert!(
        hero_features.iter().any(|feature| feature.hero < 0),
        "hero 批次必须覆盖「候选不带英雄、回落到观测英雄」的分支"
    );
    assert!(
        hero_features
            .iter()
            .any(|feature| feature.hero >= 0 && feature.hero != fixture.observation.hero),
        "hero 批次必须覆盖与观测英雄不同的显式英雄"
    );
    let hero_scores = forward_scored(&weights, &fixture.cfg, &fixture.observation, &hero_features)
        .expect("选英雄前向失败");
    assert!(
        hero_scores.kind_logits.is_empty(),
        "选英雄批次不应有类别头输出"
    );
    assert!(
        hero_scores.group_logits.is_empty(),
        "选英雄批次不应有组内头输出"
    );
    assert!(hero_scores.groups.is_empty(), "选英雄批次不应有组下标");
    assert_eq!(
        hero_scores.logits.len(),
        expected.hero_logits.len(),
        "hero_logits 长度"
    );
    for (index, (got, want)) in hero_scores
        .logits
        .iter()
        .zip(&expected.hero_logits)
        .enumerate()
    {
        assert_close_abs("hero_logits", index, *got, *want);
    }
    assert_close("hero value", 0, hero_scores.value, scores.value);
}
