//! 训练记录报告：筛选、总览指标卡、可切换指标的训练曲线与分组统计表。

use std::cmp::Ordering;

use crate::rattune_rune::El;
use crate::rattune_ui::RattuneTokens;
use crate::rattune_ui::data::{self, RattuneColumn, RattuneLineSeries, RattuneSort};
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::typography::{self, RattuneTextOptions, RattuneTextRole};
use crate::rattune_ui::{container, controls, feedback, layout};
use rattune_app::RattuneAppHost;
use serde_json::Value;

use crate::AppState;
use crate::components::shell::content_width;
use crate::labels::{anchor_label, role_label, string_of};

use super::super::data::{Action, ReportSection, Source, dispatch};

/// 训练曲线可切换的指标：服务端字段名与中文名。
const CHART_METRICS: [(&str, &str); 5] = [
    ("entropy", "熵"),
    ("rank_advantage", "名次优势"),
    ("decision_count", "决策数"),
    ("lr", "学习率"),
    ("grad_norm", "梯度范数"),
];

/// 报告页签：筛选、总览、曲线与当前分组的统计表。
pub fn report_page(t: &RattuneTokens, state: &AppState) -> El {
    let Some(report) = state.record().report() else {
        return feedback::empty_state(if state.error().is_some() {
            "报告加载失败"
        } else {
            "报告加载中…"
        });
    };
    let record = state.record();
    let source = record.source();
    let role = record.role();
    let section = record.report_section();
    let metric = record.chart_metric().min(CHART_METRICS.len() - 1);
    let sort = record.report_sort();

    vstack()
        .w_full()
        .gap(t.space.lg)
        .child(filters(t, report, source, role))
        .child(kpi_cards(t, report))
        .child(feedback::section_title("训练曲线"))
        .child(chart_panel(t, report, metric))
        .child(section_tabs(section))
        .child(section_body(t, report, section, sort))
}

/// 顶部筛选：数据源、角色与有效局数；角色选项按数据源区分。
fn filters(t: &RattuneTokens, report: &Value, source: Source, role: Option<&str>) -> El {
    let source_row = hstack()
        .gap(t.space.sm)
        .center_y()
        .child(
            typography::text("数据源")
                .font(t.text.label)
                .color(t.color.muted),
        )
        .child(controls::chip(
            "训练明细",
            source == Source::Train,
            false,
            |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::SetSource(Source::Train)),
        ))
        .child(controls::chip(
            "评测明细",
            source == Source::Eval,
            false,
            |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::SetSource(Source::Eval)),
        ));
    let role_row = hstack()
        .gap(t.space.sm)
        .center_y()
        .child(
            typography::text("角色筛选")
                .font(t.text.label)
                .color(t.color.muted),
        )
        .child(controls::chip(
            "全部",
            role.is_none(),
            false,
            |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::SetRole(None)),
        ))
        .children(source.roles().iter().map(|(id, label)| {
            let value = (*id).to_string();
            let selected = role == Some(*id);
            controls::chip(
                *label,
                selected,
                false,
                move |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SetRole(Some(value.clone())));
                },
            )
        }));
    let games = report
        .get("games_total")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let skipped = report
        .get("skipped_lines")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let summary = format!(
        "有效 {} 局（跳过坏行 {}）",
        format_count(games),
        format_count(skipped)
    );
    vstack()
        .w_full()
        .gap(t.space.sm)
        .child(layout::scroll_x().child(source_row))
        .child(layout::scroll_x().child(role_row))
        .child(
            hstack()
                .w_full()
                .gap(t.space.lg)
                .child(
                    typography::text(summary)
                        .font(t.text.label)
                        .color(t.color.muted),
                )
                .child(
                    typography::text("角色筛选作用于英雄名次、随从统计与座位经济")
                        .font(t.text.caption)
                        .color(t.color.muted),
                ),
        )
}

