//! 训练记录页 UI：顶部导航栏（返回、run 编号、详情/报告切换与操作）与内容。

use crate::rattune_rune::{Cx, El};
use crate::rattune_ui::controls;
use crate::rattune_ui::feedback::{self, RattuneActionTone, RattuneDialogAction};
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::navigation;
use crate::rattune_ui::typography::{self, RattuneTextOptions, RattuneTextRole};
use crate::rattune_ui::{RattuneSizeClass, RattuneTokens, background, container, layout};
use rattune_app::RattuneAppHost;

use crate::AppState;
use crate::components::shell::page_padding;
use crate::state::ResumeMode;

use super::components::detail::detail_page;
use super::components::report::report_page;
use super::data::{Action, DELETE_CONFIRM, RunTab, dispatch};

/// 训练记录页：顶部导航栏与当前页签的内容。
pub fn view(state: &AppState, _cx: &mut Cx<AppState>, t: &RattuneTokens) -> El {
    let mut page = vstack().w_full().max_w(1100.0).h_full().gap(t.space.md);
    if let Some(error) = state.error() {
        page = page.child(container::banner(
            error.to_string(),
            container::RattuneBannerTone::Warning,
        ));
    }
    page = page.child(match state.record().run_tab() {
        // 详情页自己左右分栏：左侧滚动内容，右侧日志占满高度。
        RunTab::Detail => detail_page(t, state),
        // 页签各自独立滚动位置；换页签时回到顶部。
        RunTab::Report => layout::scroll()
            .key("run-report-scroll")
            .child(report_page(t, state)),
    });
    vstack()
        .w_full()
        .grow(1.0)
        .child(record_nav_bar(state, t))
        .child(
            vstack()
                .w_full()
                .grow(1.0)
                .padding(page_padding(t))
                .child(hstack().w_full().grow(1.0).justify_center().child(page)),
        )
}

/// 顶部导航栏：左返回与 run 编号，中间详情/报告分段切换，右侧操作。
fn record_nav_bar(state: &AppState, t: &RattuneTokens) -> El {
    let run_id = state.selected_run().unwrap_or_default().to_string();
    let title = typography::text_with(
        run_id,
        RattuneTextOptions::new().role(RattuneTextRole::Title),
    )
    .max_lines(1);
    let back = back_action();
    let leading = hstack()
        .grow(1.0)
        .min_w(0.0)
        .gap(t.space.xs)
        .center_y()
        .child(back)
        .child(title);
    let actions = run_actions(state, t);
    if RattuneSizeClass::current() == RattuneSizeClass::Compact {
        // 紧凑屏放宽为多行栏：标题、切换与操作各占一行，避免按钮挤出窗口。
        crate::rattune_ui::chrome::report_top_bar(t.color.surface);
        let bar = vstack()
            .w_full()
            .gap(t.space.sm)
            .padding(t.space.sm)
            .fill(t.color.surface)
            .child(hstack().w_full().child(leading))
            .child(hstack().w_full().justify_center().child(tab_switch(state)))
            .child(actions);
        return background::paint_surface(bar, t).key("record-top-bar");
    }
    navigation::custom_top_bar(|| {
        hstack()
            .w_full()
            .h_full()
            .px(t.space.md)
            .gap(t.space.md)
            .center_y()
            .child(leading)
            .child(tab_switch(state))
            .child(
                hstack()
                    .grow(1.0)
                    .min_w(0.0)
                    .justify_end()
                    .center_y()
                    .child(actions),
            )
    })
    .key("record-top-bar")
}

/// 顶部导航栏的返回按钮：沿用 Rattune 顶部栏入口的内核与内容，图标加「返回」。
fn back_action() -> El {
    let action =
        navigation::RattuneTopBarAction::new("返回", |host: &mut RattuneAppHost<AppState>| {
            dispatch(host, Action::Back)
        })
        .icon(crate::rattune_ui::icons::RattuneIcon::CHEVRON_LEFT);
    let content = navigation::RattuneTopBarActionContent {
        label: action.label.clone(),
        icon: action.icon.clone(),
    };
    crate::rattune_ui::interactive::control_shell(
        "button",
        &action.label,
        &crate::rattune_ui::interactive::RattuneControlSpec {
            disabled: action.disabled,
            selected: false,
        },
        crate::rattune_ui::interactive::RattuneControlState::None,
        Some(action.on_press),
        &content,
    )
    .key("run-back")
}

