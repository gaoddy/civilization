//! 棋盘估值：棋盘对数据、分层切分、校准与配置。
//!
//! 监督训练本身由 Python/MLX（`python -m train.board_value`）承担；本模块保留 Rust
//! 侧仍需使用的数据读取、切分与留出集校准，以及两处共享的模型配置。

use std::fs;
use std::path::Path;

use ai_core::{CardFacts, CardIndex, OBS_DIM, Observation};
use ai_model::{ModelConfig, Weights, board_value};
use rule_engine::data::Catalog;
use rule_engine::state::{MinionInstance, MinionStats};
use serde::Deserialize;

use crate::ablation::zero_extended;
use crate::board_pairs::{BoardPair, BoardSample};

pub use crate::board_pairs::board_observation;

/// 棋盘估值训练配置。
///
/// 结构固定为 spec §5.6 的 512×4 / 嵌入 32，与 Python 棋盘估值产物一致；Rust 侧
/// 只用它做留出集校准与 manifest，不参与参数更新。
#[derive(Debug, Clone)]
pub struct BoardValueConfig {
    pub steps: usize,
    pub batch: usize,
    pub lr: f64,
    /// AdamW 的解耦 weight decay；抑制过拟合，与早停配合使用。
    pub weight_decay: f64,
    pub hidden: usize,
    pub layers: usize,
    pub card_emb: usize,
    pub seed: u64,
    /// 留出比例：按分层顺序每 `1 / held_out` 对取一对。
    pub held_out: f64,
}

impl Default for BoardValueConfig {
    fn default() -> Self {
        Self {
            steps: 20_000,
            // 与 Python `train.board_value.DEFAULT_BATCH_SIZE` 一致：Rust 显式传给 Python，
            // 两边默认值不能再各说各话。
            batch: 512,
            lr: 0.0003,
            weight_decay: 0.001,
            hidden: 512,
            layers: 4,
            card_emb: 32,
            seed: 0,
            held_out: 0.2,
        }
    }
}

impl BoardValueConfig {
    pub fn model_config(&self) -> ModelConfig {
        ModelConfig {
            obs_dim: OBS_DIM,
            card_emb: self.card_emb,
            hidden: self.hidden,
            layers: self.layers,
        }
    }
}

/// 数据读取与校准的错误。
#[derive(Debug)]
pub enum TrainError {
    Io(std::io::Error),
    Json(serde_json::Error),
    NoData(String),
}

impl std::fmt::Display for TrainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "读写失败：{error}"),
            Self::Json(error) => write!(f, "数据解析失败：{error}"),
            Self::NoData(message) => write!(f, "没有可用样本：{message}"),
        }
    }
}

impl std::error::Error for TrainError {}

impl From<std::io::Error> for TrainError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for TrainError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

/// 校准指标。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Calibration {
    pub brier: f32,
    pub ece: f32,
}

/// 按英雄与玩法分层切训练/留出：先按分组键排序，再等距抽取。
pub fn split_pairs(pairs: &[BoardPair], held_out: f64) -> (Vec<BoardPair>, Vec<BoardPair>) {
    let mut order: Vec<usize> = (0..pairs.len()).collect();
    order.sort_by_key(|index| {
        let pair = &pairs[*index];
        (
            pair.a.hero.clone(),
            pair.a.playstyles,
            pair.b.hero.clone(),
            pair.b.playstyles,
        )
    });
    let step = if held_out <= 0.0 {
        0
    } else {
        (1.0 / held_out).round().max(2.0) as usize
    };
    let mut train = Vec::new();
    let mut held = Vec::new();
    for (position, index) in order.into_iter().enumerate() {
        if step > 0 && position % step == 0 {
            held.push(pairs[index].clone());
        } else {
            train.push(pairs[index].clone());
        }
    }
    // 分层键过窄时可能把全部样本分到一侧，退回按顺序等距抽取。
    if (train.is_empty() || held.is_empty()) && pairs.len() >= 2 {
        train.clear();
        held.clear();
        for (index, pair) in pairs.iter().enumerate() {
            if step > 0 && index % step == 0 {
                held.push(pair.clone());
            } else {
                train.push(pair.clone());
            }
        }
    }
    (train, held)
}

