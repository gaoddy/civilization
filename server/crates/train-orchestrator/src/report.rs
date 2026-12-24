//! 报告生成：结构化 `Report` 与落盘 `report.md`。
//!
//! 客户端只展示接口返回的结构化数据；Markdown 由服务端同一份数据生成，
//! 不要求客户端做统计。

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::error::HubError;
use crate::model::{
    GameDetail, GameSource, MetricPoint, MetricSeries, MetricsSummary, Report, STAGE_KEYS, Stats4,
    stage_name,
};
use crate::run_dir::{HubPaths, load_meta, load_stages, summarize};
use crate::stats::{self, NameMap};

/// 报告的指标曲线：客户端按固定顺序展示三个对局指标。
const CURVE_METRICS: [&str; 3] = ["mean_placement", "top4_rate", "win_rate"];
/// 训练指标曲线：来自 `full-game/run/metrics.jsonl`，与对局明细无关，不按角色拆分。
const TRAIN_METRICS: [&str; 3] = ["entropy", "lr", "grad_norm"];
/// 曲线按对局序号分桶的目标数量；点数过多时折线图不可读。
const CURVE_BUCKETS: usize = 20;

/// 运行详情里的指标摘要：只含锚点摘要；角色曲线按明细聚合，只在报告页读取。
pub fn public_metrics(paths: &HubPaths, catalog_hash: &str, run_id: &str) -> MetricsSummary {
    let run_dir = paths.run_dir(catalog_hash, run_id);
    MetricsSummary {
        series: Vec::new(),
        anchors: stats::anchor_summaries(&run_dir.join("full-game/eval.json")),
    }
}

/// 训练指标与训练明细所在的 `full-game` 目录；复用完整对局时取旧 run。
fn train_full_game_dir(paths: &HubPaths, catalog_hash: &str, run_id: &str) -> PathBuf {
    let run_dir = paths.run_dir(catalog_hash, run_id);
    load_meta(paths, catalog_hash, run_id)
        .and_then(|meta| crate::stages::resolve_reuse(paths, &meta.params).ok())
        .and_then(|reuse| reuse.full_game)
        .unwrap_or_else(|| run_dir.join("full-game"))
}

/// 按角色从对局明细聚合曲线：每个指标每个角色一条；
/// `role` 为空时给出全部角色的曲线。`by_episode` 为真按训练局序排序，否则按文件顺序。
fn role_curves(games: &[GameDetail], role: Option<&str>, by_episode: bool) -> Vec<MetricSeries> {
    // 只计有名次的座位；横轴为对局序号（训练取 episode_index，评测取文件中的第几局）。
    let mut ordered: Vec<(u64, &GameDetail)> = games
        .iter()
        .enumerate()
        .filter(|(_, game)| game.seats.iter().any(|seat| seat.placement.is_some()))
        .map(|(index, game)| {
            let ordinal = if by_episode {
                game.episode_index
                    .map(|value| value + 1)
                    .unwrap_or(index as u64 + 1)
            } else {
                index as u64 + 1
            };
            (ordinal, game)
        })
        .collect();
    ordered.sort_by_key(|(ordinal, _)| *ordinal);
    if ordered.is_empty() {
        return Vec::new();
    }
    let roles: BTreeSet<String> = ordered
        .iter()
        .flat_map(|(_, game)| game.seats.iter())
        .filter(|seat| seat.placement.is_some())
        .map(|seat| seat.role.clone())
        .filter(|seat_role| role.is_none_or(|selected| selected == seat_role))
        .collect();
    let mut ordered_roles: Vec<String> = roles.into_iter().collect();
    ordered_roles.sort_by_key(|role| (hero_role_rank(role), role.clone()));
    let bucket_size = ordered.len().div_ceil(CURVE_BUCKETS).max(1);
    let mut series = Vec::new();
    for role in ordered_roles {
        let buckets: Vec<(f64, Vec<f64>)> = ordered
            .chunks(bucket_size)
            .filter_map(|chunk| {
                let x = chunk
                    .last()
                    .map(|(ordinal, _)| *ordinal)
                    .unwrap_or_default() as f64;
                let placements: Vec<f64> = chunk
                    .iter()
                    .flat_map(|(_, game)| game.seats.iter())
                    .filter(|seat| seat.role == role)
                    .filter_map(|seat| seat.placement.map(f64::from))
                    .collect();
                (!placements.is_empty()).then_some((x, placements))
            })
            .collect();
        if buckets.is_empty() {
            continue;
        }
        for metric in CURVE_METRICS {
            let points = buckets
                .iter()
                .map(|(x, placements)| {
                    let total = placements.len() as f64;
                    let y = match metric {
                        "mean_placement" => placements.iter().sum::<f64>() / total,
                        "top4_rate" => {
                            placements.iter().filter(|value| **value <= 4.0).count() as f64 / total
                        }
                        _ => {
                            placements.iter().filter(|value| **value == 1.0).count() as f64 / total
                        }
                    };
                    MetricPoint { x: *x, y }
                })
                .collect();
            series.push(MetricSeries {
                name: metric.to_string(),
                role: role.clone(),
                points,
            });
        }
    }
    series
}

/// 读取 `full-game/run/metrics.jsonl` 的训练指标曲线；`role` 留空表示训练整体指标。
/// 文件不存在（旧 run 或未产出训练指标）时返回空。
fn training_curves(paths: &HubPaths, catalog_hash: &str, run_id: &str) -> Vec<MetricSeries> {
    let path = train_full_game_dir(paths, catalog_hash, run_id).join("run/metrics.jsonl");
    let Ok(data) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut series: Vec<Vec<MetricPoint>> = vec![Vec::new(); TRAIN_METRICS.len()];
    for line in data.lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let x = value
            .get("round")
            .and_then(Value::as_f64)
            .or_else(|| value.get("step").and_then(Value::as_f64));
        let Some(x) = x else {
            continue;
        };
        for (index, key) in TRAIN_METRICS.iter().enumerate() {
            if let Some(y) = value.get(*key).and_then(Value::as_f64) {
                series[index].push(MetricPoint { x, y });
            }
        }
    }
    TRAIN_METRICS
        .iter()
        .zip(series)
        .filter(|(_, points)| !points.is_empty())
        .map(|(name, points)| MetricSeries {
            name: (*name).to_string(),
            role: String::new(),
            points,
        })
        .collect()
}

