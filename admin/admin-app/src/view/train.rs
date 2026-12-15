//! 训练模块：训练记录列表、启动表单底部抽屉、run 二级页（详情与报告）。
//!
//! 只组合 Rattune 的令牌、布局与组件；统计值全部来自服务端返回。

use crate::rattune_ui::controls::RattuneButtonContent;
use crate::rattune_ui::data::{self, RattuneColumn, RattuneLineSeries};
use crate::rattune_ui::feedback;
use crate::rattune_ui::interactive::RattuneControlSpec;
use crate::rattune_ui::{RattuneTokens, container, controls, layout, navigation};
use crate::rune::{Cx, El, OverlayTarget, col, row, text};
use serde_json::Value;

use crate::state::{
    ResumeMode, RunTab, STAGE_OPTIONS, ShapingMode, Source, StageOption, State, TrainPage,
    TrainPreset, reuse_index,
};
use rattune_app::RattuneAppHost;

/// 启动训练底部抽屉的宿主层；宿主挂在应用外壳上，未打开时没有内容。
pub(crate) const START_SHEET: OverlayTarget = OverlayTarget::new("train-start-sheet");

pub fn page(state: &State, cx: &mut Cx<State>, t: &RattuneTokens) -> El {
    col()
        .w_full()
        .grow(1.0)
        .padding(t.size.screen_pad)
        .gap(t.space.md)
        .child(match state.train_page() {
            TrainPage::List => list_page(state, cx, t),
            TrainPage::Record => record_page(state, cx, t),
        })
}

fn error_banner(state: &State) -> Option<El> {
    state
        .error
        .as_ref()
        .map(|error| container::banner(error.clone(), container::RattuneBannerTone::Warning))
}

// ── 训练记录列表 ───────────────────────────────────────────────────────────

fn list_page(state: &State, cx: &mut Cx<State>, t: &RattuneTokens) -> El {
    let mut start = controls::button(
        "启动训练",
        controls::RattuneControlSize::Compact,
        |host: &mut RattuneAppHost<State>| host.state.show_start_sheet(),
    )
    .key("start-run");
    if state.start_sheet {
        let (_, height) = cx.window_size();
        // 抽屉总高约为窗口的八成；表单区给确定高度，滚动区才不会在没有剩余空间的
        // 自动高度父列里塌成 0。
        let form_h = (height * 0.8 - t.size.touch * 2.0).clamp(160.0, 680.0);
        start = start.portal(START_SHEET, start_sheet(state, t, form_h));
    }
    let mut page = col().w_full().grow(1.0).gap(t.space.md);
    if let Some(banner) = error_banner(state) {
        page = page.child(banner);
    }
    page.child(
        layout::bar()
            .child(feedback::section_title("训练记录"))
            .child(col().grow(1.0))
            .child(controls::button(
                "刷新",
                controls::RattuneControlSize::Compact,
                |host: &mut RattuneAppHost<State>| host.state.refresh(),
            ))
            .child(start),
    )
    .child(layout::scroll().child(if state.runs.is_empty() {
        feedback::empty_state("暂无训练记录")
    } else {
        col()
            .w_full()
            .gap(2.0)
            .children(state.runs.iter().map(|run| run_row(state, run)))
    }))
}

// ── run 二级页 ────────────────────────────────────────────────────────────

fn record_page(state: &State, cx: &mut Cx<State>, t: &RattuneTokens) -> El {
    let wide = cx.window_size().0 >= 760.0;
    let mut page = col().w_full().grow(1.0).gap(t.space.md);
    if let Some(banner) = error_banner(state) {
        page = page.child(banner);
    }
    page.child(record_bar(state, t, wide))
        .child(controls::tab_bar(
            controls::RattuneTabStyle::Compact,
            RunTab::ALL
                .into_iter()
                .map(|tab| {
                    controls::RattuneTabItem::new(
                        tab.label(),
                        state.run_tab == tab,
                        move |host: &mut RattuneAppHost<State>| host.state.open_run_tab(tab),
                    )
                })
                .collect(),
        ))
        .child(
            layout::scroll()
                // 页签各自独立滚动位置；换页签时回到顶部。
                .key(match state.run_tab {
                    RunTab::Detail => "run-detail-scroll",
                    RunTab::Report => "run-report-scroll",
                })
                .child(match state.run_tab {
                    RunTab::Detail => detail_page(t, state),
                    RunTab::Report => report_page(t, state),
                }),
        )
}

fn record_bar(state: &State, t: &RattuneTokens, wide: bool) -> El {
    let run_id = state.selected.clone().unwrap_or_default();
    let status = state
        .detail
        .as_ref()
        .and_then(|detail| detail["run"]["status"].as_str())
        .or_else(|| {
            state
                .runs
                .iter()
                .find(|run| run["run_id"].as_str() == Some(run_id.as_str()))
                .and_then(|run| run["status"].as_str())
        })
        .map(status_label)
        .unwrap_or("-");
    let back = controls::icon_button("‹", "返回", |host: &mut RattuneAppHost<State>| {
        host.state.close_run()
    })
    .key("run-back");
    let title = || text(run_id.clone()).font(t.text.title).color(t.color.text);
    let state_text = || text(status).font(t.text.label).color(t.color.accent);
    if wide {
        layout::bar()
            .child(back)
            .child(title())
            .child(state_text())
            .child(col().grow(1.0))
            .child(run_actions(t))
    } else {
        col()
            .w_full()
            .gap(t.space.sm)
            .child(
                layout::bar()
                    .child(back)
                    .child(title())
                    .child(state_text())
                    .child(col().grow(1.0)),
            )
            .child(run_actions(t))
    }
}

