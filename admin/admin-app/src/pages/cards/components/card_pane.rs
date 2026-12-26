//! 卡牌列表面板与卡牌详情；桌面控制台与手机详情层共用。

use crate::rattune_rune::{El, GrowthSpec, SurfaceFit, el, text};
use crate::rattune_ui::controls::{self, RattuneControlSize, RattuneTabStyle};
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::navigation::{self, RattuneRowFrameContent, RattuneRowSpec};
use crate::rattune_ui::{RattuneSizeClass, RattuneTokens, feedback, layout};
use rattune_app::RattuneAppHost;
use serde_json::Value;

use crate::AppState;
use crate::cards_api as api;

use super::super::data::{Action, CardTab, DetailTab, Face, ROW_H, dispatch};

/// 详情「概览」页展示的字段。
const CARD_FIELDS: [(&str, &str); 9] = [
    ("类型", "card_type"),
    ("时代", "era"),
    ("等级", "level"),
    ("费用", "display_cost"),
    ("攻击", "attack"),
    ("生命", "health"),
    ("子类型", "subtype"),
    ("分类单元", "taxon"),
    ("光环核心", "aura_core"),
];

/// 卡牌页签：搜索、筛选、列表与详情两栏。
pub fn cards_page(state: &AppState, t: &RattuneTokens, wide: bool) -> El {
    let search = controls::text_field(
        state.cards().card_query(),
        "搜索卡牌",
        "按 id 或中文名搜索",
        RattuneControlSize::Compact,
        |host: &mut RattuneAppHost<AppState>| {
            dispatch(host, Action::ReloadCards);
            host.state.cards_mut().card_query_mut()
        },
    )
    .key("search-cards");

    let chips = filter_chips(state, t);
    let toolbar = if wide {
        hstack()
            .w_full()
            .gap(t.space.md)
            .center_y()
            .child(search.grow(1.0))
            .child(chips)
    } else {
        vstack()
            .w_full()
            .gap(t.space.sm)
            .child(search.w_full())
            .child(chips)
    };

    let left = vstack()
        .w_full()
        .gap(t.space.sm)
        .child(list_header(wide, "名称", "id", "费 · 攻/血", t))
        .child(
            layout::scroll()
                .key("card-list-scroll")
                .child(card_list(state, t, wide)),
        );
    let left = match RattuneSizeClass::current() {
        RattuneSizeClass::Compact => left.h(260.0),
        RattuneSizeClass::Regular => left.w(280.0).h_full(),
        RattuneSizeClass::Expanded => left.w(430.0).h_full(),
    };

    vstack()
        .w_full()
        .grow(1.0)
        .gap(t.space.md)
        .child(toolbar)
        .child(layout::split(left, card_detail_pane(state, t, wide)))
}

/// 卡牌筛选：类型、科学家与商店池，都是循环三态。
fn filter_chips(state: &AppState, t: &RattuneTokens) -> El {
    let cards = state.cards();
    let type_value = cards.card_type();
    let scientist = cards.scientist();
    let shop = cards.shop_pool();
    let (scientist_label, scientist_next) = tri_state(scientist, "科学家");
    let (shop_label, shop_next) = tri_state(shop, "商店池");
    hstack()
        .gap(t.space.sm)
        .scroll_x()
        .child(controls::chip(
            "全部",
            type_value.is_none(),
            false,
            |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::SetCardType(None)),
        ))
        .child(controls::chip(
            "随从",
            type_value == Some("minion"),
            false,
            |host: &mut RattuneAppHost<AppState>| {
                dispatch(host, Action::SetCardType(Some("minion")))
            },
        ))
        .child(controls::chip(
            "效果",
            type_value == Some("effect"),
            false,
            |host: &mut RattuneAppHost<AppState>| {
                dispatch(host, Action::SetCardType(Some("effect")))
            },
        ))
        .child(controls::chip(
            scientist_label,
            scientist.is_some(),
            false,
            move |host: &mut RattuneAppHost<AppState>| {
                dispatch(host, Action::SetScientist(scientist_next))
            },
        ))
        .child(controls::chip(
            shop_label,
            shop.is_some(),
            false,
            move |host: &mut RattuneAppHost<AppState>| {
                dispatch(host, Action::SetShopPool(shop_next))
            },
        ))
}