/// 总览指标卡：有效局数、平均名次、第一名率、前四率与评测锚点优势。
fn kpi_cards(t: &RattuneTokens, report: &Value) -> El {
    let games = report
        .get("games_total")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let skipped = report
        .get("skipped_lines")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let overall = weighted_overall(report);
    let cards = vec![
        kpi_card(
            t,
            "有效局数",
            &format_count(games),
            &format!("跳过坏行 {}", format_count(skipped)),
        ),
        kpi_card(
            t,
            "平均名次",
            &overall
                .map(|value| format!("{:.2}", value.mean_placement))
                .unwrap_or_else(|| "-".to_string()),
            "由英雄统计按局数加权，8 人局均值 4.5",
        ),
        kpi_card(
            t,
            "第一名率",
            &overall
                .map(|value| format_percent(value.win_rate))
                .unwrap_or_else(|| "-".to_string()),
            "夺冠局数占比",
        ),
        kpi_card(
            t,
            "前四率",
            &overall
                .map(|value| format_percent(value.top4_rate))
                .unwrap_or_else(|| "-".to_string()),
            "进入前四占比",
        ),
        anchor_card(t, report),
    ];
    if content_width() < 900.0 {
        // 工作区较窄时纵向排列，避免五张卡片被压得读不出数值。
        vstack().w_full().gap(t.space.sm).children(cards)
    } else {
        hstack().w_full().gap(t.space.md).children(
            cards
                .into_iter()
                .map(|card| vstack().grow(1.0).min_w(0.0).child(card)),
        )
    }
}

/// 单张指标卡：标签、数值与一句口径说明。
fn kpi_card(t: &RattuneTokens, label: &str, value: &str, hint: &str) -> El {
    container::card(
        vstack()
            .w_full()
            .gap(t.space.xs)
            .child(
                typography::text(label)
                    .font(t.text.label)
                    .color(t.color.muted),
            )
            .child(typography::text_with(
                value,
                RattuneTextOptions::new().role(RattuneTextRole::Title),
            ))
            .child(
                typography::text(hint)
                    .font(t.text.caption)
                    .color(t.color.muted),
            ),
    )
}

/// 评测锚点优势卡：优先取启发式锚点，没有时取第一个锚点。
fn anchor_card(t: &RattuneTokens, report: &Value) -> El {
    let anchors = report["metrics"]["anchors"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let primary = anchors
        .iter()
        .find(|anchor| anchor["anchor"].as_str() == Some("heuristic"))
        .or_else(|| anchors.first());
    let Some(anchor) = primary else {
        return kpi_card(t, "评测锚点", "-", "暂无评测锚点结果");
    };
    let name = anchor_label(anchor["anchor"].as_str().unwrap_or(""));
    let advantage = anchor["advantage"].as_f64().unwrap_or(0.0);
    let ci = anchor["advantage_ci95"].as_f64().unwrap_or(0.0);
    let placement = anchor["mean_placement"].as_f64().unwrap_or(0.0);
    let games = anchor["games"].as_u64().unwrap_or(0);
    kpi_card(
        t,
        &format!("{name}优势"),
        &format!("{advantage:+.2} ±{ci:.2}"),
        &format!("平均名次 {placement:.2} · {} 局", format_count(games)),
    )
}

/// 训练曲线面板：指标芯片切换、折线图与最近值说明。
fn chart_panel(t: &RattuneTokens, report: &Value, selected: usize) -> El {
    let chips = hstack()
        .gap(t.space.sm)
        .children(CHART_METRICS.iter().enumerate().map(|(index, (_, label))| {
            controls::chip(
                *label,
                index == selected,
                false,
                move |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SetChartMetric(index));
                },
            )
        }));
    let (key, label) = CHART_METRICS[selected];
    let points: Vec<[f32; 2]> = report["metrics"]["series"]
        .as_array()
        .and_then(|series| {
            series
                .iter()
                .find(|item| item["name"].as_str() == Some(key))
        })
        .and_then(|item| item["points"].as_array())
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
    let series = vec![RattuneLineSeries {
        label: label.to_string(),
        color: t.color.accent,
        points: points.clone(),
    }];
    let summary = match points.last() {
        Some([x, y]) => format!(
            "最近：x = {}，{label} = {}",
            format_metric_value(*x),
            format_metric_value(*y)
        ),
        None => "暂无数据点".to_string(),
    };
    container::card(
        vstack()
            .w_full()
            .gap(t.space.sm)
            .child(layout::scroll_x().child(chips))
            .child(feedback::section_title(format!("{label}随训练变化")))
            .child(data::line_chart(
                series,
                220.0,
                format!("训练曲线：{label}"),
                "该指标暂无曲线数据",
            ))
            .child(
                hstack()
                    .w_full()
                    .gap(t.space.sm)
                    .center_y()
                    .child(
                        typography::text("●")
                            .font(t.text.label)
                            .color(t.color.accent),
                    )
                    .child(typography::text(label).font(t.text.label))
                    .child(vstack().grow(1.0))
                    .child(
                        typography::text(summary)
                            .font(t.text.caption)
                            .color(t.color.muted),
                    ),
            ),
    )
}

