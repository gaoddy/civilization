//! 卡牌页 UI：宽窗口为多列控制台，窄窗口为手机壳层；方向由窗口宽度决定。

use crate::rattune_rune::{Cx, El};
use crate::rattune_ui::RattuneTokens;
use crate::rattune_ui::controls::{self, RattuneTabStyle};
use crate::rattune_ui::layout::{hstack, vstack};
use rattune_app::RattuneAppHost;

use crate::AppState;
use crate::components::page_header::page_header;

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
    let subtitle = summary(state);
    let header = page_header("卡牌图鉴", Some(&subtitle), None, [tabs(state)]);
    vstack().w_full().grow(1.0).padding(t.space.xxl).child(
        hstack().w_full().grow(1.0).justify_center().child(
            vstack()
                .w_full()
                .max_w(1180.0)
                .h_full()
                .gap(t.space.lg)
                .child(header)
                .child(body),
        ),
    )
}

/// 页头副标题：总数与请求状态；错误时直接显示错误。
fn summary(state: &AppState) -> String {
    let cards = state.cards();
    if let Some(error) = cards.error() {
        return format!("错误：{error}");
    }
    let cards_count = cards
        .card_total()
        .map_or_else(|| "…".to_string(), |total| format!("{total} 张卡"));
    let skills = cards
        .skill_total()
        .map_or_else(|| "…".to_string(), |total| format!("{total} 个技能"));
    format!("{cards_count} · {skills}")
}

fn tabs(state: &AppState) -> El {
    hstack()
        .gap(4.0)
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
