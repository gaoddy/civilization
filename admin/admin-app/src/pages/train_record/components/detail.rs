//! 训练记录详情：运行概况与系统占用卡片、阶段时间线与右侧日志。

use crate::rattune_rune::{El, ScrollSpec, TxHandler};
use crate::rattune_ui::controls::{self, RattuneControlSize};
use crate::rattune_ui::feedback;
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::typography::{self, RattuneTextOptions, RattuneTextRole};
use crate::rattune_ui::{RattuneTokens, container, layout};
use rattune_app::RattuneAppHost;
use serde_json::Value;

use crate::AppState;
use crate::components::shell::content_width;
use crate::labels::{
    format_bytes, format_disk_space, resume_mode_label, short_datetime, stage_description,
    stage_label, stage_status_label,
};

/// 详情页：左侧概要卡片与阶段时间线可滚动，右侧日志占满高度。
pub fn detail_page(t: &RattuneTokens, state: &AppState) -> El {
    let Some(detail) = state.record().detail() else {
        return feedback::empty_state("训练详情加载中…");
    };
    let params = detail
        .get("meta")
        .and_then(|meta| meta.get("params"))
        .unwrap_or(&Value::Null);
    let stacked = content_width() < 760.0;
    if stacked {
        // 窄工作区整页滚动：概要卡片、完整阶段时间线与固定高度的日志区依次排布，
        // 不再把剩余高度对半分给两个 grow 区，否则概要卡片会挤掉阶段时间线。
        return layout::scroll().key("run-detail-scroll").child(
            vstack()
                .w_full()
                .gap(t.space.md)
                .child(summary_cards(t, detail))
                .child(feedback::section_title("阶段时间线"))
                .child(stage_timeline(t, detail, params))
                .child(log_column(t, state, true)),
        );
    }
    // 宽工作区左右分栏：左侧概要卡片与时间线独立滚动，右侧日志占满高度。
    let main = vstack()
        .w_full()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .gap(t.space.md)
        .child(summary_cards(t, detail))
        .child(feedback::section_title("阶段时间线"))
        .child(
            layout::scroll()
                .key("run-stage-scroll")
                .child(stage_timeline(t, detail, params)),
        );
    hstack()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(t.space.md)
        .child(main)
        .child(log_column(t, state, false))
}