/// 校准输入的棋盘观测；数据本身是消融口径时同步置零扩展特征。
fn calibrated_observation(
    sample: &BoardSample,
    index: &CardIndex,
    facts: &CardFacts,
    catalog: &Catalog,
    ablate: bool,
) -> Observation {
    let mut observation = board_observation(sample, index, facts, catalog);
    if ablate {
        zero_extended(&mut observation);
    }
    observation
}

/// 一个棋盘对的模型读数与标签。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScoreLabel {
    pub diff: f64,
    pub target: f64,
}

/// 温度拟合结果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TemperatureFit {
    pub temperature: f64,
    pub clamped: bool,
    pub status: &'static str,
    pub nll_at_one: f64,
    pub nll_at_temperature: f64,
}

/// 棋盘估值校准报告：全留出集 raw、拟合/测量明细与测量集上的校准结果。
#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationReport {
    pub raw_full: Calibration,
    pub skipped: usize,
    pub fit_pairs: usize,
    pub measure_pairs: usize,
    pub fit: TemperatureFit,
    pub measure_raw: Calibration,
    pub measure_calibrated: Calibration,
}

/// 留出集上的 Brier 与 ECE（10 个等宽分箱）。
///
/// `ablate` 必须与 `board-pairs` 生成数据时的开关一致：Python 在消融后的
/// `obs.bin` 上训练，Rust 校准也要用同一口径重新编码棋盘。
pub fn calibrate(
    weights: &Weights,
    cfg: &BoardValueConfig,
    index: &CardIndex,
    catalog: &Catalog,
    pairs: &[BoardPair],
    ablate: bool,
) -> Calibration {
    let (scores, _) = collect_scores(weights, cfg, index, catalog, pairs, ablate);
    calibration_metrics(&scores, 1.0)
}

/// 逐对做一次前向，保存 `value(a) - value(b)` 与标签。
///
/// `board_value` 失败的对计入 `skipped`，不再静默当 0。
pub fn collect_scores(
    weights: &Weights,
    cfg: &BoardValueConfig,
    index: &CardIndex,
    catalog: &Catalog,
    pairs: &[BoardPair],
    ablate: bool,
) -> (Vec<ScoreLabel>, usize) {
    let model = cfg.model_config();
    let facts = CardFacts::build(catalog);
    let mut scores = Vec::with_capacity(pairs.len());
    let mut skipped = 0usize;
    for pair in pairs {
        let a = calibrated_observation(&pair.a, index, &facts, catalog, ablate);
        let b = calibrated_observation(&pair.b, index, &facts, catalog, ablate);
        let (Ok(a), Ok(b)) = (
            board_value(weights, &model, &a),
            board_value(weights, &model, &b),
        ) else {
            skipped += 1;
            continue;
        };
        let diff = f64::from(a) - f64::from(b);
        if !diff.is_finite() {
            skipped += 1;
            continue;
        }
        scores.push(ScoreLabel {
            diff,
            target: if pair.a_wins { 1.0 } else { 0.0 },
        });
    }
    (scores, skipped)
}

/// 固定温度下的 Brier 与 ECE；`temperature = 1.0` 与旧口径一致。
pub fn calibration_metrics(scores: &[ScoreLabel], temperature: f64) -> Calibration {
    let count = scores.len().max(1) as f64;
    let mut brier = 0.0f64;
    let mut bins = [(0.0f64, 0.0f64, 0usize); 10];
    for score in scores {
        let probability = 1.0 / (1.0 + (-score.diff / temperature).exp());
        brier += (probability - score.target).powi(2);
        let bin = ((probability * 10.0).floor() as usize).min(9);
        bins[bin].0 += probability;
        bins[bin].1 += score.target;
        bins[bin].2 += 1;
    }
    let mut ece = 0.0f64;
    for (sum_p, sum_y, items) in bins {
        if items == 0 {
            continue;
        }
        let items = items as f64;
        ece += (items / count) * ((sum_p / items) - (sum_y / items)).abs();
    }
    Calibration {
        brier: (brier / count) as f32,
        ece: ece as f32,
    }
}

