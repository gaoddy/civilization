//! 卡牌页 UI：宽窗口为多列控制台，窄窗口为手机壳层；方向由窗口宽度决定。

use crate::rattune_ui::RattuneTokens;
use crate::rattune_ui::controls::{self, RattuneTabStyle};
use crate::rattune_ui::feedback::{self, RattuneTone};
use crate::rune::{Cx, El, col, row};
use rattune_app::RattuneAppHost;

use crate::AppState;

use super::components::card_pane::cards_page;
use super::components::phone_layer::{Viewport, phone};
use super::components::skill_pane::skills_page;
use super::data::{Action, CardTab, dispatch};

/// 卡牌页：桌面控制台或手机壳层。
pub fn view(state: &AppState, cx: &mut Cx<AppState>, t: &RattuneTokens) -> El {
    // 安全区由应用骨架在内容外统一内缩，页面不再自己处理。
    let (width, height) = cx.window_size();
    let keyboard = cx.keyboard_inset();
    if width >= 760.0 {
        desktop(state, t)
    } else {
        let pad = t.size.screen_pad;
        let inner_w = (width - pad * 2.0).max(200.0);
        phone(
            state,
            t,
            Viewport {
                width,
                height,
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
                pad,
                inner_w,
                keyboard,
            },
        )
    }
}

// ---------------------------------------------------------------------------
// 桌面：多列控制台
// ---------------------------------------------------------------------------

fn desktop(state: &AppState, t: &RattuneTokens) -> El {
    let body = match state.cards().tab() {
        CardTab::Cards => cards_page(state, t, true),
        CardTab::Skills => skills_page(state, t, true),
    };

    col()
        .w_full()
        .h_full()
        .padding(t.space.md)
        .gap(t.space.md)
        .fill(t.color.bg)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(tabs(state, t))
                .child(status_line(state, t, true)),
        )
        .child(body)
}

fn tabs(state: &AppState, t: &RattuneTokens) -> El {
    row()
        .gap(t.space.sm)
        .child(
            controls::tab(
                "卡牌",
                state.cards().tab() == CardTab::Cards,
                RattuneTabStyle::Compact,
                |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SwitchTab(CardTab::Cards))
                },
            )
            .key("tab-cards"),
        )
        .child(
            controls::tab(
                "技能",
                state.cards().tab() == CardTab::Skills,
                RattuneTabStyle::Compact,
                |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SwitchTab(CardTab::Skills))
                },
            )
            .key("tab-skills"),
        )
}

fn status_line(state: &AppState, t: &RattuneTokens, wide: bool) -> El {
    let (message, tone) = status_text(state, wide);
    feedback::status(message, tone, 1).grow(1.0).pl(t.space.lg)
}

fn status_text(state: &AppState, wide: bool) -> (String, RattuneTone) {
    let cards = state.cards();
    match cards.error() {
        Some(error) => (format!("错误：{error}"), RattuneTone::Error),
        None if wide => (cards.status().to_string(), RattuneTone::Muted),
        None => {
            let cards_count = cards
                .card_total()
                .map_or_else(|| "…".to_string(), |total| format!("{total}卡"));
            let skills = cards
                .skill_total()
                .map_or_else(|| "…".to_string(), |total| format!("{total}技"));
            (format!("{cards_count} · {skills}"), RattuneTone::Muted)
        }
    }
}
