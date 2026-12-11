//! 界面：训练列表、启动表单、run 详情、报告与设置。
//!
//! 只组合 Rattune 的令牌、布局与组件；统计值全部来自服务端返回。

use rattune::data::{self, Column, LineSeries};
use rattune::feedback::{self, Tone};
use rattune::{Tokens, container, controls, layout, navigation};
use rune::{Cx, El, col, row, text};
use serde_json::Value;

use crate::state::{Source, State, Tab};

pub fn view(state: &State, _cx: &mut Cx<State>) -> El {
    let t = Tokens::new(true);
    layout::screen(&t)
        .padding(t.size.screen_pad)
        .child(top_bar(&t, state))
        .child(layout::scroll(&t).child(match state.tab {
            Tab::Runs => runs_page(&t, state),
            Tab::Detail => detail_page(&t, state),
            Tab::Report => report_page(&t, state),
            Tab::Settings => settings_page(&t, state),
        }))
}

fn top_bar(t: &Tokens, state: &State) -> El {
    let tabs = controls::tab_bar(
        t,
        controls::TabStyle::Compact,
        Tab::ALL
            .into_iter()
            .map(|tab| {
                controls::TabItem::new(tab.label(), state.tab == tab, move |state: &mut State| {
                    state.tab = tab
                })
            })
            .collect(),
    );
    layout::bar(t)
        .child(text("AI 训练管理").font(t.text.title).color(t.color.text))
        .child(tabs)
        .child(col().grow(1.0))
        .child(
            text(if state.connected {
                "● 已连接"
            } else {
                "○ 未连接"
            })
            .font(t.text.label)
            .color(if state.connected {
                t.color.accent
            } else {
                t.color.muted
            }),
        )
        .child(controls::button(
            t,
            "刷新",
            controls::ControlSize::Compact,
            |state: &mut State| {
                state.reload_runs();
                if state.selected.is_some() {
                    state.reload_detail();
                    state.reload_log();
                }
            },
        ))
}

fn error_banner(t: &Tokens, state: &State) -> Option<El> {
    state
        .error
        .as_ref()
        .map(|error| container::banner(t, error.clone(), container::BannerTone::Warning))
}

// ── 训练列表与启动 ─────────────────────────────────────────────────────────

fn runs_page(t: &Tokens, state: &State) -> El {
    let list = col()
        .w(420.0)
        .grow(1.0)
        .gap(t.space.sm)
        .child(feedback::section_title(t, "训练记录"))
        .child(if state.runs.is_empty() {
            feedback::empty_state(t, "暂无训练记录")
        } else {
            col()
                .w_full()
                .gap(2.0)
                .children(state.runs.iter().map(|run| run_row(t, state, run)))
        });
    let form = col()
        .w_full()
        .gap(t.space.sm)
        .child(feedback::section_title(t, "启动训练"))
        .child(start_form(t, state));
    let mut body = layout::split(t, list, form, true);
    if let Some(banner) = error_banner(t, state) {
        body = col().w_full().gap(t.space.md).child(banner).child(body);
    }
    body
}

