//! 训练记录报告：数据源与角色筛选、训练曲线与各统计表。

use crate::rattune_rune::{El, text};
use crate::rattune_ui::data::{self, RattuneColumn, RattuneLineSeries};
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::{RattuneTokens, controls, feedback};
use rattune_app::RattuneAppHost;
use serde_json::Value;

use crate::AppState;
use crate::labels::{format_value, string_of};

use super::super::data::{Action, Source, dispatch};

/// 报告页签：筛选、曲线与统计表。
pub fn report_page(t: &RattuneTokens, state: &AppState) -> El {
    let Some(report) = state.record().report() else {
        return feedback::empty_state(if state.error().is_some() {
            "报告加载失败"
        } else {
            "报告加载中…"
        });
    };
    let mut page = vstack().w_full().gap(t.space.lg);
    let source_row = hstack()
        .w_full()
        .gap(t.space.sm)
        .center_y()
        .child(text("数据源").font(t.text.label).color(t.color.muted))
        .child(vstack().grow(1.0))
        .child(controls::chip(
            "训练明细",
            state.record().source() == Source::Train,
            false,
            |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::SetSource(Source::Train)),
        ))
        .child(controls::chip(
            "评测明细",
            state.record().source() == Source::Eval,
            false,
            |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::SetSource(Source::Eval)),
        ));
    let games = report
        .get("games_total")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let skipped = report
        .get("skipped_lines")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let role_row = hstack()
        .w_full()
        .gap(t.space.sm)
        .center_y()
        .child(text("角色筛选").font(t.text.label).color(t.color.muted))
        .children(
            [
                (None, "全部"),
                (Some("learner"), "学习者"),
                (Some("anchor"), "锚点"),
                (Some("heuristic"), "启发式"),
                (Some("league"), "联盟"),
            ]
            .into_iter()
            .map(|(role, label)| {
                let value = role.map(str::to_string);
                controls::chip(
                    label,
                    state.record().role() == role,
                    false,
                    move |host: &mut RattuneAppHost<AppState>| {
                        dispatch(host, Action::SetRole(value.clone()));
                    },
                )
            }),
        );
    page = page
        .child(source_row)
        .child(role_row)
        .child(feedback::field_row(
            "有效局数",
            &format!("{games} 局（跳过坏行 {skipped}）"),
        ));
    page = page.child(feedback::section_title("训练曲线"));
    page = page.child(data::line_chart(
        chart_series(t, report),
        220.0,
        "训练曲线",
        "暂无训练曲线",
    ));
    page = page.child(feedback::section_title("英雄名次"));
    page = page.child(data::table_scroll_x(
        &[
            RattuneColumn::new("英雄", 1.6).min_width(120.0),
            RattuneColumn::new("局数", 0.6).min_width(56.0),
            RattuneColumn::new("平均名次", 0.8).min_width(72.0),
            RattuneColumn::new("第一名率", 0.8).min_width(72.0),
            RattuneColumn::new("前四率", 0.8).min_width(72.0),
        ],
        &numeric_rows(
            report,
            "heroes",
            &["name", "games", "mean_placement", "win_rate", "top4_rate"],
        ),
        "该数据源暂无英雄统计",
    ));
    page = page.child(feedback::section_title("冠军随从"));
    page = page.child(data::table_scroll_x(
        &[
            RattuneColumn::new("随从", 1.6).min_width(120.0),
            RattuneColumn::new("出现率", 0.8).min_width(72.0),
            RattuneColumn::new("平均攻击", 0.8).min_width(72.0),
            RattuneColumn::new("平均生命", 0.8).min_width(72.0),
            RattuneColumn::new("金色占比", 0.8).min_width(72.0),
        ],
        &numeric_rows(
            report,
            "champion_stats",
            &[
                "name",
                "appearance_rate",
                "mean_attack",
                "mean_health",
                "golden_rate",
            ],
        ),
        "暂无冠军阵容",
    ));
    page = page.child(feedback::section_title("最强棋盘组合"));
    page = page.child(data::table_scroll_x(
        &[
            RattuneColumn::new("排名", 0.5).min_width(48.0),
            RattuneColumn::new("组合", 2.4).min_width(180.0),
            RattuneColumn::new("出现次数", 0.7).min_width(64.0),
            RattuneColumn::new("最高战力", 0.7).min_width(64.0),
            RattuneColumn::new("平均战力", 0.7).min_width(64.0),
            RattuneColumn::new("常用英雄", 1.0).min_width(80.0),
            RattuneColumn::new("代表随从（攻/血）", 2.4).min_width(180.0),
        ],
        &board_combo_rows(report),
        "暂无最强棋盘组合",
    ));
    page = page.child(feedback::section_title("冠军阵容历史"));
    page = page.child(data::table_scroll_x(
        &[
            RattuneColumn::new("种子", 0.8).min_width(56.0),
            RattuneColumn::new("英雄", 1.0).min_width(80.0),
            RattuneColumn::new("回合", 0.5).min_width(48.0),
            RattuneColumn::new("时代", 0.5).min_width(48.0),
            RattuneColumn::new("阵型（位置顺序）", 4.0).min_width(200.0),
        ],
        &champion_rows(report),
        "暂无冠军阵容",
    ));
    page = page.child(feedback::section_title("随从统计（全部座位）"));
    page = page.child(data::table_scroll_x(
        &[
            RattuneColumn::new("随从", 1.6).min_width(120.0),
            RattuneColumn::new("出现率", 0.8).min_width(72.0),
            RattuneColumn::new("平均名次", 0.8).min_width(72.0),
            RattuneColumn::new("平均攻击", 0.8).min_width(72.0),
            RattuneColumn::new("平均生命", 0.8).min_width(72.0),
        ],
        &numeric_rows(
            report,
            "card_stats",
            &[
                "name",
                "seat_appearance_rate",
                "mean_placement",
                "mean_attack",
                "mean_health",
            ],
        ),
        "暂无随从统计",
    ));
    page = page.child(feedback::section_title("座位经济均值"));
    page.child(data::table_scroll_x(
        &[
            RattuneColumn::new("角色", 0.8).min_width(64.0),
            RattuneColumn::new("座位数", 0.6).min_width(56.0),
            RattuneColumn::new("收入", 0.8).min_width(64.0),
            RattuneColumn::new("支出", 0.8).min_width(64.0),
            RattuneColumn::new("刷新", 0.6).min_width(56.0),
            RattuneColumn::new("购买", 0.6).min_width(56.0),
            RattuneColumn::new("伤害", 0.6).min_width(56.0),
        ],
        &numeric_rows(
            report,
            "economy_averages",
            &[
                "role",
                "seats",
                "gold_earned",
                "gold_spent",
                "rerolls",
                "buys",
                "damage_dealt",
            ],
        ),
        "暂无经济统计",
    ))
}