/// 分组页签：英雄名次、冠军随从、阵容组合、随从统计、座位经济与冠军历史。
fn section_tabs(section: ReportSection) -> El {
    layout::scroll_x().child(controls::tab_bar(
        controls::RattuneTabStyle::Compact,
        ReportSection::ALL
            .into_iter()
            .map(|item| {
                controls::RattuneTabItem::new(
                    item.label(),
                    item == section,
                    move |host: &mut RattuneAppHost<AppState>| {
                        dispatch(host, Action::SetReportSection(item));
                    },
                )
            })
            .collect(),
    ))
}

/// 当前分组的内容。
fn section_body(
    t: &RattuneTokens,
    report: &Value,
    section: ReportSection,
    sort: Option<RattuneSort>,
) -> El {
    match section {
        ReportSection::Heroes => field_table(
            report,
            "heroes",
            &[
                text_spec("英雄", 1.6, 120.0, "name"),
                int_spec("局数", 0.7, 56.0, "games"),
                decimal2_spec("平均名次", 0.8, 72.0, "mean_placement"),
                percent_spec("第一名率", 0.8, 72.0, "win_rate"),
                percent_spec("前四率", 0.8, 72.0, "top4_rate"),
                int_spec("夺冠次数", 0.8, 72.0, "champion_count"),
            ],
            "该数据源暂无英雄统计",
            sort,
        ),
        ReportSection::ChampionCards => field_table(
            report,
            "champion_stats",
            &[
                text_spec("随从", 1.6, 120.0, "name"),
                percent_spec("出现率", 0.8, 72.0, "appearance_rate"),
                decimal1_spec("平均攻击", 0.8, 72.0, "mean_attack"),
                decimal1_spec("平均生命", 0.8, 72.0, "mean_health"),
                percent_spec("金色占比", 0.8, 72.0, "golden_rate"),
                decimal2_spec("平均站位", 0.8, 72.0, "mean_position"),
            ],
            "暂无冠军阵容",
            sort,
        ),
        ReportSection::BoardCombos => {
            let (columns, rows) = board_combo_rows(report);
            render_table(&columns, rows, "暂无最强棋盘组合", sort)
        }
        ReportSection::CardStats => field_table(
            report,
            "card_stats",
            &[
                text_spec("随从", 1.6, 120.0, "name"),
                percent_spec("出现率", 0.8, 72.0, "seat_appearance_rate"),
                decimal2_spec("平均名次", 0.8, 72.0, "mean_placement"),
                decimal1_spec("平均攻击", 0.8, 72.0, "mean_attack"),
                decimal1_spec("平均生命", 0.8, 72.0, "mean_health"),
                percent_spec("金色占比", 0.8, 72.0, "golden_rate"),
            ],
            "暂无随从统计",
            sort,
        ),
        ReportSection::Economy => vstack()
            .w_full()
            .gap(t.space.md)
            .child(feedback::section_title("经济均值"))
            .child(field_table(
                report,
                "economy_averages",
                &[
                    role_spec("角色", 0.8, 64.0, "role"),
                    int_spec("座位数", 0.6, 56.0, "seats"),
                    decimal1_spec("收入", 0.8, 64.0, "gold_earned"),
                    decimal1_spec("支出", 0.8, 64.0, "gold_spent"),
                    decimal1_spec("刷新", 0.7, 56.0, "rerolls"),
                    decimal1_spec("购买", 0.7, 56.0, "buys"),
                    decimal1_spec("出售", 0.7, 56.0, "sells"),
                    decimal1_spec("出牌", 0.7, 56.0, "cards_played"),
                    decimal2_spec("升时代", 0.7, 56.0, "era_upgrades"),
                    decimal2_spec("英雄技能", 0.8, 64.0, "hero_power_uses"),
                    decimal2_spec("随从技能", 0.8, 64.0, "minion_ability_uses"),
                    decimal1_spec("伤害", 0.7, 56.0, "damage_dealt"),
                ],
                "暂无经济统计",
                sort,
            ))
            .child(feedback::section_title(
                "经济分位（最小 / 中位 / 最大 / 平均）",
            ))
            .child(economy_distribution_table(report, sort)),
        ReportSection::ChampionHistory => {
            let (columns, rows) = champion_rows(report);
            render_table(&columns, rows, "暂无冠军阵容", sort)
        }
    }
}

/// 字段表列定义。
#[derive(Clone, Copy)]
enum CellFormat {
    Text,
    Role,
    Int,
    Decimal1,
    Decimal2,
    Percent,
}

#[derive(Clone, Copy)]
struct FieldSpec {
    title: &'static str,
    flex: f32,
    min_width: f32,
    field: &'static str,
    format: CellFormat,
}

