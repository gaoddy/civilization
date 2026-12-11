//! 报告生成：结构化 `Report` 与落盘 `report.md`。
//!
//! 客户端只展示接口返回的结构化数据；Markdown 由服务端同一份数据生成，
//! 不要求客户端做统计。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::error::HubError;
use crate::model::{
    GameSource, MetricPoint, MetricSeries, MetricsSummary, Report, STAGE_KEYS, stage_name,
};
use crate::run_dir::{HubPaths, load_meta, load_stages, summarize};
use crate::stats::{self, NameMap};

/// run 概览里的指标摘要。
pub fn public_metrics(paths: &HubPaths, branch: &str, run_id: &str) -> MetricsSummary {
    metrics_summary(&paths.run_dir(branch, run_id))
}

/// 读取 `full-game/run/metrics.jsonl` 的关键曲线。
fn metrics_summary(run_dir: &Path) -> MetricsSummary {
    let path = run_dir.join("full-game/run/metrics.jsonl");
    let mut summary = MetricsSummary::default();
    let Ok(data) = fs::read_to_string(&path) else {
        return summary;
    };
    let keys = [
        "entropy",
        "rank_advantage",
        "decision_count",
        "lr",
        "grad_norm",
    ];
    let mut series: BTreeMap<&str, Vec<MetricPoint>> = BTreeMap::new();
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
        for key in keys {
            if let Some(y) = value.get(key).and_then(Value::as_f64) {
                series.entry(key).or_default().push(MetricPoint { x, y });
            }
        }
    }
    // 按固定优先级输出，客户端取前几条画图时优先熵与名次优势。
    summary.series = keys
        .iter()
        .filter_map(|key| series.remove(key).map(|points| (*key, points)))
        .map(|(name, points)| MetricSeries {
            name: name.to_string(),
            points,
        })
        .collect();
    summary.anchors = stats::anchor_summaries(&run_dir.join("full-game/eval.json"));
    summary
}

/// 组装完整报告；`source` 为 `eval` 或 `train`。
pub fn build(
    paths: &HubPaths,
    branch: &str,
    run_id: &str,
    source: GameSource,
    role: Option<&str>,
) -> Result<Report, HubError> {
    let run_dir = paths.run_dir(branch, run_id);
    if !run_dir.is_dir() {
        return Err(HubError::NotFound(format!("run 不存在：{run_id}")));
    }
    let names = NameMap::load(&paths.repo_root);
    let detail_path = run_dir.join("full-game").join(source.file_name());
    let details = stats::load_details(&detail_path);
    let games = &details.games;
    let alive = load_meta(paths, branch, run_id)
        .map(|meta| crate::process::is_alive(meta.pid))
        .unwrap_or(false);
    let summary = summarize(paths, branch, run_id, alive);
    let meta = load_meta(paths, branch, run_id);
    let stages = load_stages(paths, branch, run_id);
    let (economy_rows, _) = stats::economy_rows(games, None, &names, 0, 100);
    Ok(Report {
        run: summary,
        meta,
        stages: stages.clone(),
        metrics: metrics_summary(&run_dir),
        heroes: stats::hero_stats(games, role, &names),
        champion_stats: stats::champion_stats(games, &names),
        champions: stats::champions(games, &names, 100),
        card_stats: stats::card_stats(games, role, &names),
        economy_averages: stats::economy_averages(games)
            .into_iter()
            .filter(|row| role.is_none_or(|role| row.role == role))
            .collect(),
        economy_rows,
        source: source.as_str().to_string(),
        games_total: games.len(),
        skipped_lines: details.skipped_lines,
    })
}

/// 写 `report.md`；供 `report` 阶段与手动重新生成调用。
pub fn write_markdown(paths: &HubPaths, branch: &str, run_id: &str) -> Result<(), HubError> {
    let report = build(paths, branch, run_id, GameSource::Train, None)?;
    let mut text = String::new();
    text.push_str(&format!("# 训练报告：{run_id}\n\n"));
    text.push_str(&format!("- 分支：`{branch}`\n"));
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

    text.push_str("## 阶段\n\n| 阶段 | 状态 | 开始 | 结束 |\n| --- | --- | --- | --- |\n");
    for stage in &report.stages {
        text.push_str(&format!(
            "| {} | {:?} | {} | {} |\n",
            stage_name(&stage.stage),
            stage.status,
            stage.started_at.as_deref().unwrap_or("-"),
            stage.ended_at.as_deref().unwrap_or("-")
        ));
    }

    text.push_str("\n## 英雄名次\n\n| 英雄 | 局数 | 平均名次 | 第一名率 | 前四率 |\n| --- | --- | --- | --- | --- |\n");
    for hero in report.heroes.iter().take(30) {
        text.push_str(&format!(
            "| {} | {} | {:.2} | {:.2}% | {:.2}% |\n",
            hero.name,
            hero.games,
            hero.mean_placement,
            hero.win_rate * 100.0,
            hero.top4_rate * 100.0
        ));
    }

    text.push_str("\n## 冠军随从\n\n| 随从 | 出现率 | 平均攻击 | 平均生命 | 金色占比 |\n| --- | --- | --- | --- | --- |\n");
    for card in report.champion_stats.iter().take(30) {
        text.push_str(&format!(
            "| {} | {:.2}% | {:.1} | {:.1} | {:.1}% |\n",
            card.name,
            card.appearance_rate * 100.0,
            card.mean_attack,
            card.mean_health,
            card.golden_rate * 100.0
        ));
    }

    text.push_str("\n## 座位经济（按角色均值）\n\n| 角色 | 座位数 | 收入 | 支出 | 刷新 | 购买 | 出售 | 升时代 | 技能 | 伤害 |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n");
    for row in &report.economy_averages {
        text.push_str(&format!(
            "| {} | {} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} |\n",
            row.role,
            row.seats,
            row.gold_earned,
            row.gold_spent,
            row.rerolls,
            row.buys,
            row.sells,
            row.era_upgrades,
            row.hero_power_uses,
            row.damage_dealt
        ));
    }

    let path = paths.run_dir(branch, run_id).join("report.md");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| HubError::Internal(format!("创建报告目录失败：{error}")))?;
    }
    fs::write(&path, text)
        .map_err(|error| HubError::Internal(format!("写入报告失败 {}：{error}", path.display())))
}

/// 已完成阶段数，供测试与摘要使用。
pub fn done_count(stages: &[crate::model::StageState]) -> usize {
    stages.iter().filter(|stage| stage.status.is_done()).count()
}

/// 阶段总数。
pub fn total_stages() -> usize {
    STAGE_KEYS.len()
}