fn run_actions(t: &RattuneTokens) -> El {
    row()
        .gap(t.space.sm)
        .child(controls::button(
            "停止",
            controls::RattuneControlSize::Compact,
            |host: &mut RattuneAppHost<State>| host.state.stop_run(),
        ))
        .child(controls::button(
            "重跑本阶段",
            controls::RattuneControlSize::Compact,
            |host: &mut RattuneAppHost<State>| host.state.resume_run(ResumeMode::RestartStage),
        ))
        .child(controls::button(
            "从检查点续训",
            controls::RattuneControlSize::Compact,
            |host: &mut RattuneAppHost<State>| host.state.resume_run(ResumeMode::ContinueStage),
        ))
}

fn run_row(state: &State, run: &Value) -> El {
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
        &run_id,
        &meta,
        "",
        selected,
        false,
        move |host: &mut RattuneAppHost<State>| {
            host.state.select_run(id.clone());
        },
    )
    .key(format!("run-{run_id}"))
}

/// 抽屉标题栏的固定文案；也用于在标题栏入口里挑选外观。
const SHEET_TITLE: &str = "启动训练";
const SHEET_HELP: &str = "参数说明";

/// 启动训练底部抽屉：遮罩上点击关闭，抽屉内容吸收空白区按压。
///
/// 标题栏沿用 Rattune 顶部导航栏：左侧取消、标题居中、右侧参数说明与启动训练。
fn start_sheet(state: &State, t: &RattuneTokens, form_h: f32) -> El {
    let content = col()
        .w_full()
        .gap(t.space.md)
        .child(sheet_bar(state))
        .child(
            // layout::scroll() 自带 grow(1.0)，会把 flex-basis 设为 0；抽屉内容列是
            // 自动高度，必须显式给 flex-basis，否则表单区塌成 0 高度。
            layout::scroll()
                .h(form_h)
                .flex_basis(form_h)
                .child(start_form_fields(t, state)),
        );
    let popup = feedback::popup(feedback::RattunePopupPosition::Bottom, content)
        .on_background_press(|_host: &mut RattuneAppHost<State>| {});
    feedback::overlay(popup)
        .key("start-sheet")
        .on_background_press(|host: &mut RattuneAppHost<State>| host.state.close_start_sheet())
}

/// 抽屉标题栏：左取消、中标题、右「参数说明」与主按钮「启动训练」。
fn sheet_bar(state: &State) -> El {
    let help_open = state.form.help_open;
    navigation::custom_top_bar(
        SHEET_TITLE,
        Some(navigation::RattuneTopBarAction::new(
            "取消",
            |host: &mut RattuneAppHost<State>| host.state.close_start_sheet(),
        )),
        vec![
            navigation::RattuneTopBarAction::new(SHEET_HELP, |host: &mut RattuneAppHost<State>| {
                host.state.toggle_help()
            }),
            navigation::RattuneTopBarAction::new(
                SHEET_TITLE,
                |host: &mut RattuneAppHost<State>| host.state.start_run(),
            ),
        ],
        move |action| {
            if action.label == SHEET_TITLE {
                SheetBarFace::Primary {
                    label: action.label.clone(),
                }
            } else {
                SheetBarFace::Plain {
                    label: action.label.clone(),
                    active: action.label == SHEET_HELP && help_open,
                }
            }
        },
    )
}

/// 标题栏入口外观：普通文字入口按开启态着色，主操作使用主按钮。
enum SheetBarFace {
    Plain { label: String, active: bool },
    Primary { label: String },
}

impl RattuneButtonContent for SheetBarFace {
    fn render(&self, spec: &RattuneControlSpec) -> El {
        match self {
            Self::Primary { label } => controls::RattunePrimaryButtonContent {
                text: label.clone(),
                icon: None,
                size: controls::RattuneControlSize::Compact,
            }
            .render(spec),
            Self::Plain { label, active } => {
                let t = RattuneTokens::current();
                row()
                    .min_h(t.size.touch)
                    .px(t.space.sm)
                    .center_y()
                    .radius(t.comp.button_radius)
                    .child(
                        text(label.clone())
                            .font(t.text.label)
                            .color(if *active {
                                t.color.accent
                            } else {
                                t.color.muted
                            })
                            .a11y_hidden(),
                    )
            }
        }
    }
}

fn start_form_fields(t: &RattuneTokens, state: &State) -> El {
    let mut fields = col()
        .w_full()
        .gap(t.space.md)
        .child(top_row(t, state))
        .child(stage_list(t, state));
    if !state.form.reuse_notice.is_empty() {
        fields = fields.child(group_note(t, state.form.reuse_notice.clone()));
    }
    fields
}

/// 抽屉顶部：RUN_ID 与参数预设，各占一行；阶段列表里只放阶段自己的开关与参数。
fn top_row(t: &RattuneTokens, state: &State) -> El {
    with_help(
        t,
        col()
            .w_full()
            .gap(t.space.md)
            .child(field_row(
                "RUN_ID",
                controls::text_field(
                    &state.form.run_id,
                    "RUN_ID（留空自动生成）",
                    "RUN_ID",
                    controls::RattuneControlSize::Compact,
                    |host: &mut RattuneAppHost<State>| &mut host.state.form.run_id,
                ),
            ))
            .child(field_row(
                "参数预设",
                row()
                    .gap(t.space.sm)
                    .child(controls::chip(
                        "默认",
                        false,
                        false,
                        |host: &mut RattuneAppHost<State>| {
                            host.state.apply_preset(TrainPreset::Default)
                        },
                    ))
                    .child(controls::chip(
                        "快速诊断",
                        false,
                        false,
                        |host: &mut RattuneAppHost<State>| {
                            host.state.apply_preset(TrainPreset::Smoke)
                        },
                    )),
            )),
        "RUN_ID 留空按时间自动生成；默认=完整生产参数，快速诊断=最小参数跑完整链，只验证流程与塌缩。",
        state.form.help_open,
    )
}

