//! 训练列表页 UI：页头、基座状态、训练记录列表与启动训练入口。

use crate::rattune_rune::{Cx, El};
use crate::rattune_ui::RattuneSizeClass;
use crate::rattune_ui::controls::{self, RattuneControlSize};
use crate::rattune_ui::feedback::{self, RattuneDotShape};
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::typography::{self, RattuneTextOptions, RattuneTextRole};
use crate::rattune_ui::{RattuneTokens, container, layout};
use rattune_app::RattuneAppHost;
use serde_json::Value;

use crate::AppState;
use crate::components::page_header::page_header;
use crate::components::shell::{content_width, page_padding};
use crate::labels::short_datetime;

use super::components::run_row::run_row;
use super::components::start_sheet::start_sheet;
use super::data::{Action, START_SHEET, dispatch};

/// 训练列表页：页头、基座状态、记录列表与启动抽屉。
pub fn view(state: &AppState, cx: &mut Cx<AppState>, t: &RattuneTokens) -> El {
    let mut start = controls::button(
        "启动训练",
        RattuneControlSize::Compact,
        |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::OpenStartSheet),
    )
    .key("start-run");
    if state.train().start_sheet_open() {
        let (_, height) = cx.window_size();
        // 抽屉总高约为窗口的八成；表单区给确定高度，滚动区才不会在没有剩余空间的
        // 自动高度父列里塌成 0。
        let form_h = (height * 0.8 - t.size.touch * 2.0).clamp(160.0, 680.0);
        let compact = RattuneSizeClass::current() == RattuneSizeClass::Compact;
        let width = content_width().min(720.0);
        start = start.portal(START_SHEET, start_sheet(state, t, form_h, compact, width));
    }
    let runs = state.train().runs();
    let subtitle = format!("{} 条记录 · 按开始时间倒序", runs.len());
    let header = page_header(
        "训练记录",
        Some(&subtitle),
        None,
        [
            controls::button(
                "刷新",
                RattuneControlSize::Compact,
                |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::Refresh),
            ),
            start,
        ],
    );
    let mut body = vstack().w_full().gap(t.space.md);
    if let Some(error) = state.error() {
        body = body.child(
            container::banner(error.to_string(), container::RattuneBannerTone::Warning)
                .key("train-error"),
        );
    }
    body = body.child(base_section(state, t));
    if runs.is_empty() {
        body = body.child(feedback::empty_state("暂无训练记录").key("runs-empty"));
    } else {
        let mut list = vstack().w_full();
        for (index, run) in runs.iter().enumerate() {
            if index > 0 {
                list = list.child(container::divider().key(format!("run-divider-{index}")));
            }
            list = list.child(run_row(state, run));
        }
        body = body.child(list.key("runs-list"));
    }
    layout::scroll().key("train-scroll").child(
        vstack().w_full().padding(page_padding(t)).child(
            hstack().w_full().justify_center().child(
                vstack()
                    .w_full()
                    .max_w(880.0)
                    .gap(t.space.lg)
                    .child(header.key("train-header"))
                    .child(body.key("train-body")),
            ),
        ),
    )
}

