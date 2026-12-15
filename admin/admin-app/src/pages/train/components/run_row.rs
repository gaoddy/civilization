//! 训练记录列表行：run 编号、状态与进度摘要。

use crate::rattune_ui::navigation;
use crate::rune::El;
use rattune_app::RattuneAppHost;
use serde_json::Value;

use crate::AppState;
use crate::labels::{format_duration, stage_label, status_label, string_of};

use super::super::data::{Action, dispatch};

/// 一条训练记录；点击进入记录页。
pub fn run_row(state: &AppState, run: &Value) -> El {
    let run_id = string_of(run, "run_id");
    let status = status_label(run.get("status").and_then(Value::as_str).unwrap_or(""));
    let stage = run
        .get("current_stage")
        .and_then(Value::as_str)
        .map(stage_label)
        .unwrap_or_else(|| "-".to_string());
    let done = run
        .get("progress")
        .and_then(|value| value.get("done"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let total = run
        .get("progress")
        .and_then(|value| value.get("total"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let started = run.get("started_at").and_then(Value::as_str).unwrap_or("-");
    let elapsed = run
        .get("elapsed_seconds")
        .and_then(Value::as_u64)
        .map(format_duration)
        .unwrap_or_else(|| "-".to_string());
    let meta = format!("{status} · {stage} · {done}/{total} · {started} · 已用 {elapsed}");
    let selected = state.selected_run() == Some(run_id.as_str());
    let press_id = run_id.clone();
    navigation::list_row(
        &run_id,
        &meta,
        "",
        selected,
        false,
        move |host: &mut RattuneAppHost<AppState>| {
            dispatch(host, Action::SelectRun(press_id.clone()))
        },
    )
    .key(format!("run-{run_id}"))
}