fn run_row(t: &Tokens, state: &State, run: &Value) -> El {
    let run_id = string_of(run, "run_id");
    let status = status_label(run.get("status").and_then(Value::as_str).unwrap_or(""));
    let stage = run
        .get("current_stage")
        .and_then(Value::as_str)
        .map(stage_label)
        .unwrap_or_else(|| "-".to_string());
    let done = run
        .get("progress")
        .and_then(|value| value.get("done"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let total = run
        .get("progress")
        .and_then(|value| value.get("total"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let started = run.get("started_at").and_then(Value::as_str).unwrap_or("-");
    let elapsed = run
        .get("elapsed_seconds")
        .and_then(Value::as_u64)
        .map(format_duration)
        .unwrap_or_else(|| "-".to_string());
    let meta = format!("{status} · {stage} · {done}/{total} · {started} · 已用 {elapsed}");
    let selected = state.selected.as_deref() == Some(run_id.as_str());
    let id = run_id.clone();
    navigation::list_row(
        t,
        &run_id,
        &meta,
        "",
        selected,
        false,
        move |state: &mut State| {
            state.select_run(id.clone());
        },
    )
}

fn start_form(t: &Tokens, state: &State) -> El {
    let wide = t.size.screen_pad;
    let _ = wide;
    container::card(t)
        .child(form_text(
            t,
            "RUN_ID（留空自动生成）",
            &state.form.run_id,
            "RUN_ID",
            |state: &mut State| &mut state.form.run_id,
        ))
        .child(form_text(
            t,
            "种子",
            &state.form.seed,
            "0",
            |state: &mut State| &mut state.form.seed,
        ))
        .child(form_text(
            t,
            "棋盘对局数",
            &state.form.games,
            "8000",
            |state: &mut State| &mut state.form.games,
        ))
        .child(form_text(
            t,
            "教师演示局数",
            &state.form.demo_episodes,
            "1000",
            |state: &mut State| &mut state.form.demo_episodes,
        ))
        .child(form_text(
            t,
            "演示分片局数",
            &state.form.demo_shard_episodes,
            "250",
            |state: &mut State| &mut state.form.demo_shard_episodes,
        ))
        .child(form_text(
            t,
            "行为克隆轮数",
            &state.form.behavior_cloning_epochs,
            "20",
            |state: &mut State| &mut state.form.behavior_cloning_epochs,
        ))
        .child(form_text(
            t,
            "单座位构筑局数",
            &state.form.episodes,
            "5000",
            |state: &mut State| &mut state.form.episodes,
        ))
        .child(form_text(
            t,
            "完整对局局数",
            &state.form.full_game_episodes,
            "3000",
            |state: &mut State| &mut state.form.full_game_episodes,
        ))
        .child(form_text(
            t,
            "每批局数",
            &state.form.batch_episodes,
            "8",
            |state: &mut State| &mut state.form.batch_episodes,
        ))
        .child(form_text(
            t,
            "构筑评测种子",
            &state.form.recruit_eval_seeds,
            "200",
            |state: &mut State| &mut state.form.recruit_eval_seeds,
        ))
        .child(form_text(
            t,
            "最终评测种子",
            &state.form.seeds,
            "2000",
            |state: &mut State| &mut state.form.seeds,
        ))
        .child(form_text(
            t,
            "快照评测种子",
            &state.form.snapshot_eval_seeds,
            "300",
            |state: &mut State| &mut state.form.snapshot_eval_seeds,
        ))
        .child(form_text(
            t,
            "锚点（逗号分隔）",
            &state.form.anchors,
            "heuristic,weak",
            |state: &mut State| &mut state.form.anchors,
        ))
        .child(feedback::form_row(
            t,
            "特征消融",
            row()
                .gap(t.space.sm)
                .children(
                    [(false, "关"), (true, "开")]
                        .into_iter()
                        .map(|(value, label)| {
                            controls::chip(
                                t,
                                label,
                                state.form.ablate_features == value,
                                false,
                                move |state: &mut State| state.form.ablate_features = value,
                            )
                        }),
                ),
        ))
        .child(
            row()
                .w_full()
                .gap(t.space.md)
                .child(col().grow(1.0))
                .child(controls::button(
                    t,
                    "启动训练",
                    controls::ControlSize::Touch,
                    |state: &mut State| {
                        state.start_run();
                    },
                )),
        )
}

fn form_text<F>(t: &Tokens, label: &str, edit: &rune::TextEdit, placeholder: &str, pick: F) -> El
where
    F: for<'a> Fn(&'a mut State) -> &'a mut rune::TextEdit + 'static,
{
    feedback::form_row(
        t,
        label,
        controls::text_field(
            t,
            edit,
            label,
            placeholder,
            controls::ControlSize::Compact,
            pick,
        ),
    )
}

// ── run 详情 ──────────────────────────────────────────────────────────────

fn detail_page(t: &Tokens, state: &State) -> El {
    let Some(detail) = &state.detail else {
        return feedback::empty_state(t, "选择左侧训练记录查看详情");
    };
    let run = &detail["run"];
    let process = &detail["process"];
    let mut page = col().w_full().gap(t.space.lg);
    if let Some(banner) = error_banner(t, state) {
        page = page.child(banner);
    }
    let header = row()
        .w_full()
        .gap(t.space.md)
        .center_y()
        .child(
            text(string_of(run, "run_id"))
                .font(t.text.title)
                .color(t.color.text),
        )
        .child(
            text(status_label(
                run.get("status").and_then(Value::as_str).unwrap_or(""),
            ))
            .font(t.text.label)
            .color(t.color.accent),
        )
        .child(col().grow(1.0))
        .child(controls::button(
            t,
            "停止",
            controls::ControlSize::Compact,
            |state: &mut State| {
                state.stop_run();
            },
        ))
        .child(controls::button(
            t,
            "断点续跑",
            controls::ControlSize::Compact,
            |state: &mut State| {
                state.resume_run();
            },
        ));
    let info = row()
        .w_full()
        .gap(t.space.xxl)
        .child(feedback::field_row(
            t,
            "进程",
            if process
                .get("alive")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                "存活"
            } else {
                "未运行"
            },
        ))
        .child(feedback::field_row(
            t,
            "进度",
            &format!(
                "{}/{}",
                run.get("progress")
                    .and_then(|value| value.get("done"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                run.get("progress")
                    .and_then(|value| value.get("total"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
            ),
        ))
        .child(feedback::field_row(
            t,
            "当前阶段",
            &run.get("current_stage")
                .and_then(Value::as_str)
                .map(stage_label)
                .unwrap_or_else(|| "-".to_string()),
        ))
        .child(feedback::field_row(
            t,
            "PID",
            &process
                .get("pid")
                .and_then(Value::as_u64)
                .map(|pid| pid.to_string())
                .unwrap_or_else(|| "-".to_string()),
        ))
        .child(feedback::field_row(
            t,
            "CPU",
            &process
                .get("cpu_percent")
                .and_then(Value::as_f64)
                .map(|value| format!("{value:.1}%"))
                .unwrap_or_else(|| "-".to_string()),
        ))
        .child(feedback::field_row(
            t,
            "内存",
            &process
                .get("rss_bytes")
                .and_then(Value::as_u64)
                .map(format_bytes)
                .unwrap_or_else(|| "-".to_string()),
        ))
        .child(feedback::field_row(
            t,
            "已用时长",
            process
                .get("elapsed")
                .and_then(Value::as_str)
                .unwrap_or("-"),
        ));
    let stage_rows: Vec<Vec<String>> = detail["stages"]
        .as_array()
        .map(|stages| {
            stages
                .iter()
                .map(|stage| {
                    vec![
                        stage_label(stage.get("stage").and_then(Value::as_str).unwrap_or("")),
                        stage_status_label(
                            stage.get("status").and_then(Value::as_str).unwrap_or(""),
                        ),
                        stage
                            .get("started_at")
                            .and_then(Value::as_str)
                            .unwrap_or("-")
                            .to_string(),
                        stage
                            .get("ended_at")
                            .and_then(Value::as_str)
                            .unwrap_or("-")
                            .to_string(),
                    ]
                })
                .collect()
        })
        .unwrap_or_default();
    let stages = data::table(
        t,
        &[
            Column::new("阶段", 1.4),
            Column::new("状态", 0.8),
            Column::new("开始", 1.4),
            Column::new("结束", 1.4),
        ],
        &stage_rows,
        "暂无阶段记录",
    );
    page.child(header)
        .child(info)
        .child(feedback::section_title(t, "阶段时间线"))
        .child(stages)
        .child(feedback::section_title(t, "日志尾部"))
        .child(data::log_panel(t, &state.log, 320.0))
}

// ── 报告 ──────────────────────────────────────────────────────────────────

fn report_page(t: &Tokens, state: &State) -> El {
    let Some(report) = &state.report else {
        return feedback::empty_state(t, "选择训练后查看报告");
    };
    let mut page = col().w_full().gap(t.space.lg);
    if let Some(banner) = error_banner(t, state) {
        page = page.child(banner);
    }
    let selected = state.selected.clone().unwrap_or_default();
    let source_row = row()
        .w_full()
        .gap(t.space.sm)
        .center_y()
        .child(feedback::section_title(t, format!("报告：{selected}")))
        .child(col().grow(1.0))
        .child(controls::chip(
            t,
            "训练明细",
            state.source == Source::Train,
            false,
            |state: &mut State| {
                state.set_source(Source::Train);
            },
        ))
        .child(controls::chip(
            t,
            "评测明细",
            state.source == Source::Eval,
            false,
            |state: &mut State| {
                state.set_source(Source::Eval);
            },
        ));
    let games = report
        .get("games_total")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let skipped = report
        .get("skipped_lines")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let role_row = row()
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
                    t,
                    label,
                    state.role.as_deref() == role,
                    false,
                    move |state: &mut State| {
                        state.set_role(value.clone());
                    },
                )
            }),
        );
    page = page
        .child(source_row)
        .child(role_row)
        .child(feedback::field_row(
            t,
            "有效局数",
            &format!("{games} 局（跳过坏行 {skipped}）"),
        ));
    page = page.child(feedback::section_title(t, "训练曲线"));
    page = page.child(data::line_chart(
        t,
        chart_series(t, report),
        220.0,
        "训练曲线",
    ));
    page = page.child(feedback::section_title(t, "英雄名次"));
    page = page.child(data::table(
        t,
        &[
            Column::new("英雄", 1.6),
            Column::new("局数", 0.6),
            Column::new("平均名次", 0.8),
            Column::new("第一名率", 0.8),
            Column::new("前四率", 0.8),
        ],
        &numeric_rows(
            report,
            "heroes",
            &["name", "games", "mean_placement", "win_rate", "top4_rate"],
        ),
        "该数据源暂无英雄统计",
    ));
    page = page.child(feedback::section_title(t, "冠军随从"));
    page = page.child(data::table(
        t,
        &[
            Column::new("随从", 1.6),
            Column::new("出现率", 0.8),
            Column::new("平均攻击", 0.8),
            Column::new("平均生命", 0.8),
            Column::new("金色占比", 0.8),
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
    page = page.child(feedback::section_title(t, "冠军阵容历史"));
    page = page.child(data::table(
        t,
        &[
            Column::new("种子", 0.8),
            Column::new("英雄", 1.0),
            Column::new("回合", 0.5),
            Column::new("时代", 0.5),
            Column::new("阵型（位置顺序）", 4.0),
        ],
        &champion_rows(report),
        "暂无冠军阵容",
    ));
    page = page.child(feedback::section_title(t, "随从统计（全部座位）"));
    page = page.child(data::table(
        t,
        &[
            Column::new("随从", 1.6),
            Column::new("出现率", 0.8),
            Column::new("平均名次", 0.8),
            Column::new("平均攻击", 0.8),
            Column::new("平均生命", 0.8),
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
    page = page.child(feedback::section_title(t, "座位经济均值"));
    page.child(data::table(
        t,
        &[
            Column::new("角色", 0.8),
            Column::new("座位数", 0.6),
            Column::new("收入", 0.8),
            Column::new("支出", 0.8),
            Column::new("刷新", 0.6),
            Column::new("购买", 0.6),
            Column::new("伤害", 0.6),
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

fn chart_series(t: &Tokens, report: &Value) -> Vec<LineSeries> {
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
            LineSeries {
                label: string_of(item, "name"),
                color: colors[index % colors.len()],
                points,
            }
        })
        .collect()
}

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

fn format_value(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_string();
    }
    if let Some(number) = value.as_u64() {
        return number.to_string();
    }
    if let Some(number) = value.as_f64() {
        return format!("{number:.2}");
    }
    "-".to_string()
}

// ── 设置 ──────────────────────────────────────────────────────────────────

fn settings_page(t: &Tokens, state: &State) -> El {
    let mut page = col().w_full().gap(t.space.lg);
    if let Some(banner) = error_banner(t, state) {
        page = page.child(banner);
    }
    page = page
        .child(feedback::section_title(t, "服务器"))
        .child(
            container::card(t)
                .child(feedback::form_row(
                    t,
                    "服务器地址",
                    controls::text_field(
                        t,
                        &state.server,
                        "服务器地址",
                        "http://127.0.0.1:8790",
                        controls::ControlSize::Compact,
                        |state: &mut State| &mut state.server,
                    ),
                ))
                .child(feedback::form_row(
                    t,
                    "访问令牌",
                    controls::text_field(
                        t,
                        &state.token,
                        "访问令牌",
                        "留空时读取本机 endpoint.json",
                        controls::ControlSize::Compact,
                        |state: &mut State| &mut state.token,
                    ),
                ))
                .child(feedback::form_row(
                    t,
                    "本机自动拉起",
                    row()
                        .gap(t.space.sm)
                        .children([(true, "开"), (false, "关")].into_iter().map(
                            |(value, label)| {
                                controls::chip(
                                    t,
                                    label,
                                    state.auto_launch == value,
                                    false,
                                    move |state: &mut State| state.auto_launch = value,
                                )
                            },
                        )),
                ))
                .child(row().w_full().gap(t.space.md).child(col().grow(1.0)).child(
                    controls::button(
                        t,
                        "连接",
                        controls::ControlSize::Touch,
                        |state: &mut State| {
                            state.connect();
                        },
                    ),
                )),
        )
        .child(feedback::section_title(t, "状态"))
        .child(feedback::status(t, state.status.clone(), Tone::Normal, 4))
        .child(feedback::status(
            t,
            format!("当前地址：{}", state.base()),
            Tone::Muted,
            2,
        ));
    page
}

// ── 文案映射 ──────────────────────────────────────────────────────────────

fn string_of(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("-")
        .to_string()
}

fn status_label(status: &str) -> &'static str {
    match status {
        "running" => "运行中",
        "completed" => "已完成",
        "cancelled" => "已取消",
        "failed" => "失败",
        "pending" => "等待",
        "legacy" => "旧记录",
        _ => "未知",
    }
}

fn stage_status_label(status: &str) -> String {
    match status {
        "pending" => "等待",
        "running" => "运行中",
        "done" => "完成",
        "failed" => "失败",
        "skipped" => "跳过",
        "cancelled" => "取消",
        other => other,
    }
    .to_string()
}

fn stage_label(key: &str) -> String {
    match key {
        "board-pairs" => "棋盘对",
        "board-value" => "棋盘估值",
        "teacher-demos" => "教师演示",
        "behavior-cloning" => "行为克隆",
        "bc-gate" => "行为克隆门槛",
        "recruit" => "单座位构筑",
        "full-game" => "八人完整对局",
        "eval" => "最终评测",
        "snapshot-eval" => "快照评选",
        "report" => "报告",
        other => other,
    }
    .to_string()
}

fn format_duration(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes:02}:{secs:02}")
    }
}

fn format_bytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    format!("{mb:.1} MB")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_labels_are_translated() {
        assert_eq!(stage_label("full-game"), "八人完整对局");
        assert_eq!(stage_status_label("done"), "完成");
        assert_eq!(status_label("completed"), "已完成");
    }

    #[test]
    fn numeric_rows_handle_missing() {
        let report = serde_json::json!({"heroes": [{"name": "甲", "games": 2, "mean_placement": 1.5, "win_rate": 1.0, "top4_rate": 1.0}]});
        let rows = numeric_rows(&report, "heroes", &["name", "games", "mean_placement"]);
        assert_eq!(rows[0], vec!["甲", "2", "1.50"]);
    }
}

#[cfg(test)]
mod render_tests {
    use super::*;
    use crate::state::State;
    use rune::{Env, Runtime};

    fn render(state: State) {
        let mut runtime = Runtime::new(state, view, (1180.0, 820.0), Env::new(true, 1.0));
        runtime.frame(0.0);
        runtime.frame(1.0 / 60.0);
    }

    #[test]
    fn empty_state_renders() {
        render(State::default());
    }

    #[test]
    fn running_detail_renders() {
        let state = State {
            selected: Some("s15".to_string()),
            log: "[stage] 八人完整对局 开始".to_string(),
            tab: Tab::Detail,
            detail: Some(serde_json::json!({
            "run": {"run_id": "s15", "status": "running", "current_stage": "full-game",
                    "progress": {"done": 6, "total": 10}},
            "process": {"alive": true, "pid": 42, "cpu_percent": 12.5, "rss_bytes": 1048576,
                        "elapsed": "01:02:03"},
            "stages": [
                {"stage": "board-pairs", "status": "done", "started_at": "2026-12-11 10:00:00",
                 "ended_at": "2026-12-11 10:10:00"},
                {"stage": "full-game", "status": "running", "started_at": "2026-12-11 11:00:00",
                 "ended_at": null}
            ],
            "metrics": {"series": [], "anchors": []}
            })),
            ..Default::default()
        };
        render(state);
    }

    #[test]
    fn completed_report_renders() {
        let state = State {
            selected: Some("s15".to_string()),
            tab: Tab::Report,
            report: Some(serde_json::json!({
            "games_total": 3000,
            "skipped_lines": 0,
            "metrics": {"series": [
                {"name": "entropy", "points": [{"x": 0.0, "y": 1.0}, {"x": 1.0, "y": 0.5}]}
            ], "anchors": []},
            "heroes": [{"name": "亚当·斯密", "games": 24, "mean_placement": 4.5,
                        "win_rate": 0.1, "top4_rate": 0.5}],
            "champion_stats": [{"name": "火枪手", "appearance_rate": 0.2, "mean_attack": 10.0,
                                "mean_health": 12.0, "golden_rate": 0.1}],
            "champions": [{"seed": 7, "turn": 18, "hero_name": "达尔文",
                           "names": ["火枪手", "学者"]}],
            "card_stats": [{"name": "火枪手", "seat_appearance_rate": 0.01,
                            "mean_placement": 4.0, "mean_attack": 8.0, "mean_health": 9.0}],
            "economy_averages": [{"role": "learner", "seats": 10, "gold_earned": 100.0,
                                  "gold_spent": 90.0, "rerolls": 20.0, "buys": 30.0,
                                  "damage_dealt": 12.0}]
            })),
            ..Default::default()
        };
        render(state);
    }

    #[test]
    fn failed_run_without_report_renders() {
        let state = State {
            selected: Some("bad".to_string()),
            tab: Tab::Report,
            error: Some("连接失败".to_string()),
            ..Default::default()
        };
        render(state);
    }
}
