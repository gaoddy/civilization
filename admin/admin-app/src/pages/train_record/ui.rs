//! 训练记录页 UI：页头、详情/报告页签与内容。

use crate::base::{Cx, El, col, row};
use crate::rattune_ui::controls;
use crate::rattune_ui::{RattuneTokens, container, layout};
use rattune_app::RattuneAppHost;

use crate::AppState;
use crate::components::page_header::page_header;
use crate::labels::status_label;
use crate::state::ResumeMode;

use super::components::detail::detail_page;
use super::components::report::report_page;
use super::data::{Action, RunTab, dispatch};

/// 训练记录页：页头、页签与当前页签的内容。
pub fn view(state: &AppState, _cx: &mut Cx<AppState>, t: &RattuneTokens) -> El {
    let mut page = col().w_full().max_w(1100.0).h_full().gap(t.space.md);
    if let Some(error) = state.error() {
        page = page.child(container::banner(
            error.to_string(),
            container::RattuneBannerTone::Warning,
        ));
    }
    page = page
        .child(record_bar(state, t))
        .child(controls::tab_bar(
            controls::RattuneTabStyle::Compact,
            RunTab::ALL
                .into_iter()
                .map(|tab| {
                    controls::RattuneTabItem::new(
                        tab.label(),
                        state.record().run_tab() == tab,
                        move |host: &mut RattuneAppHost<AppState>| {
                            dispatch(host, Action::OpenTab(tab));
                        },
                    )
                })
                .collect(),
        ))
        .child(
            layout::scroll()
                // 页签各自独立滚动位置；换页签时回到顶部。
                .key(match state.record().run_tab() {
                    RunTab::Detail => "run-detail-scroll",
                    RunTab::Report => "run-report-scroll",
                })
                .child(match state.record().run_tab() {
                    RunTab::Detail => detail_page(t, state),
                    RunTab::Report => report_page(t, state),
                }),
        );
    col()
        .w_full()
        .grow(1.0)
        .padding(t.space.xxl)
        .child(row().w_full().grow(1.0).justify_center().child(page))
}

/// 页头：返回、run 编号、状态与停止/续跑操作。
fn record_bar(state: &AppState, t: &RattuneTokens) -> El {
    let run_id = state.selected_run().unwrap_or_default().to_string();
    let status = status_label(state.selected_run_status().unwrap_or(""));
    let back = controls::icon_button("‹", "返回", |host: &mut RattuneAppHost<AppState>| {
        dispatch(host, Action::Back);
    })
    .key("run-back");
    page_header(&run_id, Some(status), Some(back), [run_actions(t)])
}

fn run_actions(t: &RattuneTokens) -> El {
    row()
        .gap(t.space.sm)
        .child(controls::button(
            "停止",
            controls::RattuneControlSize::Compact,
            |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::Stop),
        ))
        .child(controls::button(
            "重跑本阶段",
            controls::RattuneControlSize::Compact,
            |host: &mut RattuneAppHost<AppState>| {
                dispatch(host, Action::Resume(ResumeMode::RestartStage))
            },
        ))
        .child(controls::button(
            "从检查点续训",
            controls::RattuneControlSize::Compact,
            |host: &mut RattuneAppHost<AppState>| {
                dispatch(host, Action::Resume(ResumeMode::ContinueStage))
            },
        ))
}