/// 参数项一行一个：标签在左，控件占满剩余整行。
fn field_row(label: &str, control: El) -> El {
    feedback::form_row(label, control)
}

// ── 阶段卡片 ──────────────────────────────────────────────────────────────

fn stage_list(t: &RattuneTokens, state: &State) -> El {
    col().w_full().gap(t.space.sm).children(
        STAGE_OPTIONS
            .iter()
            .enumerate()
            .map(|(index, option)| stage_card(t, state, index, option)),
    )
}

/// 单阶段卡片：开关决定本次是否执行；执行时编辑参数，不执行时选旧数据。
fn stage_card(t: &RattuneTokens, state: &State, index: usize, option: &StageOption) -> El {
    let enabled = state.form.stages[index];
    let selected = reuse_index(option.key)
        .map(|reuse| state.form.reuse[reuse].path.text.trim().to_string())
        .filter(|path| !path.is_empty());
    let status = if enabled {
        "本次执行"
    } else if selected.is_some() {
        "复用旧数据"
    } else {
        "跳过"
    };
    let key = option.key;
    let mut card = container::card().key(format!("stage-{key}")).child(
        row()
            .w_full()
            .center_y()
            .gap(t.space.sm)
            .child(controls::toggle(
                option.label,
                enabled,
                controls::RattuneControlSize::Compact,
                move |host: &mut RattuneAppHost<State>| host.state.set_stage(key, !enabled),
            ))
            .child(col().grow(1.0))
            .child(text(status).font(t.text.label).color(if enabled {
                t.color.accent
            } else {
                t.color.muted
            })),
    );
    if enabled {
        card = card.child(stage_param_area(t, state, option.key));
    } else if let Some(reuse) = reuse_index(option.key) {
        card = card.child(old_data_row(t, state, option, reuse));
    }
    card
}

/// 阶段参数区：每个参数一行，标签在上、控件整行，不并排。
fn stage_param_area(t: &RattuneTokens, state: &State, key: &str) -> El {
    let fields = stage_fields(key);
    let mut column = col().w_full().gap(t.space.sm);
    if fields.is_empty() {
        return column.child(text("本阶段无参数").font(t.text.label).color(t.color.muted));
    }
    for field in fields {
        column = column.child(match field {
            StageField::Number(param) => param_text(t, state, *param),
            StageField::Chips(kind) => chip_row(t, state, *kind),
        });
    }
    column
}

/// 旧数据候选：只能从服务端维护的列表里选，不能手填路径。
fn old_data_row(t: &RattuneTokens, state: &State, option: &StageOption, reuse: usize) -> El {
    let current = state.form.reuse[reuse].path.text.trim().to_string();
    let key = option.key;
    let mut chips = row().gap(t.space.sm).scroll_x().child(controls::chip(
        "不共用",
        current.is_empty(),
        false,
        move |host: &mut RattuneAppHost<State>| host.state.select_reuse(key, None),
    ));
    match state
        .reuse_options
        .iter()
        .find(|stage| stage.stage == option.key)
    {
        Some(stage) if !stage.options.is_empty() => {
            for candidate in &stage.options {
                let active = current == candidate.path;
                let path = candidate.path.clone();
                let key = option.key;
                chips = chips.child(controls::chip(
                    format!(
                        "{} · {}",
                        candidate.run_id,
                        short_date(&candidate.created_at)
                    ),
                    active,
                    false,
                    move |host: &mut RattuneAppHost<State>| {
                        host.state.select_reuse(key, Some(path.clone()))
                    },
                ));
            }
        }
        _ => {
            chips = chips.child(
                text("暂无可用旧数据")
                    .font(t.text.label)
                    .color(t.color.muted),
            );
        }
    }
    row()
        .w_full()
        .center_y()
        .gap(t.space.md)
        .child(
            col()
                .w(t.comp.form_label_w)
                .child(text("旧数据").font(t.text.label).color(t.color.muted)),
        )
        .child(col().grow(1.0).min_w(0.0).child(chips))
}

/// `2026-12-11 10:00:00` → `12-11`；格式不符时原样返回。
fn short_date(created_at: &str) -> String {
    created_at
        .get(5..10)
        .map(str::to_string)
        .unwrap_or_else(|| created_at.to_string())
}

// ── 阶段参数表 ────────────────────────────────────────────────────────────

/// 阶段内可编辑的数字参数；同一个值只存一份，多个阶段共用。
#[derive(Clone, Copy)]
enum Param {
    Games,
    Seed,
    DemoEpisodes,
    DemoShardEpisodes,
    BehaviorCloningEpochs,
    Episodes,
    FullGameEpisodes,
    BatchEpisodes,
    RecruitEvalSeeds,
    Seeds,
    Anchors,
    SnapshotEvalSeeds,
}

