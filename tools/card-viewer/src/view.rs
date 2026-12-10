//! 卡牌查看界面：桌面保留多列控制台，手机按方向提供列表下钻、底部抽屉与横向翻卡。

use rune::tok::{self, Theme, type_};
use rune::{
    Align, Cx, Drag, El, GrowthSpec, Phase, ScrollSpec, SurfaceFit, SwipeEdge, Tx, col, el, row,
    text, text_input,
};
use serde_json::Value;

use crate::api;
use crate::{DetailTab, Face, ROW_H, State, Tab};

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
/// 手机列表行高。
const PHONE_ROW_H: f32 = 64.0;

/// 手机布局几何：窗口、安全区、页边距与内容宽度。
#[derive(Clone, Copy)]
struct Viewport {
    dark: bool,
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

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = cx.system_dark();
    let theme = tok::theme(dark);
    let [top, right, bottom, left] = cx.safe_area();
    let (width, height) = cx.window_size();
    let keyboard = cx.keyboard_inset();
    if width >= 760.0 {
        desktop(s, &theme, dark, top, right, bottom, left)
    } else {
        let pad = 16.0;
        let inner_w = (width - pad * 2.0 - right - left).max(200.0);
        phone(
            s,
            &theme,
            Viewport {
                dark,
                width,
                height,
                top,
                right,
                bottom,
                left,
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

fn desktop(
    s: &State,
    theme: &Theme,
    dark: bool,
    top: f32,
    right: f32,
    bottom: f32,
    left: f32,
) -> El {
    let body = match s.tab {
        Tab::Cards => cards_page(s, theme, true, dark, 32.0),
        Tab::Skills => skills_page(s, theme, true, dark, 32.0),
    };

    col()
        .w_full()
        .h_full()
        .pt(10.0 + top)
        .pr(10.0 + right)
        .pb(10.0 + bottom)
        .pl(10.0 + left)
        .gap(6.0)
        .fill(theme.bg)
        .child(header(s, theme, true, 32.0, dark))
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(tabs(s, theme, dark))
                .child(status_line(s, theme, dark, true)),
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
        .px(10.0)
        .py(4.0)
        .align_y(Align::Center)
        .radius(8.0)
        .fill(theme.card)
        .border(1.0, theme.card_border);

    let label = if s.loading { "连接中…" } else { "连接" };
    let mut connect = text(label)
        .key("connect")
        .font(type_::LABEL)
        .color(tok::accent(0, dark))
        .min_h(control_h)
        .align_y(Align::Center)
        .px(14.0)
        .py(4.0)
        .radius(8.0)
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
        .gap(4.0)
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
        .role("tab")
        .a11y_selected(active)
        .font(type_::LABEL)
        .color(if active { accent } else { theme.text_secondary })
        .px(12.0)
        .py(5.0)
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

fn status_line(s: &State, theme: &Theme, dark: bool, wide: bool) -> El {
    let (message, color) = status_text(s, theme, dark, wide);
    text(message)
        .font(type_::LABEL)
        .color(color)
        .max_lines(1)
        .grow(1.0)
        .pl(12.0)
}

fn status_text(s: &State, theme: &Theme, dark: bool, wide: bool) -> (String, rune::Color) {
    match &s.error {
        Some(error) => (format!("错误：{error}"), tok::accent(2, dark)),
        None if wide => (s.status.clone(), theme.text_secondary),
        None => {
            let cards = s
                .card_total
                .map_or_else(|| "…".to_string(), |total| format!("{total}卡"));
            let skills = s
                .skill_total
                .map_or_else(|| "…".to_string(), |total| format!("{total}技"));
            (format!("{cards} · {skills}"), theme.text_secondary)
        }
    }
}

fn cards_page(s: &State, theme: &Theme, wide: bool, dark: bool, control_h: f32) -> El {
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
        .px(10.0)
        .py(4.0)
        .align_y(Align::Center)
        .radius(8.0)
        .fill(theme.card)
        .border(1.0, theme.card_border);

    let chips = filter_chips(s, theme, dark);
    let toolbar = if wide {
        row()
            .w_full()
            .gap(6.0)
            .center_y()
            .child(search.grow(1.0))
            .child(chips)
    } else {
        col().w_full().gap(4.0).child(search.w_full()).child(chips)
    };

    let left = col()
        .w_full()
        .gap(4.0)
        .child(list_header(wide, "名称", "id", "费 · 攻/血", theme))
        .child(
            col()
                .key("card-list-scroll")
                .scroll(ScrollSpec::default())
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .child(card_list(s, theme, wide)),
        );
    let left = if wide {
        left.w(430.0).h_full()
    } else {
        left.h(260.0)
    };

    col()
        .w_full()
        .grow(1.0)
        .gap(6.0)
        .child(toolbar)
        .child(split(left, card_detail_pane(s, theme, wide), wide))
}

fn filter_chips(s: &State, theme: &Theme, dark: bool) -> El {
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
        .gap(4.0)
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
        .px(8.0)
        .py(3.0)
        .radius(6.0)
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

fn list_header(wide: bool, name: &str, id: &str, stats: &str, theme: &Theme) -> El {
    let mut header = row().w_full().gap(8.0).px(8.0).py(2.0).child(
        text(name.to_string())
            .font(type_::SECTION)
            .color(theme.text_secondary)
            .grow(1.0),
    );
    if wide {
        header = header.child(
            text(id.to_string())
                .font(type_::SECTION)
                .color(theme.text_secondary)
                .w(170.0),
        );
    }
    header.child(
        text(stats.to_string())
            .font(type_::SECTION)
            .color(theme.text_secondary)
            .w(92.0),
    )
}

fn card_list(s: &State, theme: &Theme, wide: bool) -> El {
    let theme = *theme;
    col()
        .key("card-rows")
        .w_full()
        .gap(1.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            s.card_items.len(),
            ROW_H,
            move |s: &State, index| {
                format!("card-{}", api::text_field(&s.card_items[index], "id")).into()
            },
            move |s: &State, index| {
                let item = &s.card_items[index];
                let id = api::text_field(item, "id");
                let name = api::text_field(item, "name");
                let stats = card_stats(item);
                let selected = s.selected_card.as_deref() == Some(id.as_str());
                let press_id = id.clone();
                let mut line = row()
                    .w_full()
                    .h(ROW_H)
                    .px(8.0)
                    .gap(8.0)
                    .center_y()
                    .radius(4.0)
                    .fill(if selected { theme.card } else { theme.bg })
                    .on_press(move |s: &mut State| s.select_card(&press_id))
                    .child(
                        text(name)
                            .font(type_::BODY)
                            .color(theme.text)
                            .grow(1.0)
                            .max_lines(1),
                    );
                if wide {
                    line = line.child(
                        text(id)
                            .font(type_::MONO_CAPTION.mono())
                            .color(theme.text_secondary)
                            .w(170.0)
                            .max_lines(1),
                    );
                }
                line.child(
                    text(stats)
                        .font(type_::LABEL)
                        .color(theme.text_secondary)
                        .w(92.0),
                )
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

fn card_detail_pane(s: &State, theme: &Theme, wide: bool) -> El {
    let face_size = if wide { (96.0, 118.0) } else { (76.0, 94.0) };
    let face = face_el(s, theme, face_size.0, face_size.1);

    let mut body = col().key("card-detail").w_full().gap(8.0);
    if let Some(detail) = &s.card_detail {
        let card = api::detail_card(detail);
        let id = api::text_field(card, "id");
        let skills = detail
            .get("skills")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        body = body.child(card_header(card, &id, s, theme, face, skills.len(), wide));
        body = body.child(detail_tabs(
            s.card_detail_tab,
            Tab::Cards,
            theme,
            |s, tab| s.switch_detail_tab(tab),
        ));
        body = body.child(match s.card_detail_tab {
            DetailTab::Overview => card_overview(card, theme),
            DetailTab::Skills => card_skills(skills, theme),
            DetailTab::Json => json_block(&s.card_detail_json, theme),
        });
    } else if s.selected_card.is_some() {
        body = body.child(
            text("加载详情…")
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    } else {
        body = body.child(detail_hint(s, "卡牌", theme));
    }

    col()
        .scroll(ScrollSpec::default())
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .child(body)
}

fn card_header(
    card: &Value,
    id: &str,
    s: &State,
    theme: &Theme,
    face: El,
    skill_count: usize,
    wide: bool,
) -> El {
    let name = api::text_field(card, "name");
    let mut meta = col()
        .grow(1.0)
        .gap(4.0)
        .child(text(name).font(type_::TITLE).color(theme.text).max_lines(1));
    let mut info = row().gap(8.0).center_y();
    if wide {
        info = info.child(
            text(id.to_string())
                .font(type_::MONO_CAPTION.mono())
                .color(theme.text_secondary)
                .max_lines(1),
        );
    }
    info = info.child(
        text(s.locale.clone())
            .font(type_::LABEL)
            .color(theme.text_secondary),
    );
    meta = meta.child(info);
    meta = meta.child(stat_chips(card, skill_count, theme));
    row().w_full().gap(12.0).child(face).child(meta)
}

fn stat_chips(card: &Value, skill_count: usize, theme: &Theme) -> El {
    let cost = api::display_field(card, "display_cost");
    let attack = api::display_field(card, "attack");
    let health = api::display_field(card, "health");
    let level = api::display_field(card, "level");
    let mut chips = row().gap(4.0).scroll_x();
    for label in [
        format!("费 {cost}"),
        format!("攻 {attack}"),
        format!("血 {health}"),
        format!("级 {level}"),
        format!("技能 {skill_count}"),
    ] {
        chips = chips.child(stat_chip(&label, theme));
    }
    chips
}

fn stat_chip(label: &str, theme: &Theme) -> El {
    text(label.to_string())
        .font(type_::LABEL)
        .color(theme.text_secondary)
        .px(7.0)
        .py(2.0)
        .radius(5.0)
        .fill(theme.card)
}

fn detail_tabs(
    current: DetailTab,
    page: Tab,
    theme: &Theme,
    on_pick: impl Fn(&mut State, DetailTab) + Copy + 'static,
) -> El {
    let second = match page {
        Tab::Cards => ("技能", DetailTab::Skills, "detail-skills"),
        Tab::Skills => ("效果", DetailTab::Skills, "detail-effects"),
    };
    row()
        .gap(4.0)
        .child(detail_tab_button(
            "概览",
            "detail-overview",
            current == DetailTab::Overview,
            theme,
            move |s: &mut State| on_pick(s, DetailTab::Overview),
        ))
        .child(detail_tab_button(
            second.0,
            second.2,
            current == DetailTab::Skills,
            theme,
            move |s: &mut State| on_pick(s, second.1),
        ))
        .child(detail_tab_button(
            "JSON",
            "detail-json",
            current == DetailTab::Json,
            theme,
            move |s: &mut State| on_pick(s, DetailTab::Json),
        ))
}

fn detail_tab_button(
    label: &str,
    key: &str,
    active: bool,
    theme: &Theme,
    on_press: impl Fn(&mut State) + 'static,
) -> El {
    text(label)
        .key(key)
        .role("tab")
        .a11y_selected(active)
        .font(type_::LABEL)
        .color(if active {
            theme.text
        } else {
            theme.text_secondary
        })
        .px(10.0)
        .py(3.0)
        .radius(6.0)
        .fill(if active { theme.card } else { theme.bg })
        .border(1.0, theme.card_border)
        .on_press(on_press)
}

fn card_overview(card: &Value, theme: &Theme) -> El {
    let mut body = col().w_full().gap(2.0);
    for (label, key) in CARD_FIELDS {
        body = body.child(field_row(label, &api::display_field(card, key), theme));
    }
    body = body.child(field_row("玩法", &api::play_text(card), theme));
    if let Some(introduction) = card.get("introduction").and_then(Value::as_str) {
        body = body.child(section_title("英雄介绍", theme)).child(
            text(introduction.to_string())
                .font(type_::BODY)
                .color(theme.text)
                .wrap_anywhere(),
        );
    }
    body
}

fn card_skills(skills: &[Value], theme: &Theme) -> El {
    if skills.is_empty() {
        return text("该卡没有技能。")
            .font(type_::BODY)
            .color(theme.text_secondary);
    }
    let mut body = col().w_full().gap(6.0);
    for skill in skills {
        body = body.child(skill_block(skill, theme));
    }
    body
}

fn skills_page(s: &State, theme: &Theme, wide: bool, dark: bool, control_h: f32) -> El {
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
        .px(10.0)
        .py(4.0)
        .align_y(Align::Center)
        .radius(8.0)
        .fill(theme.card)
        .border(1.0, theme.card_border);

    let left = col()
        .w_full()
        .gap(4.0)
        .child(list_header(wide, "名称", "id", "关键词", theme))
        .child(
            col()
                .key("skill-list-scroll")
                .scroll(ScrollSpec::default())
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .child(skill_list(s, theme, wide)),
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
        .gap(6.0)
        .child(search_row)
        .child(split(left, skill_detail_pane(s, theme), wide))
}

fn skill_list(s: &State, theme: &Theme, wide: bool) -> El {
    let theme = *theme;
    col()
        .key("skill-rows")
        .w_full()
        .gap(1.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            s.skill_items.len(),
            ROW_H,
            move |s: &State, index| {
                format!("skill-{}", api::text_field(&s.skill_items[index], "id")).into()
            },
            move |s: &State, index| {
                let item = &s.skill_items[index];
                let id = api::text_field(item, "id");
                let name = api::text_field(item, "name");
                let keyword = api::display_field(item, "keyword");
                let selected = s.selected_skill.as_deref() == Some(id.as_str());
                let press_id = id.clone();
                let mut line = row()
                    .w_full()
                    .h(ROW_H)
                    .px(8.0)
                    .gap(8.0)
                    .center_y()
                    .radius(4.0)
                    .fill(if selected { theme.card } else { theme.bg })
                    .on_press(move |s: &mut State| s.select_skill(&press_id))
                    .child(
                        text(name)
                            .font(type_::BODY)
                            .color(theme.text)
                            .grow(1.0)
                            .max_lines(1),
                    );
                if wide {
                    line = line.child(
                        text(id)
                            .font(type_::MONO_CAPTION.mono())
                            .color(theme.text_secondary)
                            .w(200.0)
                            .max_lines(1),
                    );
                }
                line.child(
                    text(keyword)
                        .font(type_::LABEL)
                        .color(theme.text_secondary)
                        .w(92.0)
                        .max_lines(1),
                )
            },
        )
}

fn skill_detail_pane(s: &State, theme: &Theme) -> El {
    let mut body = col().key("skill-detail").w_full().gap(8.0);
    if let Some(detail) = &s.skill_detail {
        let skill = detail.get("skill").unwrap_or(detail);
        let id = api::text_field(skill, "id");
        let mut header = col().w_full().gap(4.0).child(
            text(api::text_field(skill, "name"))
                .font(type_::TITLE)
                .color(theme.text)
                .max_lines(1),
        );
        header = header.child(
            text(format!("{id} · {}", s.locale))
                .font(type_::MONO_CAPTION.mono())
                .color(theme.text_secondary),
        );
        header = header.child(
            row()
                .gap(4.0)
                .child(stat_chip(
                    &format!("关键词 {}", api::display_field(skill, "keyword")),
                    theme,
                ))
                .child(stat_chip(
                    &format!("费用 {}", api::display_field(skill, "cost")),
                    theme,
                ))
                .child(stat_chip(
                    &format!("每回合 {}", api::display_field(skill, "uses_per_turn")),
                    theme,
                )),
        );
        body = body.child(header);
        body = body.child(detail_tabs(
            s.skill_detail_tab,
            Tab::Skills,
            theme,
            |s, tab| s.switch_detail_tab(tab),
        ));
        body = body.child(match s.skill_detail_tab {
            DetailTab::Overview => skill_overview(skill, detail, theme),
            DetailTab::Skills => skill_effects(skill, theme),
            DetailTab::Json => json_block(&s.skill_detail_json, theme),
        });
    } else if s.selected_skill.is_some() {
        body = body.child(
            text("加载详情…")
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    } else {
        body = body.child(detail_hint(s, "技能", theme));
    }

    col()
        .scroll(ScrollSpec::default())
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .child(body)
}

fn skill_overview(skill: &Value, detail: &Value, theme: &Theme) -> El {
    let mut body = col().w_full().gap(6.0);
    let plain = api::text_field(skill, "text");
    if !plain.is_empty() {
        body = body.child(
            text(plain.clone())
                .font(type_::BODY)
                .color(theme.text)
                .wrap_anywhere(),
        );
    }
    if let Some(golden) = skill.get("text_golden").and_then(Value::as_str)
        && golden != plain
    {
        body = body.child(
            text(format!("金色：{golden}"))
                .font(type_::BODY)
                .color(tok::accent(0, true))
                .wrap_anywhere(),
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
    body
}

fn skill_effects(skill: &Value, theme: &Theme) -> El {
    match skill.get("effects") {
        Some(effects) => json_block(&api::pretty(effects), theme),
        None => text("该技能没有效果数据。")
            .font(type_::BODY)
            .color(theme.text_secondary),
    }
}

fn json_block(json: &str, theme: &Theme) -> El {
    text(json.to_string())
        .font(type_::MONO_CAPTION.mono())
        .color(theme.text_secondary)
        .wrap_anywhere()
}

fn detail_hint(s: &State, kind: &str, theme: &Theme) -> El {
    let message = if s.connected_base.is_some() {
        format!("没有匹配的{kind}。")
    } else {
        format!("连接服务器后，在左侧选择一张{kind}。")
    };
    text(message).font(type_::BODY).color(theme.text_secondary)
}

fn skill_block(skill: &Value, theme: &Theme) -> El {
    let mut block = col()
        .w_full()
        .gap(2.0)
        .px(8.0)
        .py(6.0)
        .radius(6.0)
        .fill(theme.card)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    text(api::text_field(skill, "name"))
                        .font(type_::BODY)
                        .color(theme.text)
                        .grow(1.0),
                )
                .child(
                    text(api::text_field(skill, "id"))
                        .font(type_::MONO_CAPTION.mono())
                        .color(theme.text_secondary),
                ),
        );
    let plain = api::text_field(skill, "text");
    if !plain.is_empty() {
        block = block.child(
            text(plain.clone())
                .font(type_::BODY)
                .color(theme.text)
                .wrap_anywhere(),
        );
    }
    if let Some(golden) = skill.get("text_golden").and_then(Value::as_str)
        && golden != plain
    {
        block = block.child(
            text(format!("金色：{golden}"))
                .font(type_::LABEL)
                .color(tok::accent(0, true))
                .wrap_anywhere(),
        );
    }
    if let Some(effects) = skill.get("effects")
        && effects.as_array().is_some_and(|items| !items.is_empty())
    {
        block = block.child(
            text(api::pretty(effects))
                .font(type_::MONO_CAPTION.mono())
                .color(theme.text_secondary)
                .wrap_anywhere()
                .max_lines(6),
        );
    }
    block
}

fn split(left: El, detail: El, wide: bool) -> El {
    if wide {
        row()
            .w_full()
            .grow(1.0)
            .gap(10.0)
            .child(left)
            .child(col().h_full().grow(1.0).child(detail))
    } else {
        col()
            .w_full()
            .grow(1.0)
            .gap(8.0)
            .child(left)
            .child(detail.grow(1.0))
    }
}

// ---------------------------------------------------------------------------
// 手机：壳层、列表与共用控件
// ---------------------------------------------------------------------------

fn phone(s: &State, theme: &Theme, vp: Viewport) -> El {
    let Viewport {
        dark,
        top,
        right,
        bottom,
        left,
        pad,
        keyboard,
        ..
    } = vp;
    let bottom_pad = bottom.max(keyboard);

    let mut shell = col()
        .w_full()
        .h_full()
        .pt(top + 8.0)
        .pr(right + pad)
        .pb(bottom_pad + 8.0)
        .pl(left + pad)
        .gap(8.0)
        .fill(theme.bg)
        .child(phone_top(s, theme, dark));
    if s.tab == Tab::Cards {
        shell = shell.child(phone_filter_chips(s, theme, dark));
    }
    shell = shell
        .child(phone_status(s, theme, dark))
        .child(phone_body(s, theme, dark))
        .child(phone_tab_bar(s, theme, dark));

    let mut root = el()
        .key("phone-root")
        .w_full()
        .h_full()
        .fill(theme.bg)
        .child(shell);

    root = detail_layer(s, root, theme, vp);
    if s.settings_open {
        root = root.child(settings_layer(s, theme, vp));
    }
    root
}

fn phone_top(s: &State, theme: &Theme, dark: bool) -> El {
    let (placeholder, is_cards) = match s.tab {
        Tab::Cards => ("搜索卡牌…", true),
        Tab::Skills => ("搜索技能…", false),
    };
    let field = match s.tab {
        Tab::Cards => &s.card_query,
        Tab::Skills => &s.skill_query,
    };
    let search = text_input(field, type_::BODY)
        .key("phone-search")
        .label(placeholder)
        .color(theme.text)
        .placeholder(placeholder, theme.text_secondary)
        .caret(tok::accent(0, dark), tok::accent(0, dark).alpha(0.28))
        .on_edit(move |s: &mut State| {
            if is_cards {
                s.reload_cards();
                &mut s.card_query
            } else {
                s.reload_skills();
                &mut s.skill_query
            }
        })
        .min_h(TOUCH)
        .px(12.0)
        .py(4.0)
        .align_y(Align::Center)
        .radius(12.0)
        .fill(theme.card)
        .border(1.0, theme.card_border)
        .grow(1.0);

    let settings = text("⋯")
        .key("phone-settings")
        .role("button")
        .label("设置服务器")
        .font(type_::TITLE)
        .color(theme.text_secondary)
        .size(TOUCH, TOUCH)
        .center()
        .align(Align::Center)
        .align_y(Align::Center)
        .radius(12.0)
        .fill(theme.card)
        .border(1.0, theme.card_border)
        .on_press(|s: &mut State| s.open_settings());

    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(search)
        .child(settings)
}

fn phone_status(s: &State, theme: &Theme, dark: bool) -> El {
    let (message, color) = match &s.error {
        Some(error) => (format!("错误：{error}"), tok::accent(2, dark)),
        None if s.loading => ("加载中…".to_string(), theme.text_secondary),
        None if s.connected_base.is_none() => (
            "未连接 · 右上角设置服务器".to_string(),
            theme.text_secondary,
        ),
        None => {
            let cards = s
                .card_total
                .map_or_else(|| "…".to_string(), |total| format!("{total} 卡"));
            let skills = s
                .skill_total
                .map_or_else(|| "…".to_string(), |total| format!("{total} 技"));
            (format!("{cards} · {skills}"), theme.text_secondary)
        }
    };
    text(message)
        .font(type_::LABEL)
        .color(color)
        .max_lines(2)
        .min_h(16.0)
}

fn phone_body(s: &State, theme: &Theme, dark: bool) -> El {
    match s.tab {
        Tab::Cards => phone_list(s, theme, dark, true),
        Tab::Skills => phone_list(s, theme, dark, false),
    }
}

fn phone_list(s: &State, theme: &Theme, _dark: bool, cards: bool) -> El {
    let (items, empty) = match cards {
        true => (s.card_items.len(), "没有匹配的卡牌。"),
        false => (s.skill_items.len(), "没有匹配的技能。"),
    };
    if items == 0 {
        let message = if s.loading {
            "加载中…"
        } else if s.connected_base.is_some() {
            empty
        } else {
            "未连接服务器。"
        };
        return col()
            .w_full()
            .grow(1.0)
            .center()
            .child(text(message).font(type_::BODY).color(theme.text_secondary));
    }

    let theme = *theme;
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
    col()
        .key(scroll_key)
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .key(rows_key)
                .w_full()
                .gap(2.0)
                .growth(GrowthSpec::default())
                .virtual_rows(
                    items,
                    PHONE_ROW_H,
                    move |s: &State, index| {
                        let items = if cards { &s.card_items } else { &s.skill_items };
                        format!(
                            "{}-{}",
                            if cards { "card" } else { "skill" },
                            api::text_field(&items[index], "id")
                        )
                        .into()
                    },
                    move |s: &State, index| {
                        if cards {
                            phone_card_row(s, &theme, index)
                        } else {
                            phone_skill_row(s, &theme, index)
                        }
                    },
                ),
        )
}

fn phone_card_row(s: &State, theme: &Theme, index: usize) -> El {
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

    row()
        .w_full()
        .h(PHONE_ROW_H)
        .px(4.0)
        .gap(10.0)
        .center_y()
        .radius(12.0)
        .fill(if selected { theme.card } else { theme.bg })
        .on_press(move |s: &mut State| s.open_card_detail(&press_id))
        .child(
            col()
                .grow(1.0)
                .gap(3.0)
                .child(text(name).font(type_::BODY).color(theme.text).max_lines(1))
                .child(
                    text(meta)
                        .font(type_::LABEL)
                        .color(theme.text_secondary)
                        .max_lines(1),
                ),
        )
        .child(
            text(stats)
                .font(type_::LABEL)
                .color(theme.text_secondary)
                .max_lines(1),
        )
        .child(text("›").font(type_::BODY).color(theme.text_secondary))
}

fn phone_skill_row(s: &State, theme: &Theme, index: usize) -> El {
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

    row()
        .w_full()
        .h(PHONE_ROW_H)
        .px(4.0)
        .gap(10.0)
        .center_y()
        .radius(12.0)
        .fill(if selected { theme.card } else { theme.bg })
        .on_press(move |s: &mut State| s.open_skill_detail(&press_id))
        .child(
            col()
                .grow(1.0)
                .gap(3.0)
                .child(text(name).font(type_::BODY).color(theme.text).max_lines(1))
                .child(
                    text(meta)
                        .font(type_::LABEL)
                        .color(theme.text_secondary)
                        .max_lines(1),
                ),
        )
        .child(text("›").font(type_::BODY).color(theme.text_secondary))
}

fn phone_tab_bar(s: &State, theme: &Theme, dark: bool) -> El {
    row()
        .w_full()
        .h(56.0)
        .gap(6.0)
        .child(phone_tab(
            "phone-tab-cards",
            "卡牌",
            s.tab == Tab::Cards,
            theme,
            dark,
            |s: &mut State| s.switch_tab(Tab::Cards),
        ))
        .child(phone_tab(
            "phone-tab-skills",
            "技能",
            s.tab == Tab::Skills,
            theme,
            dark,
            |s: &mut State| s.switch_tab(Tab::Skills),
        ))
}

fn phone_tab(
    key: &str,
    label: &str,
    active: bool,
    theme: &Theme,
    dark: bool,
    on_press: impl Fn(&mut State) + 'static,
) -> El {
    let accent = tok::accent(0, dark);
    text(label)
        .key(key)
        .role("tab")
        .a11y_selected(active)
        .font(type_::LABEL)
        .color(if active { accent } else { theme.text_secondary })
        .grow(1.0)
        .h(TOUCH)
        .center()
        .align(Align::Center)
        .align_y(Align::Center)
        .radius(14.0)
        .fill(if active { theme.card } else { theme.bg })
        .border(
            1.0,
            if active {
                accent.alpha(0.45)
            } else {
                theme.card_border
            },
        )
        .on_press(on_press)
}

fn phone_filter_chips(s: &State, theme: &Theme, dark: bool) -> El {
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
        .gap(6.0)
        .scroll_x()
        .child(phone_chip(
            "全部",
            type_value.is_none(),
            theme,
            dark,
            |s: &mut State| {
                s.card_filters.card_type = None;
                s.reload_cards();
            },
        ))
        .child(phone_chip(
            "随从",
            type_value == Some("minion"),
            theme,
            dark,
            |s: &mut State| {
                s.card_filters.card_type = Some("minion");
                s.reload_cards();
            },
        ))
        .child(phone_chip(
            "效果",
            type_value == Some("effect"),
            theme,
            dark,
            |s: &mut State| {
                s.card_filters.card_type = Some("effect");
                s.reload_cards();
            },
        ))
        .child(phone_chip(
            scientist_label,
            scientist.is_some(),
            theme,
            dark,
            move |s: &mut State| {
                s.card_filters.scientist = scientist_next;
                s.reload_cards();
            },
        ))
        .child(phone_chip(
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

fn phone_chip(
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
        .min_h(TOUCH)
        .center()
        .align_y(Align::Center)
        .px(12.0)
        .radius(10.0)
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

// ---------------------------------------------------------------------------
// 方向 A：全屏详情 + 左缘右滑返回
// ---------------------------------------------------------------------------

fn detail_layer(s: &State, mut root: El, theme: &Theme, vp: Viewport) -> El {
    let Viewport { width, height, .. } = vp;
    let detail_x = match s.detail_drag {
        Some(x) => x,
        None if s.detail_open => 0.0,
        None => width,
    };
    let page = detail_page(s, theme, vp)
        .absolute(0.0, 0.0)
        .w(width)
        .h(height)
        .offset(detail_x, 0.0)
        .motion(tok::motion::SNAPPY);
    root = root.child(page);
    if s.detail_open {
        root = root.on_edge_drag(
            SwipeEdge::Left,
            TOUCH,
            move |s: &mut State, d: &mut Drag, tx: &mut Tx| {
                let width = width.max(1.0);
                match d.phase {
                    Phase::Down => s.detail_drag = Some(0.0),
                    Phase::Move => {
                        s.detail_drag = Some(d.dx.clamp(0.0, width));
                        tx.instant();
                    }
                    Phase::Up => {
                        let x = d.dx.clamp(0.0, width);
                        if d.cancelled() || (x < width * 0.32 && d.velocity()[0] < 700.0) {
                            s.detail_drag = Some(0.0);
                        } else {
                            s.close_detail();
                        }
                    }
                }
            },
        );
    }
    root
}

fn detail_page(s: &State, theme: &Theme, vp: Viewport) -> El {
    let Viewport {
        dark,
        height,
        top,
        bottom,
        left,
        right,
        pad,
        inner_w,
        ..
    } = vp;
    let bar = row()
        .w_full()
        .h(TOUCH)
        .gap(8.0)
        .center_y()
        .child(
            text("‹")
                .key("detail-back")
                .role("button")
                .label("返回")
                .font(type_::TITLE)
                .color(theme.text)
                .size(TOUCH, TOUCH)
                .center()
                .align(Align::Center)
                .align_y(Align::Center)
                .radius(12.0)
                .fill(theme.card)
                .border(1.0, theme.card_border)
                .on_press(|s: &mut State| s.close_detail()),
        )
        .child(
            text(if s.tab == Tab::Cards {
                "卡牌"
            } else {
                "技能"
            })
            .font(type_::TITLE)
            .color(theme.text)
            .grow(1.0),
        )
        .child(
            text("⋯")
                .role("button")
                .label("设置服务器")
                .font(type_::TITLE)
                .color(theme.text_secondary)
                .size(TOUCH, TOUCH)
                .center()
                .align(Align::Center)
                .align_y(Align::Center)
                .radius(12.0)
                .fill(theme.card)
                .border(1.0, theme.card_border)
                .on_press(|s: &mut State| s.open_settings()),
        );

    col()
        .key("detail-page")
        .w_full()
        .h(height)
        .pt(top + 8.0)
        .pb(bottom + 8.0)
        .pl(left + pad)
        .pr(right + pad)
        .gap(8.0)
        .fill(theme.bg)
        .child(bar)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(match s.tab {
                    Tab::Cards => card_phone_detail(s, theme, dark, inner_w),
                    Tab::Skills => skill_phone_detail(s, theme),
                }),
        )
}

fn card_phone_detail(s: &State, theme: &Theme, dark: bool, inner_w: f32) -> El {
    let mut body = col().w_full().gap(10.0).pb(16.0);
    let face_h = inner_w * 584.0 / 448.0;
    body = body.child(face_el(s, theme, inner_w, face_h));

    if let Some(detail) = &s.card_detail {
        let card = api::detail_card(detail);
        let skills = detail
            .get("skills")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        body = body.child(phone_card_heading(card, s, theme, skills.len()));
        body = body.child(phone_detail_tabs(
            s.card_detail_tab,
            Tab::Cards,
            theme,
            dark,
            |s, tab| s.switch_detail_tab(tab),
        ));
        body = body.child(match s.card_detail_tab {
            DetailTab::Overview => card_overview(card, theme),
            DetailTab::Skills => card_skills(skills, theme),
            DetailTab::Json => json_block(&s.card_detail_json, theme),
        });
    } else {
        body = body.child(
            text(if s.selected_card.is_some() {
                "加载详情…"
            } else {
                "选择一张卡牌。"
            })
            .font(type_::BODY)
            .color(theme.text_secondary),
        );
    }
    body
}

fn skill_phone_detail(s: &State, theme: &Theme) -> El {
    let mut body = col().w_full().gap(10.0).pb(16.0);
    if let Some(detail) = &s.skill_detail {
        let skill = detail.get("skill").unwrap_or(detail);
        body = body.child(phone_skill_heading(skill, s, theme));
        body = body.child(phone_detail_tabs(
            s.skill_detail_tab,
            Tab::Skills,
            theme,
            true,
            |s, tab| s.switch_detail_tab(tab),
        ));
        body = body.child(match s.skill_detail_tab {
            DetailTab::Overview => skill_overview(skill, detail, theme),
            DetailTab::Skills => skill_effects(skill, theme),
            DetailTab::Json => json_block(&s.skill_detail_json, theme),
        });
    } else {
        body = body.child(
            text(if s.selected_skill.is_some() {
                "加载详情…"
            } else {
                "选择一个技能。"
            })
            .font(type_::BODY)
            .color(theme.text_secondary),
        );
    }
    body
}

fn phone_card_heading(card: &Value, s: &State, theme: &Theme, skill_count: usize) -> El {
    let name = api::text_field(card, "name");
    let id = api::text_field(card, "id");
    let mut body = col()
        .w_full()
        .gap(6.0)
        .child(text(name).font(type_::TITLE).color(theme.text).max_lines(1))
        .child(
            text(format!("{id} · {}", s.locale))
                .font(type_::MONO_CAPTION.mono())
                .color(theme.text_secondary)
                .max_lines(1),
        );
    body = body.child(stat_chips(card, skill_count, theme));
    body
}

fn phone_skill_heading(skill: &Value, s: &State, theme: &Theme) -> El {
    let name = api::text_field(skill, "name");
    let id = api::text_field(skill, "id");
    col()
        .w_full()
        .gap(6.0)
        .child(text(name).font(type_::TITLE).color(theme.text).max_lines(1))
        .child(
            text(format!("{id} · {}", s.locale))
                .font(type_::MONO_CAPTION.mono())
                .color(theme.text_secondary)
                .max_lines(1),
        )
        .child(
            row()
                .gap(4.0)
                .child(stat_chip(
                    &format!("关键词 {}", api::display_field(skill, "keyword")),
                    theme,
                ))
                .child(stat_chip(
                    &format!("费用 {}", api::display_field(skill, "cost")),
                    theme,
                ))
                .child(stat_chip(
                    &format!("每回合 {}", api::display_field(skill, "uses_per_turn")),
                    theme,
                )),
        )
}

fn phone_detail_tabs(
    current: DetailTab,
    page: Tab,
    theme: &Theme,
    dark: bool,
    on_pick: impl Fn(&mut State, DetailTab) + Copy + 'static,
) -> El {
    let second = match page {
        Tab::Cards => ("技能", DetailTab::Skills),
        Tab::Skills => ("效果", DetailTab::Skills),
    };
    row()
        .w_full()
        .gap(6.0)
        .child(phone_tab_pill(
            "概览",
            current == DetailTab::Overview,
            theme,
            dark,
            move |s: &mut State| on_pick(s, DetailTab::Overview),
        ))
        .child(phone_tab_pill(
            second.0,
            current == DetailTab::Skills,
            theme,
            dark,
            move |s: &mut State| on_pick(s, second.1),
        ))
        .child(phone_tab_pill(
            "JSON",
            current == DetailTab::Json,
            theme,
            dark,
            move |s: &mut State| on_pick(s, DetailTab::Json),
        ))
}

fn phone_tab_pill(
    label: &str,
    active: bool,
    theme: &Theme,
    dark: bool,
    on_press: impl Fn(&mut State) + 'static,
) -> El {
    let accent = tok::accent(0, dark);
    text(label)
        .role("tab")
        .a11y_selected(active)
        .font(type_::LABEL)
        .color(if active { accent } else { theme.text_secondary })
        .grow(1.0)
        .h(TOUCH)
        .center()
        .align(Align::Center)
        .align_y(Align::Center)
        .radius(12.0)
        .fill(if active { theme.card } else { theme.bg })
        .border(
            1.0,
            if active {
                accent.alpha(0.45)
            } else {
                theme.card_border
            },
        )
        .on_press(on_press)
}

// ---------------------------------------------------------------------------
// 设置层与共用小件
// ---------------------------------------------------------------------------

fn settings_layer(s: &State, theme: &Theme, vp: Viewport) -> El {
    let Viewport {
        height,
        bottom,
        left,
        right,
        pad,
        ..
    } = vp;
    let scrim = el()
        .key("settings-scrim")
        .absolute(0.0, 0.0)
        .w_full()
        .h(height)
        .fill(theme.shadow.alpha(0.46))
        .on_background_press(|s: &mut State| s.close_settings());

    let url = text_input(&s.url, type_::BODY)
        .key("settings-url")
        .label("服务器地址")
        .color(theme.text)
        .placeholder(api::DEFAULT_URL, theme.text_secondary)
        .caret(tok::accent(0, true), tok::accent(0, true).alpha(0.28))
        .on_edit(|s: &mut State| &mut s.url)
        .min_h(TOUCH)
        .px(12.0)
        .align_y(Align::Center)
        .radius(12.0)
        .fill(theme.bg)
        .border(1.0, theme.card_border);

    let mut connect = text(if s.loading { "连接中…" } else { "连接" })
        .key("settings-connect")
        .font(type_::LABEL)
        .color(tok::accent(0, true))
        .min_h(TOUCH)
        .px(18.0)
        .center()
        .align(Align::Center)
        .align_y(Align::Center)
        .radius(12.0)
        .fill(theme.bg)
        .border(1.0, theme.card_border);
    if !s.loading {
        connect = connect.on_press(|s: &mut State| s.connect());
    }

    let status = match &s.error {
        Some(error) => format!("错误：{error}"),
        None => s.status.clone(),
    };

    let panel = col()
        .key("settings-sheet")
        .absolute(0.0, (height - 300.0).max(0.0))
        .w_full()
        .h(300.0)
        .pt(14.0)
        .pb(bottom.max(12.0))
        .pl(left + pad)
        .pr(right + pad)
        .gap(10.0)
        .radius(22.0)
        .fill(theme.card)
        .border(1.0, theme.card_border)
        .motion(tok::motion::SNAPPY)
        .modal(true, |s: &mut State| s.close_settings())
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_settings();
            tx.instant();
        })
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    text("服务器")
                        .font(type_::TITLE)
                        .color(theme.text)
                        .grow(1.0),
                )
                .child(
                    text("完成")
                        .role("button")
                        .label("关闭设置")
                        .font(type_::LABEL)
                        .color(tok::accent(0, true))
                        .min_h(TOUCH)
                        .px(14.0)
                        .center()
                        .align_y(Align::Center)
                        .radius(10.0)
                        .fill(theme.bg)
                        .on_press(|s: &mut State| s.close_settings()),
                ),
        )
        .child(url)
        .child(connect)
        .child(
            text(status)
                .font(type_::LABEL)
                .color(if s.error.is_some() {
                    tok::accent(2, true)
                } else {
                    theme.text_secondary
                })
                .max_lines(2),
        )
        .child(
            text(if s.version.is_empty() {
                "版本（无）".to_string()
            } else {
                format!("版本 {} · {}", s.version, s.locale)
            })
            .font(type_::LABEL)
            .color(theme.text_secondary)
            .max_lines(1),
        );

    el().key("settings-layer")
        .absolute(0.0, 0.0)
        .w_full()
        .h(height)
        .child(scrim)
        .child(panel)
}

fn face_el(s: &State, theme: &Theme, width: f32, height: f32) -> El {
    match &s.face {
        Face::Image(pixels) => el()
            .key("phone-face")
            .w(width)
            .h(height)
            .radius(16.0)
            .clip_rounded(16.0)
            .pixels_fit(pixels, SurfaceFit::Fill),
        Face::Loading => face_placeholder("加载卡面…", theme, width, height),
        Face::Missing => face_placeholder("无卡面", theme, width, height),
        Face::None => face_placeholder("未选择", theme, width, height),
    }
}

fn face_placeholder(label: &str, theme: &Theme, width: f32, height: f32) -> El {
    col()
        .w(width)
        .h(height)
        .center()
        .radius(16.0)
        .fill(theme.card)
        .border(1.0, theme.card_border)
        .child(text(label).font(type_::LABEL).color(theme.text_secondary))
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

fn section_title(label: &str, theme: &Theme) -> El {
    text(label).font(type_::SECTION).color(theme.text).pt(4.0)
}

fn field_row(label: &str, value: &str, theme: &Theme) -> El {
    row()
        .w_full()
        .gap(8.0)
        .py(1.0)
        .child(
            text(label.to_string())
                .font(type_::LABEL)
                .color(theme.text_secondary)
                .w(88.0),
        )
        .child(
            text(value.to_string())
                .font(type_::BODY)
                .color(theme.text)
                .grow(1.0)
                .wrap_anywhere(),
        )
}