/// 组装完整报告；`source` 为 `eval` 或 `train`。
pub fn build(
    paths: &HubPaths,
    catalog_hash: &str,
    run_id: &str,
    source: GameSource,
    role: Option<&str>,
) -> Result<Report, HubError> {
    let run_dir = paths.run_dir(catalog_hash, run_id);
    if !run_dir.is_dir() {
        return Err(HubError::NotFound(format!("run 不存在：{run_id}")));
    }
    let names = NameMap::load(&paths.repo_root);
    let detail_path = match source {
        GameSource::Train => {
            train_full_game_dir(paths, catalog_hash, run_id).join(source.file_name())
        }
        GameSource::Eval => run_dir.join("full-game").join(source.file_name()),
    };
    let details = stats::load_details(&detail_path);
    let games = &details.games;
    let alive = load_meta(paths, catalog_hash, run_id)
        .map(|meta| crate::process::is_alive(meta.pid))
        .unwrap_or(false);
    let summary = summarize(paths, catalog_hash, run_id, alive);
    let meta = load_meta(paths, catalog_hash, run_id);
    let stages = load_stages(paths, catalog_hash, run_id);
    let (economy_rows, _) = stats::economy_rows(games, None, &names, 0, 100);
    Ok(Report {
        run: summary,
        meta,
        stages: stages.clone(),
        metrics: MetricsSummary {
            series: role_curves(games, role, source == GameSource::Train)
                .into_iter()
                .chain(training_curves(paths, catalog_hash, run_id))
                .collect(),
            anchors: stats::anchor_summaries(&run_dir.join("full-game/eval.json")),
        },
        heroes: stats::hero_stats(games, role, &names),
        champion_stats: stats::champion_stats(games, &names),
        champions: stats::champions(games, &names, 100),
        board_combos: stats::board_combos(games, &names, 20),
        card_stats: stats::card_stats(games, role, &names),
        economy_averages: stats::economy_averages(games)
            .into_iter()
            .filter(|row| role.is_none_or(|role| row.role == role))
            .collect(),
        economy_distributions: stats::economy_distributions(games)
            .into_iter()
            .filter(|row| role.is_none_or(|role| row.role == role))
            .collect(),
        economy_rows,
        source: source.as_str().to_string(),
        games_total: games.len(),
        skipped_lines: details.skipped_lines,
    })
}

/// 最强棋盘组合里的随从标签：可选等级（星级）前缀与金色后缀。
fn combo_card_label(card: &crate::model::BoardComboCard, include_golden: bool) -> String {
    let mut label = String::new();
    if let Some(level) = card.level {
        label.push_str(&format!("{level}星 "));
    }
    label.push_str(&card.name);
    if include_golden && card.golden {
        label.push_str("（金色）");
    }
    label
}

