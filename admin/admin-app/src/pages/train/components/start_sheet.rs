//! 启动训练底部抽屉：标题栏、RUN_ID 与预设、阶段卡片与参数区。
//!
//! 只读训练页状态并派发 Action，不做副作用。

use crate::rattune_rune::{El, text};
use crate::rattune_ui::controls::{
    RattuneButtonContent, RattuneButtonSpec, RattuneControlSize, RattunePrimaryButtonContent,
};
use crate::rattune_ui::feedback;
use crate::rattune_ui::interactive::RattuneControlSpec;
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::typography::{self, RattuneTextOptions, RattuneTextRole};
use crate::rattune_ui::{RattuneTokens, container, controls, layout, navigation};
use rattune_app::RattuneAppHost;

use crate::AppState;
use crate::state::ResumeMode;

use super::super::data::{
    Action, HeroMode, Param, RewardShapeMode, STAGE_OPTIONS, ShapingMode, StageOption, TrainPreset,
    dispatch, reuse_index,
};

/// 抽屉标题栏的固定文案；也用于在标题栏入口里挑选外观。
const SHEET_TITLE: &str = "启动训练";
const SHEET_HELP: &str = "参数说明";

/// 启动训练抽屉：遮罩上点击关闭，抽屉内容吸收空白区按压。
///
/// 紧凑屏贴底占满宽度；宽屏居中并限制最大宽度。标题栏沿用 Rattune 顶部导航栏：
/// 左侧取消、标题居中、右侧参数说明与启动训练。
pub fn start_sheet(
    state: &AppState,
    t: &RattuneTokens,
    form_h: f32,
    compact: bool,
    width: f32,
) -> El {
    let mut content = vstack().gap(t.space.md).child(sheet_bar(state));
    content = if compact {
        content.w_full()
    } else {
        content.w(width)
    };
    // 操作失败时抽屉保持打开，错误必须显示在抽屉内；列表页的提示会被遮罩盖住。
    if let Some(error) = state.error() {
        content = content.child(vstack().w_full().px(t.space.md).child(container::banner(
            error.to_string(),
            container::RattuneBannerTone::Warning,
        )));
    }
    let content = content.child(
        // layout::scroll() 自带 grow(1.0)，会把 flex-basis 设为 0；抽屉内容列是
        // 自动高度，必须显式给 flex-basis，否则表单区塌成 0 高度。
        layout::scroll()
            .h(form_h)
            .flex_basis(form_h)
            .child(start_form_fields(t, state)),
    );
    let position = if compact {
        feedback::RattunePopupPosition::Bottom
    } else {
        feedback::RattunePopupPosition::Center
    };
    let popup = feedback::popup(position, SHEET_TITLE, content)
        .on_background_press(|_host: &mut RattuneAppHost<AppState>| {});
    feedback::overlay(popup)
        .key("start-sheet")
        .on_background_press(|host: &mut RattuneAppHost<AppState>| {
            dispatch(host, Action::CloseStartSheet);
        })
}

/// 抽屉标题栏：左取消、中标题、右「参数说明」与主按钮「启动训练」。
///
/// 栏内整块区域由 `custom_top_bar` 交给内容闭包；左右槽等宽以保持标题居中。
fn sheet_bar(state: &AppState) -> El {
    let help_open = state.train().form().help_open();
    navigation::custom_top_bar(move || {
        let t = RattuneTokens::current();
        hstack()
            .w_full()
            .h_full()
            .px(t.space.md)
            .gap(t.space.sm)
            .center_y()
            .role("toolbar")
            .label(SHEET_TITLE)
            .child(
                hstack()
                    .grow(1.0)
                    .min_w(0.0)
                    .h_full()
                    .center_y()
                    .justify_start()
                    .child(plain_action(
                        "取消",
                        false,
                        |host: &mut RattuneAppHost<AppState>| {
                            dispatch(host, Action::CloseStartSheet);
                        },
                    )),
            )
            .child(
                typography::text_with(
                    SHEET_TITLE,
                    RattuneTextOptions::new().role(RattuneTextRole::Title),
                )
                .max_lines(1),
            )
            .child(
                hstack()
                    .grow(1.0)
                    .min_w(0.0)
                    .h_full()
                    .center_y()
                    .justify_end()
                    .gap(t.space.xs)
                    .child(plain_action(
                        SHEET_HELP,
                        help_open,
                        |host: &mut RattuneAppHost<AppState>| {
                            dispatch(host, Action::ToggleHelp);
                        },
                    ))
                    .child(primary_action(
                        SHEET_TITLE,
                        |host: &mut RattuneAppHost<AppState>| {
                            dispatch(host, Action::StartRun);
                        },
                    )),
            )
    })
}