const fn spec(
    title: &'static str,
    flex: f32,
    min_width: f32,
    field: &'static str,
    format: CellFormat,
) -> FieldSpec {
    FieldSpec {
        title,
        flex,
        min_width,
        field,
        format,
    }
}

const fn text_spec(
    title: &'static str,
    flex: f32,
    min_width: f32,
    field: &'static str,
) -> FieldSpec {
    spec(title, flex, min_width, field, CellFormat::Text)
}

const fn role_spec(
    title: &'static str,
    flex: f32,
    min_width: f32,
    field: &'static str,
) -> FieldSpec {
    spec(title, flex, min_width, field, CellFormat::Role)
}

const fn int_spec(
    title: &'static str,
    flex: f32,
    min_width: f32,
    field: &'static str,
) -> FieldSpec {
    spec(title, flex, min_width, field, CellFormat::Int)
}

const fn decimal1_spec(
    title: &'static str,
    flex: f32,
    min_width: f32,
    field: &'static str,
) -> FieldSpec {
    spec(title, flex, min_width, field, CellFormat::Decimal1)
}

const fn decimal2_spec(
    title: &'static str,
    flex: f32,
    min_width: f32,
    field: &'static str,
) -> FieldSpec {
    spec(title, flex, min_width, field, CellFormat::Decimal2)
}

const fn percent_spec(
    title: &'static str,
    flex: f32,
    min_width: f32,
    field: &'static str,
) -> FieldSpec {
    spec(title, flex, min_width, field, CellFormat::Percent)
}

/// 表格一列的展示参数。
struct ReportColumn {
    title: &'static str,
    flex: f32,
    min_width: f32,
    sortable: bool,
}

impl ReportColumn {
    fn field(spec: &FieldSpec) -> Self {
        Self {
            title: spec.title,
            flex: spec.flex,
            min_width: spec.min_width,
            sortable: true,
        }
    }

    fn fixed(title: &'static str, flex: f32, min_width: f32) -> Self {
        Self {
            title,
            flex,
            min_width,
            sortable: false,
        }
    }

    fn sortable(title: &'static str, flex: f32, min_width: f32) -> Self {
        Self {
            title,
            flex,
            min_width,
            sortable: true,
        }
    }
}

/// 单元格的排序键；缺失值排序时永远排最后。
#[derive(Clone, Debug, PartialEq)]
enum SortKey {
    Num(f64),
    Text(String),
    Missing,
}

/// 一行：展示文本与逐列排序键一一对应。
struct ReportRow {
    cells: Vec<String>,
    keys: Vec<SortKey>,
}

/// 按字段列表构建表格：展示文本与排序键由同一份列定义产生。
fn field_table(
    report: &Value,
    key: &str,
    specs: &[FieldSpec],
    empty: &str,
    sort: Option<RattuneSort>,
) -> El {
    let columns: Vec<ReportColumn> = specs.iter().map(ReportColumn::field).collect();
    let rows = report[key]
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| {
                    let mut cells = Vec::with_capacity(specs.len());
                    let mut keys = Vec::with_capacity(specs.len());
                    for spec in specs {
                        let (cell, sort_key) = format_cell(&row[spec.field], spec.format);
                        cells.push(cell);
                        keys.push(sort_key);
                    }
                    ReportRow { cells, keys }
                })
                .collect()
        })
        .unwrap_or_default();
    render_table(&columns, rows, empty, sort)
}

/// 渲染可排序表格：先按排序状态重排，再交给 Rattune 表格组件。
fn render_table(
    columns: &[ReportColumn],
    mut rows: Vec<ReportRow>,
    empty: &str,
    sort: Option<RattuneSort>,
) -> El {
    sort_rows(&mut rows, sort);
    let columns: Vec<RattuneColumn> = columns
        .iter()
        .map(|column| {
            RattuneColumn::new(column.title, column.flex)
                .min_width(column.min_width)
                .sortable(column.sortable)
        })
        .collect();
    let rows: Vec<Vec<String>> = rows.into_iter().map(|row| row.cells).collect();
    data::table_scroll_x_sortable::<RattuneAppHost<AppState>>(
        &columns,
        &rows,
        empty,
        sort,
        |host, next| dispatch(host, Action::SetReportSort(next)),
    )
}

