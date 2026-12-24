//! 报告里的阵容展示：用卡面缩略图直接呈现「阵容组合」与「冠军历史」。

use crate::rattune_rune::{Align, El, SurfaceFit, el};
use crate::rattune_ui::layout::{hstack, vstack, zstack};
use crate::rattune_ui::typography::{self, RattuneTextOptions, RattuneTextRole};
use crate::rattune_ui::{RattuneTokens, container, controls, feedback, layout};
use serde_json::Value;

use crate::AppState;

use super::super::data::CardFace;

/// 卡面缩略图的展示尺寸；与数据层缩略图上限保持 2 倍关系。
const CARD_W: f32 = 68.0;
const CARD_H: f32 = 88.0;

/// 卡牌槽位宽度：卡名带英文原名与中文翻译，比卡面略宽以保证可读。
const TILE_W: f32 = 104.0;

/// 攻/血 chip 距卡面边缘的内缩。
const CHIP_INSET: f32 = 3.0;

/// 阵容里的一张随从卡：卡面、身材与标记。
struct CardView {
    card_id: String,
    name: String,
    attack: i64,
    health: i64,
    golden: bool,
    tags: Vec<String>,
}

/// 最强棋盘组合的一行。
struct ComboRow {
    rank: usize,
    hero: String,
    appearances: String,
    max_power: String,
    mean_power: String,
    cards: Vec<CardView>,
}

/// 冠军历史的一行。
struct ChampionRow {
    title: String,
    cards: Vec<CardView>,
    fallback: Option<String>,
}

/// 阵容组合：按最高战力排序的冠军终局阵型聚合，逐行展示卡牌。
pub fn board_combos(state: &AppState, t: &RattuneTokens, report: &Value) -> El {
    let rows = combo_rows(report);
    if rows.is_empty() {
        return feedback::placeholder("暂无最强棋盘组合");
    }
    let cards = rows
        .iter()
        .map(|row| {
            let header = format!(
                "{} · 出现 {} 次 · 最高战力 {} · 平均战力 {}",
                row.hero, row.appearances, row.max_power, row.mean_power
            );
            container::card(
                vstack()
                    .w_full()
                    .gap(t.space.sm)
                    .child(row_header(t, Some(format!("#{}", row.rank)), header))
                    .child(card_strip(state, t, &row.cards)),
            )
        })
        .collect::<Vec<_>>();
    vstack().w_full().gap(t.space.sm).children(cards)
}

/// 冠军历史：种子、英雄、回合、时代与按位置排列的终局阵型卡牌。
pub fn champion_history(state: &AppState, t: &RattuneTokens, report: &Value) -> El {
    let rows = champion_rows(report);
    if rows.is_empty() {
        return feedback::placeholder("暂无冠军阵容");
    }
    let cards = rows
        .iter()
        .map(|row| {
            let mut body =
                vstack()
                    .w_full()
                    .gap(t.space.sm)
                    .child(row_header(t, None, row.title.clone()));
            if row.cards.is_empty() {
                if let Some(fallback) = &row.fallback {
                    body = body.child(
                        typography::text(fallback.clone())
                            .font(t.text.body)
                            .color(t.color.text)
                            .wrap_anywhere(),
                    );
                }
            } else {
                body = body.child(card_strip(state, t, &row.cards));
            }
            container::card(body)
        })
        .collect::<Vec<_>>();
    vstack().w_full().gap(t.space.sm).children(cards)
}

/// 一行标题：可选强调的排名前缀与正文。
fn row_header(t: &RattuneTokens, prefix: Option<String>, header: String) -> El {
    let mut line = hstack().w_full().gap(t.space.sm).center_y();
    if let Some(prefix) = prefix {
        line = line.child(
            typography::text_with(
                prefix,
                RattuneTextOptions::new().role(RattuneTextRole::Title),
            )
            .color(t.color.accent),
        );
    }
    line.child(
        typography::text(header)
            .font(t.text.label)
            .color(t.color.text)
            .wrap_anywhere(),
    )
}

/// 横向卡牌条：随从超过一屏时横向滚动。
fn card_strip(state: &AppState, t: &RattuneTokens, cards: &[CardView]) -> El {
    layout::scroll_x().child(
        hstack()
            .gap(t.space.sm)
            .children(cards.iter().map(|card| card_tile(state, t, card))),
    )
}

