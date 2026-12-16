//! 手机端全屏详情层：卡牌/技能详情与左缘右滑返回。

use crate::rattune_rune::{Drag, El, SwipeEdge, Tx, text};
use crate::rattune_ui::controls::{self, RattuneTabStyle};
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::{RattuneTokens, feedback, layout};
use rattune_app::RattuneAppHost;
use serde_json::Value;

use crate::AppState;
use crate::cards_api as api;
use crate::state::{AppAction, Module};

use super::super::data::{Action, CardTab, DetailTab, dispatch, on_detail_drag};
use super::card_pane::{card_overview, card_skills, detail_tabs, face_el, json_block, stat_chips};
use super::phone_layer::Viewport;
use super::skill_pane::{skill_effects, skill_overview};

/// 手机可点区域下限。
const TOUCH: f32 = 44.0;

/// 全屏详情层：静止位置由开关决定，拖动中的位移由数据层给出。
pub fn detail_layer(state: &AppState, mut root: El, t: &RattuneTokens, vp: Viewport) -> El {
    let Viewport { width, height, .. } = vp;
    let cards = state.cards();
    let detail_x = match cards.detail_drag() {
        Some(x) => x,
        None if cards.detail_open() => 0.0,
        None => width,
    };
    let page = detail_page(state, t, vp)
        .absolute(0.0, 0.0)
        .w(width)
        .h(height)
        .offset(detail_x, 0.0)
        .motion(t.motion);
    root = root.child(page);
    if state.cards().detail_open() {
        root = root.on_edge_drag(
            SwipeEdge::Left,
            TOUCH,
            move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                on_detail_drag(s, d, tx, width);
            },
        );
    }
    root
}

/// 全屏详情页：标题栏与可滚动内容。
fn detail_page(state: &AppState, t: &RattuneTokens, vp: Viewport) -> El {
    let Viewport {
        height,
        top,
        bottom,
        left,
        right,
        pad,
        inner_w,
        ..
    } = vp;
    let bar = layout::bar()
        .child(
            controls::icon_button("‹", "返回", |host: &mut RattuneAppHost<AppState>| {
                dispatch(host, Action::CloseDetail);
            })
            .key("detail-back"),
        )
        .child(
            text(if state.cards().tab() == CardTab::Cards {
                "卡牌"
            } else {
                "技能"
            })
            .font(t.text.title)
            .color(t.color.text)
            .grow(1.0),
        )
        .child(controls::icon_button(
            "⋯",
            "设置服务器",
            |host: &mut RattuneAppHost<AppState>| {
                host.state
                    .dispatch_app(AppAction::SwitchModule(Module::Settings));
            },
        ));

    vstack()
        .key("detail-page")
        .w_full()
        .h(height)
        .pt(top + t.space.md)
        .pb(bottom + t.space.md)
        .pl(left + pad)
        .pr(right + pad)
        .gap(t.space.md)
        .fill(t.color.bg)
        .child(bar)
        .child(layout::scroll().child(match state.cards().tab() {
            CardTab::Cards => card_phone_detail(state, t, inner_w),
            CardTab::Skills => skill_phone_detail(state, t),
        }))
}

fn card_phone_detail(state: &AppState, t: &RattuneTokens, inner_w: f32) -> El {
    let mut body = vstack().w_full().gap(t.space.md).pb(t.space.xl);
    let face_h = inner_w * 584.0 / 448.0;
    body = body.child(face_el(state, t, inner_w, face_h));

    let cards = state.cards();
    if let Some(detail) = cards.card_detail() {
        let card = api::detail_card(detail);
        let skills = detail
            .get("skills")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        body = body.child(phone_card_heading(card, cards.locale(), t, skills.len()));
        body = body.child(detail_tabs(
            cards.detail_tab(),
            CardTab::Cards,
            RattuneTabStyle::Fill,
            t,
        ));
        body = body.child(match cards.detail_tab() {
            DetailTab::Overview => card_overview(card, t),
            DetailTab::Skills => card_skills(skills, t),
            DetailTab::Json => json_block(cards.card_detail_json(), t),
        });
    } else {
        body = body.child(feedback::placeholder(if cards.selected_card().is_some() {
            "加载详情…"
        } else {
            "选择一张卡牌。"
        }));
    }
    body
}

fn skill_phone_detail(state: &AppState, t: &RattuneTokens) -> El {
    let mut body = vstack().w_full().gap(t.space.md).pb(t.space.xl);
    let cards = state.cards();
    if let Some(detail) = cards.skill_detail() {
        let skill = detail.get("skill").unwrap_or(detail);
        body = body.child(phone_skill_heading(skill, cards.locale(), t));
        body = body.child(detail_tabs(
            cards.detail_tab(),
            CardTab::Skills,
            RattuneTabStyle::Fill,
            t,
        ));
        body = body.child(match cards.detail_tab() {
            DetailTab::Overview => skill_overview(skill, detail, t),
            DetailTab::Skills => skill_effects(skill, t),
            DetailTab::Json => json_block(cards.skill_detail_json(), t),
        });
    } else {
        body = body.child(feedback::placeholder(if cards.selected_skill().is_some() {
            "加载详情…"
        } else {
            "选择一个技能。"
        }));
    }
    body
}

fn phone_card_heading(card: &Value, locale: &str, t: &RattuneTokens, skill_count: usize) -> El {
    let name = api::text_field(card, "name");
    let id = api::text_field(card, "id");
    let mut body = vstack()
        .w_full()
        .gap(t.space.sm)
        .child(
            text(name)
                .font(t.text.title)
                .color(t.color.text)
                .max_lines(1),
        )
        .child(
            text(format!("{id} · {locale}"))
                .font(t.text.mono.mono())
                .color(t.color.muted)
                .max_lines(1),
        );
    body = body.child(stat_chips(card, skill_count, t));
    body
}

fn phone_skill_heading(skill: &Value, locale: &str, t: &RattuneTokens) -> El {
    let name = api::text_field(skill, "name");
    let id = api::text_field(skill, "id");
    vstack()
        .w_full()
        .gap(t.space.sm)
        .child(
            text(name)
                .font(t.text.title)
                .color(t.color.text)
                .max_lines(1),
        )
        .child(
            text(format!("{id} · {locale}"))
                .font(t.text.mono.mono())
                .color(t.color.muted)
                .max_lines(1),
        )
        .child(
            hstack()
                .gap(t.space.sm)
                .child(controls::badge(format!(
                    "关键词 {}",
                    api::display_field(skill, "keyword")
                )))
                .child(controls::badge(format!(
                    "费用 {}",
                    api::display_field(skill, "cost")
                )))
                .child(controls::badge(format!(
                    "每回合 {}",
                    api::display_field(skill, "uses_per_turn")
                ))),
        )
}
