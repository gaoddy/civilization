//! 卡牌查看界面：桌面保留多列控制台，手机按方向提供列表下钻、底部抽屉与横向翻卡。

use crate::rattune_ui::RattuneTokens;
use crate::rattune_ui::controls::{self, RattuneControlSize, RattuneTabStyle};
use crate::rattune_ui::feedback::{self, RattuneTone};
use crate::rattune_ui::layout;
use crate::rattune_ui::navigation::{self, RattuneRowFrameContent, RattuneRowSpec};
use crate::rune::{Cx, Drag, El, GrowthSpec, Phase, SurfaceFit, SwipeEdge, Tx, col, el, row, text};
use serde_json::Value;

use crate::cards_api as api;
use crate::state::{CardTab, DetailTab, Face, Module, ROW_H, State};
use rattune_app::RattuneAppHost;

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

/// 手机可点区域下限。
const TOUCH: f32 = 44.0;

/// 手机布局几何：窗口、安全区、页边距与内容宽度。
#[derive(Clone, Copy)]
struct Viewport {
    width: f32,
    height: f32,
    top: f32,
    right: f32,
    bottom: f32,
    left: f32,
    pad: f32,
    inner_w: f32,
    keyboard: f32,
}

pub fn page(s: &State, cx: &mut Cx<State>, t: &RattuneTokens) -> El {
    // 安全区由应用骨架在内容外统一内缩，页面不再自己处理。
    let (width, height) = cx.window_size();
    let keyboard = cx.keyboard_inset();
    if width >= 760.0 {
        desktop(s, t)
    } else {
        let pad = t.size.screen_pad;
        let inner_w = (width - pad * 2.0).max(200.0);
        phone(
            s,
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
// 桌面：现有多列控制台
// ---------------------------------------------------------------------------

fn desktop(s: &State, t: &RattuneTokens) -> El {
    let body = match s.cards_tab {
        CardTab::Cards => cards_page(s, t, true),
        CardTab::Skills => skills_page(s, t, true),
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
                .child(tabs(s, t))
                .child(status_line(s, t, true)),
        )
        .child(body)
}

fn tabs(s: &State, t: &RattuneTokens) -> El {
    row()
        .gap(t.space.sm)
        .child(
            controls::tab(
                "卡牌",
                s.cards_tab == CardTab::Cards,
                RattuneTabStyle::Compact,
                |host: &mut RattuneAppHost<State>| host.state.cards_switch_tab(CardTab::Cards),
            )
            .key("tab-cards"),
        )
        .child(
            controls::tab(
                "技能",
                s.cards_tab == CardTab::Skills,
                RattuneTabStyle::Compact,
                |host: &mut RattuneAppHost<State>| host.state.cards_switch_tab(CardTab::Skills),
            )
            .key("tab-skills"),
        )
}

fn status_line(s: &State, t: &RattuneTokens, wide: bool) -> El {
    let (message, tone) = status_text(s, wide);
    feedback::status(message, tone, 1).grow(1.0).pl(t.space.lg)
}

fn status_text(s: &State, wide: bool) -> (String, RattuneTone) {
    match &s.cards_error {
        Some(error) => (format!("错误：{error}"), RattuneTone::Error),
        None if wide => (s.cards_status.clone(), RattuneTone::Muted),
        None => {
            let cards = s
                .card_total
                .map_or_else(|| "…".to_string(), |total| format!("{total}卡"));
            let skills = s
                .skill_total
                .map_or_else(|| "…".to_string(), |total| format!("{total}技"));
            (format!("{cards} · {skills}"), RattuneTone::Muted)
        }
    }
}

fn cards_page(s: &State, t: &RattuneTokens, wide: bool) -> El {
    let search = controls::text_field(
        &s.card_query,
        "搜索卡牌",
        "按 id 或中文名搜索",
        RattuneControlSize::Compact,
        |host: &mut RattuneAppHost<State>| {
            host.state.cards_reload_cards();
            &mut host.state.card_query
        },
    )
    .key("search-cards");

    let chips = filter_chips(s, t);
    let toolbar = if wide {
        row()
            .w_full()
            .gap(t.space.md)
            .center_y()
            .child(search.grow(1.0))
            .child(chips)
    } else {
        col()
            .w_full()
            .gap(t.space.sm)
            .child(search.w_full())
            .child(chips)
    };

    let left = col()
        .w_full()
        .gap(t.space.sm)
        .child(list_header(wide, "名称", "id", "费 · 攻/血", t))
        .child(
            layout::scroll()
                .key("card-list-scroll")
                .child(card_list(s, t, wide)),
        );
    let left = if wide {
        left.w(430.0).h_full()
    } else {
        left.h(260.0)
    };

    col()
        .w_full()
        .grow(1.0)
        .gap(t.space.md)
        .child(toolbar)
        .child(layout::split(left, card_detail_pane(s, t, wide)))
}

fn filter_chips(s: &State, t: &RattuneTokens) -> El {
    let type_value = s.card_filters.card_type;
    let scientist = s.card_filters.scientist;
    let shop = s.card_filters.in_shop_pool;
    let (scientist_label, scientist_next) = match scientist {
        None => ("科学家", Some(true)),
        Some(true) => ("科学家 是", Some(false)),
        Some(false) => ("科学家 否", None),
    };
    let (shop_label, shop_next) = match shop {
        None => ("商店池", Some(true)),
        Some(true) => ("商店池 是", Some(false)),
        Some(false) => ("商店池 否", None),
    };
    row()
        .gap(t.space.sm)
        .scroll_x()
        .child(controls::chip(
            "全部",
            type_value.is_none(),
            false,
            |host: &mut RattuneAppHost<State>| {
                host.state.card_filters.card_type = None;
                host.state.cards_reload_cards();
            },
        ))
        .child(controls::chip(
            "随从",
            type_value == Some("minion"),
            false,
            |host: &mut RattuneAppHost<State>| {
                host.state.card_filters.card_type = Some("minion");
                host.state.cards_reload_cards();
            },
        ))
        .child(controls::chip(
            "效果",
            type_value == Some("effect"),
            false,
            |host: &mut RattuneAppHost<State>| {
                host.state.card_filters.card_type = Some("effect");
                host.state.cards_reload_cards();
            },
        ))
        .child(controls::chip(
            scientist_label,
            scientist.is_some(),
            false,
            move |host: &mut RattuneAppHost<State>| {
                host.state.card_filters.scientist = scientist_next;
                host.state.cards_reload_cards();
            },
        ))
        .child(controls::chip(
            shop_label,
            shop.is_some(),
            false,
            move |host: &mut RattuneAppHost<State>| {
                host.state.card_filters.in_shop_pool = shop_next;
                host.state.cards_reload_cards();
            },
        ))
}

fn list_header(wide: bool, name: &str, id: &str, stats: &str, t: &RattuneTokens) -> El {
    let mut header = row()
        .w_full()
        .gap(t.space.md)
        .px(t.space.md)
        .py(t.space.xs)
        .child(
            text(name.to_string())
                .font(t.text.section)
                .color(t.color.muted)
                .grow(1.0),
        );
    if wide {
        header = header.child(
            text(id.to_string())
                .font(t.text.section)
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

fn card_list(s: &State, t: &RattuneTokens, wide: bool) -> El {
    let t = *t;
    col()
        .key("card-rows")
        .w_full()
        .gap(1.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            s.card_items.len(),
            ROW_H,
            move |s: &RattuneAppHost<State>, index| {
                format!("card-{}", api::text_field(&s.state.card_items[index], "id")).into()
            },
            move |s: &RattuneAppHost<State>, index| {
                let item = &s.state.card_items[index];
                let id = api::text_field(item, "id");
                let name = api::text_field(item, "name");
                let stats = card_stats(item);
                let selected = s.state.selected_card.as_deref() == Some(id.as_str());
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
                    move |host: &mut RattuneAppHost<State>| host.state.cards_select_card(&press_id),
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
                            .w(170.0)
                            .max_lines(1),
                    );
                }
                line.child(text(stats).font(t.text.label).color(t.color.muted).w(92.0))
            },
        )
}

fn card_stats(item: &Value) -> String {
    let cost = api::display_field(item, "display_cost");
    match (item.get("attack"), item.get("health")) {
        (Some(Value::Number(attack)), Some(Value::Number(health))) => {
            format!("费{cost} · {attack}/{health}")
        }
        _ => format!("费{cost}"),
    }
}

fn card_detail_pane(s: &State, t: &RattuneTokens, wide: bool) -> El {
    let face_size = if wide { (96.0, 118.0) } else { (76.0, 94.0) };
    let face = face_el(s, t, face_size.0, face_size.1);

    let mut body = col().key("card-detail").w_full().gap(t.space.md);
    if let Some(detail) = &s.card_detail {
        let card = api::detail_card(detail);
        let id = api::text_field(card, "id");
        let skills = detail
            .get("skills")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        body = body.child(card_header(card, &id, s, t, face, skills.len(), wide));
        body = body.child(detail_tabs(
            s.card_detail_tab,
            CardTab::Cards,
            t,
            |s, tab| s.cards_switch_detail_tab(tab),
        ));
        body = body.child(match s.card_detail_tab {
            DetailTab::Overview => card_overview(card, t),
            DetailTab::Skills => card_skills(skills, t),
            DetailTab::Json => json_block(&s.card_detail_json, t),
        });
    } else if s.selected_card.is_some() {
        body = body.child(feedback::placeholder("加载详情…"));
    } else {
        body = body.child(detail_hint(s, "卡牌"));
    }

    layout::scroll().child(body)
}

fn card_header(
    card: &Value,
    id: &str,
    s: &State,
    t: &RattuneTokens,
    face: El,
    skill_count: usize,
    wide: bool,
) -> El {
    let name = api::text_field(card, "name");
    let mut meta = col().grow(1.0).gap(t.space.sm).child(
        text(name)
            .font(t.text.title)
            .color(t.color.text)
            .max_lines(1),
    );
    let mut info = row().gap(t.space.md).center_y();
    if wide {
        info = info.child(
            text(id.to_string())
                .font(t.text.mono.mono())
                .color(t.color.muted)
                .max_lines(1),
        );
    }
    info = info.child(
        text(s.cards_locale.clone())
            .font(t.text.label)
            .color(t.color.muted),
    );
    meta = meta.child(info);
    meta = meta.child(stat_chips(card, skill_count, t));
    row().w_full().gap(t.space.lg).child(face).child(meta)
}

fn stat_chips(card: &Value, skill_count: usize, t: &RattuneTokens) -> El {
    let cost = api::display_field(card, "display_cost");
    let attack = api::display_field(card, "attack");
    let health = api::display_field(card, "health");
    let level = api::display_field(card, "level");
    let mut chips = row().gap(t.space.sm).scroll_x();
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

fn detail_tabs(
    current: DetailTab,
    page: CardTab,
    t: &RattuneTokens,
    on_pick: impl Fn(&mut State, DetailTab) + Copy + 'static,
) -> El {
    let second = match page {
        CardTab::Cards => ("技能", DetailTab::Skills, "detail-skills"),
        CardTab::Skills => ("效果", DetailTab::Skills, "detail-effects"),
    };
    row()
        .gap(t.space.sm)
        .child(
            controls::tab(
                "概览",
                current == DetailTab::Overview,
                RattuneTabStyle::Compact,
                move |host: &mut RattuneAppHost<State>| {
                    on_pick(&mut host.state, DetailTab::Overview)
                },
            )
            .key("detail-overview"),
        )
        .child(
            controls::tab(
                second.0,
                current == DetailTab::Skills,
                RattuneTabStyle::Compact,
                move |host: &mut RattuneAppHost<State>| on_pick(&mut host.state, second.1),
            )
            .key(second.2),
        )
        .child(
            controls::tab(
                "JSON",
                current == DetailTab::Json,
                RattuneTabStyle::Compact,
                move |host: &mut RattuneAppHost<State>| on_pick(&mut host.state, DetailTab::Json),
            )
            .key("detail-json"),
        )
}

fn card_overview(card: &Value, t: &RattuneTokens) -> El {
    let mut body = col().w_full().gap(t.space.xs);
    for (label, key) in CARD_FIELDS {
        body = body.child(feedback::field_row(label, &api::display_field(card, key)));
    }
    body = body.child(feedback::field_row("玩法", &api::play_text(card)));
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

fn card_skills(skills: &[Value], t: &RattuneTokens) -> El {
    if skills.is_empty() {
        return feedback::placeholder("该卡没有技能。");
    }
    let mut body = col().w_full().gap(t.space.sm);
    for skill in skills {
        body = body.child(skill_block(skill, t));
    }
    body
}

fn skills_page(s: &State, t: &RattuneTokens, wide: bool) -> El {
    let search = controls::text_field(
        &s.skill_query,
        "搜索技能",
        "按 id、中文名或文本搜索",
        RattuneControlSize::Compact,
        |host: &mut RattuneAppHost<State>| {
            host.state.cards_reload_skills();
            &mut host.state.skill_query
        },
    )
    .key("search-skills");

    let left = col()
        .w_full()
        .gap(t.space.sm)
        .child(list_header(wide, "名称", "id", "关键词", t))
        .child(
            layout::scroll()
                .key("skill-list-scroll")
                .child(skill_list(s, t, wide)),
        );
    let left = if wide {
        left.w(430.0).h_full()
    } else {
        left.h(260.0)
    };

    let search_row = if wide {
        row().w_full().child(row().w(460.0).child(search.grow(1.0)))
    } else {
        row().w_full().child(search.w_full())
    };
    col()
        .w_full()
        .grow(1.0)
        .gap(t.space.md)
        .child(search_row)
        .child(layout::split(left, skill_detail_pane(s, t)))
}

fn skill_list(s: &State, t: &RattuneTokens, wide: bool) -> El {
    let t = *t;
    col()
        .key("skill-rows")
        .w_full()
        .gap(1.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            s.skill_items.len(),
            ROW_H,
            move |s: &RattuneAppHost<State>, index| {
                format!(
                    "skill-{}",
                    api::text_field(&s.state.skill_items[index], "id")
                )
                .into()
            },
            move |s: &RattuneAppHost<State>, index| {
                let item = &s.state.skill_items[index];
                let id = api::text_field(item, "id");
                let name = api::text_field(item, "name");
                let keyword = api::display_field(item, "keyword");
                let selected = s.state.selected_skill.as_deref() == Some(id.as_str());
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
                    move |host: &mut RattuneAppHost<State>| {
                        host.state.cards_select_skill(&press_id)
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

fn skill_detail_pane(s: &State, t: &RattuneTokens) -> El {
    let mut body = col().key("skill-detail").w_full().gap(t.space.md);
    if let Some(detail) = &s.skill_detail {
        let skill = detail.get("skill").unwrap_or(detail);
        let id = api::text_field(skill, "id");
        let mut header = col().w_full().gap(t.space.sm).child(
            text(api::text_field(skill, "name"))
                .font(t.text.title)
                .color(t.color.text)
                .max_lines(1),
        );
        header = header.child(
            text(format!("{id} · {}", s.cards_locale))
                .font(t.text.mono.mono())
                .color(t.color.muted),
        );
        header = header.child(
            row()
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
            s.skill_detail_tab,
            CardTab::Skills,
            t,
            |s, tab| s.cards_switch_detail_tab(tab),
        ));
        body = body.child(match s.skill_detail_tab {
            DetailTab::Overview => skill_overview(skill, detail, t),
            DetailTab::Skills => skill_effects(skill, t),
            DetailTab::Json => json_block(&s.skill_detail_json, t),
        });
    } else if s.selected_skill.is_some() {
        body = body.child(feedback::placeholder("加载详情…"));
    } else {
        body = body.child(detail_hint(s, "技能"));
    }

    layout::scroll().child(body)
}

fn skill_overview(skill: &Value, detail: &Value, t: &RattuneTokens) -> El {
    let mut body = col().w_full().gap(t.space.sm);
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
            let card_id = api::text_field(card, "id");
            let press_id = card_id.clone();
            body = body.child(
                text(api::text_field(card, "name"))
                    .font(t.text.label)
                    .color(t.color.accent)
                    .on_press(move |host: &mut RattuneAppHost<State>| {
                        host.state.cards_open_card(&press_id)
                    }),
            );
        }
    }
    body
}

fn skill_effects(skill: &Value, t: &RattuneTokens) -> El {
    match skill.get("effects") {
        Some(effects) => json_block(&api::pretty(effects), t),
        None => feedback::placeholder("该技能没有效果数据。"),
    }
}

fn json_block(json: &str, t: &RattuneTokens) -> El {
    text(json.to_string())
        .font(t.text.mono.mono())
        .color(t.color.muted)
        .wrap_anywhere()
}

fn detail_hint(s: &State, kind: &str) -> El {
    let message = if s.cards_connected_base.is_some() {
        format!("没有匹配的{kind}。")
    } else {
        format!("连接服务器后，在左侧选择一张{kind}。")
    };
    feedback::placeholder(message)
}

fn skill_block(skill: &Value, t: &RattuneTokens) -> El {
    let mut block = col()
        .w_full()
        .gap(t.space.xs)
        .px(t.space.md)
        .py(t.space.md)
        .radius(t.radius.sm)
        .fill(t.color.surface)
        .child(
            row()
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

// ---------------------------------------------------------------------------
// 手机：壳层、列表与共用控件
// ---------------------------------------------------------------------------

fn phone(s: &State, t: &RattuneTokens, vp: Viewport) -> El {
    let Viewport {
        top,
        right,
        bottom,
        left,
        pad,
        keyboard,
        ..
    } = vp;
    let bottom_pad = bottom.max(keyboard);

    let mut shell = layout::screen()
        .pt(top + t.space.md)
        .pr(right + pad)
        .pb(bottom_pad + t.space.md)
        .pl(left + pad)
        .child(phone_top(s));
    if s.cards_tab == CardTab::Cards {
        shell = shell.child(phone_filter_chips(s, t));
    }
    shell = shell
        .child(phone_status(s, t))
        .child(phone_body(s, t))
        .child(phone_tab_bar(s, t));

    let root = el()
        .key("phone-root")
        .w_full()
        .h_full()
        .fill(t.color.bg)
        .child(shell);

    detail_layer(s, root, t, vp)
}

fn phone_top(s: &State) -> El {
    let (placeholder, is_cards) = match s.cards_tab {
        CardTab::Cards => ("搜索卡牌…", true),
        CardTab::Skills => ("搜索技能…", false),
    };
    let field = match s.cards_tab {
        CardTab::Cards => &s.card_query,
        CardTab::Skills => &s.skill_query,
    };
    let search = controls::text_field(
        field,
        placeholder,
        placeholder,
        RattuneControlSize::Touch,
        move |host: &mut RattuneAppHost<State>| {
            if is_cards {
                host.state.cards_reload_cards();
                &mut host.state.card_query
            } else {
                host.state.cards_reload_skills();
                &mut host.state.skill_query
            }
        },
    )
    .key("phone-search")
    .grow(1.0);

    let settings = controls::icon_button("⋯", "设置", |host: &mut RattuneAppHost<State>| {
        host.state.set_module(Module::Settings)
    })
    .key("phone-settings");

    layout::bar().child(search).child(settings)
}

fn phone_status(s: &State, t: &RattuneTokens) -> El {
    let (message, tone) = match &s.cards_error {
        Some(error) => (format!("错误：{error}"), RattuneTone::Error),
        None if s.cards_loading => ("加载中…".to_string(), RattuneTone::Muted),
        None if s.cards_connected_base.is_none() => {
            ("未连接 · 右上角设置服务器".to_string(), RattuneTone::Muted)
        }
        None => {
            let cards = s
                .card_total
                .map_or_else(|| "…".to_string(), |total| format!("{total} 卡"));
            let skills = s
                .skill_total
                .map_or_else(|| "…".to_string(), |total| format!("{total} 技"));
            (format!("{cards} · {skills}"), RattuneTone::Muted)
        }
    };
    feedback::status(message, tone, 2).min_h(t.space.xl)
}

fn phone_body(s: &State, t: &RattuneTokens) -> El {
    match s.cards_tab {
        CardTab::Cards => phone_list(s, t, true),
        CardTab::Skills => phone_list(s, t, false),
    }
}

fn phone_list(s: &State, t: &RattuneTokens, cards: bool) -> El {
    let (items, empty) = match cards {
        true => (s.card_items.len(), "没有匹配的卡牌。"),
        false => (s.skill_items.len(), "没有匹配的技能。"),
    };
    if items == 0 {
        let message = if s.cards_loading {
            "加载中…"
        } else if s.cards_connected_base.is_some() {
            empty
        } else {
            "未连接服务器。"
        };
        return feedback::empty_state(message);
    }

    let t = *t;
    let scroll_key = if cards {
        "phone-card-scroll"
    } else {
        "phone-skill-scroll"
    };
    let rows_key = if cards {
        "phone-card-rows"
    } else {
        "phone-skill-rows"
    };
    layout::scroll().key(scroll_key).child(
        col()
            .key(rows_key)
            .w_full()
            .gap(t.space.xs)
            .growth(GrowthSpec::default())
            .virtual_rows(
                items,
                t.size.phone_row,
                move |s: &RattuneAppHost<State>, index| {
                    let items = if cards {
                        &s.state.card_items
                    } else {
                        &s.state.skill_items
                    };
                    format!(
                        "{}-{}",
                        if cards { "card" } else { "skill" },
                        api::text_field(&items[index], "id")
                    )
                    .into()
                },
                move |s: &RattuneAppHost<State>, index| {
                    if cards {
                        phone_card_row(&s.state, index)
                    } else {
                        phone_skill_row(&s.state, index)
                    }
                },
            ),
    )
}

fn phone_card_row(s: &State, index: usize) -> El {
    let item = &s.card_items[index];
    let id = api::text_field(item, "id");
    let name = api::text_field(item, "name");
    let selected = s.selected_card.as_deref() == Some(id.as_str());
    let press_id = id.clone();
    let meta = format!(
        "{} · {} · {}",
        era_label(&api::text_field(item, "era")),
        level_label(&api::display_field(item, "level")),
        type_label(&api::text_field(item, "card_type")),
    );
    let stats = card_stats(item);

    navigation::list_row(
        &name,
        &meta,
        &stats,
        selected,
        true,
        move |host: &mut RattuneAppHost<State>| host.state.cards_open_card_detail(&press_id),
    )
}

fn phone_skill_row(s: &State, index: usize) -> El {
    let item = &s.skill_items[index];
    let id = api::text_field(item, "id");
    let name = api::text_field(item, "name");
    let selected = s.selected_skill.as_deref() == Some(id.as_str());
    let press_id = id.clone();
    let meta = format!(
        "关键词 {} · 费用 {}",
        api::display_field(item, "keyword"),
        api::display_field(item, "cost"),
    );

    navigation::list_row(
        &name,
        &meta,
        "",
        selected,
        true,
        move |host: &mut RattuneAppHost<State>| host.state.cards_open_skill_detail(&press_id),
    )
}

fn phone_tab_bar(s: &State, t: &RattuneTokens) -> El {
    row()
        .w_full()
        .h(t.size.tab_bar)
        .gap(t.space.sm)
        .child(
            controls::tab(
                "卡牌",
                s.cards_tab == CardTab::Cards,
                RattuneTabStyle::Fill,
                |host: &mut RattuneAppHost<State>| host.state.cards_switch_tab(CardTab::Cards),
            )
            .key("phone-tab-cards"),
        )
        .child(
            controls::tab(
                "技能",
                s.cards_tab == CardTab::Skills,
                RattuneTabStyle::Fill,
                |host: &mut RattuneAppHost<State>| host.state.cards_switch_tab(CardTab::Skills),
            )
            .key("phone-tab-skills"),
        )
}

fn phone_filter_chips(s: &State, t: &RattuneTokens) -> El {
    let type_value = s.card_filters.card_type;
    let scientist = s.card_filters.scientist;
    let shop = s.card_filters.in_shop_pool;
    let (scientist_label, scientist_next) = match scientist {
        None => ("科学家", Some(true)),
        Some(true) => ("科学家 是", Some(false)),
        Some(false) => ("科学家 否", None),
    };
    let (shop_label, shop_next) = match shop {
        None => ("商店池", Some(true)),
        Some(true) => ("商店池 是", Some(false)),
        Some(false) => ("商店池 否", None),
    };
    row()
        .w_full()
        .gap(t.space.sm)
        .scroll_x()
        .child(controls::chip(
            "全部",
            type_value.is_none(),
            true,
            |host: &mut RattuneAppHost<State>| {
                host.state.card_filters.card_type = None;
                host.state.cards_reload_cards();
            },
        ))
        .child(controls::chip(
            "随从",
            type_value == Some("minion"),
            true,
            |host: &mut RattuneAppHost<State>| {
                host.state.card_filters.card_type = Some("minion");
                host.state.cards_reload_cards();
            },
        ))
        .child(controls::chip(
            "效果",
            type_value == Some("effect"),
            true,
            |host: &mut RattuneAppHost<State>| {
                host.state.card_filters.card_type = Some("effect");
                host.state.cards_reload_cards();
            },
        ))
        .child(controls::chip(
            scientist_label,
            scientist.is_some(),
            true,
            move |host: &mut RattuneAppHost<State>| {
                host.state.card_filters.scientist = scientist_next;
                host.state.cards_reload_cards();
            },
        ))
        .child(controls::chip(
            shop_label,
            shop.is_some(),
            true,
            move |host: &mut RattuneAppHost<State>| {
                host.state.card_filters.in_shop_pool = shop_next;
                host.state.cards_reload_cards();
            },
        ))
}

// ---------------------------------------------------------------------------
// 方向 A：全屏详情 + 左缘右滑返回
// ---------------------------------------------------------------------------

fn detail_layer(s: &State, mut root: El, t: &RattuneTokens, vp: Viewport) -> El {
    let Viewport { width, height, .. } = vp;
    let detail_x = match s.cards_detail_drag {
        Some(x) => x,
        None if s.cards_detail_open => 0.0,
        None => width,
    };
    let page = detail_page(s, t, vp)
        .absolute(0.0, 0.0)
        .w(width)
        .h(height)
        .offset(detail_x, 0.0)
        .motion(t.motion);
    root = root.child(page);
    if s.cards_detail_open {
        root = root.on_edge_drag(
            SwipeEdge::Left,
            TOUCH,
            move |s: &mut State, d: &mut Drag, tx: &mut Tx| {
                let width = width.max(1.0);
                match d.phase {
                    Phase::Down => s.cards_detail_drag = Some(0.0),
                    Phase::Move => {
                        s.cards_detail_drag = Some(d.dx.clamp(0.0, width));
                        tx.instant();
                    }
                    Phase::Up => {
                        let x = d.dx.clamp(0.0, width);
                        if d.cancelled() || (x < width * 0.32 && d.velocity()[0] < 700.0) {
                            s.cards_detail_drag = Some(0.0);
                        } else {
                            s.cards_close_detail();
                        }
                    }
                }
            },
        );
    }
    root
}

fn detail_page(s: &State, t: &RattuneTokens, vp: Viewport) -> El {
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
            controls::icon_button("‹", "返回", |host: &mut RattuneAppHost<State>| {
                host.state.cards_close_detail()
            })
            .key("detail-back"),
        )
        .child(
            text(if s.cards_tab == CardTab::Cards {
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
            |host: &mut RattuneAppHost<State>| {
                host.state.set_module(Module::Settings);
            },
        ));

    col()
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
        .child(layout::scroll().child(match s.cards_tab {
            CardTab::Cards => card_phone_detail(s, t, inner_w),
            CardTab::Skills => skill_phone_detail(s, t),
        }))
}

fn card_phone_detail(s: &State, t: &RattuneTokens, inner_w: f32) -> El {
    let mut body = col().w_full().gap(t.space.md).pb(t.space.xl);
    let face_h = inner_w * 584.0 / 448.0;
    body = body.child(face_el(s, t, inner_w, face_h));

    if let Some(detail) = &s.card_detail {
        let card = api::detail_card(detail);
        let skills = detail
            .get("skills")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        body = body.child(phone_card_heading(card, s, t, skills.len()));
        body = body.child(phone_detail_tabs(
            s.card_detail_tab,
            CardTab::Cards,
            t,
            |s, tab| s.cards_switch_detail_tab(tab),
        ));
        body = body.child(match s.card_detail_tab {
            DetailTab::Overview => card_overview(card, t),
            DetailTab::Skills => card_skills(skills, t),
            DetailTab::Json => json_block(&s.card_detail_json, t),
        });
    } else {
        body = body.child(feedback::placeholder(if s.selected_card.is_some() {
            "加载详情…"
        } else {
            "选择一张卡牌。"
        }));
    }
    body
}

fn skill_phone_detail(s: &State, t: &RattuneTokens) -> El {
    let mut body = col().w_full().gap(t.space.md).pb(t.space.xl);
    if let Some(detail) = &s.skill_detail {
        let skill = detail.get("skill").unwrap_or(detail);
        body = body.child(phone_skill_heading(skill, s, t));
        body = body.child(phone_detail_tabs(
            s.skill_detail_tab,
            CardTab::Skills,
            t,
            |s, tab| s.cards_switch_detail_tab(tab),
        ));
        body = body.child(match s.skill_detail_tab {
            DetailTab::Overview => skill_overview(skill, detail, t),
            DetailTab::Skills => skill_effects(skill, t),
            DetailTab::Json => json_block(&s.skill_detail_json, t),
        });
    } else {
        body = body.child(feedback::placeholder(if s.selected_skill.is_some() {
            "加载详情…"
        } else {
            "选择一个技能。"
        }));
    }
    body
}

fn phone_card_heading(card: &Value, s: &State, t: &RattuneTokens, skill_count: usize) -> El {
    let name = api::text_field(card, "name");
    let id = api::text_field(card, "id");
    let mut body = col()
        .w_full()
        .gap(t.space.sm)
        .child(
            text(name)
                .font(t.text.title)
                .color(t.color.text)
                .max_lines(1),
        )
        .child(
            text(format!("{id} · {}", s.cards_locale))
                .font(t.text.mono.mono())
                .color(t.color.muted)
                .max_lines(1),
        );
    body = body.child(stat_chips(card, skill_count, t));
    body
}

fn phone_skill_heading(skill: &Value, s: &State, t: &RattuneTokens) -> El {
    let name = api::text_field(skill, "name");
    let id = api::text_field(skill, "id");
    col()
        .w_full()
        .gap(t.space.sm)
        .child(
            text(name)
                .font(t.text.title)
                .color(t.color.text)
                .max_lines(1),
        )
        .child(
            text(format!("{id} · {}", s.cards_locale))
                .font(t.text.mono.mono())
                .color(t.color.muted)
                .max_lines(1),
        )
        .child(
            row()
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

fn phone_detail_tabs(
    current: DetailTab,
    page: CardTab,
    t: &RattuneTokens,
    on_pick: impl Fn(&mut State, DetailTab) + Copy + 'static,
) -> El {
    let second = match page {
        CardTab::Cards => ("技能", DetailTab::Skills),
        CardTab::Skills => ("效果", DetailTab::Skills),
    };
    row()
        .w_full()
        .gap(t.space.sm)
        .child(controls::tab(
            "概览",
            current == DetailTab::Overview,
            RattuneTabStyle::Fill,
            move |host: &mut RattuneAppHost<State>| on_pick(&mut host.state, DetailTab::Overview),
        ))
        .child(controls::tab(
            second.0,
            current == DetailTab::Skills,
            RattuneTabStyle::Fill,
            move |host: &mut RattuneAppHost<State>| on_pick(&mut host.state, second.1),
        ))
        .child(controls::tab(
            "JSON",
            current == DetailTab::Json,
            RattuneTabStyle::Fill,
            move |host: &mut RattuneAppHost<State>| on_pick(&mut host.state, DetailTab::Json),
        ))
}

// ---------------------------------------------------------------------------
// 设置层与共用小件
// ---------------------------------------------------------------------------

fn face_el(s: &State, t: &RattuneTokens, width: f32, height: f32) -> El {
    match &s.face {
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
    col()
        .w(width)
        .h(height)
        .center()
        .radius(t.radius.xxl)
        .fill(t.color.surface)
        .border(1.0, t.color.border)
        .child(text(label).font(t.text.label).color(t.color.muted))
}

fn era_label(era: &str) -> &'static str {
    match era {
        "prehistoric" => "史前",
        "primitive" => "原始",
        "classical" => "古典",
        "feudal" => "封建",
        "industrial" => "工业",
        "modern" => "现代",
        "future" => "未来",
        _ => "—",
    }
}

fn type_label(kind: &str) -> &'static str {
    match kind {
        "minion" => "随从",
        "effect" => "效果",
        _ => "—",
    }
}

fn level_label(level: &str) -> String {
    if level == "—" {
        "无等级".to_string()
    } else {
        format!("{level}级")
    }
}

#[cfg(test)]
mod tests {
    use crate::rune::{Env, Runtime};
    use crate::state::{CardTab, Face, Module, State};
    use rattune_app::{RattuneAppHost, RattuneMemoryStore};
    use serde_json::json;

    fn sample() -> State {
        let mut state = State {
            cards_connected_base: Some("http://127.0.0.1:8790".to_string()),
            cards_status: "已连接".to_string(),
            cards_version: "abc123".to_string(),
            cards_locale: "zh-Hans".to_string(),
            card_items: vec![json!({
                "id": "adam-smith",
                "name": "亚当·斯密",
                "card_type": "minion",
                "era": "industrial",
                "level": 4,
                "display_cost": 3,
                "attack": 6,
                "health": 6,
                "scientist": true,
                "in_shop_pool": true,
                "play": ["mammal"]
            })],
            card_total: Some(1),
            card_detail: Some(json!({
                "card": {
                    "id": "adam-smith",
                    "name": "亚当·斯密",
                    "card_type": "minion",
                    "display_cost": 3,
                    "introduction": "苏格兰经济学家。",
                    "play": ["mammal"]
                },
                "skills": [{
                    "id": "division-of-labor",
                    "name": "分工",
                    "text": "使一个友方人科随从获得一次成长",
                    "effects": []
                }]
            })),
            card_detail_json: "{}".to_string(),
            selected_card: Some("adam-smith".to_string()),
            skill_items: vec![json!({
                "id": "division-of-labor",
                "name": "分工",
                "keyword": null,
                "cost": 1,
                "uses_per_turn": null
            })],
            skill_total: Some(1),
            skill_detail: Some(json!({
                "skill": {
                    "id": "division-of-labor",
                    "name": "分工",
                    "text": "使一个友方人科随从获得一次成长",
                    "effects": []
                },
                "cards": [{"id": "adam-smith", "name": "亚当·斯密"}]
            })),
            skill_detail_json: "{}".to_string(),
            selected_skill: Some("division-of-labor".to_string()),
            face: Face::None,
            ..State::default()
        };
        state.set_module(Module::Cards);
        state
    }

    fn runtime(state: State, size: (f32, f32), scale: f32) -> Runtime<RattuneAppHost<State>> {
        let mut host = RattuneAppHost::with_state(state, Box::new(RattuneMemoryStore::new()));
        host.shell.finish_launching();
        let mut rt = Runtime::new(host, crate::view::view, size, Env::new(true, scale));
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        rt
    }

    #[test]
    fn desktop_renders_sidebar_and_card_detail() {
        let rt = runtime(sample(), (1280.0, 860.0), 2.0);
        assert!(rt.find("module-cards").is_some());
        assert!(rt.find("card-adam-smith").is_some());
        assert!(rt.find("card-detail").is_some());
    }

    #[test]
    fn skills_tab_renders_the_skill_detail() {
        let mut state = sample();
        state.cards_tab = CardTab::Skills;
        let rt = runtime(state, (1280.0, 860.0), 2.0);
        assert!(rt.find("skill-division-of-labor").is_some());
        assert!(rt.find("skill-detail").is_some());
    }

    #[test]
    fn phone_renders_search_and_detail_layer() {
        let mut host = RattuneAppHost::with_state(sample(), Box::new(RattuneMemoryStore::new()));
        host.shell.finish_launching();
        let mut rt = Runtime::new(host, crate::view::view, (393.0, 852.0), Env::new(true, 3.0));
        rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("phone-search").is_some());
        assert!(rt.find("phone-tab-skills").is_some());
        assert!(rt.find("detail-page").is_some());
    }
}