/// 标题栏普通文字入口：无底色描边，开启态用主色。
fn plain_action(
    label: &str,
    selected: bool,
    on_press: impl Fn(&mut RattuneAppHost<AppState>) + 'static,
) -> El {
    controls::custom_button(
        RattuneButtonSpec {
            disabled: false,
            selected,
        },
        label,
        PlainActionContent {
            label: label.to_string(),
        },
        Some(on_press),
    )
}

/// 标题栏主操作入口：主按钮外观，紧凑尺寸。
fn primary_action(label: &str, on_press: impl Fn(&mut RattuneAppHost<AppState>) + 'static) -> El {
    controls::custom_button(
        RattuneButtonSpec {
            disabled: false,
            selected: false,
        },
        label,
        RattunePrimaryButtonContent {
            text: label.to_string(),
            icon: None,
            size: RattuneControlSize::Compact,
        },
        Some(on_press),
    )
}

/// 普通文字入口外观：无底色、无描边；开启时用主色。
struct PlainActionContent {
    label: String,
}

impl RattuneButtonContent for PlainActionContent {
    fn render(&self, spec: &RattuneControlSpec) -> El {
        let t = RattuneTokens::current();
        hstack()
            .min_h(t.size.touch)
            .px(t.space.sm)
            .center_y()
            .radius(t.comp.button_radius)
            .child(
                text(self.label.clone())
                    .font(t.text.label)
                    .color(if spec.selected {
                        t.color.accent
                    } else {
                        t.color.muted
                    })
                    .a11y_hidden(),
            )
    }
}

fn start_form_fields(t: &RattuneTokens, state: &AppState) -> El {
    let mut fields = vstack()
        .w_full()
        .gap(t.space.md)
        .child(top_row(t, state))
        .child(stage_list(t, state));
    let notice = state.train().reuse_notice();
    if !notice.is_empty() {
        fields = fields.child(group_note(t, notice.to_string()));
    }
    fields
}

/// 抽屉顶部：RUN_ID 与参数预设，各占一行；阶段列表里只放阶段自己的开关与参数。
fn top_row(t: &RattuneTokens, state: &AppState) -> El {
    with_help(
        t,
        vstack()
            .w_full()
            .gap(t.space.md)
            .child(field_row(
                "RUN_ID",
                controls::text_field(
                    state.train().form().run_id(),
                    "RUN_ID（留空自动生成）",
                    "RUN_ID",
                    controls::RattuneControlSize::Compact,
                    |host: &mut RattuneAppHost<AppState>| {
                        host.state.train_mut().form_mut().run_id_mut()
                    },
                ),
            ))
            .child(field_row(
                "参数预设",
                hstack()
                    .gap(t.space.sm)
                    .child(controls::chip(
                        "默认",
                        false,
                        false,
                        |host: &mut RattuneAppHost<AppState>| {
                            dispatch(host, Action::ApplyPreset(TrainPreset::Default));
                        },
                    ))
                    .child(controls::chip(
                        "快速诊断",
                        false,
                        false,
                        |host: &mut RattuneAppHost<AppState>| {
                            dispatch(host, Action::ApplyPreset(TrainPreset::Smoke));
                        },
                    )),
            )),
        "RUN_ID 留空按时间自动生成；默认=完整生产参数，快速诊断=最小参数跑完整链，只验证流程与塌缩。",
        state.train().form().help_open(),
    )
}

/// 参数项一行一个：标签在左，控件占满剩余整行。
///
/// 控件允许收缩到标签列外的剩余宽度，避免长文本（如默认座位策略）把输入框撑出窄窗口。
fn field_row(label: &str, control: El) -> El {
    feedback::form_row(label, control.min_w(0.0))
}

// ── 阶段卡片 ──────────────────────────────────────────────────────────────

fn stage_list(t: &RattuneTokens, state: &AppState) -> El {
    vstack().w_full().gap(t.space.sm).children(
        STAGE_OPTIONS
            .iter()
            .map(|option| stage_card(t, state, option)),
    )
}

/// 单阶段卡片：开关决定本次是否执行；执行时编辑参数，不执行时选旧数据。
fn stage_card(t: &RattuneTokens, state: &AppState, option: &StageOption) -> El {
    let key = option.key();
    let enabled = state.train().stage_selected(key);
    let reused = state.train().reuse_path(key);
    let has_reuse = !reused.is_empty();
    let status = if enabled {
        "本次执行"
    } else if has_reuse {
        "复用旧数据"
    } else {
        "跳过"
    };
    let mut content = vstack().w_full().child(
        hstack()
            .w_full()
            .center_y()
            .gap(t.space.sm)
            .child(controls::toggle(
                option.label(),
                enabled,
                controls::RattuneControlSize::Compact,
                move |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SetStage(key, !enabled));
                },
            ))
            .child(vstack().grow(1.0))
            .child(text(status).font(t.text.label).color(if enabled {
                t.color.accent
            } else {
                t.color.muted
            })),
    );
    if enabled {
        content = content.child(stage_param_area(t, state, key));
    } else if reuse_index(key).is_some() {
        content = content.child(old_data_row(t, state, option));
    }
    container::card(content).key(format!("stage-{key}"))
}

