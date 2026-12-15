//! 训练列表页 UI：训练记录列表与启动训练入口。

use crate::rattune_ui::controls::{self, RattuneControlSize};
use crate::rattune_ui::feedback;
use crate::rattune_ui::{RattuneTokens, container, layout};
use crate::rune::{Cx, El, col};
use rattune_app::RattuneAppHost;

use crate::AppState;

use super::components::run_row::run_row;
use super::components::start_sheet::start_sheet;
use super::data::{Action, START_SHEET, dispatch};

/// 训练列表页：工具条、记录列表与启动抽屉。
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
        start = start.portal(START_SHEET, start_sheet(state, t, form_h));
    }
    let mut page = col().w_full().grow(1.0).gap(t.space.md);
    if let Some(error) = state.error() {
        page = page.child(container::banner(
            error.to_string(),
            container::RattuneBannerTone::Warning,
        ));
    }
    page.child(
        layout::bar()
            .child(feedback::section_title("训练记录"))
            .child(col().grow(1.0))
            .child(controls::button(
                "刷新",
                RattuneControlSize::Compact,
                |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::Refresh),
            ))
            .child(start),
    )
    .child(layout::scroll().child(if state.train().runs().is_empty() {
        feedback::empty_state("暂无训练记录")
    } else {
        col()
            .w_full()
            .gap(2.0)
            .children(state.train().runs().iter().map(|run| run_row(state, run)))
    }))
}