impl Param {
    fn label(self) -> &'static str {
        match self {
            Self::Games => "棋盘对局数",
            Self::Seed => "种子",
            Self::DemoEpisodes => "教师演示局数",
            Self::DemoShardEpisodes => "演示分片局数",
            Self::BehaviorCloningEpochs => "行为克隆轮数",
            Self::Episodes => "单座位构筑局数",
            Self::FullGameEpisodes => "完整对局局数",
            Self::BatchEpisodes => "每批局数",
            Self::RecruitEvalSeeds => "构筑评测种子",
            Self::Seeds => "最终评测种子",
            Self::Anchors => "锚点（逗号分隔）",
            Self::SnapshotEvalSeeds => "快照评测种子",
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            Self::Games => "8000",
            Self::Seed => "0",
            Self::DemoEpisodes => "1000",
            Self::DemoShardEpisodes => "250",
            Self::BehaviorCloningEpochs => "20",
            Self::Episodes => "5000",
            Self::FullGameEpisodes => "3000",
            Self::BatchEpisodes => "8",
            Self::RecruitEvalSeeds => "200",
            Self::Seeds => "2000",
            Self::Anchors => "heuristic,weak",
            Self::SnapshotEvalSeeds => "300",
        }
    }

    fn help(self) -> &'static str {
        match self {
            Self::Games => "生成棋盘强弱样本对的自博弈局数；默认 8000。",
            Self::Seed => {
                "全局随机种子，影响数据生成、训练采样与评测的可复现性；各阶段共用同一值。"
            }
            Self::DemoEpisodes => "启发式教师完整对局的演示局数；默认 1000。",
            Self::DemoShardEpisodes => "教师演示按该局数分片写出 demos-<n>.bin；默认每片 250 局。",
            Self::BehaviorCloningEpochs => "行为克隆 epoch 上限，验证集早停可提前结束；默认 20。",
            Self::Episodes => "单座位招募/构筑阶段的 PPO 对局数；默认 5000。",
            Self::FullGameEpisodes => "八人完整对局 PPO 的自博弈局数；默认 3000。",
            Self::BatchEpisodes => {
                "每次 PPO 更新采集的对局批大小，单座位构筑与完整对局共用；默认 8。"
            }
            Self::RecruitEvalSeeds => "单座位构筑阶段内评测的种子数；默认 200。",
            Self::Seeds => "最终验收评测的种子数；默认 2000。",
            Self::Anchors => {
                "最终评测的对手锚点，支持 heuristic、weak 或 weights:<权重路径>；默认 heuristic,weak。"
            }
            Self::SnapshotEvalSeeds => "快照评选时的启发式评测种子数；默认 300。",
        }
    }

    fn edit(self, form: &crate::state::Form) -> &crate::rune::TextEdit {
        match self {
            Self::Games => &form.games,
            Self::Seed => &form.seed,
            Self::DemoEpisodes => &form.demo_episodes,
            Self::DemoShardEpisodes => &form.demo_shard_episodes,
            Self::BehaviorCloningEpochs => &form.behavior_cloning_epochs,
            Self::Episodes => &form.episodes,
            Self::FullGameEpisodes => &form.full_game_episodes,
            Self::BatchEpisodes => &form.batch_episodes,
            Self::RecruitEvalSeeds => &form.recruit_eval_seeds,
            Self::Seeds => &form.seeds,
            Self::Anchors => &form.anchors,
            Self::SnapshotEvalSeeds => &form.snapshot_eval_seeds,
        }
    }

    fn edit_mut(self, form: &mut crate::state::Form) -> &mut crate::rune::TextEdit {
        match self {
            Self::Games => &mut form.games,
            Self::Seed => &mut form.seed,
            Self::DemoEpisodes => &mut form.demo_episodes,
            Self::DemoShardEpisodes => &mut form.demo_shard_episodes,
            Self::BehaviorCloningEpochs => &mut form.behavior_cloning_epochs,
            Self::Episodes => &mut form.episodes,
            Self::FullGameEpisodes => &mut form.full_game_episodes,
            Self::BatchEpisodes => &mut form.batch_episodes,
            Self::RecruitEvalSeeds => &mut form.recruit_eval_seeds,
            Self::Seeds => &mut form.seeds,
            Self::Anchors => &mut form.anchors,
            Self::SnapshotEvalSeeds => &mut form.snapshot_eval_seeds,
        }
    }
}

/// 阶段内的选择参数。
#[derive(Clone, Copy)]
enum ChipKind {
    Ablate,
    Shaping,
    Resume,
}

#[derive(Clone, Copy)]
enum StageField {
    Number(Param),
    Chips(ChipKind),
}

/// 阶段用到的参数；顺序即卡片内的展示顺序。
fn stage_fields(key: &str) -> &'static [StageField] {
    match key {
        "board-pairs" => &[
            StageField::Number(Param::Games),
            StageField::Number(Param::Seed),
            StageField::Chips(ChipKind::Ablate),
        ],
        "board-value" => &[StageField::Number(Param::Seed)],
        "teacher-demos" => &[
            StageField::Number(Param::DemoEpisodes),
            StageField::Number(Param::DemoShardEpisodes),
            StageField::Number(Param::Seed),
            StageField::Chips(ChipKind::Ablate),
        ],
        "behavior-cloning" => &[
            StageField::Number(Param::BehaviorCloningEpochs),
            StageField::Number(Param::Seed),
        ],
        "recruit" => &[
            StageField::Number(Param::Episodes),
            StageField::Number(Param::BatchEpisodes),
            StageField::Number(Param::RecruitEvalSeeds),
            StageField::Number(Param::Seed),
            StageField::Chips(ChipKind::Ablate),
            StageField::Chips(ChipKind::Resume),
        ],
        "full-game" => &[
            StageField::Number(Param::FullGameEpisodes),
            StageField::Number(Param::BatchEpisodes),
            StageField::Number(Param::Seed),
            StageField::Chips(ChipKind::Shaping),
            StageField::Chips(ChipKind::Ablate),
            StageField::Chips(ChipKind::Resume),
        ],
        "snapshot-eval" => &[
            StageField::Number(Param::SnapshotEvalSeeds),
            StageField::Chips(ChipKind::Ablate),
        ],
        "eval" => &[
            StageField::Number(Param::Seeds),
            StageField::Number(Param::Anchors),
            StageField::Chips(ChipKind::Ablate),
        ],
        _ => &[],
    }
}

fn param_text(t: &RattuneTokens, state: &State, param: Param) -> El {
    with_help(
        t,
        field_row(
            param.label(),
            controls::text_field(
                param.edit(&state.form),
                param.label(),
                param.placeholder(),
                controls::RattuneControlSize::Compact,
                move |host: &mut RattuneAppHost<State>| param.edit_mut(&mut host.state.form),
            ),
        ),
        param.help(),
        state.form.help_open,
    )
}

