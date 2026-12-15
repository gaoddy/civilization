//! 训练记录详情：进程与进度字段、阶段时间线与日志尾部。

use crate::base::{El, col, row};
use crate::rattune_ui::data::{self, RattuneColumn};
use crate::rattune_ui::{RattuneTokens, feedback};
use serde_json::Value;

use crate::AppState;
use crate::labels::{format_bytes, resume_mode_label, stage_label, stage_status_label};

/// 详情页签：全部字段来自服务端返回。
pub fn detail_page(t: &RattuneTokens, state: &AppState) -> El {
    let Some(detail) = state.record().detail() else {
        return feedback::empty_state("训练详情加载中…");
    };
    let run = &detail["run"];
    let process = &detail["process"];
    let page = col().w_full().gap(t.space.lg);
    // 字段行本身是满宽行，并排时用自适应网格换行；普通行不收缩，内容会把页面撑出窗口。
    let info = row()
        .w_full()
        .auto_fit_columns(220.0)
        .gap(t.space.md)
        .child(feedback::field_row(
            "进程",
            if process
                .get("alive")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                "存活"
            } else {
                "未运行"
            },
        ))
        .child(feedback::field_row(
            "进度",
            &format!(
                "{}/{}",
                run.get("progress")
                    .and_then(|value| value.get("done"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                run.get("progress")
                    .and_then(|value| value.get("total"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
            ),
        ))
        .child(feedback::field_row(
            "当前阶段",
            &run.get("current_stage")
                .and_then(Value::as_str)
                .map(stage_label)
                .unwrap_or_else(|| "-".to_string()),
        ))
        .child(feedback::field_row(
            "PID",
            &process
                .get("pid")
                .and_then(Value::as_u64)
                .map(|pid| pid.to_string())
                .unwrap_or_else(|| "-".to_string()),
        ))
        .child(feedback::field_row(
            "CPU",
            &process
                .get("cpu_percent")
                .and_then(Value::as_f64)
                .map(|value| format!("{value:.1}%"))
                .unwrap_or_else(|| "-".to_string()),
        ))
        .child(feedback::field_row(
            "内存",
            &process
                .get("rss_bytes")
                .and_then(Value::as_u64)
                .map(format_bytes)
                .unwrap_or_else(|| "-".to_string()),
        ))
        .child(feedback::field_row(
            "已用时长",
            process
                .get("elapsed")
                .and_then(Value::as_str)
                .unwrap_or("-"),
        ))
        .child(feedback::field_row(
            "默认续跑",
            detail
                .get("meta")
                .and_then(|meta| meta.get("params"))
                .and_then(|params| params.get("resume_mode"))
                .and_then(Value::as_str)
                .map(resume_mode_label)
                .unwrap_or("-"),
        ));
    let params = detail
        .get("meta")
        .and_then(|meta| meta.get("params"))
        .unwrap_or(&Value::Null);
    let stage_rows: Vec<Vec<String>> = detail["stages"]
        .as_array()
        .map(|stages| {
            stages
                .iter()
                .map(|stage| {
                    let key = stage.get("stage").and_then(Value::as_str).unwrap_or("");
                    let status = stage.get("status").and_then(Value::as_str).unwrap_or("");
                    vec![
                        stage_label(key),
                        stage_status_label(status),
                        // 跳过的阶段没有执行，不展示参数，避免与复用来源混淆。
                        if status == "skipped" {
                            "-".to_string()
                        } else {
                            stage_params(params, key)
                        },
                        stage
                            .get("note")
                            .and_then(Value::as_str)
                            .unwrap_or("-")
                            .to_string(),
                        stage
                            .get("started_at")
                            .and_then(Value::as_str)
                            .unwrap_or("-")
                            .to_string(),
                        stage
                            .get("ended_at")
                            .and_then(Value::as_str)
                            .unwrap_or("-")
                            .to_string(),
                    ]
                })
                .collect()
        })
        .unwrap_or_default();
    let stages = data::table_scroll_x(
        &[
            RattuneColumn::new("阶段", 1.4).min_width(120.0),
            RattuneColumn::new("状态", 0.8).min_width(72.0),
            RattuneColumn::new("参数", 2.4).min_width(200.0),
            RattuneColumn::new("备注", 2.0).min_width(160.0),
            RattuneColumn::new("开始", 1.4).min_width(150.0),
            RattuneColumn::new("结束", 1.4).min_width(150.0),
        ],
        &stage_rows,
        "暂无阶段记录",
    );
    page.child(info)
        .child(feedback::section_title("阶段时间线"))
        .child(stages)
        .child(feedback::section_title("日志尾部"))
        .child(data::log_panel(state.record().log(), "暂无日志", 320.0))
}

/// 阶段实际使用的训练参数；名称为训练命令的参数名，缺失时为 `-`。
///
/// `params` 是全 run 一份的 `run-meta.params`；这里按阶段取该阶段命令真正读取的
/// 字段，与 `admin-server` 的阶段参数拼装保持一致。
fn stage_params(params: &Value, stage: &str) -> String {
    if !params.is_object() {
        return "-".to_string();
    }
    let number = |key: &str| {
        params
            .get(key)
            .and_then(Value::as_u64)
            .map(|value| value.to_string())
            .unwrap_or_else(|| "-".to_string())
    };
    let text = |key: &str| {
        params
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("-")
            .to_string()
    };
    let anchors = params
        .get("anchors")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(",")
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "-".to_string());
    let parts: Vec<String> = match stage {
        "board-pairs" => vec![
            format!("games={}", number("games")),
            format!("seed={}", number("seed")),
        ],
        "board-value" => vec![format!("seed={}", number("seed"))],
        "teacher-demos" => vec![
            format!("episodes={}", number("demo_episodes")),
            format!("shard={}", number("demo_shard_episodes")),
            format!("seed={}", number("seed")),
        ],
        "behavior-cloning" => vec![
            format!("epochs={}", number("behavior_cloning_epochs")),
            format!("seed={}", number("seed")),
        ],
        "recruit" => vec![
            format!("episodes={}", number("episodes")),
            format!("batch={}", number("batch_episodes")),
            format!("eval_seeds={}", number("recruit_eval_seeds")),
            format!("seed={}", number("seed")),
        ],
        "full-game" => vec![
            format!("episodes={}", number("full_game_episodes")),
            format!("batch={}", number("batch_episodes")),
            format!("shaping={}", text("shaping")),
            format!("seed={}", number("seed")),
        ],
        "snapshot-eval" => vec![
            format!("seeds={}", number("snapshot_eval_seeds")),
            "anchor=heuristic".to_string(),
        ],
        "eval" => vec![
            format!("seeds={}", number("seeds")),
            format!("anchors={anchors}"),
        ],
        _ => Vec::new(),
    };
    if parts.is_empty() {
        return "-".to_string();
    }
    let summary = parts.join(" · ");
    // 特征消融是命令级开关，只加在参数拼装里带 `--ablate-features` 的阶段。
    let ablated = matches!(
        stage,
        "board-pairs" | "teacher-demos" | "recruit" | "full-game" | "eval" | "snapshot-eval"
    ) && params
        .get("ablate_features")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if ablated {
        format!("{summary} · ablate=on")
    } else {
        summary
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stage_params_list_command_arguments() {
        let params = json!({
            "games": 8000, "seed": 3, "demo_episodes": 1000, "demo_shard_episodes": 250,
            "behavior_cloning_epochs": 20, "episodes": 5000, "full_game_episodes": 3000,
            "batch_episodes": 8, "recruit_eval_seeds": 200, "seeds": 2000,
            "snapshot_eval_seeds": 300, "anchors": ["heuristic", "weak"],
            "shaping": "enhanced", "ablate_features": true
        });
        assert_eq!(
            stage_params(&params, "board-pairs"),
            "games=8000 · seed=3 · ablate=on"
        );
        assert_eq!(
            stage_params(&params, "full-game"),
            "episodes=3000 · batch=8 · shaping=enhanced · seed=3 · ablate=on"
        );
        assert_eq!(
            stage_params(&params, "eval"),
            "seeds=2000 · anchors=heuristic,weak · ablate=on"
        );
        assert_eq!(stage_params(&params, "report"), "-");
        assert_eq!(stage_params(&Value::Null, "recruit"), "-");
    }
}