/// 写 `report.md`；供 `report` 阶段与手动重新生成调用。
pub fn write_markdown(paths: &HubPaths, catalog_hash: &str, run_id: &str) -> Result<(), HubError> {
    let report = build(paths, catalog_hash, run_id, GameSource::Train, None)?;
    let run_dir = paths.run_dir(catalog_hash, run_id);
    let mut text = String::new();
    text.push_str(&format!("# 训练报告：{run_id}\n\n"));
    text.push_str(&format!(
        "- 状态：{:?}，进度 {}/{}\n",
        report.run.status, report.run.progress.done, report.run.progress.total
    ));
    if let Some(meta) = &report.meta {
        text.push_str(&format!("- 开始时间：{}\n", meta.created_at));
        text.push_str(&format!("- 提交：{}\n", meta.commit));
    }
    text.push_str(&format!(
        "- 训练明细：{} 局（跳过坏行 {}）\n\n",
        report.games_total, report.skipped_lines
    ));

    text.push_str(
        "## 阶段\n\n| 阶段 | 状态 | 备注 | 开始 | 结束 |\n| --- | --- | --- | --- | --- |\n",
    );
    for stage in &report.stages {
        text.push_str(&format!(
            "| {} | {:?} | {} | {} | {} |\n",
            stage_name(&stage.stage),
            stage.status,
            stage.note.as_deref().unwrap_or("-"),
            stage.started_at.as_deref().unwrap_or("-"),
            stage.ended_at.as_deref().unwrap_or("-")
        ));
    }

    write_diagnostics(&mut text, paths, catalog_hash, run_id);
    write_final_eval(&mut text, &run_dir.join("full-game/eval.json"));
    write_snapshot_eval(&mut text, &run_dir.join("full-game/snapshots/eval.json"));

    // 英雄名次按座位角色拆开：学习方、联盟与固定锚点的英雄分布与名次口径不同，
    // 混在一张表里会把策略偏好读成英雄分配不均。
    let train_detail_path =
        train_full_game_dir(paths, catalog_hash, run_id).join("train-games.jsonl");
    let train_details = stats::load_details(&train_detail_path);
    let names = NameMap::load(&paths.repo_root);
    let roles: BTreeSet<String> = train_details
        .games
        .iter()
        .flat_map(|game| game.seats.iter())
        .map(|seat| seat.role.clone())
        .collect();
    let mut ordered_roles: Vec<String> = roles.into_iter().collect();
    ordered_roles.sort_by_key(|role| (hero_role_rank(role), role.clone()));
    text.push_str("\n## 英雄名次\n");
    if ordered_roles.is_empty() {
        text.push_str("\n暂无可统计的英雄名次。\n");
    }
    for role in ordered_roles {
        let heroes = stats::hero_stats(&train_details.games, Some(role.as_str()), &names);
        if heroes.is_empty() {
            continue;
        }
        text.push_str(&format!(
            "\n### {}（{}）\n\n| 英雄 | 局数 | 名次最小 | 名次中位 | 名次最大 | 平均名次 | 第一名率 | 前四率 |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n",
            hero_role_label(&role),
            role
        ));
        for hero in heroes.iter().take(30) {
            let stats = hero.placement_stats;
            text.push_str(&format!(
                "| {} | {} | {:.0} | {:.1} | {:.0} | {:.2} | {:.2}% | {:.2}% |\n",
                hero.name,
                hero.games,
                stats.min,
                stats.median,
                stats.max,
                hero.mean_placement,
                hero.win_rate * 100.0,
                hero.top4_rate * 100.0
            ));
        }
    }

    text.push_str("\n## 冠军随从\n\n| 随从 | 出现率 | 攻击最小 | 攻击中位 | 攻击最大 | 平均攻击 | 生命最小 | 生命中位 | 生命最大 | 平均生命 | 金色占比 |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n");
    for card in report.champion_stats.iter().take(30) {
        let attack = card.attack_stats;
        let health = card.health_stats;
        text.push_str(&format!(
            "| {} | {:.2}% | {:.0} | {:.0} | {:.0} | {:.1} | {:.0} | {:.0} | {:.0} | {:.1} | {:.1}% |\n",
            card.name,
            card.appearance_rate * 100.0,
            attack.min,
            attack.median,
            attack.max,
            card.mean_attack,
            health.min,
            health.median,
            health.max,
            card.mean_health,
            card.golden_rate * 100.0
        ));
    }

    text.push_str("\n## 最强棋盘组合\n\n");
    if report.board_combos.is_empty() {
        text.push_str("暂无可统计的冠军终局棋盘。\n");
    } else {
        text.push_str(
            "按冠军终局棋盘的随从组合归并，战力为随从攻击与生命之和；代表随从取该组合最高战力的一次实例，随从名前的数字为等级（星级）。\n\n",
        );
        text.push_str(
            "| 排名 | 组合 | 出现次数 | 最高战力 | 平均战力 | 常用英雄 | 代表随从（攻/血） |\n| --- | --- | --- | --- | --- | --- | --- |\n",
        );
        for (index, combo) in report.board_combos.iter().enumerate() {
            let cards = combo
                .cards
                .iter()
                .map(|card| combo_card_label(card, true))
                .collect::<Vec<_>>()
                .join(" + ");
            let body = combo
                .cards
                .iter()
                .map(|card| {
                    format!(
                        "{} {}/{}",
                        combo_card_label(card, false),
                        card.attack,
                        card.health
                    )
                })
                .collect::<Vec<_>>()
                .join("、");
            let hero = combo.hero_name.as_deref().unwrap_or("-");
            text.push_str(&format!(
                "| {} | {} | {} | {} | {:.1} | {} | {} |\n",
                index + 1,
                cards,
                combo.appearances,
                combo.max_power,
                combo.mean_power,
                hero,
                body
            ));
        }
    }

    text.push_str("\n## 座位经济（按角色分布）\n\n| 角色 | 座位数 | 指标 | 最小 | 中位 | 最大 | 平均 |\n| --- | --- | --- | --- | --- | --- | --- |\n");
    for row in &report.economy_distributions {
        for (index, metric) in row.metrics.iter().enumerate() {
            let stats = metric.stats;
            let (role, seats) = if index == 0 {
                (row.role.as_str(), row.seats.to_string())
            } else {
                ("", String::new())
            };
            if metric.metric == "金币利用率" {
                text.push_str(&format!(
                    "| {role} | {seats} | {} | {:.2} | {:.2} | {:.2} | {:.2} |\n",
                    metric.metric, stats.min, stats.median, stats.max, stats.mean
                ));
            } else {
                text.push_str(&format!(
                    "| {role} | {seats} | {} | {:.1} | {:.1} | {:.1} | {:.1} |\n",
                    metric.metric, stats.min, stats.median, stats.max, stats.mean
                ));
            }
        }
    }

    let path = paths.run_dir(catalog_hash, run_id).join("report.md");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| HubError::Internal(format!("创建报告目录失败：{error}")))?;
    }
    fs::write(&path, text)
        .map_err(|error| HubError::Internal(format!("写入报告失败 {}：{error}", path.display())))
}

/// `eval.json` 里的一个锚点结果。
struct AnchorEval {
    anchor: String,
    games: u64,
    mean: f64,
    advantage: f64,
    advantage_ci95: f64,
    wins: u64,
    losses: u64,
}

/// `eval.json` 里的一个检查点结果。
struct CheckpointEval {
    name: String,
    primary_anchor: String,
    primary_games: u64,
    games: u64,
    mean_placement: f64,
    anchor_mean: f64,
    advantage: f64,
    advantage_ci95: f64,
    win_rate: f64,
    top4_rate: f64,
    truncated: u64,
    anchors: Vec<AnchorEval>,
}

/// 一个评测文件（最终评测或快照评选）。
struct EvalFile {
    seeds: u64,
    learner_seats: u64,
    decode: String,
    best: String,
    checkpoints: Vec<CheckpointEval>,
}

fn u64_at(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn f64_at(value: &Value, key: &str) -> f64 {
    value.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn str_at<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// 检查点名取权重目录名：`.../snapshots/00040/deploy.safetensors` → `00040`；
/// 训练终点 `.../full-game/deploy.safetensors` 记为 `final`。
fn checkpoint_name(path: &str) -> String {
    let name = Path::new(path)
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if name == "full-game" {
        "final".to_string()
    } else {
        name.to_string()
    }
}

fn checkpoint_eval(checkpoint: &Value) -> Option<CheckpointEval> {
    let report = checkpoint.get("report")?;
    let anchors = report
        .get("anchors")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .map(|row| AnchorEval {
                    anchor: str_at(row, "anchor").to_string(),
                    games: u64_at(row, "games"),
                    mean: f64_at(row, "mean"),
                    advantage: f64_at(row, "advantage"),
                    advantage_ci95: f64_at(row, "advantage_ci95"),
                    wins: u64_at(row, "wins"),
                    losses: u64_at(row, "losses"),
                })
                .collect()
        })
        .unwrap_or_default();
    Some(CheckpointEval {
        name: checkpoint_name(str_at(checkpoint, "path")),
        primary_anchor: str_at(report, "primary_anchor").to_string(),
        primary_games: u64_at(report, "primary_games"),
        games: u64_at(report, "games"),
        mean_placement: f64_at(report, "mean_placement"),
        anchor_mean: f64_at(report, "anchor_mean"),
        advantage: f64_at(report, "advantage"),
        advantage_ci95: f64_at(report, "advantage_ci95"),
        win_rate: f64_at(report, "win_rate"),
        top4_rate: f64_at(report, "top4_rate"),
        truncated: u64_at(report, "truncated"),
        anchors,
    })
}