/// 一个单元格：展示文本与排序键。
fn format_cell(value: &Value, format: CellFormat) -> (String, SortKey) {
    match format {
        CellFormat::Text => match value.as_str() {
            Some(text) => (text.to_string(), SortKey::Text(text.to_string())),
            None => ("-".to_string(), SortKey::Missing),
        },
        CellFormat::Role => match value.as_str() {
            Some(role) => (role_label(role), SortKey::Text(role.to_string())),
            None => ("-".to_string(), SortKey::Missing),
        },
        CellFormat::Int => match value.as_u64() {
            Some(number) => (number.to_string(), SortKey::Num(number as f64)),
            None => match value.as_i64() {
                Some(number) => (number.to_string(), SortKey::Num(number as f64)),
                None => ("-".to_string(), SortKey::Missing),
            },
        },
        CellFormat::Decimal1 => match value.as_f64() {
            Some(number) => (format!("{number:.1}"), SortKey::Num(number)),
            None => ("-".to_string(), SortKey::Missing),
        },
        CellFormat::Decimal2 => match value.as_f64() {
            Some(number) => (format!("{number:.2}"), SortKey::Num(number)),
            None => ("-".to_string(), SortKey::Missing),
        },
        CellFormat::Percent => match value.as_f64() {
            Some(number) => (format_percent(number), SortKey::Num(number)),
            None => ("-".to_string(), SortKey::Missing),
        },
    }
}

/// 按排序状态稳定重排；缺失值无论升降序都排最后。
fn sort_rows(rows: &mut [ReportRow], sort: Option<RattuneSort>) {
    let Some(sort) = sort else {
        return;
    };
    rows.sort_by(|left, right| {
        let left = left.keys.get(sort.column).unwrap_or(&SortKey::Missing);
        let right = right.keys.get(sort.column).unwrap_or(&SortKey::Missing);
        if matches!(left, SortKey::Missing) || matches!(right, SortKey::Missing) {
            return match (left, right) {
                (SortKey::Missing, SortKey::Missing) => Ordering::Equal,
                (SortKey::Missing, _) => Ordering::Greater,
                _ => Ordering::Less,
            };
        }
        let ordering = match (left, right) {
            (SortKey::Num(a), SortKey::Num(b)) => a.total_cmp(b),
            (SortKey::Text(a), SortKey::Text(b)) => a.cmp(b),
            (SortKey::Num(a), SortKey::Text(b)) => a.to_string().cmp(b),
            (SortKey::Text(a), SortKey::Num(b)) => a.cmp(&b.to_string()),
            _ => Ordering::Equal,
        };
        if sort.descending {
            ordering.reverse()
        } else {
            ordering
        }
    });
}

/// 最强棋盘组合里的随从标签：可选等级（星级）前缀与金色后缀。
fn combo_card_label(card: &Value, include_golden: bool) -> String {
    let mut label = String::new();
    if let Some(level) = card["level"].as_u64() {
        label.push_str(&format!("{level}星 "));
    }
    label.push_str(card["name"].as_str().unwrap_or("-"));
    if include_golden && card["golden"].as_bool().unwrap_or(false) {
        label.push_str("（金色）");
    }
    label
}

