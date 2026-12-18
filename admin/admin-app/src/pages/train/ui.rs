//! 训练列表页 UI：页头、训练记录列表与启动训练入口。

use crate::rattune_rune::{Cx, El};
use crate::rattune_ui::RattuneSizeClass;
use crate::rattune_ui::controls::{self, RattuneControlSize};
use crate::rattune_ui::feedback;
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::{RattuneTokens, container, layout};
use rattune_app::RattuneAppHost;

use crate::AppState;
use crate::components::page_header::page_header;
use crate::components::shell::page_padding;

use super::components::run_row::run_row;
use super::components::start_sheet::start_sheet;
use super::data::{Action, START_SHEET, dispatch};

/// 训练列表页：页头、记录列表与启动抽屉。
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
        let width = rattune_app::navigation::adaptive_content_width().min(720.0);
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
        body = body.child(container::banner(
            error.to_string(),
            container::RattuneBannerTone::Warning,
        ));
    }
    if runs.is_empty() {
        body = body.child(feedback::empty_state("暂无训练记录"));
    } else {
        let mut list = vstack().w_full();
        for (index, run) in runs.iter().enumerate() {
            if index > 0 {
                list = list.child(container::divider());
            }
            list = list.child(run_row(state, run));
        }
        body = body.child(list);
    }
    layout::scroll().child(
        vstack().w_full().padding(page_padding(t)).child(
            hstack().w_full().justify_center().child(
                vstack()
                    .w_full()
                    .max_w(880.0)
                    .gap(t.space.lg)
                    .child(header)
                    .child(body),
            ),
        ),
    )
}