/// 单张随从卡：卡面缩略图（缺卡面时显示卡名），左下攻击、右下生命为 chip，
/// 卡下是「英文原名（中文名）」与星级/金色/关键词。
fn card_tile(state: &AppState, t: &RattuneTokens, card: &CardView) -> El {
    let border = if card.golden {
        t.color.accent
    } else {
        t.color.border
    };
    let display = display_name(&card.card_id, &card.name);
    let thumb = match state.record().face(&card.card_id) {
        Some(CardFace::Image(pixels)) => el()
            .w(CARD_W)
            .h(CARD_H)
            .radius(t.radius.md)
            .clip_rounded(t.radius.md)
            .border(1.0, border)
            .pixels_fit(pixels, SurfaceFit::Fill)
            .role("image")
            .label(display.clone()),
        _ => vstack()
            .w(CARD_W)
            .h(CARD_H)
            .center()
            .radius(t.radius.md)
            .fill(t.color.surface)
            .border(1.0, border)
            .role("img")
            .label(display.clone())
            .child(
                typography::text(card.name.clone())
                    .font(t.text.caption)
                    .color(t.color.muted)
                    .max_lines(2)
                    .wrap_anywhere()
                    .align(Align::Center)
                    .a11y_hidden(),
            ),
    };
    let face = zstack()
        .w(CARD_W)
        .h(CARD_H)
        .child(thumb)
        .child(
            controls::badge(card.attack.to_string())
                .pin(Some(CHIP_INSET), None, None, Some(CHIP_INSET))
                .label(format!("攻击 {}", card.attack)),
        )
        .child(
            controls::badge(card.health.to_string())
                .pin(None, None, Some(CHIP_INSET), Some(CHIP_INSET))
                .label(format!("生命 {}", card.health)),
        );
    let mut tile = vstack()
        .w(TILE_W)
        .items_center()
        .gap(t.space.xs)
        .child(face)
        .child(
            typography::text(display)
                .font(t.text.caption)
                .color(t.color.text)
                .max_lines(3)
                .wrap_anywhere()
                .align(Align::Center)
                .a11y_hidden(),
        );
    if !card.tags.is_empty() {
        tile = tile.child(
            typography::text(card.tags.join(" · "))
                .font(t.text.caption)
                .color(t.color.muted)
                .max_lines(2)
                .wrap_anywhere()
                .align(Align::Center)
                .a11y_hidden(),
        );
    }
    tile
}

/// 卡牌展示名：英文原名后附中文翻译，缺翻译时只保留原名。
fn display_name(card_id: &str, name: &str) -> String {
    let id = card_id.trim();
    let name = name.trim();
    if id.is_empty() {
        return name.to_string();
    }
    if name.is_empty() || name == id {
        return id.to_string();
    }
    format!("{id}（{name}）")
}