/// 三态筛选的标签与下一个取值：未筛 → 是 → 否 → 未筛。
fn tri_state(value: Option<bool>, label: &str) -> (String, Option<bool>) {
    match value {
        None => (label.to_string(), Some(true)),
        Some(true) => (format!("{label} 是"), Some(false)),
        Some(false) => (format!("{label} 否"), None),
    }
}

/// 列表表头：名称、id 与数值列。
pub fn list_header(wide: bool, name: &str, id: &str, stats: &str, t: &RattuneTokens) -> El {
    let mut header = hstack()
        .w_full()
        .gap(t.space.md)
        .px(t.space.md)
        .py(t.space.xs)
        .child(
            text(name.to_string())
                .font(t.text.label)
                .color(t.color.muted)
                .grow(1.0),
        );
    if wide {
        header = header.child(
            text(id.to_string())
                .font(t.text.label)
                .color(t.color.muted)
                .w(170.0),
        );
    }
    header.child(
        text(stats.to_string())
            .font(t.text.section)
            .color(t.color.muted)
            .w(92.0),
    )
}

/// 卡牌列表：虚拟行，键盘选择与滚动位置由应用按行高估算。
fn card_list(state: &AppState, t: &RattuneTokens, wide: bool) -> El {
    let t = t.clone();
    vstack()
        .key("card-rows")
        .w_full()
        .gap(1.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            state.cards().card_items().len(),
            ROW_H,
            move |host: &RattuneAppHost<AppState>, index| {
                format!(
                    "card-{}",
                    api::text_field(&host.state.cards().card_items()[index], "id")
                )
                .into()
            },
            move |host: &RattuneAppHost<AppState>, index| {
                let cards = host.state.cards();
                let item = &cards.card_items()[index];
                let id = api::text_field(item, "id");
                let name = api::text_field(item, "name");
                let stats = card_stats(item);
                let selected = cards.selected_card() == Some(id.as_str());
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
                        dispatch(host, Action::SelectCard(press_id.clone()));
                    },
                )
                .child(
                    text(name)
                        .font(t.text.emphasis)
                        .color(t.color.text)
                        .grow(1.0)
                        .max_lines(1),
                );
                if wide {
                    line = line.child(
                        text(id)
                            .font(t.text.mono.mono())
                            .color(t.color.muted)
                            .w(170.0)
                            .max_lines(1),
                    );
                }
                line.child(text(stats).font(t.text.label).color(t.color.muted).w(92.0))
            },
        )
}

/// 列表行的数值摘要：费用与攻击/生命。
pub fn card_stats(item: &Value) -> String {
    let cost = api::display_field(item, "display_cost");
    match (item.get("attack"), item.get("health")) {
        (Some(Value::Number(attack)), Some(Value::Number(health))) => {
            format!("费{cost} · {attack}/{health}")
        }
        _ => format!("费{cost}"),
    }
}

/// 卡牌详情面板：卡面、标题、内页签与内容。
fn card_detail_pane(state: &AppState, t: &RattuneTokens, wide: bool) -> El {
    let face_size = if wide { (96.0, 118.0) } else { (76.0, 94.0) };
    let face = face_el(state, t, face_size.0, face_size.1);

    let mut body = vstack().key("card-detail").w_full().gap(t.space.md);
    let cards = state.cards();
    if let Some(detail) = cards.card_detail() {
        let card = api::detail_card(detail);
        let id = api::text_field(card, "id");
        let skills = detail
            .get("skills")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        body = body.child(card_header(
            card,
            &id,
            cards.locale(),
            t,
            face,
            skills.len(),
            wide,
        ));
        body = body.child(detail_tabs(
            cards.detail_tab(),
            CardTab::Cards,
            RattuneTabStyle::Compact,
            t,
        ));
        body = body.child(match cards.detail_tab() {
            DetailTab::Overview => card_overview(card, t),
            DetailTab::Skills => card_skills(skills, t),
            DetailTab::Json => json_block(cards.card_detail_json(), t),
        });
    } else if cards.selected_card().is_some() {
        body = body.child(feedback::placeholder("加载详情…"));
    } else {
        body = body.child(detail_hint(state, "卡牌"));
    }

    layout::scroll().child(body)
}

