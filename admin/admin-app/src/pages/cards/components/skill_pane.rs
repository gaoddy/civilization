//! 技能列表与技能详情：桌面控制台的技能页签。

use crate::rattune_rune::{El, GrowthSpec, text};
use crate::rattune_ui::controls::{self, RattuneControlSize, RattuneTabStyle};
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::navigation::{self, RattuneRowFrameContent, RattuneRowSpec};
use crate::rattune_ui::{RattuneSizeClass, RattuneTokens, feedback, layout};
use rattune_app::RattuneAppHost;
use serde_json::Value;

use crate::AppState;
use crate::cards_api as api;

use super::super::data::{Action, CardTab, DetailTab, ROW_H, dispatch};
use super::card_pane::{detail_hint, detail_tabs, json_block, list_header};

/// 技能页签：搜索、列表与详情两栏。
pub fn skills_page(state: &AppState, t: &RattuneTokens, wide: bool) -> El {
    let search = controls::text_field(
        state.cards().skill_query(),
        "搜索技能",
        "按 id、中文名或文本搜索",
        RattuneControlSize::Compact,
        |host: &mut RattuneAppHost<AppState>| {
            dispatch(host, Action::ReloadSkills);
            host.state.cards_mut().skill_query_mut()
        },
    )
    .key("search-skills");

    let left = vstack()
        .w_full()
        .gap(t.space.sm)
        .child(list_header(wide, "名称", "id", "关键词", t))
        .child(
            layout::scroll()
                .key("skill-list-scroll")
                .child(skill_list(state, t, wide)),
        );
    let left = match RattuneSizeClass::current() {
        RattuneSizeClass::Compact => left.h(260.0),
        RattuneSizeClass::Regular => left.w(280.0).h_full(),
        RattuneSizeClass::Expanded => left.w(430.0).h_full(),
    };

    let search_row = if wide {
        hstack()
            .w_full()
            .child(hstack().w(460.0).child(search.grow(1.0)))
    } else {
        hstack().w_full().child(search.w_full())
    };
    vstack()
        .w_full()
        .grow(1.0)
        .gap(t.space.md)
        .child(search_row)
        .child(layout::split(left, skill_detail_pane(state, t)))
}

/// 技能列表：虚拟行，键盘选择与滚动位置由应用按行高估算。
fn skill_list(state: &AppState, t: &RattuneTokens, wide: bool) -> El {
    let t = t.clone();
    vstack()
        .key("skill-rows")
        .w_full()
        .gap(1.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            state.cards().skill_items().len(),
            ROW_H,
            move |host: &RattuneAppHost<AppState>, index| {
                format!(
                    "skill-{}",
                    api::text_field(&host.state.cards().skill_items()[index], "id")
                )
                .into()
            },
            move |host: &RattuneAppHost<AppState>, index| {
                let cards = host.state.cards();
                let item = &cards.skill_items()[index];
                let id = api::text_field(item, "id");
                let name = api::text_field(item, "name");
                let keyword = api::display_field(item, "keyword");
                let selected = cards.selected_skill() == Some(id.as_str());
                let press_id = id.clone();
                let mut line = navigation::custom_row_surface(
                    RattuneRowSpec {
                        disabled: false,
                        selected,
                    },
                    RattuneRowFrameContent {
                        height: ROW_H,
                        radius: t.radius.row,
                    },
                    move |host: &mut RattuneAppHost<AppState>| {
                        dispatch(host, Action::SelectSkill(press_id.clone()));
                    },
                )
                .child(
                    text(name)
                        .font(t.text.body)
                        .color(t.color.text)
                        .grow(1.0)
                        .max_lines(1),
                );
                if wide {
                    line = line.child(
                        text(id)
                            .font(t.text.mono.mono())
                            .color(t.color.muted)
                            .w(200.0)
                            .max_lines(1),
                    );
                }
                line.child(
                    text(keyword)
                        .font(t.text.label)
                        .color(t.color.muted)
                        .w(92.0)
                        .max_lines(1),
                )
            },
        )
}

/// 技能详情面板：标题、内页签与内容。
fn skill_detail_pane(state: &AppState, t: &RattuneTokens) -> El {
    let mut body = vstack().key("skill-detail").w_full().gap(t.space.md);
    let cards = state.cards();
    if let Some(detail) = cards.skill_detail() {
        let skill = detail.get("skill").unwrap_or(detail);
        let id = api::text_field(skill, "id");
        let mut header = vstack().w_full().gap(t.space.sm).child(
            text(api::text_field(skill, "name"))
                .font(t.text.title)
                .color(t.color.text)
                .max_lines(1),
        );
        header = header.child(
            text(format!("{id} · {}", cards.locale()))
                .font(t.text.mono.mono())
                .color(t.color.muted),
        );
        header = header.child(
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
        );
        body = body.child(header);
        body = body.child(detail_tabs(
            cards.detail_tab(),
            CardTab::Skills,
            RattuneTabStyle::Compact,
            t,
        ));
        body = body.child(match cards.detail_tab() {
            DetailTab::Overview => skill_overview(skill, detail, t),
            DetailTab::Skills => skill_effects(skill, t),
            DetailTab::Json => json_block(cards.skill_detail_json(), t),
        });
    } else if cards.selected_skill().is_some() {
        body = body.child(feedback::placeholder("加载详情…"));
    } else {
        body = body.child(detail_hint(state, "技能"));
    }

    layout::scroll().child(body)
}

/// 技能概览：文本、金色文本与引用卡牌。
pub fn skill_overview(skill: &Value, detail: &Value, t: &RattuneTokens) -> El {
    let mut body = vstack().w_full().gap(t.space.sm);
    let plain = api::text_field(skill, "text");
    if !plain.is_empty() {
        body = body.child(
            text(plain.clone())
                .font(t.text.body)
                .color(t.color.text)
                .wrap_anywhere(),
        );
    }
    if let Some(golden) = skill.get("text_golden").and_then(Value::as_str)
        && golden != plain
    {
        body = body.child(
            text(format!("金色：{golden}"))
                .font(t.text.body)
                .color(t.color.accent)
                .wrap_anywhere(),
        );
    }
    if let Some(cards) = detail.get("cards").and_then(Value::as_array)
        && !cards.is_empty()
    {
        body = body.child(feedback::section_title("引用卡牌"));
        for card in cards {
            let press_id = api::text_field(card, "id");
            body = body.child(
                text(api::text_field(card, "name"))
                    .font(t.text.label)
                    .color(t.color.accent)
                    .on_press(move |host: &mut RattuneAppHost<AppState>| {
                        dispatch(host, Action::OpenCard(press_id.clone()));
                    }),
            );
        }
    }
    body
}

/// 技能效果：原始 effects 的 JSON。
pub fn skill_effects(skill: &Value, t: &RattuneTokens) -> El {
    match skill.get("effects") {
        Some(effects) => json_block(&api::pretty(effects), t),
        None => feedback::placeholder("该技能没有效果数据。"),
    }
}
