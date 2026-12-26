//! 手机壳层：顶部搜索、筛选、状态、列表、页签与全屏详情层。

use crate::rattune_rune::{El, GrowthSpec, el};
use crate::rattune_ui::controls::{self, RattuneControlSize, RattuneTabStyle};
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::navigation;
use crate::rattune_ui::{RattuneTokens, feedback, layout};
use rattune_app::RattuneAppHost;

use crate::AppState;
use crate::cards_api as api;
use crate::state::{AppAction, Module};

use super::super::data::CardsData;

use super::super::data::{Action, CardTab, dispatch};
use super::card_pane::card_stats;
use super::phone_detail::detail_layer;

/// 手机布局几何：窗口、安全区、页边距与内容宽度。
#[derive(Clone, Copy)]
pub struct Viewport {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
    pub pad: f32,
    pub inner_w: f32,
    pub keyboard: f32,
}

/// 手机壳层：列表页加叠加其上的全屏详情层。
pub fn phone(state: &AppState, t: &RattuneTokens, vp: Viewport) -> El {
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
        .child(phone_top(state));
    if state.cards().tab() == CardTab::Cards {
        shell = shell.child(phone_filter_chips(state, t));
    }
    shell = shell
        .child(phone_status(state, t))
        .child(phone_body(state, t))
        .child(phone_tab_bar(state, t));

    let root = el()
        .key("phone-root")
        .w_full()
        .h_full()
        .fill(t.color.bg)
        .child(shell);

    detail_layer(state, root, t, vp)
}

fn phone_top(state: &AppState) -> El {
    let (placeholder, is_cards) = match state.cards().tab() {
        CardTab::Cards => ("搜索卡牌…", true),
        CardTab::Skills => ("搜索技能…", false),
    };
    let field = match state.cards().tab() {
        CardTab::Cards => state.cards().card_query(),
        CardTab::Skills => state.cards().skill_query(),
    };
    let search = controls::text_field(
        field,
        placeholder,
        placeholder,
        RattuneControlSize::Touch,
        move |host: &mut RattuneAppHost<AppState>| {
            if is_cards {
                dispatch(host, Action::ReloadCards);
                host.state.cards_mut().card_query_mut()
            } else {
                dispatch(host, Action::ReloadSkills);
                host.state.cards_mut().skill_query_mut()
            }
        },
    )
    .key("phone-search")
    .grow(1.0);

    let settings = controls::icon_button("⋯", "设置", |host: &mut RattuneAppHost<AppState>| {
        host.state
            .dispatch_app(AppAction::SwitchModule(Module::Settings));
    })
    .key("phone-settings");

    layout::bar().child(search).child(settings)
}

fn phone_status(state: &AppState, t: &RattuneTokens) -> El {
    let cards = state.cards();
    let (message, tone) = match cards.error() {
        Some(error) => (format!("错误：{error}"), feedback::RattuneTone::Error),
        None if cards.loading() => ("加载中…".to_string(), feedback::RattuneTone::Muted),
        None if cards.connected_base().is_none() => (
            "未连接 · 右上角设置服务器".to_string(),
            feedback::RattuneTone::Muted,
        ),
        None => {
            let card_count = cards
                .card_total()
                .map_or_else(|| "…".to_string(), |total| format!("{total} 卡"));
            let skills = cards
                .skill_total()
                .map_or_else(|| "…".to_string(), |total| format!("{total} 技"));
            (
                format!("{card_count} · {skills}"),
                feedback::RattuneTone::Muted,
            )
        }
    };
    feedback::status(message, tone, 2).min_h(t.space.xl)
}

fn phone_body(state: &AppState, t: &RattuneTokens) -> El {
    match state.cards().tab() {
        CardTab::Cards => phone_list(state, t, true),
        CardTab::Skills => phone_list(state, t, false),
    }
}