fn softplus(x: f64) -> f64 {
    if x > 0.0 {
        x + (-x).exp().ln_1p()
    } else {
        x.exp().ln_1p()
    }
}

fn temperature_nll(scores: &[ScoreLabel], scale: f64) -> f64 {
    if scores.is_empty() {
        return 0.0;
    }
    let total: f64 = scores
        .iter()
        .map(|score| softplus(scale * score.diff) - score.target * scale * score.diff)
        .sum();
    total / scores.len() as f64
}

fn temperature_gradient(scores: &[ScoreLabel], scale: f64) -> f64 {
    if scores.is_empty() {
        return 0.0;
    }
    let total: f64 = scores
        .iter()
        .map(|score| {
            let probability = 1.0 / (1.0 + (-scale * score.diff).exp());
            score.diff * (probability - score.target)
        })
        .sum();
    total / scores.len() as f64
}

/// 在给定分数上拟合 `p = sigmoid(diff / T)` 的一维温度。
///
/// NLL 对 `s = 1/T` 的导数在 `s > 0` 上单调不减，因此用导数二分即可；
/// 样本不足或全零 diff 时回退 `T = 1`，由 `status` 标明原因。
pub fn fit_temperature(scores: &[ScoreLabel]) -> TemperatureFit {
    const SCALE_LO: f64 = 0.05;
    const SCALE_HI: f64 = 20.0;
    let nll_at_one = temperature_nll(scores, 1.0);
    if scores.len() < 8 {
        return TemperatureFit {
            temperature: 1.0,
            clamped: false,
            status: "insufficient",
            nll_at_one,
            nll_at_temperature: nll_at_one,
        };
    }
    if scores.iter().all(|score| score.diff.abs() < 1e-12) {
        return TemperatureFit {
            temperature: 1.0,
            clamped: false,
            status: "degenerate",
            nll_at_one,
            nll_at_temperature: nll_at_one,
        };
    }
    let mut lo = SCALE_LO;
    let mut hi = SCALE_HI;
    let (scale, clamped) = if temperature_gradient(scores, lo) >= 0.0 {
        (lo, true)
    } else if temperature_gradient(scores, hi) <= 0.0 {
        (hi, true)
    } else {
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if temperature_gradient(scores, mid) > 0.0 {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        (0.5 * (lo + hi), false)
    };
    let scale = scale.clamp(SCALE_LO, SCALE_HI);
    TemperatureFit {
        temperature: 1.0 / scale,
        clamped,
        status: "ok",
        nll_at_one,
        nll_at_temperature: temperature_nll(scores, scale),
    }
}

/// 按奇偶下标把分数切成拟合/测量两半；任一半不足 8 条时全部用于测量。
pub fn split_fit_measure(scores: &[ScoreLabel]) -> (Vec<ScoreLabel>, Vec<ScoreLabel>) {
    let fit: Vec<ScoreLabel> = scores.iter().step_by(2).copied().collect();
    let measure: Vec<ScoreLabel> = scores.iter().skip(1).step_by(2).copied().collect();
    if fit.len() >= 8 && measure.len() >= 8 {
        (fit, measure)
    } else {
        (Vec::new(), scores.to_vec())
    }
}

/// 全留出集 raw 指标 + 拟合/测量两半的温度校准报告。
///
/// 拟合与测量按 held-out 的奇偶下标确定性切分，互斥覆盖；测量集不参与
/// 温度拟合，避免把门槛读数本身拟合进去。
pub fn calibrate_report(
    weights: &Weights,
    cfg: &BoardValueConfig,
    index: &CardIndex,
    catalog: &Catalog,
    pairs: &[BoardPair],
    ablate: bool,
) -> CalibrationReport {
    let (scores, skipped) = collect_scores(weights, cfg, index, catalog, pairs, ablate);
    let raw_full = calibration_metrics(&scores, 1.0);
    let (fit, measure) = split_fit_measure(&scores);
    let fit_result = fit_temperature(&fit);
    CalibrationReport {
        raw_full,
        skipped,
        fit_pairs: fit.len(),
        measure_pairs: measure.len(),
        fit: fit_result,
        measure_raw: calibration_metrics(&measure, 1.0),
        measure_calibrated: calibration_metrics(&measure, fit_result.temperature),
    }
}

#[derive(Deserialize)]
struct PairLine {
    a: SampleLine,
    b: SampleLine,
    a_wins: bool,
}

#[derive(Deserialize)]
struct SampleLine {
    hero: String,
    playstyles: u16,
    /// 采样回合；旧数据集没有该字段，schema 版本检查会先拒绝。
    turn: u8,
    /// 采样时代；旧数据集默认 0。
    #[serde(default)]
    era: u8,
    board: Vec<MinionLine>,
}

#[derive(Deserialize)]
struct MinionLine {
    card: String,
    golden: bool,
    attack: i32,
    health: i32,
}

/// 读 JSONL 棋盘对；首行表头跳过。
pub fn read_pairs(path: &Path, catalog: &Catalog) -> Result<Vec<BoardPair>, TrainError> {
    let text = fs::read_to_string(path)?;
    let mut pairs = Vec::new();
    let mut next_id = 1u64;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: serde_json::Value = serde_json::from_str(line)?;
        if value.get("kind").and_then(|kind| kind.as_str()) == Some("header") {
            let schema = value
                .get("schema")
                .and_then(|schema| schema.as_u64())
                .unwrap_or(0);
            if schema != u64::from(crate::DATA_SCHEMA_VERSION) {
                return Err(TrainError::NoData(format!(
                    "{} 的 schema 为 {schema}，当前要求 {}；请重跑 ai-board-pairs",
                    path.display(),
                    crate::DATA_SCHEMA_VERSION
                )));
            }
            continue;
        }
        let line: PairLine = serde_json::from_value(value)?;
        let a = sample_from_line(&line.a, catalog, &mut next_id);
        let b = sample_from_line(&line.b, catalog, &mut next_id);
        pairs.push(BoardPair {
            a,
            b,
            a_wins: line.a_wins,
        });
    }
    if pairs.is_empty() {
        return Err(TrainError::NoData(path.display().to_string()));
    }
    Ok(pairs)
}