fn load_eval(path: &Path) -> Option<EvalFile> {
    let data = fs::read(path).ok()?;
    let value = serde_json::from_slice::<Value>(&data).ok()?;
    let checkpoints = value
        .get("checkpoints")?
        .as_array()?
        .iter()
        .filter_map(checkpoint_eval)
        .collect();
    Some(EvalFile {
        seeds: u64_at(&value, "seeds"),
        learner_seats: u64_at(&value, "learner_seats"),
        decode: value
            .get("decode")
            .map(|decode| str_at(decode, "mode").to_string())
            .unwrap_or_else(|| "unknown".to_string()),
        best: str_at(&value, "best").to_string(),
        checkpoints,
    })
}

/// 座位角色的展示名。
fn hero_role_label(role: &str) -> &str {
    match role {
        "learner" => "学习方",
        "heuristic" => "启发式",
        "league" => "联盟",
        "anchor" => "锚点",
        "weak_greedy" => "弱贪心",
        "random" => "随机",
        other => other,
    }
}

/// 英雄名次分角色表的固定排序。
fn hero_role_rank(role: &str) -> u8 {
    match role {
        "learner" => 0,
        "heuristic" => 1,
        "weak_greedy" => 2,
        "league" => 3,
        "anchor" => 4,
        "random" => 5,
        _ => 6,
    }
}

/// 一条自动诊断。
struct DiagnosticCheck {
    name: &'static str,
    level: &'static str,
    detail: String,
}

/// 训练曲线里的健康标记：跳过更新数、NaN 数、最大截断率。
fn metrics_health(path: &Path) -> Option<(u64, u64, f64)> {
    let data = fs::read_to_string(path).ok()?;
    let mut skipped = 0u64;
    let mut nan = 0u64;
    let mut truncation: f64 = 0.0;
    for line in data.lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        skipped += f64_at(&value, "skipped_updates") as u64;
        nan += f64_at(&value, "nan_count") as u64;
        truncation = truncation.max(f64_at(&value, "truncation_rate"));
    }
    Some((skipped, nan, truncation))
}

/// 写自动诊断：塌缩、时代推进、金币利用率、快照退化与异常值。
fn write_diagnostics(text: &mut String, paths: &HubPaths, catalog_hash: &str, run_id: &str) {
    let run_dir = paths.run_dir(catalog_hash, run_id);
    let train_dir = train_full_game_dir(paths, catalog_hash, run_id);
    let mut checks: Vec<DiagnosticCheck> = Vec::new();

    match metrics_health(&train_dir.join("run/metrics.jsonl")) {
        Some((skipped, nan, truncation)) => {
            // 跳过更新是批次不足 min_update_decisions 的正常路径，只在详情里显示，
            // 不单独判为注意；只有 NaN 或截断才需要人工关注。
            let level = if nan > 0 {
                "失败"
            } else if truncation > 0.0 {
                "注意"
            } else {
                "通过"
            };
            checks.push(DiagnosticCheck {
                name: "训练健康",
                level,
                detail: format!("跳过更新 {skipped}，NaN {nan}，最大截断率 {truncation:.3}"),
            });
        }
        None => checks.push(DiagnosticCheck {
            name: "训练健康",
            level: "注意",
            detail: "没有训练曲线 metrics.jsonl".to_string(),
        }),
    }

    let details = stats::load_details(&run_dir.join("full-game/eval-games.jsonl"));
    let learner: Vec<&crate::model::SeatDetail> = details
        .games
        .iter()
        .flat_map(|game| game.seats.iter())
        .filter(|seat| seat.role == "learner")
        .collect();
    if learner.is_empty() {
        checks.push(DiagnosticCheck {
            name: "经济动作",
            level: "注意",
            detail: "没有 eval-games.jsonl，经济与时代检查跳过".to_string(),
        });
    } else {
        let rerolls: Vec<f64> = learner
            .iter()
            .map(|seat| f64::from(seat.economy.rerolls))
            .collect();
        let sells: Vec<f64> = learner
            .iter()
            .map(|seat| f64::from(seat.economy.sells))
            .collect();
        let upgrades: Vec<f64> = learner
            .iter()
            .map(|seat| f64::from(seat.economy.era_upgrades))
            .collect();
        let reroll_median = Stats4::of(&rerolls).median;
        let sell_median = Stats4::of(&sells).median;
        let upgrade_median = Stats4::of(&upgrades).median;
        let level = if reroll_median == 0.0 && sell_median == 0.0 && upgrade_median == 0.0 {
            "失败"
        } else if reroll_median == 0.0 || sell_median == 0.0 || upgrade_median == 0.0 {
            "注意"
        } else {
            "通过"
        };
        checks.push(DiagnosticCheck {
            name: "经济动作",
            level,
            detail: format!(
                "刷新中位 {reroll_median:.1}，出售中位 {sell_median:.1}，升时代中位 {upgrade_median:.1}"
            ),
        });

        let utilization: Vec<f64> = learner
            .iter()
            .map(|seat| {
                let earned = f64::from(seat.economy.gold_earned);
                if earned > 0.0 {
                    f64::from(seat.economy.gold_spent) / earned
                } else {
                    0.0
                }
            })
            .collect();
        let utilization_mean = Stats4::of(&utilization).mean;
        let level = if utilization_mean < 0.6 {
            "失败"
        } else if utilization_mean < 0.8 {
            "注意"
        } else {
            "通过"
        };
        checks.push(DiagnosticCheck {
            name: "金币利用率",
            level,
            detail: format!("支出/收入 {:.2}", utilization_mean),
        });

        let upgrade_total: u32 = learner
            .iter()
            .map(|seat| u32::from(seat.economy.era_upgrades))
            .sum();
        let max_era = learner.iter().map(|seat| seat.era).max().unwrap_or(0);
        let level = if upgrade_total == 0 && max_era <= 1 {
            "失败"
        } else {
            "通过"
        };
        checks.push(DiagnosticCheck {
            name: "时代推进",
            level,
            detail: format!("学习方升时代 {upgrade_total} 次，终局最高时代 {max_era}"),
        });
    }

    let train_details = stats::load_details(&train_dir.join("train-games.jsonl"));
    let eval_max_attack = details
        .games
        .iter()
        .flat_map(|game| game.seats.iter())
        .flat_map(|seat| seat.board.iter())
        .map(|minion| minion.attack)
        .max()
        .unwrap_or(0);
    let train_max_attack = train_details
        .games
        .iter()
        .flat_map(|game| game.seats.iter())
        .flat_map(|seat| seat.board.iter())
        .map(|minion| minion.attack)
        .max()
        .unwrap_or(0);
    let max_attack = eval_max_attack.max(train_max_attack);
    let level = if max_attack > 1_000_000 {
        "注意"
    } else {
        "通过"
    };
    checks.push(DiagnosticCheck {
        name: "数值异常",
        level,
        detail: format!(
            "全座位最大攻击 {max_attack}（训练 {train_max_attack}，评测 {eval_max_attack}）"
        ),
    });

    if let Some(eval) = load_eval(&run_dir.join("full-game/snapshots/eval.json"))
        && let Some(best) = eval
            .checkpoints
            .iter()
            .max_by(|left, right| left.advantage.total_cmp(&right.advantage))
        && let Some(final_checkpoint) = eval
            .checkpoints
            .iter()
            .find(|checkpoint| checkpoint.name == "final")
    {
        let drop = best.advantage - final_checkpoint.advantage;
        checks.push(DiagnosticCheck {
            name: "后期退化",
            level: if drop > 0.15 { "注意" } else { "通过" },
            detail: format!(
                "最优 {} {:+.2}，训练终点 final {:+.2}",
                best.name, best.advantage, final_checkpoint.advantage
            ),
        });
    }

    if let Some(eval) = load_eval(&run_dir.join("full-game/eval.json"))
        && let Some(checkpoint) = eval.checkpoints.first()
    {
        let lower = checkpoint.advantage - checkpoint.advantage_ci95;
        checks.push(DiagnosticCheck {
            name: "验收优势",
            level: if lower <= 0.0 { "注意" } else { "通过" },
            detail: format!(
                "主锚点 {}，优势 {:+.2} ±{:.2}",
                checkpoint.primary_anchor, checkpoint.advantage, checkpoint.advantage_ci95
            ),
        });
    }

    text.push_str("\n## 诊断\n\n| 检查 | 结果 | 说明 |\n| --- | --- | --- |\n");
    for check in checks {
        text.push_str(&format!(
            "| {} | {} | {} |\n",
            check.name, check.level, check.detail
        ));
    }
}