/// 阶段参数区：每个参数一行，标签在上、控件整行，不并排。
fn stage_param_area(t: &RattuneTokens, state: &AppState, key: &str) -> El {
    let fields = stage_fields(key);
    let mut column = vstack().w_full().gap(t.space.sm);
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
fn old_data_row(t: &RattuneTokens, state: &AppState, option: &StageOption) -> El {
    let key = option.key();
    let current = state.train().reuse_path(key).to_string();
    let mut chips = hstack().gap(t.space.sm).scroll_x().child(controls::chip(
        "不共用",
        current.is_empty(),
        false,
        move |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::SelectReuse(key, None)),
    ));
    let options = state.train().reuse_options_for(key);
    if options.is_empty() {
        chips = chips.child(
            text("暂无可用旧数据")
                .font(t.text.label)
                .color(t.color.muted),
        );
    } else {
        for candidate in options {
            let active = current == candidate.path();
            let path = candidate.path().to_string();
            let label = format!(
                "{} · {}",
                candidate.run_id(),
                short_date(candidate.created_at())
            );
            chips = chips.child(controls::chip(
                label,
                active,
                false,
                move |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SelectReuse(key, Some(path.clone())));
                },
            ));
        }
    }
    hstack()
        .w_full()
        .center_y()
        .gap(t.space.md)
        .child(
            vstack()
                .w(t.comp.form_label_w)
                .child(text("旧数据").font(t.text.label).color(t.color.muted)),
        )
        .child(vstack().grow(1.0).min_w(0.0).child(chips))
}

/// `2026-12-11 10:00:00` → `12-11`；格式不符时原样返回。
fn short_date(created_at: &str) -> String {
    created_at
        .get(5..10)
        .map(str::to_string)
        .unwrap_or_else(|| created_at.to_string())
}

// ── 阶段参数表 ────────────────────────────────────────────────────────────

/// 阶段内的选择参数。
#[derive(Clone, Copy)]
enum ChipKind {
    Ablate,
    Shaping,
    RewardShape,
    HeroMode,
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
            StageField::Number(Param::RecruitDistribution),
            StageField::Number(Param::RecruitHoldoutPercent),
            StageField::Number(Param::RecruitSnapshotEvery),
            StageField::Number(Param::RecruitEvalEvery),
            StageField::Number(Param::RecruitSnapshotEvalSeeds),
            StageField::Number(Param::RecruitCombatSamples),
            StageField::Number(Param::Seed),
            StageField::Chips(ChipKind::RewardShape),
            StageField::Chips(ChipKind::HeroMode),
            StageField::Chips(ChipKind::Ablate),
            StageField::Chips(ChipKind::Resume),
        ],
        "full-game" => &[
            StageField::Number(Param::FullGameEpisodes),
            StageField::Number(Param::BatchEpisodes),
            StageField::Number(Param::FullGameInit),
            StageField::Number(Param::RecruitMix),
            StageField::Number(Param::Seed),
            StageField::Number(Param::SeatStrategies),
            StageField::Chips(ChipKind::Shaping),
            StageField::Number(Param::BuildGuide),
            StageField::Chips(ChipKind::Ablate),
            StageField::Chips(ChipKind::Resume),
        ],
        "eval" => &[
            StageField::Number(Param::EvalCoarseSeeds),
            StageField::Number(Param::EvalScreenSeeds),
            StageField::Number(Param::EvalTopK),
            StageField::Number(Param::Seeds),
            StageField::Number(Param::Anchors),
            StageField::Number(Param::SeatStrategies),
            StageField::Chips(ChipKind::Ablate),
        ],
        _ => &[],
    }
}

fn param_text(t: &RattuneTokens, state: &AppState, param: Param) -> El {
    with_help(
        t,
        field_row(
            param.label(),
            controls::text_field(
                state.train().form().field(param),
                param.label(),
                param.placeholder(),
                controls::RattuneControlSize::Compact,
                move |host: &mut RattuneAppHost<AppState>| {
                    host.state.train_mut().form_mut().field_mut(param)
                },
            ),
        ),
        param.help(),
        state.train().form().help_open(),
    )
}