/// 卡牌标题：名称、id、语言与数值徽标。
fn card_header(
    card: &Value,
    id: &str,
    locale: &str,
    t: &RattuneTokens,
    face: El,
    skill_count: usize,
    wide: bool,
) -> El {
    let name = api::text_field(card, "name");
    let mut meta = vstack().grow(1.0).gap(t.space.sm).child(
        text(name)
            .font(t.text.title)
            .color(t.color.text)
            .max_lines(1),
    );
    let mut info = hstack().gap(t.space.md).center_y();
    if wide {
        info = info.child(
            text(id.to_string())
                .font(t.text.mono.mono())
                .color(t.color.muted)
                .max_lines(1),
        );
    }
    info = info.child(
        text(locale.to_string())
            .font(t.text.label)
            .color(t.color.muted),
    );
    meta = meta.child(info);
    meta = meta.child(stat_chips(card, skill_count, t));
    hstack().w_full().gap(t.space.lg).child(face).child(meta)
}

/// 数值徽标：费用、攻击、生命、等级与技能数。
pub fn stat_chips(card: &Value, skill_count: usize, t: &RattuneTokens) -> El {
    let cost = api::display_field(card, "display_cost");
    let attack = api::display_field(card, "attack");
    let health = api::display_field(card, "health");
    let level = api::display_field(card, "level");
    let mut chips = hstack().gap(t.space.sm).scroll_x();
    for label in [
        format!("费 {cost}"),
        format!("攻 {attack}"),
        format!("血 {health}"),
        format!("级 {level}"),
        format!("技能 {skill_count}"),
    ] {
        chips = chips.child(controls::badge(label));
    }
    chips
}

/// 详情内页签；技能页的第二页标为「效果」。
pub fn detail_tabs(
    current: DetailTab,
    page: CardTab,
    style: RattuneTabStyle,
    t: &RattuneTokens,
) -> El {
    let second = match page {
        CardTab::Cards => ("技能", DetailTab::Skills, "detail-skills"),
        CardTab::Skills => ("效果", DetailTab::Skills, "detail-effects"),
    };
    hstack()
        .gap(t.space.sm)
        .child(
            controls::tab(
                "概览",
                current == DetailTab::Overview,
                style,
                |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SwitchDetailTab(DetailTab::Overview));
                },
            )
            .key("detail-overview"),
        )
        .child(
            controls::tab(
                second.0,
                current == DetailTab::Skills,
                style,
                move |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SwitchDetailTab(second.1));
                },
            )
            .key(second.2),
        )
        .child(
            controls::tab(
                "JSON",
                current == DetailTab::Json,
                style,
                |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SwitchDetailTab(DetailTab::Json));
                },
            )
            .key("detail-json"),
        )
}

/// 卡牌概览：两列字段、玩法与英雄介绍。
pub fn card_overview(card: &Value, t: &RattuneTokens) -> El {
    let (left, right) = CARD_FIELDS.split_at(5);
    let mut body =
        vstack().w_full().gap(t.space.lg).child(
            hstack()
                .w_full()
                .gap(t.space.xl)
                .child(vstack().grow(1.0).gap(t.space.xs).children(left.iter().map(
                    |(label, key)| feedback::field_row(label, &api::display_field(card, key)),
                )))
                .child(
                    vstack()
                        .grow(1.0)
                        .gap(t.space.xs)
                        .children(right.iter().map(|(label, key)| {
                            feedback::field_row(label, &api::display_field(card, key))
                        })),
                ),
        );
    body = body.child(feedback::section_title("玩法")).child(
        text(api::play_text(card))
            .font(t.text.body)
            .color(t.color.text)
            .wrap_anywhere(),
    );
    if let Some(introduction) = card.get("introduction").and_then(Value::as_str) {
        body = body.child(feedback::section_title("英雄介绍")).child(
            text(introduction.to_string())
                .font(t.text.body)
                .color(t.color.text)
                .wrap_anywhere(),
        );
    }
    body
}