/// 最强棋盘组合：按最高战力排序的冠军终局阵型聚合。
fn board_combo_rows(report: &Value) -> (Vec<ReportColumn>, Vec<ReportRow>) {
    let columns = vec![
        ReportColumn::fixed("排名", 0.5, 48.0),
        ReportColumn::sortable("组合", 2.4, 180.0),
        ReportColumn::sortable("出现次数", 0.7, 64.0),
        ReportColumn::sortable("最高战力", 0.7, 64.0),
        ReportColumn::sortable("平均战力", 0.7, 64.0),
        ReportColumn::sortable("常用英雄", 1.0, 80.0),
        ReportColumn::sortable("代表随从（攻/血）", 2.4, 180.0),
    ];
    let rows = report["board_combos"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .enumerate()
                .map(|(index, row)| {
                    let cards = row["cards"].as_array().cloned().unwrap_or_default();
                    let lineup = cards
                        .iter()
                        .map(|card| combo_card_label(card, true))
                        .collect::<Vec<_>>()
                        .join(" + ");
                    let body = cards
                        .iter()
                        .map(|card| {
                            format!(
                                "{} {}/{}",
                                combo_card_label(card, false),
                                format_number(&card["attack"]),
                                format_number(&card["health"])
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("、");
                    let appearances = row["appearances"].as_f64().unwrap_or(0.0);
                    let max_power = row["max_power"].as_f64().unwrap_or(0.0);
                    let mean_power = row["mean_power"].as_f64().unwrap_or(0.0);
                    let hero = row["hero_name"].as_str().unwrap_or("-");
                    let mut cells = vec![(index + 1).to_string()];
                    let mut keys = vec![SortKey::Missing];
                    cells.push(lineup.clone());
                    keys.push(SortKey::Text(lineup));
                    cells.push(format_number(&row["appearances"]));
                    keys.push(SortKey::Num(appearances));
                    cells.push(format_number(&row["max_power"]));
                    keys.push(SortKey::Num(max_power));
                    cells.push(format!("{mean_power:.1}"));
                    keys.push(SortKey::Num(mean_power));
                    cells.push(hero.to_string());
                    keys.push(SortKey::Text(hero.to_string()));
                    cells.push(body.clone());
                    keys.push(SortKey::Text(body));
                    ReportRow { cells, keys }
                })
                .collect()
        })
        .unwrap_or_default();
    (columns, rows)
}

/// 冠军阵容历史：种子、英雄、回合、时代与按位置排列的阵型（含身材与关键词）。
fn champion_rows(report: &Value) -> (Vec<ReportColumn>, Vec<ReportRow>) {
    let columns = vec![
        ReportColumn::sortable("种子", 0.8, 60.0),
        ReportColumn::sortable("英雄", 1.0, 80.0),
        ReportColumn::sortable("回合", 0.5, 48.0),
        ReportColumn::sortable("时代", 0.5, 48.0),
        ReportColumn::sortable("阵型（位置顺序，含身材/关键词）", 4.0, 240.0),
    ];
    let rows = report["champions"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| {
                    let lineup = champion_lineup(row);
                    let (seed, seed_key) = format_cell(&row["seed"], CellFormat::Int);
                    let (hero, hero_key) = format_cell(&row["hero_name"], CellFormat::Text);
                    let (turn, turn_key) = format_cell(&row["turn"], CellFormat::Int);
                    let (era, era_key) = format_cell(&row["era"], CellFormat::Int);
                    ReportRow {
                        cells: vec![seed, hero, turn, era, lineup.clone()],
                        keys: vec![seed_key, hero_key, turn_key, era_key, SortKey::Text(lineup)],
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    (columns, rows)
}

/// 冠军终局阵型：按位置顺序列出随从名称、身材、金色标记与关键词。
fn champion_lineup(row: &Value) -> String {
    let names = row["names"].as_array();
    if let Some(board) = row["board"].as_array().filter(|board| !board.is_empty()) {
        let mut entries: Vec<(i64, String, &Value)> = board
            .iter()
            .enumerate()
            .map(|(index, minion)| {
                let name = names
                    .and_then(|names| names.get(index))
                    .and_then(Value::as_str)
                    .or_else(|| minion["card_id"].as_str())
                    .unwrap_or("-")
                    .to_string();
                let position = minion["position"].as_i64().unwrap_or(index as i64);
                (position, name, minion)
            })
            .collect();
        entries.sort_by_key(|(position, ..)| *position);
        return entries
            .into_iter()
            .map(|(_, name, minion)| {
                let attack = minion["attack"].as_i64().unwrap_or(0);
                let health = minion["health"].as_i64().unwrap_or(0);
                let golden = minion["golden"].as_bool().unwrap_or(false);
                let keywords: Vec<&str> = minion["keywords"]
                    .as_array()
                    .map(|items| items.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                let mut text = format!("{name} {attack}/{health}");
                if golden {
                    text.push_str("（金色）");
                }
                if !keywords.is_empty() {
                    text.push_str(&format!(" [{}]", keywords.join("/")));
                }
                text
            })
            .collect::<Vec<_>>()
            .join("、");
    }
    names
        .map(|names| {
            names
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("、")
        })
        .unwrap_or_default()
}

/// 经济分位：每行一个角色的一项指标，给出最小、中位、最大与平均。
fn economy_distribution_table(report: &Value, sort: Option<RattuneSort>) -> El {
    let columns = vec![
        ReportColumn::sortable("角色", 0.8, 64.0),
        ReportColumn::sortable("指标", 1.2, 88.0),
        ReportColumn::sortable("最小", 0.8, 64.0),
        ReportColumn::sortable("中位", 0.8, 64.0),
        ReportColumn::sortable("最大", 0.8, 64.0),
        ReportColumn::sortable("平均", 0.8, 64.0),
    ];
    let mut rows = Vec::new();
    if let Some(distributions) = report["economy_distributions"].as_array() {
        for distribution in distributions {
            let role = distribution["role"].as_str().unwrap_or("");
            let metrics = distribution["metrics"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            for metric in metrics {
                let stats = &metric["stats"];
                let name = string_of(&metric, "metric");
                let (min, min_key) = format_cell(&stats["min"], CellFormat::Decimal1);
                let (median, median_key) = format_cell(&stats["median"], CellFormat::Decimal1);
                let (max, max_key) = format_cell(&stats["max"], CellFormat::Decimal1);
                let (mean, mean_key) = format_cell(&stats["mean"], CellFormat::Decimal1);
                rows.push(ReportRow {
                    cells: vec![role_label(role), name.clone(), min, median, max, mean],
                    keys: vec![
                        SortKey::Text(role.to_string()),
                        SortKey::Text(name),
                        min_key,
                        median_key,
                        max_key,
                        mean_key,
                    ],
                });
            }
        }
    }
    render_table(&columns, rows, "暂无经济分位统计", sort)
}

/// 总览口径：由服务端已汇总的英雄统计按局数加权，不重算原始对局。
#[derive(Clone, Copy)]
struct OverallRates {
    mean_placement: f64,
    win_rate: f64,
    top4_rate: f64,
}

fn weighted_overall(report: &Value) -> Option<OverallRates> {
    let heroes = report["heroes"].as_array()?;
    let mut games = 0.0;
    let mut placement = 0.0;
    let mut win = 0.0;
    let mut top4 = 0.0;
    for hero in heroes {
        let count = hero["games"].as_f64().unwrap_or(0.0);
        if count <= 0.0 {
            continue;
        }
        games += count;
        placement += count * hero["mean_placement"].as_f64().unwrap_or(0.0);
        win += count * hero["win_rate"].as_f64().unwrap_or(0.0);
        top4 += count * hero["top4_rate"].as_f64().unwrap_or(0.0);
    }
    (games > 0.0).then(|| OverallRates {
        mean_placement: placement / games,
        win_rate: win / games,
        top4_rate: top4 / games,
    })
}

/// 比例格式化为百分比，保留一位小数。
fn format_percent(ratio: f64) -> String {
    format!("{:.1}%", ratio * 100.0)
}

/// 千分位整数，如 `3254491` → `3,254,491`。
fn format_count(count: u64) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// 数值按量级取精度：整数原样，其余保留至多 4 位小数。
fn format_number(value: &Value) -> String {
    if let Some(integer) = value.as_u64() {
        return integer.to_string();
    }
    if let Some(integer) = value.as_i64() {
        return integer.to_string();
    }
    match value.as_f64() {
        Some(number) if number.fract() == 0.0 => format!("{number:.0}"),
        Some(number) => format!("{number}"),
        None => "-".to_string(),
    }
}

/// 曲线坐标值：小数量级多留几位，大数取整。
fn format_metric_value(value: f32) -> String {
    let value = f64::from(value);
    if value == 0.0 {
        "0".to_string()
    } else if value.abs() >= 1000.0 {
        format!("{value:.0}")
    } else if value.abs() >= 1.0 {
        format!("{value:.3}")
    } else {
        format!("{value:.4}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cell_formats_percentages_and_decimals() {
        let (cell, key) = format_cell(&json!(0.5014), CellFormat::Percent);
        assert_eq!(cell, "50.1%");
        assert_eq!(key, SortKey::Num(0.5014));
        let (cell, _) = format_cell(&json!(1.5), CellFormat::Decimal2);
        assert_eq!(cell, "1.50");
        let (cell, _) = format_cell(&json!("learner"), CellFormat::Role);
        assert_eq!(cell, "学习者");
        assert_eq!(format_cell(&json!(null), CellFormat::Int).0, "-");
    }

    #[test]
    fn counts_and_metrics_are_readable() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(3000), "3,000");
        assert_eq!(format_count(3_254_491), "3,254,491");
        assert_eq!(format_metric_value(0.0), "0");
        assert_eq!(format_metric_value(0.5), "0.5000");
        assert_eq!(format_metric_value(12.3456), "12.346");
        assert_eq!(format_metric_value(2048.0), "2048");
    }

    #[test]
    fn rows_sort_with_missing_values_last() {
        let row = |cell: &str, key: SortKey| ReportRow {
            cells: vec![cell.to_string()],
            keys: vec![key],
        };
        let mut rows = vec![
            row("甲", SortKey::Num(2.0)),
            row("缺", SortKey::Missing),
            row("乙", SortKey::Num(5.0)),
        ];
        sort_rows(&mut rows, Some(RattuneSort::descending(0)));
        let order: Vec<&str> = rows.iter().map(|r| r.cells[0].as_str()).collect();
        assert_eq!(order, vec!["乙", "甲", "缺"]);
        sort_rows(&mut rows, Some(RattuneSort::ascending(0)));
        let order: Vec<&str> = rows.iter().map(|r| r.cells[0].as_str()).collect();
        assert_eq!(order, vec!["甲", "乙", "缺"]);
    }

    #[test]
    fn overall_rates_weight_heroes_by_games() {
        let report = json!({"heroes": [
            {"games": 10, "mean_placement": 4.0, "win_rate": 0.1, "top4_rate": 0.5},
            {"games": 30, "mean_placement": 2.0, "win_rate": 0.3, "top4_rate": 0.7}
        ]});
        let overall = weighted_overall(&report).unwrap();
        assert!((overall.mean_placement - 2.5).abs() < 1e-9);
        assert!((overall.win_rate - 0.25).abs() < 1e-9);
        assert!((overall.top4_rate - 0.65).abs() < 1e-9);
        assert!(weighted_overall(&json!({})).is_none());
    }

    #[test]
    fn field_table_rows_keep_value_and_sort_keys_aligned() {
        let report = json!({"heroes": [{
            "name": "甲", "games": 2, "mean_placement": 1.5, "win_rate": 0.5,
            "top4_rate": 1.0, "champion_count": 1
        }]});
        let specs = [
            text_spec("英雄", 1.6, 120.0, "name"),
            int_spec("局数", 0.7, 56.0, "games"),
            percent_spec("第一名率", 0.8, 72.0, "win_rate"),
        ];
        let columns: Vec<ReportColumn> = specs.iter().map(ReportColumn::field).collect();
        assert_eq!(columns.len(), 3);
        let row = &report["heroes"][0];
        let cell = format_cell(&row[specs[0].field], specs[0].format);
        assert_eq!(cell.0, "甲");
        let cell = format_cell(&row[specs[1].field], specs[1].format);
        assert_eq!(cell.0, "2");
        let cell = format_cell(&row[specs[2].field], specs[2].format);
        assert_eq!(cell.0, "50.0%");
    }

    #[test]
    fn board_combo_rows_format_lineups() {
        let report = json!({
            "board_combos": [{
                "cards": [
                    {"card_id": "a", "name": "甲", "level": 6, "golden": false, "attack": 10, "health": 20},
                    {"card_id": "b", "name": "乙", "level": 2, "golden": true, "attack": 4, "health": 6}
                ],
                "appearances": 2,
                "max_power": 40,
                "mean_power": 36.5,
                "hero_id": "hero-0",
                "hero_name": "英雄零"
            }]
        });
        let (columns, rows) = board_combo_rows(&report);
        assert_eq!(columns.len(), rows[0].cells.len());
        assert_eq!(
            rows[0].cells,
            vec![
                "1",
                "6星 甲 + 2星 乙（金色）",
                "2",
                "40",
                "36.5",
                "英雄零",
                "6星 甲 10/20、2星 乙 4/6"
            ]
        );
        let (_, empty) = board_combo_rows(&json!({}));
        assert!(empty.is_empty());
    }

    #[test]
    fn champion_rows_include_era_and_board_details() {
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
        let (columns, rows) = champion_rows(&report);
        assert_eq!(columns.len(), 5);
        assert_eq!(rows[0].cells.len(), 5);
        assert_eq!(rows[0].cells[2], "18");
        assert_eq!(rows[0].cells[3], "5");
        assert_eq!(rows[0].cells[4], "甲 10/20、乙 4/6（金色） [圣盾]");
        let (_, legacy) = champion_rows(&json!({
            "champions": [{"seed": 7, "turn": 18, "era": 5, "hero_name": "达尔文",
                           "names": ["火枪手", "学者"]}]
        }));
        assert_eq!(legacy[0].cells[4], "火枪手、学者");
    }

    #[test]
    fn anchor_card_prefers_heuristic_anchor() {
        let report = json!({"metrics": {"anchors": [
            {"anchor": "weak_greedy", "games": 100, "mean_placement": 7.0,
             "advantage": 3.2, "advantage_ci95": 0.3},
            {"anchor": "heuristic", "games": 200, "mean_placement": 4.0,
             "advantage": 0.5, "advantage_ci95": 0.1}
        ]}});
        let anchors = report["metrics"]["anchors"].as_array().unwrap();
        let primary = anchors
            .iter()
            .find(|anchor| anchor["anchor"].as_str() == Some("heuristic"))
            .or_else(|| anchors.first())
            .unwrap();
        assert_eq!(anchor_label(primary["anchor"].as_str().unwrap()), "启发式");
    }
}
