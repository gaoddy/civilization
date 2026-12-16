//! 训练记录列表行：状态点、run 编号、阶段摘要与右侧进度。

use crate::rattune_rune::El;
use crate::rattune_ui::RattuneTokens;
use crate::rattune_ui::feedback::{self, RattuneDotShape};
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::navigation::{self, RattuneRowFrameContent, RattuneRowSpec};
use crate::rattune_ui::typography::{self, RattuneTextOptions, RattuneTextRole};
use rattune_app::RattuneAppHost;
use serde_json::Value;

use crate::AppState;
use crate::labels::{format_duration, stage_label, status_label, string_of};

use super::super::data::{Action, dispatch};

/// 一条训练记录；点击进入记录页。
pub fn run_row(state: &AppState, run: &Value) -> El {
    let t = RattuneTokens::current();
    let run_id = string_of(run, "run_id");
    let status_key = run.get("status").and_then(Value::as_str).unwrap_or("");
    let status = status_label(status_key);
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
    let dot = match status_key {
        "running" => t.color.accent,
        "failed" => t.color.danger,
        _ => t.color.muted,
    };
    let selected = state.selected_run() == Some(run_id.as_str());
    let press_id = run_id.clone();
    navigation::custom_row_surface(
        RattuneRowSpec {
            disabled: false,
            selected,
        },
        RattuneRowFrameContent {
            height: t.size.row + t.space.md,
            radius: t.comp.row_radius,
        },
        move |host: &mut RattuneAppHost<AppState>| {
            dispatch(host, Action::SelectRun(press_id.clone()))
        },
    )
    .key(format!("run-{run_id}"))
    .child(
        hstack()
            .w_full()
            .px(t.space.md)
            .gap(t.space.md)
            .center_y()
            .child(feedback::status_dot(status, RattuneDotShape::Circle, dot))
            .child(
                vstack()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(t.space.xs)
                    .child(
                        typography::text_with(
                            run_id.clone(),
                            RattuneTextOptions::new().role(RattuneTextRole::Emphasis),
                        )
                        .max_lines(1),
                    )
                    .child(
                        typography::text_with(
                            format!("{stage} · {started}"),
                            RattuneTextOptions::new().role(RattuneTextRole::Caption),
                        )
                        .max_lines(1),
                    ),
            )
            .child(
                vstack()
                    .gap(t.space.xs)
                    .child(
                        typography::text_with(
                            format!("{done}/{total}"),
                            RattuneTextOptions::new().role(RattuneTextRole::Mono),
                        )
                        .color(t.color.text),
                    )
                    .child(
                        typography::text_with(
                            format!("已用 {elapsed}"),
                            RattuneTextOptions::new().role(RattuneTextRole::Caption),
                        )
                        .max_lines(1),
                    ),
            ),
    )
}