/// 卡牌技能列表。
pub fn card_skills(skills: &[Value], t: &RattuneTokens) -> El {
    if skills.is_empty() {
        return feedback::placeholder("该卡没有技能。");
    }
    let mut body = vstack().w_full().gap(t.space.sm);
    for skill in skills {
        body = body.child(skill_block(skill, t));
    }
    body
}

/// 单个技能块：名称、id、文本、金色文本与效果。
fn skill_block(skill: &Value, t: &RattuneTokens) -> El {
    let mut block = vstack()
        .w_full()
        .gap(t.space.xs)
        .px(t.space.md)
        .py(t.space.md)
        .radius(t.radius.sm)
        .fill(t.color.surface)
        .child(
            hstack()
                .w_full()
                .gap(t.space.md)
                .child(
                    text(api::text_field(skill, "name"))
                        .font(t.text.body)
                        .color(t.color.text)
                        .grow(1.0),
                )
                .child(
                    text(api::text_field(skill, "id"))
                        .font(t.text.mono.mono())
                        .color(t.color.muted),
                ),
        );
    let plain = api::text_field(skill, "text");
    if !plain.is_empty() {
        block = block.child(
            text(plain.clone())
                .font(t.text.body)
                .color(t.color.text)
                .wrap_anywhere(),
        );
    }
    if let Some(golden) = skill.get("text_golden").and_then(Value::as_str)
        && golden != plain
    {
        block = block.child(
            text(format!("金色：{golden}"))
                .font(t.text.label)
                .color(t.color.accent)
                .wrap_anywhere(),
        );
    }
    if let Some(effects) = skill.get("effects")
        && effects.as_array().is_some_and(|items| !items.is_empty())
    {
        block = block.child(
            text(api::pretty(effects))
                .font(t.text.mono.mono())
                .color(t.color.muted)
                .wrap_anywhere()
                .max_lines(6),
        );
    }
    block
}

/// JSON 块：等宽、可换行。
pub fn json_block(json: &str, t: &RattuneTokens) -> El {
    text(json.to_string())
        .font(t.text.mono.mono())
        .color(t.color.muted)
        .wrap_anywhere()
}

/// 未选中任何条目时的提示。
pub fn detail_hint(state: &AppState, kind: &str) -> El {
    let message = if state.cards().connected_base().is_some() {
        format!("没有匹配的{kind}。")
    } else {
        format!("连接服务器后，在左侧选择一张{kind}。")
    };
    feedback::placeholder(message)
}

/// 卡面：按加载状态渲染图像或占位。
pub fn face_el(state: &AppState, t: &RattuneTokens, width: f32, height: f32) -> El {
    match state.cards().face() {
        Face::Image(pixels) => el()
            .key("phone-face")
            .w(width)
            .h(height)
            .radius(t.radius.xxl)
            .clip_rounded(t.radius.xxl)
            .pixels_fit(pixels, SurfaceFit::Fill),
        Face::Loading => face_placeholder("加载卡面…", t, width, height),
        Face::Missing => face_placeholder("无卡面", t, width, height),
        Face::None => face_placeholder("未选择", t, width, height),
    }
}

fn face_placeholder(label: &str, t: &RattuneTokens, width: f32, height: f32) -> El {
    vstack()
        .w(width)
        .h(height)
        .center()
        .radius(t.radius.xxl)
        .fill(t.color.surface)
        .border(1.0, t.color.border)
        .child(text(label).font(t.text.label).color(t.color.muted))
}