/// 报告里的指标曲线；最多三条，颜色取令牌。
fn chart_series(t: &RattuneTokens, report: &Value) -> Vec<RattuneLineSeries> {
    let colors = [t.color.accent, t.color.danger, t.color.text, t.color.muted];
    let series = report["metrics"]["series"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    series
        .iter()
        .take(3)
        .enumerate()
        .map(|(index, item)| {
            let points = item["points"]
                .as_array()
                .map(|points| {
                    points
                        .iter()
                        .filter_map(|point| {
                            Some([
                                point.get("x")?.as_f64()? as f32,
                                point.get("y")?.as_f64()? as f32,
                            ])
                        })
                        .collect()
                })
                .unwrap_or_default();
            RattuneLineSeries {
                label: string_of(item, "name"),
                color: colors[index % colors.len()],
                points,
            }
        })
        .collect()
}

/// 按字段列表取统计行。
fn numeric_rows(report: &Value, key: &str, fields: &[&str]) -> Vec<Vec<String>> {
    report[key]
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| {
                    fields
                        .iter()
                        .map(|field| format_value(&row[*field]))
                        .collect()
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 最强棋盘组合：按最高战力排序的冠军终局阵型聚合。
fn board_combo_rows(report: &Value) -> Vec<Vec<String>> {
    report["board_combos"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .enumerate()
                .map(|(index, row)| {
                    let cards = row["cards"].as_array().cloned().unwrap_or_default();
                    let lineup = cards
                        .iter()
                        .map(|card| {
                            let name = card["name"].as_str().unwrap_or("-");
                            if card["golden"].as_bool().unwrap_or(false) {
                                format!("{name}（金色）")
                            } else {
                                name.to_string()
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" + ");
                    let body = cards
                        .iter()
                        .map(|card| {
                            format!(
                                "{} {}/{}",
                                card["name"].as_str().unwrap_or("-"),
                                format_value(&card["attack"]),
                                format_value(&card["health"])
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("、");
                    vec![
                        (index + 1).to_string(),
                        lineup,
                        format_value(&row["appearances"]),
                        format_value(&row["max_power"]),
                        format!("{:.1}", row["mean_power"].as_f64().unwrap_or(0.0)),
                        row["hero_name"].as_str().unwrap_or("-").to_string(),
                        body,
                    ]
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 冠军阵容历史：种子、英雄、回合、阵型。
fn champion_rows(report: &Value) -> Vec<Vec<String>> {
    report["champions"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| {
                    let board = row["names"]
                        .as_array()
                        .map(|names| {
                            names
                                .iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join("、")
                        })
                        .unwrap_or_default();
                    vec![
                        format_value(&row["seed"]),
                        row["hero_name"].as_str().unwrap_or("-").to_string(),
                        format_value(&row["turn"]),
                        board,
                    ]
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numeric_rows_handle_missing() {
        let report = json!({"heroes": [{"name": "甲", "games": 2, "mean_placement": 1.5, "win_rate": 1.0, "top4_rate": 1.0}]});
        let rows = numeric_rows(&report, "heroes", &["name", "games", "mean_placement"]);
        assert_eq!(rows[0], vec!["甲", "2", "1.50"]);
    }

    #[test]
    fn board_combo_rows_format_lineups() {
        let report = json!({
            "board_combos": [{
                "cards": [
                    {"card_id": "a", "name": "甲", "golden": false, "attack": 10, "health": 20},
                    {"card_id": "b", "name": "乙", "golden": true, "attack": 4, "health": 6}
                ],
                "appearances": 2,
                "max_power": 40,
                "mean_power": 36.5,
                "hero_id": "hero-0",
                "hero_name": "英雄零"
            }]
        });
        let rows = board_combo_rows(&report);
        assert_eq!(
            rows[0],
            vec![
                "1",
                "甲 + 乙（金色）",
                "2",
                "40",
                "36.5",
                "英雄零",
                "甲 10/20、乙 4/6"
            ]
        );
        assert!(board_combo_rows(&json!({})).is_empty());
    }
}