fn phone_list(state: &AppState, t: &RattuneTokens, cards: bool) -> El {
    let items = if cards {
        state.cards().card_items().len()
    } else {
        state.cards().skill_items().len()
    };
    if items == 0 {
        let empty = if cards {
            "没有匹配的卡牌。"
        } else {
            "没有匹配的技能。"
        };
        let message = if state.cards().loading() {
            "加载中…"
        } else if state.cards().connected_base().is_some() {
            empty
        } else {
            "未连接服务器。"
        };
        return feedback::empty_state(message);
    }

    let t = t.clone();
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
        vstack()
            .key(rows_key)
            .w_full()
            .gap(t.space.xs)
            .growth(GrowthSpec::default())
            .virtual_rows(
                items,
                t.size.phone_row,
                move |host: &RattuneAppHost<AppState>, index| {
                    let cards_data = host.state.cards();
                    let items = if cards {
                        cards_data.card_items()
                    } else {
                        cards_data.skill_items()
                    };
                    format!(
                        "{}-{}",
                        if cards { "card" } else { "skill" },
                        api::text_field(&items[index], "id")
                    )
                    .into()
                },
                move |host: &RattuneAppHost<AppState>, index| {
                    if cards {
                        phone_card_row(host.state.cards(), index)
                    } else {
                        phone_skill_row(host.state.cards(), index)
                    }
                },
            ),
    )
}

fn phone_skill_row(cards: &CardsData, index: usize) -> El {
    let item = &cards.skill_items()[index];
    let id = api::text_field(item, "id");
    let name = api::text_field(item, "name");
    let selected = cards.selected_skill() == Some(id.as_str());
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
        move |host: &mut RattuneAppHost<AppState>| {
            dispatch(host, Action::OpenSkillDetail(press_id.clone()));
        },
    )
}

fn phone_card_row(cards: &CardsData, index: usize) -> El {
    let item = &cards.card_items()[index];
    let id = api::text_field(item, "id");
    let name = api::text_field(item, "name");
    let selected = cards.selected_card() == Some(id.as_str());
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
        move |host: &mut RattuneAppHost<AppState>| {
            dispatch(host, Action::OpenCardDetail(press_id.clone()));
        },
    )
}

fn phone_tab_bar(state: &AppState, t: &RattuneTokens) -> El {
    hstack()
        .w_full()
        .h(t.size.tab_bar)
        .gap(t.space.sm)
        .child(
            controls::tab(
                "卡牌",
                state.cards().tab() == CardTab::Cards,
                RattuneTabStyle::Fill,
                |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SwitchTab(CardTab::Cards))
                },
            )
            .key("phone-tab-cards"),
        )
        .child(
            controls::tab(
                "技能",
                state.cards().tab() == CardTab::Skills,
                RattuneTabStyle::Fill,
                |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SwitchTab(CardTab::Skills))
                },
            )
            .key("phone-tab-skills"),
        )
}

fn phone_filter_chips(state: &AppState, t: &RattuneTokens) -> El {
    let cards = state.cards();
    let type_value = cards.card_type();
    let scientist = cards.scientist();
    let shop = cards.shop_pool();
    let (scientist_label, scientist_next) = tri_state(scientist, "科学家");
    let (shop_label, shop_next) = tri_state(shop, "商店池");
    hstack()
        .w_full()
        .gap(t.space.sm)
        .scroll_x()
        .child(controls::chip(
            "全部",
            type_value.is_none(),
            true,
            |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::SetCardType(None)),
        ))
        .child(controls::chip(
            "随从",
            type_value == Some("minion"),
            true,
            |host: &mut RattuneAppHost<AppState>| {
                dispatch(host, Action::SetCardType(Some("minion")))
            },
        ))
        .child(controls::chip(
            "效果",
            type_value == Some("effect"),
            true,
            |host: &mut RattuneAppHost<AppState>| {
                dispatch(host, Action::SetCardType(Some("effect")))
            },
        ))
        .child(controls::chip(
            scientist_label,
            scientist.is_some(),
            true,
            move |host: &mut RattuneAppHost<AppState>| {
                dispatch(host, Action::SetScientist(scientist_next))
            },
        ))
        .child(controls::chip(
            shop_label,
            shop.is_some(),
            true,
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

/// 时代的中文标签。
pub fn era_label(era: &str) -> &'static str {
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

/// 卡牌类型的中文标签。
pub fn type_label(kind: &str) -> &'static str {
    match kind {
        "minion" => "随从",
        "effect" => "效果",
        _ => "—",
    }
}

/// 等级的中文标签。
pub fn level_label(level: &str) -> String {
    if level == "—" {
        "无等级".to_string()
    } else {
        format!("{level}级")
    }
}
