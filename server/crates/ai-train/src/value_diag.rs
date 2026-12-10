//! 价值头诊断：把离线对局记录的 `V(s)` 与最终名次回报配对，判断价值头是
//! 「尺度偏差」还是「排序失效」。
//!
//! 诊断只回答一个问题：固定权重下，学习者在每步决策前的 `V(s)` 是否随最终
//! 名次单调变化、尺度是否接近 `[0, 1]`。它不评估动作级排序（那需要反事实
//! 回放），因此结论只用于决定「先做仿射标定」还是「先重训 critic」。

use serde::Serialize;

use crate::env::placement_reward;

/// 一次学习者决策的状态价值记录。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ValueSample {
    /// 当前回合；选英雄阶段记为 0。
    pub turn: u8,
    /// 价值头在决策前的读数。
    pub value: f32,
}

/// 单局诊断数据；`placement` 为 `None` 表示该局被截断。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ValueGame {
    pub placement: Option<u8>,
    pub samples: Vec<ValueSample>,
}

/// 分位校准箱。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CalibrationBin {
    pub count: usize,
    pub mean_value: f32,
    pub mean_target: f32,
    /// 用回归系数标定到 `[0, 1]` 后的价值均值。
    pub mean_calibrated: f32,
}

/// 按回合分组的统计。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TurnBucket {
    pub label: String,
    pub decisions: usize,
    pub mean_value: f32,
    pub mean_target: f32,
    pub spearman: f32,
}

/// 价值头诊断报告。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ValueDiagnosticReport {
    pub games: usize,
    pub truncated: usize,
    pub games_without_samples: usize,
    pub decisions: usize,
    pub mean_value: f32,
    pub mean_target: f32,
    pub sd_value: f32,
    pub sd_target: f32,
    pub pearson: f32,
    pub spearman: f32,
    /// `target ≈ slope * value + intercept` 的最小二乘系数。
    pub slope: f32,
    pub intercept: f32,
    pub r2: f32,
    /// `sd_target / sd_value`；远离 1 说明尺度偏差。
    pub target_sd_ratio: f32,
    /// 原始价值直接当概率时的分箱校准误差；价值不在 `[0, 1]` 时只能作参考。
    pub ece_raw: f32,
    /// 回归标定后的分箱校准误差，诊断结论主要看这个。
    pub ece_calibrated: f32,
    pub bins: Vec<CalibrationBin>,
    pub by_turn: Vec<TurnBucket>,
    /// 一句话结论，给命令行直接打印。
    pub verdict: String,
}

const EPSILON: f64 = 1e-9;

/// 把逐局记录聚合成报告。
///
/// 只统计有 `placement` 且有样本的局；截断局计入 `truncated` 但不进入统计。
pub fn build_report(games: &[ValueGame], truncated: usize) -> ValueDiagnosticReport {
    let mut pairs: Vec<(f64, f64, u8)> = Vec::new();
    let mut games_without_samples = 0;
    for game in games {
        let Some(placement) = game.placement else {
            continue;
        };
        if game.samples.is_empty() {
            games_without_samples += 1;
            continue;
        }
        let target = f64::from(placement_reward(placement));
        for sample in &game.samples {
            pairs.push((f64::from(sample.value), target, sample.turn));
        }
    }
    if pairs.is_empty() {
        return ValueDiagnosticReport {
            games: games.len(),
            truncated,
            games_without_samples,
            decisions: 0,
            mean_value: 0.0,
            mean_target: 0.0,
            sd_value: 0.0,
            sd_target: 0.0,
            pearson: 0.0,
            spearman: 0.0,
            slope: 0.0,
            intercept: 0.0,
            r2: 0.0,
            target_sd_ratio: 0.0,
            ece_raw: 0.0,
            ece_calibrated: 0.0,
            bins: Vec::new(),
            by_turn: Vec::new(),
            verdict: "没有记录到可用决策".to_string(),
        };
    }

    let values: Vec<f64> = pairs.iter().map(|(value, _, _)| *value).collect();
    let targets: Vec<f64> = pairs.iter().map(|(_, target, _)| *target).collect();
    let mean_value = mean(&values);
    let mean_target = mean(&targets);
    let sd_value = standard_deviation(&values, mean_value);
    let sd_target = standard_deviation(&targets, mean_target);
    let pearson = pearson(
        &values,
        &targets,
        mean_value,
        mean_target,
        sd_value,
        sd_target,
    );
    let spearman = spearman(&values, &targets);
    let (slope, intercept) =
        least_squares(&values, &targets, mean_value, mean_target).unwrap_or((0.0, mean_target));
    let target_sd_ratio = if sd_value > EPSILON {
        (sd_target / sd_value) as f32
    } else {
        0.0
    };
    let bins = calibration_bins(&pairs, slope, intercept);
    let ece_raw = weighted_ece(&bins, false);
    let ece_calibrated = weighted_ece(&bins, true);
    let by_turn = turn_buckets(&pairs);
    let verdict = verdict(pairs.len(), spearman, slope, intercept, ece_calibrated);

    ValueDiagnosticReport {
        games: games.len(),
        truncated,
        games_without_samples,
        decisions: pairs.len(),
        mean_value: mean_value as f32,
        mean_target: mean_target as f32,
        sd_value: sd_value as f32,
        sd_target: sd_target as f32,
        pearson: pearson as f32,
        spearman: spearman as f32,
        slope: slope as f32,
        intercept: intercept as f32,
        r2: (pearson * pearson) as f32,
        target_sd_ratio,
        ece_raw,
        ece_calibrated,
        bins,
        by_turn,
        verdict,
    }
}

