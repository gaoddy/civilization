//! 评测基线回归：已提交的夹具权重与 `eval.json` 必须能被当前库路径逐字段复现。
//!
//! 夹具由真实 CLI 生成：
//!
//! ```text
//! ai-train baseline-export --out server/crates/ai-train/tests/baseline
//! ai-train eval --dir server/crates/ai-train/tests/baseline --seeds 20
//! ```
//!
//! 本文件只读夹具，绝不在夹具目录写盘；评测走库路径 `eval_full`，与 CLI 用同一份
//! `EvalConfig`（20 个固定种子、8 个学习者座位、强启发式锚点、贪心解码）。

#![cfg(feature = "train")]

use std::path::{Path, PathBuf};
use std::process::Command;

use ai_core::CardIndex;
use ai_model::{ModelConfig, Weights};
use ai_train::eval_full::{Anchor, EVAL_SEED_BASE, EvalConfig, eval_full};
use ai_train::league::League;
use rule_engine::data::Catalog;

const FIXTURE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/baseline");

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

/// 与 `ai-train eval --dir <夹具> --seeds 20` 完全一致的评测配置。
fn baseline_config() -> EvalConfig {
    EvalConfig {
        seeds: (EVAL_SEED_BASE..EVAL_SEED_BASE + 20).collect(),
        learner_seats: 8,
        anchors: vec![Anchor::Heuristic],
        ..EvalConfig::default()
    }
}

fn committed_eval() -> serde_json::Value {
    serde_json::from_str(include_str!("baseline/eval.json")).expect("解析已提交的 eval.json")
}

fn as_usize(value: &serde_json::Value, name: &str) -> usize {
    value[name]
        .as_u64()
        .unwrap_or_else(|| panic!("字段 {name} 缺失或不是非负整数")) as usize
}

fn as_f32(value: &serde_json::Value, name: &str) -> f32 {
    value[name]
        .as_f64()
        .unwrap_or_else(|| panic!("字段 {name} 缺失或不是数字")) as f32
}

fn unique_dir() -> PathBuf {
    std::env::temp_dir().join(format!(
        "ai-train-baseline-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("时钟")
            .as_nanos()
    ))
}

/// `--out` 是唯一入口参数，缺失时必须给出点名 `--out` 的错误。
#[test]
fn baseline_export_requires_out() {
    let output = Command::new(env!("CARGO_BIN_EXE_ai-train"))
        .arg("baseline-export")
        .output()
        .expect("运行 baseline-export");
    assert!(!output.status.success(), "缺少 --out 必须失败");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--out"), "错误信息应点名 --out：{stderr}");
}

/// 用已提交的夹具走库路径评测，稳定字段必须与已提交的 `eval.json` 完全一致。
///
/// 只比较稳定字段：`strategy_version` 含编译期 git 短号、`path` 是绝对路径，
/// 这两者随构建环境变化，不参与比较。
#[test]
fn baseline_report_matches_committed_eval_json() {
    let catalog = catalog();
    let weights = Weights::load(Path::new(FIXTURE_DIR)).expect("加载基线夹具权重");

    let config = ModelConfig::from_weights(&weights).expect("反推夹具模型结构");
    assert_eq!(
        config,
        ModelConfig {
            obs_dim: ai_core::OBS_DIM,
            card_emb: 8,
            hidden: 32,
            layers: 2,
        },
        "夹具必须保持小体积结构 hidden=32 / layers=2 / card_emb=8"
    );

    let index = CardIndex::build(&catalog);
    assert_eq!(weights.card_count, index.card_count(), "卡表条目数");
    assert_eq!(weights.hero_count, index.hero_count(), "英雄条目数");
    assert_eq!(weights.skill_count, index.skill_count(), "技能条目数");

    let league = League::new(0, 0);
    let report =
        eval_full(&catalog, &weights, &league, &baseline_config()).expect("基线评测必须完成");

    let json = committed_eval();
    let checkpoints = json["checkpoints"]
        .as_array()
        .expect("checkpoints 应是数组");
    assert_eq!(checkpoints.len(), 1, "夹具目录只有一份权重");
    let committed = &checkpoints[0]["report"];

    assert_eq!(
        report.mean_placement,
        as_f32(committed, "mean_placement"),
        "平均名次必须与已提交基线逐位一致"
    );
    assert_eq!(
        report.decisions,
        as_usize(committed, "decisions"),
        "决策数必须与已提交基线一致"
    );
    assert_eq!(
        report.games,
        as_usize(committed, "games"),
        "总局数必须与已提交基线一致"
    );
    assert_eq!(
        report.truncated,
        as_usize(committed, "truncated"),
        "截断局数必须与已提交基线一致"
    );
    let committed_anchor = &committed["anchors"][0];
    assert_eq!(
        report.anchors[0].anchor,
        committed_anchor["anchor"].as_str().expect("锚点标识"),
        "主锚点必须是启发式"
    );
    assert_eq!(
        report.anchors[0].games,
        as_usize(committed_anchor, "games"),
        "锚点完成局数必须与已提交基线一致"
    );
    assert_eq!(
        report.anchor_mean,
        as_f32(committed, "anchor_mean"),
        "锚点平均名次必须与已提交基线逐位一致"
    );
    assert_eq!(
        report.advantage,
        as_f32(committed, "advantage"),
        "名次优势必须与已提交基线逐位一致"
    );
    assert_eq!(
        report.advantage_ci95,
        as_f32(committed, "advantage_ci95"),
        "名次优势置信区间必须与已提交基线逐位一致"
    );
    assert_eq!(
        report.primary_anchor,
        committed["primary_anchor"].as_str().expect("主锚点标识"),
        "主锚点必须与已提交基线一致"
    );
    assert_eq!(
        report.primary_games,
        as_usize(committed, "primary_games"),
        "主锚点计分局数必须与已提交基线一致"
    );
}

/// `baseline-export` 必须是确定性的：重新导出到临时目录后，按 `Weights::load`
/// 读回的全张量与已提交夹具逐位相等。
///
/// 不比较原始字节：safetensors 的 metadata 是 `HashMap`，序列化键序不保证稳定，
/// 逐字节比较会在不同进程里误报；张量与 metadata 的三个计数才是夹具语义。
#[test]
fn baseline_export_is_deterministic() {
    let directory = unique_dir();
    std::fs::create_dir_all(&directory).expect("创建临时目录");

    let output = Command::new(env!("CARGO_BIN_EXE_ai-train"))
        .arg("baseline-export")
        .arg("--out")
        .arg(&directory)
        .output()
        .expect("运行 baseline-export");
    assert!(
        output.status.success(),
        "baseline-export 失败：{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let exported = Weights::load(&directory).expect("加载重新导出的权重");
    let committed = Weights::load(Path::new(FIXTURE_DIR)).expect("加载已提交夹具权重");

    assert_eq!(
        exported.tensors, committed.tensors,
        "重导出的张量必须与已提交夹具逐位相等"
    );
    assert_eq!(
        (
            exported.card_count,
            exported.hero_count,
            exported.skill_count
        ),
        (
            committed.card_count,
            committed.hero_count,
            committed.skill_count
        ),
        "metadata 计数不得漂移"
    );

    std::fs::remove_dir_all(&directory).expect("清理临时目录");
}
