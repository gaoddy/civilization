//! 卡牌查看界面：顶部连接栏、卡牌/技能页签、索引与详情。

use rune::tok::{self, Theme, type_};
use rune::{Cx, El, GrowthSpec, ScrollSpec, SurfaceFit, col, el, row, text, text_input};
use serde_json::Value;

use crate::{Face, State, Tab, api};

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

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = cx.system_dark();
    let theme = tok::theme(dark);
    let [top, right, bottom, left_inset] = cx.safe_area();
    let (width, _) = cx.window_size();
    let wide = width >= 760.0;
    let touch = cx.touch_controls();
    let control_h = if touch { 44.0 } else { 34.0 };
    let row_h = if touch { 54.0 } else { 48.0 };
    let bottom_pad = bottom.max(cx.keyboard_inset());

    let body = match s.tab {
        Tab::Cards => cards_page(s, &theme, wide, dark, control_h, row_h),
        Tab::Skills => skills_page(s, &theme, wide, dark, control_h, row_h),
    };

    col()
        .w_full()
        .h_full()
        .pt(12.0 + top)
        .pr(12.0 + right)
        .pb(12.0 + bottom_pad)
        .pl(12.0 + left_inset)
        .gap(8.0)
        .fill(theme.bg)
        .child(header(s, &theme, wide, control_h, dark))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(tabs(s, &theme, dark))
                .child(status_line(s, &theme, dark)),
        )
        .child(body)
}

fn header(s: &State, theme: &Theme, wide: bool, control_h: f32, dark: bool) -> El {
    let url = text_input(&s.url, type_::BODY)
        .key("server-url")
        .label("服务器地址")
        .color(theme.text)
        .placeholder(api::DEFAULT_URL, theme.text_secondary)
        .caret(tok::accent(0, dark), tok::accent(0, dark).alpha(0.28))
        .on_edit(|s: &mut State| &mut s.url)
        .grow(1.0)
        .min_h(control_h)
        .px(12.0)
        .py(6.0)
        .radius(10.0)
        .fill(theme.card)
        .border(1.0, theme.card_border);

    let label = if s.loading { "连接中…" } else { "连接" };
    let mut connect = text(label)
        .key("connect")
        .font(type_::LABEL)
        .color(tok::accent(0, dark))
        .min_h(control_h)
        .px(18.0)
        .py(6.0)
        .radius(10.0)
        .fill(theme.card)
        .border(1.0, theme.card_border);
    if !s.loading {
        connect = connect.on_press(|s: &mut State| s.connect());
    }

    let mut bar = row().w_full().gap(8.0).center_y();
    if wide {
        bar = bar.child(
            text("文明战旗 · 卡牌查看")
                .font(type_::TITLE)
                .color(theme.text),
        );
    }
    bar.child(url).child(connect)
}

fn tabs(s: &State, theme: &Theme, dark: bool) -> El {
    row()
        .gap(6.0)
        .child(tab_button(
            "卡牌",
            "tab-cards",
            s.tab == Tab::Cards,
            theme,
            dark,
            |s: &mut State| s.switch_tab(Tab::Cards),
        ))
        .child(tab_button(
            "技能",
            "tab-skills",
            s.tab == Tab::Skills,
            theme,
            dark,
            |s: &mut State| s.switch_tab(Tab::Skills),
        ))
}

fn tab_button(
    label: &str,
    key: &str,
    active: bool,
    theme: &Theme,
    dark: bool,
    on_press: impl Fn(&mut State) + 'static,
) -> El {
    let accent = tok::accent(0, dark);
    text(label)
        .key(key)
        .font(type_::LABEL)
        .color(if active { accent } else { theme.text_secondary })
        .px(14.0)
        .py(6.0)
        .radius(8.0)
        .fill(if active { theme.card } else { theme.bg })
        .border(
            1.0,
            if active {
                accent.alpha(0.5)
            } else {
                theme.card_border
            },
        )
        .on_press(on_press)
}

fn status_line(s: &State, theme: &Theme, dark: bool) -> El {
    let (message, color) = match &s.error {
        Some(error) => (format!("错误：{error}"), tok::accent(2, dark)),
        None => (s.status.clone(), theme.text_secondary),
    };
    text(message).font(type_::LABEL).color(color)
}