/// 顶部并排两张卡片：运行概况（当前阶段、进度、已用时长、默认续跑）与进程占用。
fn summary_cards(t: &RattuneTokens, detail: &Value) -> El {
    let run = &detail["run"];
    let process = &detail["process"];
    let current_stage = run
        .get("current_stage")
        .and_then(Value::as_str)
        .map(stage_label)
        .unwrap_or_else(|| "-".to_string());
    let progress = format!(
        "{}/{}",
        run.get("progress")
            .and_then(|value| value.get("done"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
        run.get("progress")
            .and_then(|value| value.get("total"))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    );
    let elapsed = process
        .get("elapsed")
        .and_then(Value::as_str)
        .unwrap_or("-");
    let resume = detail
        .get("meta")
        .and_then(|meta| meta.get("params"))
        .and_then(|params| params.get("resume_mode"))
        .and_then(Value::as_str)
        .map(resume_mode_label)
        .unwrap_or("-");
    let alive = process
        .get("alive")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let pid = process
        .get("pid")
        .and_then(Value::as_u64)
        .map(|pid| pid.to_string())
        .unwrap_or_else(|| "-".to_string());
    let cpu = process
        .get("cpu_percent")
        .and_then(Value::as_f64)
        .map(|value| format!("{value:.1}%"))
        .unwrap_or_else(|| "-".to_string());
    let memory = process
        .get("rss_bytes")
        .and_then(Value::as_u64)
        .map(format_bytes)
        .unwrap_or_else(|| "-".to_string());
    let disk_free = detail
        .get("disk_free_bytes")
        .and_then(Value::as_u64)
        .map(format_disk_space)
        .unwrap_or_else(|| "-".to_string());
    let progress_card = container::card(
        vstack()
            .w_full()
            .child(feedback::field_row("当前阶段", &current_stage))
            .child(feedback::field_row("进度", &progress))
            .child(feedback::field_row("已用时长", elapsed))
            .child(feedback::field_row("默认续跑", resume)),
    )
    .key("run-progress-card");
    let process_card = container::card(
        vstack()
            .w_full()
            .child(feedback::field_row(
                "进程",
                if alive { "存活" } else { "未运行" },
            ))
            .child(feedback::field_row("PID", &pid))
            .child(feedback::field_row("CPU", &cpu))
            .child(feedback::field_row("内存", &memory))
            .child(feedback::field_row("磁盘剩余", &disk_free)),
    )
    .key("run-process-card");
    if content_width() < 560.0 {
        // 窄工作区上下排列，避免两张卡片在窄屏被压得过窄。
        vstack()
            .w_full()
            .gap(t.space.md)
            .child(progress_card)
            .child(process_card)
    } else {
        hstack()
            .w_full()
            .gap(t.space.md)
            .child(vstack().grow(1.0).min_w(0.0).child(progress_card))
            .child(vstack().grow(1.0).min_w(0.0).child(process_card))
    }
}

/// 阶段时间线：每个阶段一张卡片，运行中的阶段用主色高亮。
fn stage_timeline(t: &RattuneTokens, detail: &Value, params: &Value) -> El {
    let stages = detail
        .get("stages")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if stages.is_empty() {
        return typography::text_with(
            "暂无阶段记录",
            RattuneTextOptions::new().role(RattuneTextRole::Body),
        )
        .color(t.color.muted);
    }
    vstack()
        .w_full()
        .gap(t.space.sm)
        .children(stages.iter().map(|stage| stage_card(t, stage, params)))
}

/// 日志面板显示的最大行数；接口仍取 500 行，复制按钮保留完整尾部。
const LOG_VIEW_LINES: usize = 200;

/// 单个阶段卡片：标题行状态在右、解释、运行中进度、参数描述与逐项解释、开始/结束时间、备注。
fn stage_card(t: &RattuneTokens, stage: &Value, params: &Value) -> El {
    let key = stage.get("stage").and_then(Value::as_str).unwrap_or("");
    let status = stage.get("status").and_then(Value::as_str).unwrap_or("");
    let running = status == "running";
    let status_ink = match status {
        "running" => t.color.accent,
        "failed" => t.color.danger,
        _ => t.color.muted,
    };
    let title = typography::text_with(
        stage_label(key),
        RattuneTextOptions::new().role(RattuneTextRole::Emphasis),
    )
    .color(if running {
        t.color.accent
    } else {
        t.color.text
    });
    let mut content = vstack().w_full().child(
        hstack()
            .w_full()
            .center_y()
            .gap(t.space.md)
            .child(vstack().grow(1.0).min_w(0.0).child(title))
            .child(
                typography::text_with(
                    stage_status_label(status),
                    RattuneTextOptions::new().role(RattuneTextRole::Label),
                )
                .color(status_ink),
            ),
    );
    let description = stage_description(key);
    if !description.is_empty() {
        content = content.child(
            typography::text_with(
                description,
                RattuneTextOptions::new().role(RattuneTextRole::Caption),
            )
            .color(t.color.muted)
            .w_full()
            .wrap_anywhere(),
        );
    }
    // 运行中阶段展示自己的进度：数值行加进度条，没有进度数据时整行不出现。
    if running && let Some(progress) = stage.get("progress").filter(|value| value.is_object()) {
        let done = progress.get("done").and_then(Value::as_u64).unwrap_or(0);
        let total = progress.get("total").and_then(Value::as_u64).unwrap_or(0);
        let unit = progress.get("unit").and_then(Value::as_str).unwrap_or("");
        let percent = if total > 0 {
            ((done as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
        } else {
            0.0
        };
        let mut text = format!("{done}/{total} {unit}（{percent:.0}%）");
        if let Some(detail) = progress
            .get("detail")
            .and_then(Value::as_str)
            .filter(|detail| !detail.trim().is_empty())
        {
            text.push_str(" · ");
            text.push_str(detail);
        }
        let label = format!("{}进度", stage_label(key));
        content = content
            .child(wrapped_field_row(t, "进度", &text))
            .child(feedback::progress(percent, &label));
    }
    // 跳过的阶段没有执行，不展示参数，避免与复用来源混淆。
    let parts = if status == "skipped" {
        Vec::new()
    } else {
        stage_param_parts(key, params)
    };
    if parts.is_empty() {
        content = content.child(wrapped_field_row(t, "参数", "-"));
    } else {
        let summary = parts
            .iter()
            .map(|part| part.text.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
        let help = parts
            .iter()
            .map(|part| format!("{}：{}", part.name, part.help))
            .collect::<Vec<_>>()
            .join(" · ");
        content = content
            .child(wrapped_field_row(t, "参数", &summary))
            .child(help_line(t, &help));
    }
    let time_line = format!(
        "开始 {} · 结束 {}",
        short_datetime(stage.get("started_at").and_then(Value::as_str)),
        short_datetime(stage.get("ended_at").and_then(Value::as_str)),
    );
    content = content.child(wrapped_field_row(t, "时间", &time_line));
    if let Some(note) = stage
        .get("note")
        .and_then(Value::as_str)
        .filter(|note| !note.trim().is_empty())
    {
        content = content.child(wrapped_field_row(t, "备注", note));
    }
    let mut card = container::card(content).key(format!("stage-{key}"));
    if running {
        card = card.border(t.comp.card_border, t.color.accent);
    }
    card
}

/// 阶段卡片里的参数行：左标签固定宽，右侧值占满剩余宽度并允许任意位置折行，
/// 避免长参数串（如 shaping 与 seat_strategy）在卡片右侧被裁掉。
fn wrapped_field_row(t: &RattuneTokens, label: &str, value: &str) -> El {
    hstack()
        .w_full()
        .center_y()
        .gap(t.space.md)
        .child(
            typography::text_with(
                label.to_string(),
                RattuneTextOptions::new().role(RattuneTextRole::Label),
            )
            .color(t.color.muted)
            .a11y_hidden()
            .max_lines(1)
            .w(t.comp.form_label_w),
        )
        .child(
            typography::text_with(
                value.to_string(),
                RattuneTextOptions::new().role(RattuneTextRole::Body),
            )
            .grow(1.0)
            .min_w(0.0)
            .wrap_anywhere(),
        )
}

/// 参数说明行：与参数值列对齐的弱化文字。
fn help_line(t: &RattuneTokens, help: &str) -> El {
    hstack()
        .w_full()
        .gap(t.space.md)
        .child(vstack().w(t.comp.form_label_w))
        .child(
            typography::text_with(
                help.to_string(),
                RattuneTextOptions::new().role(RattuneTextRole::Caption),
            )
            .color(t.color.muted)
            .grow(1.0)
            .min_w(0.0)
            .wrap_anywhere(),
        )
}

/// 右侧日志列：标题行带复制按钮，日志面板占满剩余高度并跟随末尾。
fn log_column(t: &RattuneTokens, state: &AppState, compact: bool) -> El {
    let logs = state.record().log();
    let copy_text = logs.to_string();
    let copy = controls::button(
        "复制",
        RattuneControlSize::Compact,
        |_host: &mut RattuneAppHost<AppState>| {},
    )
    .key("run-log-copy")
    .on_press(TxHandler::any(move |tx| tx.copy(copy_text.clone())));
    let column = if compact {
        // 窄工作区在整页滚动流里给日志一个固定高度，日志面板内部继续独立滚动。
        vstack().w_full().h(360.0).min_h(0.0)
    } else {
        vstack().w(340.0).h_full().min_h(0.0)
    };
    column
        .gap(t.space.sm)
        .child(
            hstack()
                .w_full()
                .center_y()
                .gap(t.space.sm)
                .child(
                    vstack()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(feedback::section_title("日志尾部")),
                )
                .child(copy),
        )
        .child(log_view(t, logs))
}

/// 日志面板：等宽字体、深色底、独立滚动并跟随末尾；逐行着色并限制显示行数，
/// 阶段边界行用主色、错误行用危险色、进度行用正文色，普通输出弱化显示。
fn log_view(t: &RattuneTokens, logs: &str) -> El {
    let empty = logs.trim().is_empty();
    let mut body = vstack().w_full().gap(t.space.xs);
    if empty {
        body = body.child(
            typography::text_with(
                "暂无日志",
                RattuneTextOptions::new().role(RattuneTextRole::Body),
            )
            .color(t.color.muted),
        );
    } else {
        let lines: Vec<&str> = logs.lines().collect();
        let start = lines.len().saturating_sub(LOG_VIEW_LINES);
        for line in &lines[start..] {
            let color = if line.starts_with("=== ") {
                t.color.accent
            } else if line.contains("错误")
                || line.contains("失败")
                || line.contains("panic")
                || line.contains("Error:")
            {
                t.color.danger
            } else if line.starts_with("进度[") {
                t.color.text
            } else {
                t.color.muted
            };
            let text = if line.is_empty() { " " } else { *line };
            body = body.child(
                typography::text_with(
                    text.to_string(),
                    RattuneTextOptions::new()
                        .role(RattuneTextRole::Mono)
                        .selectable(true),
                )
                .color(color)
                .max_lines(2),
            );
        }
    }
    vstack()
        .role("log")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(t.comp.card_radius)
        .fill(t.color.bg)
        .border(t.comp.card_border, t.color.border)
        .padding(t.space.sm)
        .child(
            vstack()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::stick_bottom())
                .key("run-log-scroll")
                .child(body),
        )
}

/// 阶段参数的一段：命令行描述文本与它对应的解释。
struct StageParamPart {
    /// 解释里的参数名（训练命令的参数名）。
    name: &'static str,
    /// 参数描述里的片段，如 `games=8000`。
    text: String,
    /// 参数含义的一句话解释。
    help: &'static str,
}

impl StageParamPart {
    fn new(name: &'static str, text: String, help: &'static str) -> Self {
        Self { name, text, help }
    }
}

/// 阶段实际使用的训练参数；名称为训练命令的参数名，缺失时为 `-`。
///
/// `params` 是全 run 一份的 `run-meta.params`；这里按阶段取该阶段命令真正读取的
/// 字段，与 `admin-server` 的阶段参数拼装保持一致。
fn stage_param_parts(stage: &str, params: &Value) -> Vec<StageParamPart> {
    if !params.is_object() {
        return Vec::new();
    }
    let number = |key: &str| {
        params
            .get(key)
            .and_then(Value::as_u64)
            .map(|value| value.to_string())
            .unwrap_or_else(|| "-".to_string())
    };
    // 势函数：当前是数组（每个 current 座位一个），旧 run 是单个字符串。
    let shapings = match params.get("shaping") {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::String(single)) => single.clone(),
        _ => "-".to_string(),
    };
    let anchors = params
        .get("anchors")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(",")
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "-".to_string());
    let seat_strategies = params
        .get("seat_strategies")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(";")
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "-".to_string());
    let mut parts: Vec<StageParamPart> = match stage {
        "board-pairs" => vec![
            StageParamPart::new(
                "games",
                format!("games={}", number("games")),
                "棋盘自博弈局数",
            ),
            StageParamPart::new("seed", format!("seed={}", number("seed")), "全局随机种子"),
        ],
        "board-value" => vec![StageParamPart::new(
            "seed",
            format!("seed={}", number("seed")),
            "全局随机种子",
        )],
        "teacher-demos" => vec![
            StageParamPart::new(
                "episodes",
                format!("episodes={}", number("demo_episodes")),
                "教师完整演示局数",
            ),
            StageParamPart::new(
                "shard",
                format!("shard={}", number("demo_shard_episodes")),
                "每个演示分片写出的局数",
            ),
            StageParamPart::new("seed", format!("seed={}", number("seed")), "全局随机种子"),
        ],
        "behavior-cloning" => vec![
            StageParamPart::new(
                "epochs",
                format!("epochs={}", number("behavior_cloning_epochs")),
                "行为克隆 epoch 上限，验证集早停可提前结束",
            ),
            StageParamPart::new("seed", format!("seed={}", number("seed")), "全局随机种子"),
        ],
        "recruit" => vec![
            StageParamPart::new(
                "episodes",
                format!("episodes={}", number("episodes")),
                "单座位构筑 PPO 对局数",
            ),
            StageParamPart::new(
                "batch",
                format!("batch={}", number("batch_episodes")),
                "每次 PPO 更新采集的对局批大小",
            ),
            StageParamPart::new(
                "eval_seeds",
                format!("eval_seeds={}", number("recruit_eval_seeds")),
                "构筑阶段内评测种子数",
            ),
            StageParamPart::new("seed", format!("seed={}", number("seed")), "全局随机种子"),
        ],
        "full-game" => vec![
            StageParamPart::new(
                "episodes",
                format!("episodes={}", number("full_game_episodes")),
                "八人完整对局 PPO 自博弈局数",
            ),
            StageParamPart::new(
                "batch",
                format!("batch={}", number("batch_episodes")),
                "每次 PPO 更新采集的对局批大小",
            ),
            StageParamPart::new(
                "shaping",
                format!("shaping={shapings}"),
                "势函数列表：选中几种就开几个 current 座位，各用一个；rule 规则型 / enhanced 增强规则型 / learned 学习型",
            ),
            StageParamPart::new(
                "seat_strategy",
                format!("seat_strategy={seat_strategies}"),
                "按座位覆盖策略（座位=策略[,策略...]，分号分隔）；current/league/heuristic/weak_greedy/random，覆盖全部座位含轮换学习者",
            ),
            StageParamPart::new("seed", format!("seed={}", number("seed")), "全局随机种子"),
        ],
        "snapshot-eval" => vec![
            StageParamPart::new(
                "seeds",
                format!("seeds={}", number("snapshot_eval_seeds")),
                "快照评选的启发式评测种子数",
            ),
            StageParamPart::new(
                "anchor",
                "anchor=heuristic".to_string(),
                "以启发式策略作为评测锚点",
            ),
            StageParamPart::new(
                "seat_strategy",
                format!("seat_strategy={seat_strategies}"),
                "按座位覆盖评测策略；current 为被评测权重，league 从锚点池抽样，覆盖全部座位",
            ),
        ],
        "eval" => vec![
            StageParamPart::new(
                "seeds",
                format!("seeds={}", number("seeds")),
                "最终验收评测种子数",
            ),
            StageParamPart::new(
                "anchors",
                format!("anchors={anchors}"),
                "评测对手锚点，支持 heuristic、weak 或 weights:<权重路径>",
            ),
            StageParamPart::new(
                "seat_strategy",
                format!("seat_strategy={seat_strategies}"),
                "按座位覆盖评测策略；current 为被评测权重，league 从锚点池抽样，覆盖全部座位",
            ),
        ],
        _ => Vec::new(),
    };
    if parts.is_empty() {
        return parts;
    }
    // 特征消融是命令级开关，只加在参数拼装里带 `--ablate-features` 的阶段。
    let ablated = matches!(
        stage,
        "board-pairs" | "teacher-demos" | "recruit" | "full-game" | "eval" | "snapshot-eval"
    ) && params
        .get("ablate_features")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if ablated {
        parts.push(StageParamPart::new(
            "ablate",
            "ablate=on".to_string(),
            "特征消融开关，屏蔽部分特征做对照",
        ));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn summary(stage: &str, params: &Value) -> String {
        stage_param_parts(stage, params)
            .iter()
            .map(|part| part.text.clone())
            .collect::<Vec<_>>()
            .join(" · ")
    }

    #[test]
    fn stage_params_list_command_arguments() {
        let params = json!({
            "games": 8000, "seed": 3, "demo_episodes": 1000, "demo_shard_episodes": 250,
            "behavior_cloning_epochs": 20, "episodes": 5000, "full_game_episodes": 3000,
            "batch_episodes": 8, "recruit_eval_seeds": 200, "seeds": 2000,
            "snapshot_eval_seeds": 300, "anchors": ["heuristic", "weak"],
            "seat_strategies": ["0=heuristic"],
            "shaping": ["enhanced", "rule", "learned"], "ablate_features": true
        });
        assert_eq!(
            summary("board-pairs", &params),
            "games=8000 · seed=3 · ablate=on"
        );
        assert_eq!(
            summary("full-game", &params),
            "episodes=3000 · batch=8 · shaping=enhanced,rule,learned · seat_strategy=0=heuristic · seed=3 · ablate=on"
        );
        assert_eq!(
            summary("eval", &params),
            "seeds=2000 · anchors=heuristic,weak · seat_strategy=0=heuristic · ablate=on"
        );
        assert_eq!(summary("report", &params), "");
        assert_eq!(summary("recruit", &Value::Null), "");
    }

    #[test]
    fn every_param_part_carries_a_description() {
        let params = json!({
            "games": 8000, "seed": 3, "demo_episodes": 1000, "demo_shard_episodes": 250,
            "behavior_cloning_epochs": 20, "episodes": 5000, "full_game_episodes": 3000,
            "batch_episodes": 8, "recruit_eval_seeds": 200, "seeds": 2000,
            "snapshot_eval_seeds": 300, "anchors": ["heuristic"], "shaping": "rule",  // 旧 run 的单字符串
            "ablate_features": false
        });
        for stage in [
            "board-pairs",
            "board-value",
            "teacher-demos",
            "behavior-cloning",
            "recruit",
            "full-game",
            "snapshot-eval",
            "eval",
        ] {
            let parts = stage_param_parts(stage, &params);
            assert!(!parts.is_empty(), "{stage} 应有参数");
            assert!(
                parts.iter().all(|part| !part.help.is_empty()),
                "{stage} 的每个参数都应有解释"
            );
        }
        assert!(stage_description("board-pairs").contains("棋盘"));
    }
}