/// 最小二乘系数；`value` 方差为 0 时返回 `None`。
fn least_squares(
    values: &[f64],
    targets: &[f64],
    mean_value: f64,
    mean_target: f64,
) -> Result<(f64, f64), ()> {
    let mut covariance = 0.0;
    let mut variance = 0.0;
    for (value, target) in values.iter().zip(targets) {
        let dv = value - mean_value;
        covariance += dv * (target - mean_target);
        variance += dv * dv;
    }
    if variance <= EPSILON {
        return Err(());
    }
    let slope = covariance / variance;
    Ok((slope, mean_target - slope * mean_value))
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

fn standard_deviation(values: &[f64], mean: f64) -> f64 {
    let variance = values
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / values.len() as f64;
    variance.sqrt()
}

fn pearson(
    values: &[f64],
    targets: &[f64],
    mean_value: f64,
    mean_target: f64,
    sd_value: f64,
    sd_target: f64,
) -> f64 {
    if sd_value <= EPSILON || sd_target <= EPSILON {
        return 0.0;
    }
    let covariance = values
        .iter()
        .zip(targets)
        .map(|(value, target)| (value - mean_value) * (target - mean_target))
        .sum::<f64>()
        / values.len() as f64;
    covariance / (sd_value * sd_target)
}

/// 平均秩；并列值取相同秩。
fn average_ranks(values: &[f64]) -> Vec<f64> {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|left, right| {
        values[*left]
            .partial_cmp(&values[*right])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut ranks = vec![0.0; values.len()];
    let mut start = 0;
    while start < order.len() {
        let mut end = start + 1;
        while end < order.len() && (values[order[end]] - values[order[start]]).abs() <= EPSILON {
            end += 1;
        }
        let rank = (start + end - 1) as f64 / 2.0 + 1.0;
        for index in &order[start..end] {
            ranks[*index] = rank;
        }
        start = end;
    }
    ranks
}

fn spearman(values: &[f64], targets: &[f64]) -> f64 {
    let value_ranks = average_ranks(values);
    let target_ranks = average_ranks(targets);
    let mean_value = mean(&value_ranks);
    let mean_target = mean(&target_ranks);
    let sd_value = standard_deviation(&value_ranks, mean_value);
    let sd_target = standard_deviation(&target_ranks, mean_target);
    pearson(
        &value_ranks,
        &target_ranks,
        mean_value,
        mean_target,
        sd_value,
        sd_target,
    )
}

/// 按价值分位切 10 箱；每箱给出原始与标定后的均值。
fn calibration_bins(pairs: &[(f64, f64, u8)], slope: f64, intercept: f64) -> Vec<CalibrationBin> {
    let mut sorted: Vec<(f64, f64)> = pairs
        .iter()
        .map(|(value, target, _)| (*value, *target))
        .collect();
    sorted.sort_by(|left, right| {
        left.0
            .partial_cmp(&right.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let bin_count = sorted.len().min(10);
    if bin_count == 0 {
        return Vec::new();
    }
    let mut bins = Vec::with_capacity(bin_count);
    for bin in 0..bin_count {
        let start = bin * sorted.len() / bin_count;
        let end = (bin + 1) * sorted.len() / bin_count;
        let only = &sorted[start..end];
        if only.is_empty() {
            continue;
        }
        let mean_value = mean(&only.iter().map(|(value, _)| *value).collect::<Vec<_>>());
        let mean_target = mean(&only.iter().map(|(_, target)| *target).collect::<Vec<_>>());
        let mean_calibrated = (slope * mean_value + intercept).clamp(0.0, 1.0);
        bins.push(CalibrationBin {
            count: only.len(),
            mean_value: mean_value as f32,
            mean_target: mean_target as f32,
            mean_calibrated: mean_calibrated as f32,
        });
    }
    bins
}

/// 按样本数加权的分箱校准误差；`calibrated` 为真时用回归标定后的均值。
fn weighted_ece(bins: &[CalibrationBin], calibrated: bool) -> f32 {
    let total: usize = bins.iter().map(|bin| bin.count).sum();
    if total == 0 {
        return 0.0;
    }
    bins.iter()
        .map(|bin| {
            let predicted = if calibrated {
                bin.mean_calibrated
            } else {
                bin.mean_value.clamp(0.0, 1.0)
            };
            bin.count as f32 / total as f32 * (predicted - bin.mean_target).abs()
        })
        .sum()
}

/// 回合分桶：1–3、4–6、7–9、10–12、13+。
fn turn_buckets(pairs: &[(f64, f64, u8)]) -> Vec<TurnBucket> {
    const BUCKETS: [(usize, usize, &str); 5] = [
        (1, 3, "1-3"),
        (4, 6, "4-6"),
        (7, 9, "7-9"),
        (10, 12, "10-12"),
        (13, usize::MAX, "13+"),
    ];
    BUCKETS
        .iter()
        .map(|(low, high, label)| {
            let selected: Vec<(f64, f64, u8)> = pairs
                .iter()
                .filter(|(_, _, turn)| usize::from(*turn) >= *low && usize::from(*turn) <= *high)
                .copied()
                .collect();
            if selected.is_empty() {
                return TurnBucket {
                    label: (*label).to_string(),
                    decisions: 0,
                    mean_value: 0.0,
                    mean_target: 0.0,
                    spearman: 0.0,
                };
            }
            let values: Vec<f64> = selected.iter().map(|(value, _, _)| *value).collect();
            let targets: Vec<f64> = selected.iter().map(|(_, target, _)| *target).collect();
            TurnBucket {
                label: (*label).to_string(),
                decisions: selected.len(),
                mean_value: mean(&values) as f32,
                mean_target: mean(&targets) as f32,
                spearman: spearman(&values, &targets) as f32,
            }
        })
        .collect()
}

fn verdict(
    decisions: usize,
    spearman: f64,
    slope: f64,
    intercept: f64,
    ece_calibrated: f32,
) -> String {
    if decisions == 0 {
        return "没有记录到可用决策".to_string();
    }
    if spearman.abs() < 0.2 {
        return "排序失效：V(s) 与最终名次几乎不相关，优先重训 critic，仿射标定无法修复"
            .to_string();
    }
    if (slope - 1.0).abs() > 0.25 || intercept.abs() > 0.25 || ece_calibrated > 0.05 {
        return "排序可用、尺度偏差：先做仿射标定（target ≈ slope * V + intercept）".to_string();
    }
    "校准可接受：排序与尺度都接近目标，可直接用于 critic".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(placement: u8, values: &[(u8, f32)]) -> ValueGame {
        ValueGame {
            placement: Some(placement),
            samples: values
                .iter()
                .map(|(turn, value)| ValueSample {
                    turn: *turn,
                    value: *value,
                })
                .collect(),
        }
    }

    #[test]
    fn perfect_ranking_has_unit_spearman() {
        let games = vec![
            game(1, &[(1, 0.4)]),
            game(2, &[(1, 0.3)]),
            game(3, &[(1, 0.2)]),
            game(8, &[(1, 0.1)]),
        ];
        let report = build_report(&games, 0);
        assert!((report.spearman - 1.0).abs() < 1e-6);
        // 名次奖励不是等距（1、6/7、5/7、0），所以 Pearson 不完美，但应显著为正。
        assert!(report.r2 > 0.8);
    }

    #[test]
    fn inverted_ranking_is_detected() {
        let games = vec![
            game(1, &[(1, 0.6)]),
            game(2, &[(1, 0.7)]),
            game(3, &[(1, 0.8)]),
            game(8, &[(1, 0.9)]),
        ];
        let report = build_report(&games, 0);
        assert!((report.spearman + 1.0).abs() < 1e-6);
    }

    #[test]
    fn truncated_and_empty_games_are_excluded() {
        let games = vec![
            ValueGame {
                placement: None,
                samples: vec![ValueSample {
                    turn: 1,
                    value: 0.3,
                }],
            },
            ValueGame {
                placement: Some(1),
                samples: Vec::new(),
            },
            game(2, &[(1, 0.5)]),
        ];
        let report = build_report(&games, 1);
        assert_eq!(report.decisions, 1);
        assert_eq!(report.truncated, 1);
        assert_eq!(report.games_without_samples, 1);
    }

    #[test]
    fn affine_scale_bias_is_reported() {
        // 目标在 [0,1]，价值头输出放大约 10 倍但排序正确：应给出尺度偏差结论。
        let games = vec![
            game(1, &[(1, 10.0)]),
            game(2, &[(1, 60.0 / 7.0)]),
            game(3, &[(1, 50.0 / 7.0)]),
            game(8, &[(1, 0.0)]),
        ];
        let report = build_report(&games, 0);
        assert!(report.verdict.contains("尺度偏差"));
        assert!(report.slope < 0.2);
        assert!((report.spearman - 1.0).abs() < 1e-6);
    }

    #[test]
    fn average_ranks_handle_ties() {
        let ranks = average_ranks(&[1.0, 2.0, 2.0, 3.0]);
        assert!((ranks[0] - 1.0).abs() < 1e-9);
        assert!((ranks[1] - 2.5).abs() < 1e-9);
        assert!((ranks[2] - 2.5).abs() < 1e-9);
        assert!((ranks[3] - 4.0).abs() < 1e-9);
    }
}