/// 写「最终评测」：验收口径的锚点结果，缺失时跳过。
fn write_final_eval(text: &mut String, path: &Path) {
    let Some(eval) = load_eval(path) else {
        return;
    };
    let Some(checkpoint) = eval.checkpoints.first() else {
        return;
    };
    text.push_str("\n## 最终评测\n\n");
    text.push_str(&format!("- 验收检查点：`{}`\n", checkpoint.name));
    text.push_str(&format!(
        "- 种子：{}，学习座位：{}，解码：{}，截断：{}\n",
        eval.seeds, eval.learner_seats, eval.decode, checkpoint.truncated
    ));
    text.push_str(&format!(
        "- 主锚点 {}：{} 局，学习方平均名次 {:.2}，吃鸡：{:.2}%，前四：{:.2}%\n",
        checkpoint.primary_anchor,
        checkpoint.primary_games,
        checkpoint.mean_placement,
        checkpoint.win_rate * 100.0,
        checkpoint.top4_rate * 100.0
    ));
    if checkpoint.games > checkpoint.primary_games {
        text.push_str(&format!("- 全部锚点：{} 局\n", checkpoint.games));
    }
    if !checkpoint.anchors.is_empty() {
        text.push_str(
            "\n| 锚点 | 局数 | 锚点名次 | 优势 | 95% 区间 | 胜/负 |\n| --- | --- | --- | --- | --- | --- |\n",
        );
        for anchor in &checkpoint.anchors {
            text.push_str(&format!(
                "| {} | {} | {:.2} | {:+.2} | ±{:.2} | {}/{} |\n",
                anchor.anchor,
                anchor.games,
                anchor.mean,
                anchor.advantage,
                anchor.advantage_ci95,
                anchor.wins,
                anchor.losses
            ));
        }
    }
}

/// 写「快照评选」：各快照的粗排序与最佳检查点，缺失时跳过。
fn write_snapshot_eval(text: &mut String, path: &Path) {
    let Some(eval) = load_eval(path) else {
        return;
    };
    if eval.checkpoints.is_empty() {
        return;
    }
    let best = checkpoint_name(&eval.best);
    text.push_str("\n## 快照评选\n\n");
    text.push_str(&format!(
        "- 种子：{}，锚点：{}，最佳检查点：`{}`\n",
        eval.seeds,
        eval.checkpoints
            .first()
            .map(|checkpoint| checkpoint.primary_anchor.as_str())
            .unwrap_or("unknown"),
        best
    ));
    text.push_str(
        "\n| 快照 | 局数 | 平均名次 | 锚点名次 | 优势 | 95% 区间 | 吃鸡 | 前四 |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n",
    );
    for checkpoint in &eval.checkpoints {
        let mark = if checkpoint.name == best { "★ " } else { "" };
        text.push_str(&format!(
            "| {mark}{} | {} | {:.2} | {:.2} | {:+.2} | ±{:.2} | {:.2}% | {:.2}% |\n",
            checkpoint.name,
            checkpoint.games,
            checkpoint.mean_placement,
            checkpoint.anchor_mean,
            checkpoint.advantage,
            checkpoint.advantage_ci95,
            checkpoint.win_rate * 100.0,
            checkpoint.top4_rate * 100.0
        ));
    }
}