/// 紧凑分段内容：沿用分段控件的底色与选中态，但按紧凑控件高度与正文标签字号，
/// 不占触控尺寸，避免在顶部导航栏里显得过大。
struct CompactSegmentContent {
    label: String,
}

impl controls::RattuneSegmentedContent for CompactSegmentContent {
    fn render(&self, spec: &controls::RattuneSegmentedSpec) -> El {
        let t = RattuneTokens::current();
        typography::text_with(
            self.label.clone(),
            RattuneTextOptions::new().role(RattuneTextRole::Label),
        )
        .color(if spec.selected {
            t.color.accent
        } else {
            t.color.muted
        })
        .w_full()
        .min_h(t.size.control)
        .center()
        .align(crate::rattune_rune::Align::Center)
        .align_y(crate::rattune_rune::Align::Center)
        .radius(t.radius.sm)
        .fill(if spec.selected {
            t.color.surface
        } else {
            t.color.bg
        })
    }
}

/// 详情/报告切换：分段控件，选中当前页签。
fn tab_switch(state: &AppState) -> El {
    let tabs = RunTab::ALL;
    let selected = tabs
        .iter()
        .position(|tab| *tab == state.record().run_tab())
        .unwrap_or(0);
    let options: Vec<_> = tabs
        .iter()
        .map(|tab| controls::RattuneSegmentOption::new(tab.label()))
        .collect();
    hstack().w(180.0).child(
        controls::custom_segmented(
            &options,
            selected,
            "记录视图",
            |option| CompactSegmentContent {
                label: option.label.clone(),
            },
            move |host: &mut RattuneAppHost<AppState>, index| {
                dispatch(host, Action::OpenTab(RunTab::ALL[index]));
            },
        )
        .key("run-tab-switch"),
    )
}

/// 导航栏操作：停止/重跑/续训只在详情页签显示，删除始终可见。
fn run_actions(state: &AppState, t: &RattuneTokens) -> El {
    let mut delete = controls::button(
        "删除",
        controls::RattuneControlSize::Compact,
        |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::AskDelete),
    )
    .key("run-delete");
    if state.record().delete_confirm_open() {
        delete = delete.portal(DELETE_CONFIRM, delete_confirm(state, t));
    }
    let mut actions = hstack().gap(t.space.sm).flex_wrap().center_y();
    if state.record().run_tab() == RunTab::Detail {
        actions = actions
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
            ));
    }
    actions.child(delete)
}

/// 删除确认框：点遮罩或「取消」关闭，「删除」后回到列表。
fn delete_confirm(state: &AppState, t: &RattuneTokens) -> El {
    let run_id = state.selected_run().unwrap_or_default();
    let message = typography::text_with(
        format!("将删除 {run_id} 的训练产物与日志，删除后无法恢复。"),
        RattuneTextOptions::new().role(RattuneTextRole::Body),
    )
    .color(t.color.muted);
    let dialog = feedback::dialog(
        "删除训练记录",
        message,
        vec![
            RattuneDialogAction::new("取消", |host: &mut RattuneAppHost<AppState>| {
                dispatch(host, Action::CancelDelete)
            }),
            RattuneDialogAction::new("删除", |host: &mut RattuneAppHost<AppState>| {
                dispatch(host, Action::ConfirmDelete)
            })
            .tone(RattuneActionTone::Danger),
        ],
    )
    .on_background_press(|_host: &mut RattuneAppHost<AppState>| {});
    feedback::overlay(dialog)
        .key("run-delete-confirm")
        .on_background_press(|host: &mut RattuneAppHost<AppState>| {
            dispatch(host, Action::CancelDelete)
        })
}