/// 最强棋盘组合行数据。
fn combo_rows(report: &Value) -> Vec<ComboRow> {
    report["board_combos"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .enumerate()
                .map(|(index, row)| {
                    let cards = row["cards"]
                        .as_array()
                        .map(|cards| {
                            cards
                                .iter()
                                .map(|card| {
                                    let mut tags = Vec::new();
                                    if let Some(level) = card["level"].as_u64() {
                                        tags.push(format!("{level}星"));
                                    }
                                    let golden = card["golden"].as_bool().unwrap_or(false);
                                    if golden {
                                        tags.push("金色".to_string());
                                    }
                                    CardView {
                                        card_id: card["card_id"].as_str().unwrap_or("").to_string(),
                                        name: card["name"].as_str().unwrap_or("-").to_string(),
                                        attack: card["attack"].as_i64().unwrap_or(0),
                                        health: card["health"].as_i64().unwrap_or(0),
                                        golden,
                                        tags,
                                    }
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    ComboRow {
                        rank: index + 1,
                        hero: row["hero_name"].as_str().unwrap_or("-").to_string(),
                        appearances: number_text(&row["appearances"]),
                        max_power: number_text(&row["max_power"]),
                        mean_power: format!("{:.1}", row["mean_power"].as_f64().unwrap_or(0.0)),
                        cards,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 冠军历史行数据。
fn champion_rows(report: &Value) -> Vec<ChampionRow> {
    report["champions"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| {
                    let names = row["names"].as_array();
                    let title = format!(
                        "种子 {} · {} · 第 {} 回合 · 时代 {}",
                        number_text(&row["seed"]),
                        row["hero_name"].as_str().unwrap_or("-"),
                        number_text(&row["turn"]),
                        number_text(&row["era"]),
                    );
                    let mut entries: Vec<(i64, CardView)> = row["board"]
                        .as_array()
                        .map(|board| {
                            board
                                .iter()
                                .enumerate()
                                .map(|(index, minion)| {
                                    let name = names
                                        .and_then(|names| names.get(index))
                                        .and_then(Value::as_str)
                                        .or_else(|| minion["card_id"].as_str())
                                        .unwrap_or("-")
                                        .to_string();
                                    let golden = minion["golden"].as_bool().unwrap_or(false);
                                    let mut tags = Vec::new();
                                    if golden {
                                        tags.push("金色".to_string());
                                    }
                                    if let Some(keywords) = minion["keywords"].as_array() {
                                        tags.extend(
                                            keywords
                                                .iter()
                                                .filter_map(Value::as_str)
                                                .map(str::to_string),
                                        );
                                    }
                                    let position =
                                        minion["position"].as_i64().unwrap_or(index as i64);
                                    (
                                        position,
                                        CardView {
                                            card_id: minion["card_id"]
                                                .as_str()
                                                .unwrap_or("")
                                                .to_string(),
                                            name,
                                            attack: minion["attack"].as_i64().unwrap_or(0),
                                            health: minion["health"].as_i64().unwrap_or(0),
                                            golden,
                                            tags,
                                        },
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    entries.sort_by_key(|(position, _)| *position);
                    let cards: Vec<CardView> = entries.into_iter().map(|(_, card)| card).collect();
                    let fallback = cards.is_empty().then(|| {
                        names
                            .map(|names| {
                                names
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .collect::<Vec<_>>()
                                    .join("、")
                            })
                            .unwrap_or_default()
                    });
                    ChampionRow {
                        title,
                        cards,
                        fallback,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 数值转展示文本：整数原样，其余按浮点输出。
fn number_text(value: &Value) -> String {
    if let Some(number) = value.as_u64() {
        return number.to_string();
    }
    if let Some(number) = value.as_i64() {
        return number.to_string();
    }
    match value.as_f64() {
        Some(number) if number.fract() == 0.0 => format!("{number:.0}"),
        Some(number) => format!("{number}"),
        None => "-".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn display_name_pairs_english_id_with_chinese_name() {
        assert_eq!(display_name("musketeer", "火枪手"), "musketeer（火枪手）");
        assert_eq!(display_name("musketeer", ""), "musketeer");
        assert_eq!(display_name("musketeer", "musketeer"), "musketeer");
        assert_eq!(display_name("", "火枪手"), "火枪手");
    }

    #[test]
    fn combo_rows_keep_cards_and_metrics() {
        let report = json!({
            "board_combos": [{
                "cards": [
                    {"card_id": "a", "name": "甲", "level": 6, "golden": false,
                     "attack": 10, "health": 20},
                    {"card_id": "b", "name": "乙", "level": 2, "golden": true,
                     "attack": 4, "health": 6}
                ],
                "appearances": 2,
                "max_power": 40,
                "mean_power": 36.5,
                "hero_name": "英雄零"
            }]
        });
        let rows = combo_rows(&report);
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.rank, 1);
        assert_eq!(row.hero, "英雄零");
        assert_eq!(row.appearances, "2");
        assert_eq!(row.max_power, "40");
        assert_eq!(row.mean_power, "36.5");
        assert_eq!(row.cards.len(), 2);
        assert_eq!(row.cards[0].name, "甲");
        assert_eq!(row.cards[0].tags, vec!["6星"]);
        assert_eq!(row.cards[1].tags, vec!["2星", "金色"]);
        assert!(row.cards[1].golden);
        assert!(combo_rows(&json!({})).is_empty());
    }

    #[test]
    fn champion_rows_sort_board_and_keep_tags() {
        let report = json!({
            "champions": [{
                "seed": 7,
                "turn": 18,
                "era": 5,
                "hero_name": "达尔文",
                "names": ["乙", "甲"],
                "board": [
                    {"position": 2, "card_id": "b", "golden": true, "attack": 4, "health": 6,
                     "keywords": ["圣盾"]},
                    {"position": 1, "card_id": "a", "golden": false, "attack": 10, "health": 20,
                     "keywords": []}
                ]
            }]
        });
        let rows = champion_rows(&report);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "种子 7 · 达尔文 · 第 18 回合 · 时代 5");
        let names: Vec<&str> = rows[0].cards.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["甲", "乙"]);
        assert_eq!(rows[0].cards[1].tags, vec!["金色", "圣盾"]);
        let legacy = champion_rows(&json!({
            "champions": [{"seed": 7, "turn": 18, "era": 5, "hero_name": "达尔文",
                           "names": ["火枪手", "学者"]}]
        }));
        assert_eq!(legacy[0].fallback.as_deref(), Some("火枪手、学者"));
    }
}