fn cards_page(s: &State, theme: &Theme, wide: bool, dark: bool, control_h: f32, row_h: f32) -> El {
    let search = text_input(&s.card_query, type_::BODY)
        .key("search-cards")
        .label("搜索卡牌")
        .color(theme.text)
        .placeholder("按 id 或中文名搜索", theme.text_secondary)
        .caret(tok::accent(0, dark), tok::accent(0, dark).alpha(0.28))
        .on_edit(|s: &mut State| {
            s.reload_cards();
            &mut s.card_query
        })
        .min_h(control_h)
        .px(12.0)
        .py(6.0)
        .radius(10.0)
        .fill(theme.card)
        .border(1.0, theme.card_border);

    let filters = filter_chips(s, theme, dark);
    let list_view = col()
        .scroll(ScrollSpec::default())
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .child(card_list(s, theme, row_h));
    let mut left = col()
        .w_full()
        .gap(6.0)
        .child(search)
        .child(filters)
        .child(list_view);
    if wide {
        left = left.w(380.0).h_full();
    } else {
        left = left.h(300.0);
    }

    let detail = card_detail_pane(s, theme, wide);
    split(left, detail, wide)
}

fn filter_chips(s: &State, theme: &Theme, dark: bool) -> El {
    let type_value = s.card_filters.card_type;
    let scientist = s.card_filters.scientist;
    let shop = s.card_filters.in_shop_pool;
    let (scientist_label, scientist_next) = match scientist {
        None => ("科学家：全部", Some(true)),
        Some(true) => ("科学家：是", Some(false)),
        Some(false) => ("科学家：否", None),
    };
    let (shop_label, shop_next) = match shop {
        None => ("商店池：全部", Some(true)),
        Some(true) => ("商店池：是", Some(false)),
        Some(false) => ("商店池：否", None),
    };
    row()
        .w_full()
        .gap(6.0)
        .scroll_x()
        .child(chip(
            "全部",
            type_value.is_none(),
            theme,
            dark,
            |s: &mut State| {
                s.card_filters.card_type = None;
                s.reload_cards();
            },
        ))
        .child(chip(
            "随从",
            type_value == Some("minion"),
            theme,
            dark,
            |s: &mut State| {
                s.card_filters.card_type = Some("minion");
                s.reload_cards();
            },
        ))
        .child(chip(
            "效果",
            type_value == Some("effect"),
            theme,
            dark,
            |s: &mut State| {
                s.card_filters.card_type = Some("effect");
                s.reload_cards();
            },
        ))
        .child(chip(
            scientist_label,
            scientist.is_some(),
            theme,
            dark,
            move |s: &mut State| {
                s.card_filters.scientist = scientist_next;
                s.reload_cards();
            },
        ))
        .child(chip(
            shop_label,
            shop.is_some(),
            theme,
            dark,
            move |s: &mut State| {
                s.card_filters.in_shop_pool = shop_next;
                s.reload_cards();
            },
        ))
}

fn chip(
    label: &str,
    active: bool,
    theme: &Theme,
    dark: bool,
    on_press: impl Fn(&mut State) + 'static,
) -> El {
    let accent = tok::accent(0, dark);
    text(label.to_string())
        .font(type_::LABEL)
        .color(if active { accent } else { theme.text_secondary })
        .px(10.0)
        .py(4.0)
        .radius(7.0)
        .fill(if active { theme.card } else { theme.bg })
        .border(
            1.0,
            if active {
                accent.alpha(0.5)
            } else {
                theme.card_border
            },
        )
        .on_press(on_press)
}

fn card_list(s: &State, theme: &Theme, row_h: f32) -> El {
    let theme = *theme;
    col()
        .key("card-rows")
        .w_full()
        .gap(2.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            s.card_items.len(),
            row_h,
            move |s: &State, index| {
                format!("card-{}", api::text_field(&s.card_items[index], "id")).into()
            },
            move |s: &State, index| {
                let item = &s.card_items[index];
                let id = api::text_field(item, "id");
                let name = api::text_field(item, "name");
                let line = card_row_line(item);
                let selected = s.selected_card.as_deref() == Some(id.as_str());
                let press_id = id.clone();
                col()
                    .w_full()
                    .px(10.0)
                    .py(6.0)
                    .gap(2.0)
                    .radius(6.0)
                    .fill(if selected { theme.card } else { theme.bg })
                    .on_press(move |s: &mut State| s.select_card(&press_id))
                    .child(text(name).font(type_::BODY).color(theme.text))
                    .child(text(line).font(type_::LABEL).color(theme.text_secondary))
            },
        )
}

fn card_row_line(item: &Value) -> String {
    let id = api::text_field(item, "id");
    let card_type = api::display_field(item, "card_type");
    let era = api::display_field(item, "era");
    let cost = api::display_field(item, "display_cost");
    let attack = api::display_field(item, "attack");
    let health = api::display_field(item, "health");
    format!("{id} · {card_type} · {era} · 费{cost} 攻{attack} 血{health}")
}

