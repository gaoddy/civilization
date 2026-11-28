//! C0：棋盘对数据、分层切分、校准与配置。
//!
//! 监督训练本身由 Python/MLX（`python -m train.c0`）承担；本模块保留 Rust
//! 侧仍需使用的数据读取、切分与留出集校准，以及两处共享的模型配置。

use std::fs;
use std::path::Path;

use ai_core::{CardFacts, CardIndex, OBS_DIM, Observation};
use ai_model::{ModelConfig, Weights, board_value};
use rule_engine::data::Catalog;
use rule_engine::state::{MinionInstance, MinionStats};
use serde::Deserialize;

use crate::ablation::zero_extended;
use crate::data_c0::{BoardPair, BoardSample};

pub use crate::data_c0::board_observation;

/// C0 训练配置。
///
/// 结构固定为 spec §5.6 的 512×4 / 嵌入 32，与 Python C0 产物一致；Rust 侧
/// 只用它做留出集校准与 manifest，不参与参数更新。
#[derive(Debug, Clone)]
pub struct C0Config {
    pub steps: usize,
    pub batch: usize,
    pub lr: f64,
    pub hidden: usize,
    pub layers: usize,
    pub card_emb: usize,
    pub seed: u64,
    /// 留出比例：按分层顺序每 `1 / held_out` 对取一对。
    pub held_out: f64,
}

impl Default for C0Config {
    fn default() -> Self {
        Self {
            steps: 20_000,
            // 与 Python `train.c0.DEFAULT_BATCH_SIZE` 一致：Rust 显式传给 Python，
            // 两边默认值不能再各说各话。
            batch: 512,
            lr: 0.001,
            hidden: 512,
            layers: 4,
            card_emb: 32,
            seed: 0,
            held_out: 0.2,
        }
    }
}

impl C0Config {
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

/// 留出集上的 Brier 与 ECE（10 个等宽分箱）。
///
/// `ablate` 必须与 `data-c0` 生成数据时的开关一致：Python 在消融后的
/// `obs.bin` 上训练，Rust 校准也要用同一口径重新编码棋盘。
pub fn calibrate(
    weights: &Weights,
    cfg: &C0Config,
    index: &CardIndex,
    catalog: &Catalog,
    pairs: &[BoardPair],
    ablate: bool,
) -> Calibration {
    let model = cfg.model_config();
    let facts = CardFacts::build(catalog);
    let mut brier = 0.0f64;
    let mut bins = [(0.0f64, 0.0f64, 0usize); 10];
    for pair in pairs {
        let a = calibrated_observation(&pair.a, index, &facts, catalog, ablate);
        let b = calibrated_observation(&pair.b, index, &facts, catalog, ablate);
        let diff = f64::from(board_value(weights, &model, &a).unwrap_or(0.0))
            - f64::from(board_value(weights, &model, &b).unwrap_or(0.0));
        let probability = 1.0 / (1.0 + (-diff).exp());
        let target = if pair.a_wins { 1.0 } else { 0.0 };
        brier += (probability - target).powi(2);
        let bin = ((probability * 10.0).floor() as usize).min(9);
        bins[bin].0 += probability;
        bins[bin].1 += target;
        bins[bin].2 += 1;
    }
    let count = pairs.len().max(1) as f64;
    let brier = (brier / count) as f32;
    let mut ece = 0.0f64;
    for (sum_p, sum_y, items) in bins {
        if items == 0 {
            continue;
        }
        let items = items as f64;
        ece += (items / count) * ((sum_p / items) - (sum_y / items)).abs();
    }
    Calibration {
        brier,
        ece: ece as f32,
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
        board,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Catalog {
        Catalog::from_json(
            include_str!("../../../data/v0.1/cards.json"),
            include_str!("../../../data/v0.1/heroes.json"),
            include_str!("../../../data/v0.1/skills.json"),
            include_str!("../../../data/v0.1/config.json"),
            include_str!("../../../data/v0.1/taxonomy.json"),
        )
        .expect("卡表")
    }

    /// 两张同名随从：`copies` 非零，扩展特征不会全为零。
    fn duplicate_sample(catalog: &Catalog) -> BoardSample {
        let hero = catalog.heroes.keys().next().expect("英雄").clone();
        let card = catalog
            .cards
            .values()
            .find(|card| card.in_shop_pool && card.attack.is_some())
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
            board,
        }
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
}