/// 已完成阶段数，供测试与摘要使用。
pub fn done_count(stages: &[crate::model::StageState]) -> usize {
    stages.iter().filter(|stage| stage.status.is_done()).count()
}

/// 阶段总数。
pub fn total_stages() -> usize {
    STAGE_KEYS.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run_dir::HubPaths;

    #[test]
    fn combo_card_label_includes_level() {
        let card = crate::model::BoardComboCard {
            card_id: "m1".into(),
            name: "甲".into(),
            level: Some(6),
            golden: true,
            attack: 10,
            health: 20,
        };
        assert_eq!(combo_card_label(&card, true), "6星 甲（金色）");
        assert_eq!(combo_card_label(&card, false), "6星 甲");
        let unknown = crate::model::BoardComboCard {
            level: None,
            golden: false,
            ..card
        };
        assert_eq!(combo_card_label(&unknown, true), "甲");
    }

    fn unique_root(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("系统时钟")
            .as_nanos();
        std::env::temp_dir().join(format!("admin-report-{tag}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn markdown_includes_eval_sections() {
        let paths = HubPaths::new(unique_root("eval"));
        let hash = crate::catalog::current_catalog_hash();
        let run_dir = paths.run_dir(&hash, "run-1");
        fs::create_dir_all(run_dir.join("full-game/snapshots")).expect("创建目录");
        let final_eval = serde_json::json!({
            "seeds": 2000,
            "learner_seats": 8,
            "decode": {"mode": "greedy"},
            "best": "/tmp/run-1/full-game/deploy.safetensors",
            "checkpoints": [{
                "path": "/tmp/run-1/full-game/deploy.safetensors",
                "report": {
                    "primary_anchor": "heuristic",
                    "primary_games": 2000,
                    "games": 4000,
                    "mean_placement": 4.146,
                    "anchor_mean": 4.55,
                    "advantage": 0.4046,
                    "advantage_ci95": 0.0965,
                    "win_rate": 0.128,
                    "top4_rate": 0.5415,
                    "truncated": 0,
                    "anchors": [{
                        "anchor": "heuristic",
                        "games": 2000,
                        "mean": 4.55,
                        "advantage": 0.4046,
                        "advantage_ci95": 0.0965,
                        "wins": 1083,
                        "losses": 917
                    }]
                }
            }]
        });
        let snapshot_eval = serde_json::json!({
            "seeds": 300,
            "best": "/tmp/run-1/full-game/snapshots/00040/deploy.safetensors",
            "checkpoints": [
                {
                    "path": "/tmp/run-1/full-game/snapshots/00020/deploy.safetensors",
                    "report": {
                        "primary_anchor": "heuristic",
                        "games": 300,
                        "mean_placement": 4.02,
                        "anchor_mean": 4.57,
                        "advantage": 0.55,
                        "advantage_ci95": 0.23,
                        "win_rate": 0.1167,
                        "top4_rate": 0.5933,
                        "truncated": 0,
                        "anchors": []
                    }
                },
                {
                    "path": "/tmp/run-1/full-game/snapshots/00040/deploy.safetensors",
                    "report": {
                        "primary_anchor": "heuristic",
                        "games": 300,
                        "mean_placement": 4.0,
                        "anchor_mean": 4.57,
                        "advantage": 0.58,
                        "advantage_ci95": 0.23,
                        "win_rate": 0.1233,
                        "top4_rate": 0.59,
                        "truncated": 0,
                        "anchors": []
                    }
                }
            ]
        });
        fs::write(run_dir.join("full-game/eval.json"), final_eval.to_string()).expect("写最终评测");
        fs::write(
            run_dir.join("full-game/snapshots/eval.json"),
            snapshot_eval.to_string(),
        )
        .expect("写快照评选");

        write_markdown(&paths, &hash, "run-1").expect("生成报告");

        let text = fs::read_to_string(run_dir.join("report.md")).expect("读取报告");
        assert!(text.contains("## 最终评测"), "{text}");
        assert!(
            text.contains("| heuristic | 2000 | 4.55 | +0.40 | ±0.10 | 1083/917 |"),
            "{text}"
        );
        assert!(text.contains("## 快照评选"), "{text}");
        assert!(text.contains("最佳检查点：`00040`"), "{text}");
        assert!(text.contains("| ★ 00040 |"), "{text}");
        assert!(
            text.contains("- 主锚点 heuristic：2000 局，学习方平均名次 4.15"),
            "{text}"
        );
        assert!(text.contains("- 全部锚点：4000 局"), "{text}");
        assert!(text.contains("- 验收检查点：`final`"), "{text}");
    }

    fn detail_game(
        seed: u64,
        placement: u8,
        attack: i32,
        health: i32,
        earned: u32,
        spent: u32,
    ) -> serde_json::Value {
        serde_json::json!({
            "schema": 1,
            "source": "train",
            "run_id": "run-1",
            "seed": seed,
            "learner_seat": 0,
            "truncated": false,
            "complete": true,
            "turn": 20,
            "champion_seat": 0,
            "seats": [{
                "seat": 0,
                "role": "learner",
                "hero_id": "alpha",
                "placement": placement,
                "era": 1,
                "hp": 0,
                "eliminated": false,
                "board": [{
                    "position": 0,
                    "card_id": "m1",
                    "golden": false,
                    "attack": attack,
                    "health": health,
                    "keywords": []
                }],
                "economy": {
                    "gold_earned": earned,
                    "gold_spent": spent,
                    "final_gold": 0,
                    "rerolls": 0,
                    "buys": 0,
                    "sells": 0,
                    "cards_played": 0,
                    "era_upgrades": 0,
                    "era_upgrade_turns": [],
                    "hero_power_uses": 0,
                    "minion_ability_uses": 0,
                    "damage_dealt": 0
                }
            }]
        })
    }

    /// 按角色与局序构造对局明细：每个座位给角色与名次。
    fn role_game(episode: u64, seats: &[(&str, Option<u8>)]) -> GameDetail {
        let base = detail_game(episode + 1, 1, 5, 5, 100, 60);
        let template = base["seats"][0].clone();
        let mut game = base;
        game["seats"] = Value::Array(
            seats
                .iter()
                .enumerate()
                .map(|(index, (role, placement))| {
                    let mut seat = template.clone();
                    seat["seat"] = serde_json::json!(index);
                    seat["role"] = serde_json::json!(*role);
                    seat["placement"] = serde_json::json!(placement);
                    seat
                })
                .collect(),
        );
        game["episode_index"] = serde_json::json!(episode);
        serde_json::from_value(game).expect("反序列化对局明细")
    }

    #[test]
    fn curves_aggregate_by_role_and_episode_order() {
        // 乱序传入，按 episode_index 排序后每个角色一条曲线。
        let games = vec![
            role_game(2, &[("learner", Some(3)), ("heuristic", Some(6))]),
            role_game(0, &[("learner", Some(1)), ("heuristic", Some(8))]),
            role_game(3, &[("learner", Some(4)), ("heuristic", Some(5))]),
            role_game(1, &[("learner", Some(2)), ("heuristic", Some(7))]),
        ];
        let series = role_curves(&games, None, true);
        assert_eq!(series.len(), 6, "三个指标 × 两个角色");
        let names: Vec<(&str, &str)> = series
            .iter()
            .map(|item| (item.name.as_str(), item.role.as_str()))
            .collect();
        assert_eq!(
            names,
            vec![
                ("mean_placement", "learner"),
                ("top4_rate", "learner"),
                ("win_rate", "learner"),
                ("mean_placement", "heuristic"),
                ("top4_rate", "heuristic"),
                ("win_rate", "heuristic"),
            ]
        );
        let learner: Vec<(f64, f64)> = series[0]
            .points
            .iter()
            .map(|point| (point.x, point.y))
            .collect();
        assert_eq!(
            learner,
            vec![(1.0, 1.0), (2.0, 2.0), (3.0, 3.0), (4.0, 4.0)],
            "学习者平均名次应按训练局序排列"
        );
        let learner_win: Vec<f64> = series[2].points.iter().map(|point| point.y).collect();
        assert_eq!(learner_win, vec![1.0, 0.0, 0.0, 0.0]);
        let heuristic_placement: Vec<f64> = series[3].points.iter().map(|point| point.y).collect();
        assert_eq!(heuristic_placement, vec![8.0, 7.0, 6.0, 5.0]);

        let only_heuristic = role_curves(&games, Some("heuristic"), true);
        assert_eq!(only_heuristic.len(), 3);
        assert!(only_heuristic.iter().all(|item| item.role == "heuristic"));
        assert!(role_curves(&games, Some("league"), true).is_empty());
    }

    #[test]
    fn curves_bucket_large_runs_into_twenty_points() {
        let games: Vec<GameDetail> = (0..40)
            .map(|episode| role_game(episode, &[("learner", Some((episode % 8 + 1) as u8))]))
            .collect();
        let series = role_curves(&games, Some("learner"), true);
        assert_eq!(series.len(), 3);
        assert_eq!(series[0].points.len(), 20, "40 局分 20 桶，每桶 2 局");
        assert_eq!(series[0].points[0].x, 2.0);
        assert_eq!(series[0].points[1].x, 4.0);
        assert_eq!(series[0].points[19].x, 40.0);
    }

    #[test]
    fn report_curves_follow_role_filter() {
        let paths = HubPaths::new(unique_root("curves"));
        let hash = crate::catalog::current_catalog_hash();
        let run_dir = paths.run_dir(&hash, "run-1");
        fs::create_dir_all(run_dir.join("full-game")).expect("创建目录");
        let lines: Vec<String> = [
            role_game(0, &[("learner", Some(1)), ("heuristic", Some(8))]),
            role_game(1, &[("learner", Some(2)), ("heuristic", Some(7))]),
        ]
        .iter()
        .map(|game| serde_json::to_string(game).expect("序列化明细"))
        .collect();
        fs::write(
            run_dir.join("full-game/train-games.jsonl"),
            lines.join("\n"),
        )
        .expect("写训练明细");

        let all = build(&paths, &hash, "run-1", GameSource::Train, None).expect("生成报告");
        assert_eq!(all.metrics.series.len(), 6);
        let heuristic =
            build(&paths, &hash, "run-1", GameSource::Train, Some("heuristic")).expect("生成报告");
        assert_eq!(heuristic.metrics.series.len(), 3);
        assert!(
            heuristic
                .metrics
                .series
                .iter()
                .all(|item| item.role == "heuristic")
        );
        assert_ne!(
            all.metrics.series[0].points[0].y, heuristic.metrics.series[0].points[0].y,
            "角色筛选后曲线数值应改变"
        );
    }

    #[test]
    fn report_keeps_training_metric_curves_under_role_filter() {
        let paths = HubPaths::new(unique_root("train-curves"));
        let hash = crate::catalog::current_catalog_hash();
        let run_dir = paths.run_dir(&hash, "run-1");
        fs::create_dir_all(run_dir.join("full-game/run")).expect("创建目录");
        let lines = [
            role_game(0, &[("learner", Some(1)), ("heuristic", Some(8))]),
            role_game(1, &[("learner", Some(2)), ("heuristic", Some(7))]),
        ]
        .iter()
        .map(|game| serde_json::to_string(game).expect("序列化明细"))
        .collect::<Vec<_>>()
        .join("\n");
        fs::write(run_dir.join("full-game/train-games.jsonl"), lines).expect("写训练明细");
        let metrics = [
            serde_json::json!({"round": 0, "step": 1, "entropy": 1.2, "lr": 0.0003, "grad_norm": 10.0}),
            serde_json::json!({"round": 1, "step": 2, "entropy": 0.9, "lr": 0.0002, "grad_norm": 4.0}),
        ]
        .iter()
        .map(|item| item.to_string())
        .collect::<Vec<_>>()
        .join("\n");
        fs::write(run_dir.join("full-game/run/metrics.jsonl"), metrics).expect("写训练指标");

        let report =
            build(&paths, &hash, "run-1", GameSource::Train, Some("heuristic")).expect("生成报告");
        let train: Vec<&MetricSeries> = report
            .metrics
            .series
            .iter()
            .filter(|item| item.role.is_empty())
            .collect();
        let names: Vec<&str> = train.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, vec!["entropy", "lr", "grad_norm"]);
        let entropy: Vec<(f64, f64)> = train[0]
            .points
            .iter()
            .map(|point| (point.x, point.y))
            .collect();
        assert_eq!(entropy, vec![(0.0, 1.2), (1.0, 0.9)]);
        assert_eq!(
            report
                .metrics
                .series
                .iter()
                .filter(|item| item.role == "heuristic")
                .count(),
            3,
            "角色筛选仍只作用于对局曲线"
        );
    }

    #[test]
    fn markdown_includes_four_stat_tables() {
        let paths = HubPaths::new(unique_root("stats4"));
        let hash = crate::catalog::current_catalog_hash();
        let run_dir = paths.run_dir(&hash, "run-1");
        fs::create_dir_all(run_dir.join("full-game")).expect("创建目录");
        let lines = [
            detail_game(1, 1, 5, 5, 100, 60).to_string(),
            detail_game(2, 3, 9, 7, 120, 80).to_string(),
        ]
        .join("\n");
        fs::write(run_dir.join("full-game/train-games.jsonl"), lines).expect("写训练明细");

        write_markdown(&paths, &hash, "run-1").expect("生成报告");

        let text = fs::read_to_string(run_dir.join("report.md")).expect("读取报告");
        assert!(
            text.contains("| alpha | 2 | 1 | 2.0 | 3 | 2.00 | 50.00% | 100.00% |"),
            "{text}"
        );
        assert!(
            text.contains("| m1 | 100.00% | 5 | 7 | 9 | 7.0 | 5 | 6 | 7 | 6.0 | 0.0% |"),
            "{text}"
        );
        assert!(
            text.contains("| learner | 2 | 收入 | 100.0 | 110.0 | 120.0 | 110.0 |"),
            "{text}"
        );
        assert!(
            text.contains("|  |  | 支出 | 60.0 | 70.0 | 80.0 | 70.0 |"),
            "{text}"
        );
        assert!(
            text.contains("|  |  | 金币利用率 | 0.60 | 0.63 | 0.67 | 0.63 |"),
            "{text}"
        );
        assert!(text.contains("## 最强棋盘组合"), "{text}");
        assert!(
            text.contains("| 1 | m1 | 2 | 16 | 13.0 | alpha | m1 9/7 |"),
            "{text}"
        );
        assert!(text.contains("## 诊断"), "{text}");
    }

    /// 数值异常同时扫描训练明细与评测明细，阈值保持 100 万；跳过更新不判注意。
    #[test]
    fn diagnostics_scan_train_attack_and_ignore_skipped_updates() {
        let paths = HubPaths::new(unique_root("diag"));
        let hash = crate::catalog::current_catalog_hash();
        let run_dir = paths.run_dir(&hash, "run-1");
        fs::create_dir_all(run_dir.join("full-game/run")).expect("创建目录");
        fs::write(
            run_dir.join("full-game/run/metrics.jsonl"),
            r#"{"skipped_updates":6,"nan_count":0,"truncation_rate":0.0}"#,
        )
        .expect("写曲线");
        fs::write(
            run_dir.join("full-game/train-games.jsonl"),
            detail_game(1, 1, 1_453_202, 100, 100, 50).to_string(),
        )
        .expect("写训练明细");

        write_markdown(&paths, &hash, "run-1").expect("生成报告");
        let text = fs::read_to_string(run_dir.join("report.md")).expect("读取报告");
        assert!(
            text.contains("| 训练健康 | 通过 | 跳过更新 6，NaN 0，最大截断率 0.000 |"),
            "跳过更新属正常路径，不应判注意：{text}"
        );
        assert!(
            text.contains("| 数值异常 | 注意 | 全座位最大攻击 1453202（训练 1453202，评测 0） |"),
            "训练明细里的百万攻击必须被扫描到：{text}"
        );
    }

    /// 英雄名次按座位角色拆表，学习方与联盟分开展示。
    #[test]
    fn markdown_splits_hero_stats_by_role() {
        let paths = HubPaths::new(unique_root("hero-roles"));
        let hash = crate::catalog::current_catalog_hash();
        let run_dir = paths.run_dir(&hash, "run-1");
        fs::create_dir_all(run_dir.join("full-game")).expect("创建目录");
        let mut game = detail_game(1, 1, 5, 5, 100, 60);
        let mut league_seat = game["seats"][0].clone();
        league_seat["seat"] = serde_json::json!(1);
        league_seat["role"] = serde_json::json!("league");
        league_seat["hero_id"] = serde_json::json!("beta");
        league_seat["placement"] = serde_json::json!(2);
        game["seats"]
            .as_array_mut()
            .expect("seats 数组")
            .push(league_seat);
        fs::write(
            run_dir.join("full-game/train-games.jsonl"),
            game.to_string(),
        )
        .expect("写训练明细");

        write_markdown(&paths, &hash, "run-1").expect("生成报告");
        let text = fs::read_to_string(run_dir.join("report.md")).expect("读取报告");
        assert!(text.contains("### 学习方（learner）"), "{text}");
        assert!(text.contains("### 联盟（league）"), "{text}");
        let learner_start = text.find("### 学习方（learner）").expect("学习方小节");
        let league_start = text.find("### 联盟（league）").expect("联盟小节");
        let learner_section = &text[learner_start..league_start];
        let league_section = &text[league_start..];
        assert!(
            learner_section.contains("| alpha | 1 |"),
            "学习方小节只应统计学习方英雄：{learner_section}"
        );
        assert!(
            !learner_section.contains("| beta |"),
            "学习方小节不应混入联盟英雄：{learner_section}"
        );
        assert!(
            league_section.contains("| beta | 1 |"),
            "联盟小节应统计联盟英雄：{league_section}"
        );
    }
}