fn chip_row(t: &RattuneTokens, state: &State, kind: ChipKind) -> El {
    match kind {
        ChipKind::Shaping => with_help(
            t,
            field_row("势函数（shaping）", shaping_chips(t, state)),
            shaping_help(state),
            state.form.help_open,
        ),
        ChipKind::Ablate => with_help(
            t,
            field_row("特征消融", ablate_chips(t, state)),
            "开启后把新增特征整组置零，贯穿数据、演示、训练与评测；各阶段共用同一开关。",
            state.form.help_open,
        ),
        ChipKind::Resume => with_help(
            t,
            field_row("续跑模式", resume_chips(t, state)),
            "重跑本阶段=清空该阶段目录从阶段起点重跑；阶段内续训=保留目录并从检查点补齐剩余局数。",
            state.form.help_open,
        ),
    }
}

fn shaping_help(state: &State) -> String {
    format!(
        "完整对局 PPO 势函数塑形口径（--shaping {}）：{}",
        state.form.shaping.as_str(),
        state.form.shaping.description()
    )
}

fn shaping_chips(t: &RattuneTokens, state: &State) -> El {
    row()
        .gap(t.space.sm)
        .children(ShapingMode::ALL.into_iter().map(|mode| {
            controls::chip(
                mode.label(),
                state.form.shaping == mode,
                false,
                move |host: &mut RattuneAppHost<State>| host.state.form.shaping = mode,
            )
        }))
}

fn ablate_chips(t: &RattuneTokens, state: &State) -> El {
    row()
        .gap(t.space.sm)
        .children(
            [(false, "关"), (true, "开")]
                .into_iter()
                .map(|(value, label)| {
                    controls::chip(
                        label,
                        state.form.ablate_features == value,
                        false,
                        move |host: &mut RattuneAppHost<State>| {
                            host.state.form.ablate_features = value
                        },
                    )
                }),
        )
}

fn resume_chips(t: &RattuneTokens, state: &State) -> El {
    row()
        .gap(t.space.sm)
        .children(ResumeMode::ALL.into_iter().map(|mode| {
            controls::chip(
                mode.label(),
                state.form.resume_mode == mode,
                false,
                move |host: &mut RattuneAppHost<State>| host.state.form.resume_mode = mode,
            )
        }))
}

/// 参数项下方的说明，与控件列对齐；默认收起，由标题栏的「参数说明」开关控制。
fn with_help(t: &RattuneTokens, content: El, help: impl Into<String>, show: bool) -> El {
    if !show {
        return content;
    }
    col().w_full().gap(2.0).child(content).child(
        row()
            .w_full()
            .gap(t.space.md)
            .child(col().w(t.comp.form_label_w))
            .child(
                text(help.into())
                    .font(t.text.label)
                    .color(t.color.muted)
                    .grow(1.0),
            ),
    )
}

/// 分组说明：抽屉内的状态提示一行。
fn group_note(t: &RattuneTokens, note: impl Into<String>) -> El {
    text(note.into()).font(t.text.label).color(t.color.muted)
}

// ── run 详情 ──────────────────────────────────────────────────────────────