fn card_detail_pane(s: &State, theme: &Theme, wide: bool) -> El {
    let face_height = if wide { 220.0 } else { 170.0 };
    let face = match &s.face {
        Face::Image(pixels) => el()
            .key("card-face")
            .w_full()
            .h(face_height)
            .radius(10.0)
            .pixels_fit(pixels, SurfaceFit::Fill),
        Face::Loading => placeholder("加载卡面…", theme, face_height),
        Face::Missing => placeholder("无卡面", theme, face_height),
        Face::None => placeholder("选择一张卡牌", theme, face_height),
    };

    let mut body = col().key("card-detail").w_full().gap(8.0).child(face);
    if let Some(detail) = &s.card_detail {
        let card = api::detail_card(detail);
        let id = api::text_field(card, "id");
        body = body
            .child(
                text(api::text_field(card, "name"))
                    .font(type_::TITLE)
                    .color(theme.text),
            )
            .child(
                text(format!("{id} · 语言 {} · 版本 {}", s.locale, s.version))
                    .font(type_::LABEL)
                    .color(theme.text_secondary),
            );
        for (label, key) in CARD_FIELDS {
            body = body.child(field_row(label, &api::display_field(card, key), theme));
        }
        body = body.child(field_row("玩法", &api::play_text(card), theme));
        if let Some(introduction) = card.get("introduction").and_then(Value::as_str) {
            body = body.child(section_title("英雄介绍", theme)).child(
                text(introduction.to_string())
                    .font(type_::BODY)
                    .color(theme.text),
            );
        }
        let skills = detail
            .get("skills")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if !skills.is_empty() {
            body = body.child(section_title("技能", theme));
            for skill in skills {
                body = body.child(skill_block(skill, theme));
            }
        }
        body = body.child(section_title("原始 JSON", theme)).child(
            text(s.card_detail_json.clone())
                .font(type_::MONO_CAPTION.mono())
                .color(theme.text_secondary),
        );
    } else if s.selected_card.is_some() {
        body = body.child(
            text("加载详情…")
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    } else {
        body = body.child(
            text("连接服务器后，在左侧选择一张卡牌。")
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    }

    col()
        .scroll(ScrollSpec::default())
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .child(body)
}

fn skills_page(s: &State, theme: &Theme, wide: bool, dark: bool, control_h: f32, row_h: f32) -> El {
    let search = text_input(&s.skill_query, type_::BODY)
        .key("search-skills")
        .label("搜索技能")
        .color(theme.text)
        .placeholder("按 id、中文名或文本搜索", theme.text_secondary)
        .caret(tok::accent(0, dark), tok::accent(0, dark).alpha(0.28))
        .on_edit(|s: &mut State| {
            s.reload_skills();
            &mut s.skill_query
        })
        .min_h(control_h)
        .px(12.0)
        .py(6.0)
        .radius(10.0)
        .fill(theme.card)
        .border(1.0, theme.card_border);

    let list_view = col()
        .scroll(ScrollSpec::default())
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .child(skill_list(s, theme, row_h));
    let mut left = col().w_full().gap(6.0).child(search).child(list_view);
    if wide {
        left = left.w(380.0).h_full();
    } else {
        left = left.h(300.0);
    }

    let detail = skill_detail_pane(s, theme);
    split(left, detail, wide)
}

fn skill_list(s: &State, theme: &Theme, row_h: f32) -> El {
    let theme = *theme;
    col()
        .key("skill-rows")
        .w_full()
        .gap(2.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            s.skill_items.len(),
            row_h,
            move |s: &State, index| {
                format!("skill-{}", api::text_field(&s.skill_items[index], "id")).into()
            },
            move |s: &State, index| {
                let item = &s.skill_items[index];
                let id = api::text_field(item, "id");
                let name = api::text_field(item, "name");
                let keyword = api::display_field(item, "keyword");
                let line = format!("{id} · {keyword}");
                let selected = s.selected_skill.as_deref() == Some(id.as_str());
                let press_id = id.clone();
                col()
                    .w_full()
                    .px(10.0)
                    .py(6.0)
                    .gap(2.0)
                    .radius(6.0)
                    .fill(if selected { theme.card } else { theme.bg })
                    .on_press(move |s: &mut State| s.select_skill(&press_id))
                    .child(text(name).font(type_::BODY).color(theme.text))
                    .child(text(line).font(type_::LABEL).color(theme.text_secondary))
            },
        )
}

fn skill_detail_pane(s: &State, theme: &Theme) -> El {
    let mut body = col().key("skill-detail").w_full().gap(8.0);
    if let Some(detail) = &s.skill_detail {
        let skill = detail.get("skill").unwrap_or(detail);
        let id = api::text_field(skill, "id");
        body = body
            .child(
                text(api::text_field(skill, "name"))
                    .font(type_::TITLE)
                    .color(theme.text),
            )
            .child(
                text(format!("{id} · 语言 {} · 版本 {}", s.locale, s.version))
                    .font(type_::LABEL)
                    .color(theme.text_secondary),
            )
            .child(field_row(
                "关键词",
                &api::display_field(skill, "keyword"),
                theme,
            ))
            .child(field_row("费用", &api::display_field(skill, "cost"), theme))
            .child(field_row(
                "每回合次数",
                &api::display_field(skill, "uses_per_turn"),
                theme,
            ));
        let plain = api::text_field(skill, "text");
        if !plain.is_empty() {
            body = body.child(text(plain.clone()).font(type_::BODY).color(theme.text));
        }
        if let Some(golden) = skill.get("text_golden").and_then(Value::as_str)
            && golden != plain
        {
            body = body.child(
                text(format!("金色：{golden}"))
                    .font(type_::BODY)
                    .color(tok::accent(0, true)),
            );
        }
        if let Some(effects) = skill.get("effects") {
            body = body.child(section_title("效果", theme)).child(
                text(api::pretty(effects))
                    .font(type_::MONO_CAPTION.mono())
                    .color(theme.text_secondary),
            );
        }
        if let Some(cards) = detail.get("cards").and_then(Value::as_array)
            && !cards.is_empty()
        {
            body = body.child(section_title("引用卡牌", theme));
            for card in cards {
                let card_id = api::text_field(card, "id");
                let press_id = card_id.clone();
                body = body.child(
                    text(api::text_field(card, "name"))
                        .font(type_::LABEL)
                        .color(tok::accent(0, true))
                        .on_press(move |s: &mut State| s.open_card(&press_id)),
                );
            }
        }
        body = body.child(section_title("原始 JSON", theme)).child(
            text(s.skill_detail_json.clone())
                .font(type_::MONO_CAPTION.mono())
                .color(theme.text_secondary),
        );
    } else if s.selected_skill.is_some() {
        body = body.child(
            text("加载详情…")
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    } else {
        body = body.child(
            text("连接服务器后，在左侧选择一个技能。")
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    }

    col()
        .scroll(ScrollSpec::default())
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .child(body)
}

fn split(left: El, detail: El, wide: bool) -> El {
    if wide {
        row()
            .w_full()
            .grow(1.0)
            .gap(12.0)
            .child(left)
            .child(col().h_full().grow(1.0).child(detail))
    } else {
        col()
            .w_full()
            .grow(1.0)
            .gap(10.0)
            .child(left)
            .child(detail.grow(1.0))
    }
}

fn skill_block(skill: &Value, theme: &Theme) -> El {
    let mut block = col()
        .w_full()
        .gap(3.0)
        .px(8.0)
        .py(6.0)
        .radius(6.0)
        .fill(theme.card)
        .child(
            text(api::text_field(skill, "name"))
                .font(type_::BODY)
                .color(theme.text),
        )
        .child(
            text(format!("id: {}", api::text_field(skill, "id")))
                .font(type_::LABEL)
                .color(theme.text_secondary),
        );
    let plain = api::text_field(skill, "text");
    if !plain.is_empty() {
        block = block.child(text(plain.clone()).font(type_::BODY).color(theme.text));
    }
    if let Some(golden) = skill.get("text_golden").and_then(Value::as_str)
        && golden != plain
    {
        block = block.child(
            text(format!("金色：{golden}"))
                .font(type_::LABEL)
                .color(tok::accent(0, true)),
        );
    }
    if let Some(effects) = skill.get("effects")
        && effects.as_array().is_some_and(|items| !items.is_empty())
    {
        block = block.child(
            text(api::pretty(effects))
                .font(type_::MONO_CAPTION.mono())
                .color(theme.text_secondary),
        );
    }
    block
}

fn placeholder(label: &str, theme: &Theme, height: f32) -> El {
    el().w_full()
        .h(height)
        .radius(10.0)
        .center()
        .fill(theme.card)
        .border(1.0, theme.card_border)
        .child(text(label).font(type_::BODY).color(theme.text_secondary))
}

fn section_title(label: &str, theme: &Theme) -> El {
    text(label).font(type_::SECTION).color(theme.text)
}

fn field_row(label: &str, value: &str, theme: &Theme) -> El {
    row()
        .w_full()
        .gap(10.0)
        .child(
            text(label.to_string())
                .font(type_::LABEL)
                .color(theme.text_secondary)
                .w(110.0),
        )
        .child(
            text(value.to_string())
                .font(type_::BODY)
                .color(theme.text)
                .grow(1.0),
        )
}
