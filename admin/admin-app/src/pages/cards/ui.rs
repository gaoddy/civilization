//! 卡牌页 UI：宽窗口为多列控制台，窄窗口为手机壳层；方向由窗口宽度决定。

use crate::rattune_rune::{Cx, El};
use crate::rattune_ui::controls::{self, RattuneTabStyle};
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::{RattuneSizeClass, RattuneTokens, RattuneViewport};
use rattune_app::RattuneAppHost;

use crate::AppState;
use crate::components::page_header::page_header;
use crate::components::shell::page_padding;

use super::components::card_pane::cards_page;
use super::components::phone_layer::{Viewport, phone};
use super::components::skill_pane::skills_page;
use super::data::{Action, CardTab, dispatch};

/// 卡牌页：常规及以上宽度用桌面控制台，紧凑宽度用手机壳层。
pub fn view(state: &AppState, _cx: &mut Cx<AppState>, t: &RattuneTokens) -> El {
    // 安全区由应用骨架在内容外统一内缩，页面不再自己处理。
    if RattuneSizeClass::current() != RattuneSizeClass::Compact {
        desktop(state, t)
    } else {
        let vp = RattuneViewport::current();
        let width = vp.content_width().max(200.0);
        // 页面位于自适应底栏之上：可用高度扣掉底栏。
        let height = (vp.content_height() - t.size.tab_bar).max(0.0);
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
                keyboard: vp.keyboard_inset,
            },
        )
    }
}

// ---------------------------------------------------------------------------
// 桌面：多列控制台
// ---------------------------------------------------------------------------

fn desktop(state: &AppState, t: &RattuneTokens) -> El {
    let wide = RattuneSizeClass::current() == RattuneSizeClass::Expanded;
    let body = match state.cards().tab() {
        CardTab::Cards => cards_page(state, t, wide),
        CardTab::Skills => skills_page(state, t, wide),
    };
    let subtitle = summary(state);
    let header = page_header("卡牌图鉴", Some(&subtitle), None, [tabs(state)]);
    vstack().w_full().grow(1.0).padding(page_padding(t)).child(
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