fn sample_from_line(line: &SampleLine, catalog: &Catalog, next_id: &mut u64) -> BoardSample {
    let board = line
        .board
        .iter()
        .map(|minion| {
            let mut instance = MinionInstance::new(catalog, *next_id, &minion.card, minion.golden);
            *next_id += 1;
            instance.stats = MinionStats::new(minion.attack, minion.health);
            instance
        })
        .collect();
    BoardSample {
        hero: line.hero.clone(),
        playstyles: line.playstyles,
        turn: line.turn,
        era: line.era,
        board,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// 两张同名随从：`copies` 非零，扩展特征不会全为零。
    fn duplicate_sample(catalog: &Catalog) -> BoardSample {
        let hero = catalog.heroes.keys().next().expect("英雄").clone();
        let card = catalog
            .cards
            .values()
            .find(|card| card.in_shop_pool && card.enabled && card.attack.is_some())
            .expect("商店随从")
            .id
            .clone();
        let board = (1..=2)
            .map(|id| {
                let mut minion = MinionInstance::new(catalog, id, &card, false);
                minion.stats = MinionStats::new(2, 2);
                minion
            })
            .collect();
        BoardSample {
            hero,
            playstyles: 1,
            turn: 0,
            era: 1,
            board,
        }
    }

    #[test]
    fn default_config_matches_training_plan() {
        let cfg = BoardValueConfig::default();
        assert_eq!(cfg.steps, 20_000);
        assert_eq!(cfg.batch, 512);
        assert!((cfg.lr - 0.0003).abs() < 1e-12);
        assert!(
            (cfg.weight_decay - 0.001).abs() < 1e-12,
            "计划 1.3：默认 weight decay 0.001，实际 {}",
            cfg.weight_decay
        );
    }

    #[test]
    fn calibration_observation_follows_header_ablation() {
        let catalog = catalog();
        let index = CardIndex::build(&catalog);
        let facts = CardFacts::build(&catalog);
        let sample = duplicate_sample(&catalog);
        let plain = board_observation(&sample, &index, &facts, &catalog);
        assert!(
            plain.board.iter().any(|slot| slot.copies != 0.0),
            "夹具应带扩展特征，否则消融断言是空对空"
        );

        let off = calibrated_observation(&sample, &index, &facts, &catalog, false);
        assert_eq!(
            off.to_vec(),
            plain.to_vec(),
            "关闭消融时校准输入必须与改动前逐位一致"
        );

        let on = calibrated_observation(&sample, &index, &facts, &catalog, true);
        assert_eq!(on.to_vec().len(), OBS_DIM);
        assert!(crate::ablation::is_ablated(&on), "开启消融时扩展特征应为 0");
        assert_eq!(on.board[0].card, plain.board[0].card, "卡索引不在清零面");
        assert_eq!(on.board[0].attack, plain.board[0].attack, "攻击不在清零面");
        assert_eq!(on.board[0].health, plain.board[0].health, "生命不在清零面");
    }

    #[test]
    fn temperature_one_reproduces_raw_probability() {
        // diff = 0 时 p = 0.5：Brier = 0.25，ECE = |0.5 - 1| = 0.5。
        let score = ScoreLabel {
            diff: 0.0,
            target: 1.0,
        };
        let metrics = calibration_metrics(&[score], 1.0);
        assert!((metrics.brier - 0.25).abs() < 1e-6, "{metrics:?}");
        assert!((metrics.ece - 0.5).abs() < 1e-6, "{metrics:?}");
    }

    #[test]
    fn fit_temperature_matches_grid_minimum() {
        let scores: Vec<ScoreLabel> = (0..64)
            .map(|index| {
                let diff = if index % 2 == 0 { 2.0 } else { -2.0 };
                let label = if diff > 0.0 { 1.0 } else { 0.0 };
                // 每 8 条翻转一次标签，避免完美可分把温度推到边界。
                let target = if index % 8 == 7 { 1.0 - label } else { label };
                ScoreLabel { diff, target }
            })
            .collect();
        let fit = fit_temperature(&scores);
        assert_eq!(fit.status, "ok");
        let mut best = f64::INFINITY;
        for step in 0..=400 {
            let scale = 0.05 * (400.0f64 / 0.05).powf(step as f64 / 400.0);
            best = best.min(temperature_nll(&scores, scale));
        }
        assert!(
            fit.nll_at_temperature <= best + 1e-3,
            "二分 NLL {} 应不高于网格最优 {best}",
            fit.nll_at_temperature
        );
    }

    #[test]
    fn split_fit_measure_is_disjoint_and_deterministic() {
        let scores: Vec<ScoreLabel> = (0..20)
            .map(|index| ScoreLabel {
                diff: index as f64 - 10.0,
                target: if index % 2 == 0 { 1.0 } else { 0.0 },
            })
            .collect();
        let (fit, measure) = split_fit_measure(&scores);
        assert_eq!(fit.len(), 10);
        assert_eq!(measure.len(), 10);
        assert_eq!(fit[0].diff, scores[0].diff);
        assert_eq!(measure[0].diff, scores[1].diff);
        assert_eq!(split_fit_measure(&scores), (fit, measure));
    }

    #[test]
    fn tiny_or_degenerate_samples_fall_back_to_one() {
        let few = vec![
            ScoreLabel {
                diff: 1.0,
                target: 1.0
            };
            4
        ];
        assert_eq!(fit_temperature(&few).status, "insufficient");
        let flat = vec![
            ScoreLabel {
                diff: 0.0,
                target: 1.0
            };
            16
        ];
        let fit = fit_temperature(&flat);
        assert_eq!(fit.status, "degenerate");
        assert_eq!(fit.temperature, 1.0);
    }
}