/// 基座卡片：状态、元信息、产物指纹与历史归档。
fn base_section(state: &AppState, t: &RattuneTokens) -> El {
    let train = state.train();
    let building = train.base_building();
    let (status, color) = if building {
        ("构建中", t.color.accent)
    } else if !train.base_exists() {
        ("未构建", t.color.danger)
    } else if train.base_valid() == Some(false) {
        ("产物指纹不一致", t.color.danger)
    } else {
        ("已就绪", t.color.accent)
    };
    let header = hstack()
        .w_full()
        .gap(t.space.sm)
        .center_y()
        .child(
            typography::text_with(
                "训练基座",
                RattuneTextOptions::new().role(RattuneTextRole::Emphasis),
            )
            .grow(1.0),
        )
        .child(feedback::status_dot(status, RattuneDotShape::Circle, color))
        .child(
            controls::button(
                if building {
                    "构建中…"
                } else {
                    "构建基座"
                },
                RattuneControlSize::Compact,
                |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::BuildBase),
            )
            .key("base-build"),
        );
    let mut body = vstack()
        .w_full()
        .gap(t.space.xs)
        .child(header.key("base-header"));
    let meta = train.base_meta();
    if train.base_exists() && meta.is_object() {
        body = body.child(
            vstack()
                .w_full()
                .child(feedback::field_row("来源", &base_source(meta)))
                .child(feedback::field_row(
                    "创建时间",
                    &short_datetime(meta.get("created_at").and_then(Value::as_str)),
                ))
                .child(feedback::field_row(
                    "卡表指纹",
                    meta.get("catalog_hash")
                        .and_then(Value::as_str)
                        .unwrap_or("-"),
                ))
                .child(feedback::field_row(
                    "基座参数",
                    &base_params(meta.get("params")),
                ))
                .child(feedback::field_row("产物指纹", &base_artifacts(meta)))
                .key("base-meta"),
        );
    } else {
        body = body.child(
            typography::text_with(
                "尚无基座：分支 run 默认复用基座产物，请先构建基座。",
                RattuneTextOptions::new().role(RattuneTextRole::Caption),
            )
            .color(t.color.muted)
            .key("base-empty"),
        );
    }
    for name in train.base_archives() {
        let confirming = train.archive_confirm() == Some(name.as_str());
        let mut row = hstack().w_full().gap(t.space.sm).center_y().child(
            typography::text_with(
                name.clone(),
                RattuneTextOptions::new().role(RattuneTextRole::Caption),
            )
            .grow(1.0)
            .key("archive-name"),
        );
        if confirming {
            let cancel = controls::button(
                "取消",
                RattuneControlSize::Compact,
                |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::CancelDeleteArchive),
            )
            .key("archive-cancel");
            let confirm = controls::button(
                "确认删除",
                RattuneControlSize::Compact,
                |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::ConfirmDeleteArchive),
            )
            .key("archive-confirm");
            row = row.child(cancel).child(confirm);
        } else {
            let press = name.clone();
            row = row.child(
                controls::button(
                    "删除",
                    RattuneControlSize::Compact,
                    move |host: &mut RattuneAppHost<AppState>| {
                        dispatch(host, Action::AskDeleteArchive(press.clone()));
                    },
                )
                .key(format!("archive-{name}")),
            );
        }
        body = body.child(row.key(format!("archive-row-{name}")));
    }
    container::card(body).key("base-card")
}

/// 基座来源文案：直接构建，或从某条 run 提升。
fn base_source(meta: &Value) -> String {
    let source = meta.get("source");
    let kind = source
        .and_then(|value| value.get("kind"))
        .and_then(Value::as_str);
    match kind {
        Some("from-run") => format!(
            "从 run {} 提升",
            source
                .and_then(|value| value.get("run_id"))
                .and_then(Value::as_str)
                .unwrap_or("-")
        ),
        _ => "base-build 直接生成".to_string(),
    }
}

/// 基座参数摘要：势函数与主要局数。
fn base_params(params: Option<&Value>) -> String {
    let Some(params) = params.filter(|value| value.is_object()) else {
        return "-".to_string();
    };
    let shaping = params
        .get("shaping")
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
    let number = |key: &str| {
        params
            .get(key)
            .and_then(Value::as_u64)
            .map(|value| value.to_string())
            .unwrap_or_else(|| "-".to_string())
    };
    format!(
        "势函数 {} · 行为克隆 {} 轮 · 棋盘对 {} 局 · 演示 {} 局 · 构筑 {} 局 · 验收 {} 种子",
        shaping,
        number("behavior_cloning_epochs"),
        number("games"),
        number("demo_episodes"),
        number("episodes"),
        number("seeds"),
    )
}

/// 产物指纹摘要：阶段名与截断哈希。
fn base_artifacts(meta: &Value) -> String {
    let Some(artifacts) = meta.get("artifacts").and_then(Value::as_object) else {
        return "-".to_string();
    };
    let parts: Vec<String> = artifacts
        .iter()
        .map(|(stage, hash)| {
            format!(
                "{} {}",
                crate::labels::stage_label(stage),
                hash.as_str().unwrap_or("-")
            )
        })
        .collect();
    if parts.is_empty() {
        "-".to_string()
    } else {
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn base_source_and_params_summarize_meta() {
        let meta = json!({
            "source": { "kind": "from-run", "run_id": "run-20261223" },
            "params": {
                "shaping": ["enhanced", "rule"],
                "behavior_cloning_epochs": 8,
                "games": 8000,
                "demo_episodes": 1000,
                "episodes": 5000,
                "seeds": 2000
            }
        });
        assert_eq!(base_source(&meta), "从 run run-20261223 提升");
        assert_eq!(
            base_params(meta.get("params")),
            "势函数 enhanced,rule · 行为克隆 8 轮 · 棋盘对 8000 局 · 演示 1000 局 · 构筑 5000 局 · 验收 2000 种子"
        );
        assert_eq!(
            base_source(&json!({ "source": { "kind": "build" } })),
            "base-build 直接生成"
        );
    }

    #[test]
    fn base_artifacts_lists_stage_hashes() {
        let meta = json!({
            "artifacts": { "board-pairs": "0123456789abcdef" }
        });
        assert_eq!(base_artifacts(&meta), "棋盘对 0123456789abcdef");
        assert_eq!(base_artifacts(&json!({})), "-");
    }
}