fn chip_row(t: &RattuneTokens, state: &AppState, kind: ChipKind) -> El {
    match kind {
        ChipKind::Shaping => with_help(
            t,
            field_row("势函数（shaping）", shaping_chips(t, state)),
            shaping_help(state),
            state.train().form().help_open(),
        ),
        ChipKind::RewardShape => with_help(
            t,
            field_row("构筑奖励塑形", reward_shape_chips(t, state)),
            reward_shape_help(state),
            state.train().form().help_open(),
        ),
        ChipKind::HeroMode => with_help(
            t,
            field_row("英雄抽样", hero_mode_chips(t, state)),
            hero_mode_help(state),
            state.train().form().help_open(),
        ),
        ChipKind::Ablate => with_help(
            t,
            field_row("特征消融", ablate_chips(t, state)),
            "开启后把新增特征整组置零，贯穿数据、演示、训练与评测；各阶段共用同一开关。",
            state.train().form().help_open(),
        ),
        ChipKind::Resume => with_help(
            t,
            field_row("续跑模式", resume_chips(t, state)),
            "重跑本阶段=清空该阶段目录从阶段起点重跑；阶段内续训=保留目录并从检查点补齐剩余局数。",
            state.train().form().help_open(),
        ),
    }
}

fn shaping_help(state: &AppState) -> String {
    let form = state.train().form();
    let selected = form.shapings();
    let detail = ShapingMode::ALL
        .into_iter()
        .map(|mode| {
            let mark = if selected.contains(&mode) {
                "✓"
            } else {
                "✗"
            };
            format!("{mark} {}：{}", mode.label(), mode.description())
        })
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "完整对局 PPO 势函数（--shaping {}）：选中几种就开几个 current 座位，各用一个；至少选一种。{detail}",
        selected
            .iter()
            .map(|mode| mode.as_str())
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn shaping_chips(t: &RattuneTokens, state: &AppState) -> El {
    let form = state.train().form();
    hstack()
        .w_full()
        .flex_wrap()
        .gap(t.space.sm)
        .children(ShapingMode::ALL.into_iter().map(|mode| {
            let selected = form.shaping_selected(mode);
            controls::chip(
                mode.label(),
                selected,
                false,
                move |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::ToggleShaping(mode));
                },
            )
        }))
}

fn reward_shape_help(state: &AppState) -> String {
    let shape = state.train().form().reward_shape();
    format!(
        "单座位构筑 combat 奖励口径（--reward-shape {}）：{}",
        shape.as_str(),
        shape.description()
    )
}

fn reward_shape_chips(t: &RattuneTokens, state: &AppState) -> El {
    let current = state.train().form().reward_shape();
    hstack()
        .gap(t.space.sm)
        .children(RewardShapeMode::ALL.into_iter().map(|mode| {
            controls::chip(
                mode.label(),
                current == mode,
                false,
                move |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SetRewardShape(mode));
                },
            )
        }))
}

fn hero_mode_help(state: &AppState) -> String {
    let mode = state.train().form().hero_mode();
    format!(
        "单座位构筑英雄抽样口径（--hero-mode {}）：{}",
        mode.as_str(),
        mode.description()
    )
}

fn hero_mode_chips(t: &RattuneTokens, state: &AppState) -> El {
    let current = state.train().form().hero_mode();
    hstack()
        .gap(t.space.sm)
        .children(HeroMode::ALL.into_iter().map(|mode| {
            controls::chip(
                mode.label(),
                current == mode,
                false,
                move |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SetHeroMode(mode));
                },
            )
        }))
}

fn ablate_chips(t: &RattuneTokens, state: &AppState) -> El {
    let current = state.train().form().ablate();
    hstack()
        .gap(t.space.sm)
        .children(
            [(false, "关"), (true, "开")]
                .into_iter()
                .map(|(value, label)| {
                    controls::chip(
                        label,
                        current == value,
                        false,
                        move |host: &mut RattuneAppHost<AppState>| {
                            dispatch(host, Action::SetAblate(value));
                        },
                    )
                }),
        )
}

fn resume_chips(t: &RattuneTokens, state: &AppState) -> El {
    let current = state.train().form().resume_mode();
    hstack()
        .gap(t.space.sm)
        .children(ResumeMode::ALL.into_iter().map(|mode| {
            controls::chip(
                mode.label(),
                current == mode,
                false,
                move |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SetResumeMode(mode));
                },
            )
        }))
}

/// 参数项下方的说明，与控件列对齐；默认收起，由标题栏的「参数说明」开关控制。
fn with_help(t: &RattuneTokens, content: El, help: impl Into<String>, show: bool) -> El {
    if !show {
        return content;
    }
    vstack().w_full().gap(2.0).child(content).child(
        hstack()
            .w_full()
            .gap(t.space.md)
            .child(vstack().w(t.comp.form_label_w))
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