fn detail_page(t: &RattuneTokens, state: &State) -> El {
    let Some(detail) = &state.detail else {
        return feedback::empty_state("训练详情加载中…");
    };
    let run = &detail["run"];
    let process = &detail["process"];
    let page = col().w_full().gap(t.space.lg);
    // 字段行本身是满宽行，并排时用自适应网格换行；普通行不收缩，内容会把页面撑出窗口。
    let info = row()
        .w_full()
        .auto_fit_columns(220.0)
        .gap(t.space.md)
        .child(feedback::field_row(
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
            "当前阶段",
            &run.get("current_stage")
                .and_then(Value::as_str)
                .map(stage_label)
                .unwrap_or_else(|| "-".to_string()),
        ))
        .child(feedback::field_row(
            "PID",
            &process
                .get("pid")
                .and_then(Value::as_u64)
                .map(|pid| pid.to_string())
                .unwrap_or_else(|| "-".to_string()),
        ))
        .child(feedback::field_row(
            "CPU",
            &process
                .get("cpu_percent")
                .and_then(Value::as_f64)
                .map(|value| format!("{value:.1}%"))
                .unwrap_or_else(|| "-".to_string()),
        ))
        .child(feedback::field_row(
            "内存",
            &process
                .get("rss_bytes")
                .and_then(Value::as_u64)
                .map(format_bytes)
                .unwrap_or_else(|| "-".to_string()),
        ))
        .child(feedback::field_row(
            "已用时长",
            process
                .get("elapsed")
                .and_then(Value::as_str)
                .unwrap_or("-"),
        ))
        .child(feedback::field_row(
            "默认续跑",
            detail
                .get("meta")
                .and_then(|meta| meta.get("params"))
                .and_then(|params| params.get("resume_mode"))
                .and_then(Value::as_str)
                .map(resume_mode_label)
                .unwrap_or("-"),
        ));
    let params = detail
        .get("meta")
        .and_then(|meta| meta.get("params"))
        .unwrap_or(&Value::Null);
    let stage_rows: Vec<Vec<String>> = detail["stages"]
        .as_array()
        .map(|stages| {
            stages
                .iter()
                .map(|stage| {
                    let key = stage.get("stage").and_then(Value::as_str).unwrap_or("");
                    let status = stage.get("status").and_then(Value::as_str).unwrap_or("");
                    vec![
                        stage_label(key),
                        stage_status_label(status),
                        // 跳过的阶段没有执行，不展示参数，避免与复用来源混淆。
                        if status == "skipped" {
                            "-".to_string()
                        } else {
                            stage_params(params, key)
                        },
                        stage
                            .get("note")
                            .and_then(Value::as_str)
                            .unwrap_or("-")
                            .to_string(),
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
    let stages = data::table_scroll_x(
        &[
            RattuneColumn::new("阶段", 1.4).min_width(120.0),
            RattuneColumn::new("状态", 0.8).min_width(72.0),
            RattuneColumn::new("参数", 2.4).min_width(200.0),
            RattuneColumn::new("备注", 2.0).min_width(160.0),
            RattuneColumn::new("开始", 1.4).min_width(150.0),
            RattuneColumn::new("结束", 1.4).min_width(150.0),
        ],
        &stage_rows,
        "暂无阶段记录",
    );
    page.child(info)
        .child(feedback::section_title("阶段时间线"))
        .child(stages)
        .child(feedback::section_title("日志尾部"))
        .child(data::log_panel(&state.log, "暂无日志", 320.0))
}

/// 阶段实际使用的训练参数；名称为训练命令的参数名，缺失时为 `-`。
///
/// `params` 是全 run 一份的 `run-meta.params`；这里按阶段取该阶段命令真正读取的
/// 字段，与 `admin-server` 的阶段参数拼装保持一致。
fn stage_params(params: &Value, stage: &str) -> String {
    if !params.is_object() {
        return "-".to_string();
    }
    let number = |key: &str| {
        params
            .get(key)
            .and_then(Value::as_u64)
            .map(|value| value.to_string())
            .unwrap_or_else(|| "-".to_string())
    };
    let text = |key: &str| {
        params
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("-")
            .to_string()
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
    let parts: Vec<String> = match stage {
        "board-pairs" => vec![
            format!("games={}", number("games")),
            format!("seed={}", number("seed")),
        ],
        "board-value" => vec![format!("seed={}", number("seed"))],
        "teacher-demos" => vec![
            format!("episodes={}", number("demo_episodes")),
            format!("shard={}", number("demo_shard_episodes")),
            format!("seed={}", number("seed")),
        ],
        "behavior-cloning" => vec![
            format!("epochs={}", number("behavior_cloning_epochs")),
            format!("seed={}", number("seed")),
        ],
        "recruit" => vec![
            format!("episodes={}", number("episodes")),
            format!("batch={}", number("batch_episodes")),
            format!("eval_seeds={}", number("recruit_eval_seeds")),
            format!("seed={}", number("seed")),
        ],
        "full-game" => vec![
            format!("episodes={}", number("full_game_episodes")),
            format!("batch={}", number("batch_episodes")),
            format!("shaping={}", text("shaping")),
            format!("seed={}", number("seed")),
        ],
        "snapshot-eval" => vec![
            format!("seeds={}", number("snapshot_eval_seeds")),
            "anchor=heuristic".to_string(),
        ],
        "eval" => vec![
            format!("seeds={}", number("seeds")),
            format!("anchors={anchors}"),
        ],
        _ => Vec::new(),
    };
    if parts.is_empty() {
        return "-".to_string();
    }
    let summary = parts.join(" · ");
    // 特征消融是命令级开关，只加在参数拼装里带 `--ablate-features` 的阶段。
    let ablated = matches!(
        stage,
        "board-pairs" | "teacher-demos" | "recruit" | "full-game" | "eval" | "snapshot-eval"
    ) && params
        .get("ablate_features")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if ablated {
        format!("{summary} · ablate=on")
    } else {
        summary
    }
}

// ── 报告 ──────────────────────────────────────────────────────────────────

fn report_page(t: &RattuneTokens, state: &State) -> El {
    let Some(report) = &state.report else {
        return feedback::empty_state(if state.error.is_some() {
            "报告加载失败"
        } else {
            "报告加载中…"
        });
    };
    let mut page = col().w_full().gap(t.space.lg);
    let source_row = row()
        .w_full()
        .gap(t.space.sm)
        .center_y()
        .child(text("数据源").font(t.text.label).color(t.color.muted))
        .child(col().grow(1.0))
        .child(controls::chip(
            "训练明细",
            state.source == Source::Train,
            false,
            |host: &mut RattuneAppHost<State>| {
                host.state.set_source(Source::Train);
            },
        ))
        .child(controls::chip(
            "评测明细",
            state.source == Source::Eval,
            false,
            |host: &mut RattuneAppHost<State>| {
                host.state.set_source(Source::Eval);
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
                    label,
                    state.role.as_deref() == role,
                    false,
                    move |host: &mut RattuneAppHost<State>| {
                        host.state.set_role(value.clone());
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

fn resume_mode_label(value: &str) -> &str {
    match value {
        "restart-stage" => "重跑本阶段",
        "continue-stage" => "阶段内续训",
        other => other,
    }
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
    fn stage_params_list_command_arguments() {
        let params = serde_json::json!({
            "games": 8000, "seed": 3, "demo_episodes": 1000, "demo_shard_episodes": 250,
            "behavior_cloning_epochs": 20, "episodes": 5000, "full_game_episodes": 3000,
            "batch_episodes": 8, "recruit_eval_seeds": 200, "seeds": 2000,
            "snapshot_eval_seeds": 300, "anchors": ["heuristic", "weak"],
            "shaping": "enhanced", "ablate_features": true
        });
        assert_eq!(
            stage_params(&params, "board-pairs"),
            "games=8000 · seed=3 · ablate=on"
        );
        assert_eq!(
            stage_params(&params, "full-game"),
            "episodes=3000 · batch=8 · shaping=enhanced · seed=3 · ablate=on"
        );
        assert_eq!(
            stage_params(&params, "eval"),
            "seeds=2000 · anchors=heuristic,weak · ablate=on"
        );
        assert_eq!(stage_params(&params, "report"), "-");
        assert_eq!(stage_params(&serde_json::Value::Null, "recruit"), "-");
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
    use crate::rune::{Env, Runtime};
    use crate::state::{Page, ReuseOption, StageReuseOptions, State};
    use rattune_app::{RattuneAppHost, RattuneMemoryStore};

    fn host(state: State) -> RattuneAppHost<State> {
        let mut host = RattuneAppHost::with_state(state, Box::new(RattuneMemoryStore::new()));
        host.shell.finish_launching();
        host
    }

    fn runtime_with_width(state: State, width: f32) -> Runtime<RattuneAppHost<State>> {
        Runtime::new(
            host(state),
            crate::view::view,
            (width, 820.0),
            Env::new(true, 1.0),
        )
    }

    fn runtime(state: State) -> Runtime<RattuneAppHost<State>> {
        runtime_with_width(state, 1180.0)
    }

    fn render(state: State) {
        let mut runtime = runtime(state);
        runtime.frame(0.0);
        runtime.frame(1.0 / 60.0);
    }

    #[test]
    fn empty_state_renders() {
        render(State::default());
    }

    /// 运行中的详情页数据：字段齐全，供渲染与宽度检查使用。
    fn running_detail_state() -> State {
        let mut state = State {
            selected: Some("s15".to_string()),
            log: "[stage] 八人完整对局 开始".to_string(),
            run_tab: RunTab::Detail,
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
            "meta": {"params": {"resume_mode": "continue"}},
            "metrics": {"series": [], "anchors": []}
            })),
            ..Default::default()
        };
        state.router.push(Page::Record);
        state
    }

    #[test]
    fn running_detail_renders() {
        render(running_detail_state());
    }

    #[test]
    fn detail_page_fits_window_width() {
        for width in [1180.0, 900.0, 390.0] {
            let mut runtime = runtime_with_width(running_detail_state(), width);
            runtime.frame(0.0);
            runtime.frame(1.0 / 60.0);
            // 表格内容按最小列宽横向滚动，超出视口是预期；控件与标题必须留在窗口内。
            let overflowing: Vec<String> = runtime
                .elements()
                .into_iter()
                .filter(|element| {
                    matches!(
                        element.role,
                        "button" | "tab" | "textbox" | "tablist" | "heading"
                    )
                })
                .filter(|element| element.rect[0] + element.rect[2] > width + 0.5)
                .map(|element| {
                    format!(
                        "role={} label={:?} rect={:?}",
                        element.role, element.label, element.rect
                    )
                })
                .collect();
            assert!(
                overflowing.is_empty(),
                "窗口宽 {width} 时控件横向溢出：{overflowing:#?}"
            );
        }
    }

    #[test]
    fn completed_report_renders() {
        let mut state = State {
            selected: Some("s15".to_string()),
            run_tab: RunTab::Report,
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
        state.router.push(Page::Record);
        render(state);
    }

    #[test]
    fn failed_run_without_report_renders() {
        let mut state = State {
            selected: Some("bad".to_string()),
            run_tab: RunTab::Report,
            error: Some("连接失败".to_string()),
            ..Default::default()
        };
        state.router.push(Page::Record);
        render(state);
    }

    #[test]
    fn list_with_start_sheet_renders() {
        let state = State {
            start_sheet: true,
            ..Default::default()
        };
        render(state);
    }

    #[test]
    fn start_sheet_header_centers_title_between_actions() {
        let width = 1180.0;
        let mut runtime = runtime(State {
            start_sheet: true,
            ..Default::default()
        });
        runtime.frame(0.0);
        // 列表页还有打开抽屉的「启动训练」按钮，标题栏内的控件按抽屉层限定。
        let cancel = runtime
            .find_by_role_in("start-sheet", "button", "取消")
            .expect("取消按钮")
            .rect;
        let title = runtime
            .find_by_role_in("start-sheet", "heading", "启动训练")
            .expect("居中标题")
            .rect;
        let help = runtime
            .find_by_role_in("start-sheet", "button", "参数说明")
            .expect("参数说明入口")
            .rect;
        let start = runtime
            .find_by_role_in("start-sheet", "button", "启动训练")
            .expect("启动训练按钮")
            .rect;
        assert!(
            cancel[0] + cancel[2] <= title[0],
            "取消应在标题左侧：取消 {cancel:?} 标题 {title:?}"
        );
        assert!(
            title[0] + title[2] <= help[0],
            "标题应在右侧入口左侧：标题 {title:?} 参数说明 {help:?}"
        );
        assert!(
            help[0] + help[2] <= start[0],
            "参数说明应在启动训练左侧：参数说明 {help:?} 启动训练 {start:?}"
        );
        let left_gap = title[0];
        let right_gap = width - (title[0] + title[2]);
        assert!(
            (left_gap - right_gap).abs() < 40.0,
            "标题未居中：左留白 {left_gap} 右留白 {right_gap}"
        );
    }

    #[test]
    fn start_button_opens_and_cancels_sheet() {
        let mut runtime = runtime(State::default());
        runtime.frame(0.0);
        runtime.click("start-run");
        assert!(runtime.state.state.start_sheet);
        let field = runtime
            .find_by_role("textbox", "RUN_ID（留空自动生成）")
            .expect("抽屉表单字段可见");
        assert!(
            field.rect[3] > 0.0,
            "抽屉表单字段高度为 0：{:?}",
            field.rect
        );
        let dialog = runtime
            .elements()
            .into_iter()
            .find(|element| element.role == "dialog")
            .expect("抽屉为对话层");
        assert!(
            dialog.rect[1] + dialog.rect[3] > 700.0,
            "抽屉未贴在窗口底部：{:?}",
            dialog.rect
        );
        assert!(
            dialog.rect[3] > 400.0,
            "抽屉表单区高度不足：{:?}",
            dialog.rect
        );
        runtime.click_by_role("button", "取消");
        assert!(!runtime.state.state.start_sheet);
    }

    #[test]
    fn start_sheet_fits_narrow_width() {
        for width in [1180.0, 900.0, 390.0] {
            let state = State {
                start_sheet: true,
                ..Default::default()
            };
            let mut runtime = runtime_with_width(state, width);
            runtime.frame(0.0);
            runtime.frame(1.0 / 60.0);
            let overflowing: Vec<String> = runtime
                .elements()
                .into_iter()
                .filter(|element| {
                    matches!(
                        element.role,
                        "button" | "checkbox" | "switch" | "textbox" | "heading"
                    )
                })
                .filter(|element| element.rect[0] + element.rect[2] > width + 0.5)
                .map(|element| {
                    format!(
                        "role={} label={:?} rect={:?}",
                        element.role, element.label, element.rect
                    )
                })
                .collect();
            assert!(
                overflowing.is_empty(),
                "窗口宽 {width} 时启动抽屉控件横向溢出：{overflowing:#?}"
            );
        }
    }

    #[test]
    fn start_sheet_toggles_stage_selection() {
        let mut runtime = runtime(State::default());
        runtime.frame(0.0);
        runtime.click("start-run");
        runtime.frame(0.0);
        assert!(runtime.state.state.stage_selected("board-value"));
        runtime.click_by_role("switch", "棋盘估值");
        runtime.frame(0.0);
        assert!(!runtime.state.state.stage_selected("board-value"));
        runtime.click_by_role("switch", "棋盘估值");
        runtime.frame(0.0);
        assert!(runtime.state.state.stage_selected("board-value"));
    }

    #[test]
    fn start_sheet_stage_card_switches_between_params_and_old_data() {
        let mut runtime = runtime(State {
            start_sheet: true,
            ..Default::default()
        });
        runtime.frame(0.0);
        // 启用时只有参数，没有旧数据行；停用后反过来。
        assert!(runtime.find_by_role("textbox", "棋盘对局数").is_ok());
        assert!(runtime.find_by_role("button", "不共用").is_err());
        runtime.click_by_role("switch", "棋盘对");
        runtime.frame(0.0);
        assert!(!runtime.state.state.stage_selected("board-pairs"));
        assert!(runtime.find_by_role("textbox", "棋盘对局数").is_err());
        assert!(runtime.find_by_role("button", "不共用").is_ok());
        runtime.click_by_role("switch", "棋盘对");
        runtime.frame(0.0);
        assert!(runtime.find_by_role("textbox", "棋盘对局数").is_ok());
        assert!(runtime.find_by_role("button", "不共用").is_err());
    }

    #[test]
    fn start_sheet_fields_are_one_per_row_with_label_first() {
        let mut runtime = runtime(State {
            start_sheet: true,
            ..Default::default()
        });
        runtime.frame(0.0);
        // 同一阶段的两个参数各占一行，不并排。
        let games = runtime
            .find_by_role_in("stage-board-pairs", "textbox", "棋盘对局数")
            .expect("棋盘对局数字段")
            .rect;
        let seed = runtime
            .find_by_role_in("stage-board-pairs", "textbox", "种子")
            .expect("种子字段")
            .rect;
        assert!(
            seed[1] >= games[1] + games[3],
            "同一阶段参数应各占一行：棋盘对局数 {games:?} 种子 {seed:?}"
        );
        // 标签在左、控件占满剩余整行：控件左缘位于标签列之后，右缘贴到行尾。
        let row = runtime
            .find_by_role_in("stage-board-pairs", "group", "棋盘对局数")
            .expect("参数行")
            .rect;
        assert!(
            games[0] > row[0] + 20.0,
            "控件应在标签右侧：行 {row:?} 控件 {games:?}"
        );
        assert!(
            games[0] + games[2] >= row[0] + row[2] - 1.0,
            "控件应占满剩余宽度：行 {row:?} 控件 {games:?}"
        );
    }

    #[test]
    fn start_sheet_selects_old_data_from_options() {
        let mut state = State {
            start_sheet: true,
            ..Default::default()
        };
        state.reuse_options = vec![StageReuseOptions {
            stage: "board-pairs".to_string(),
            options: vec![ReuseOption {
                run_id: "s15".to_string(),
                created_at: "2026-12-11 10:00:00".to_string(),
                path: "/old/pairs.jsonl".to_string(),
            }],
        }];
        let mut runtime = runtime(state);
        runtime.frame(0.0);
        // 候选只在不启用时出现。
        assert!(runtime.find_by_role("button", "s15 · 12-11").is_err());
        runtime.click_by_role("switch", "棋盘对");
        runtime.frame(0.0);
        runtime.click_by_role("button", "s15 · 12-11");
        runtime.frame(0.0);
        assert!(!runtime.state.state.stage_selected("board-pairs"));
        assert_eq!(
            runtime.state.state.form.reuse[0].path.text,
            "/old/pairs.jsonl"
        );
        assert_eq!(
            runtime.state.state.form_body()["reuse"]["board_pairs"],
            "/old/pairs.jsonl"
        );
    }

    #[test]
    fn record_row_opens_detail_and_report_tabs() {
        let state = State {
            connected: true,
            runs: vec![serde_json::json!({
                "run_id": "s15",
                "status": "completed",
                "current_stage": "report",
                "progress": {"done": 10, "total": 10},
                "started_at": "2026-12-11 10:00:00",
                "elapsed_seconds": 3600
            })],
            ..Default::default()
        };
        let mut runtime = runtime(state);
        runtime.frame(0.0);
        runtime.click("run-s15");
        assert_eq!(runtime.state.state.train_page(), TrainPage::Record);
        assert_eq!(runtime.state.state.run_tab, RunTab::Detail);
        runtime.click_by_role("tab", "报告");
        assert_eq!(runtime.state.state.run_tab, RunTab::Report);
        runtime.click("run-back");
        assert_eq!(runtime.state.state.train_page(), TrainPage::List);
    }
}
