//! 实验组启动抽屉：公共参数与各臂覆盖行。
//!
//! 只读训练页状态并派发 Action，不做副作用。

use crate::rattune_rune::{El, TextEdit};
use crate::rattune_ui::controls::{self, RattuneControlSize};
use crate::rattune_ui::feedback::{self, RattunePopupPosition};
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::typography::{self, RattuneTextOptions, RattuneTextRole};
use crate::rattune_ui::{RattuneTokens, container, layout};
use rattune_app::RattuneAppHost;

use crate::AppState;

use super::super::data::{Action, dispatch};

const TITLE: &str = "启动实验组";

/// 实验组抽屉：遮罩点击关闭，抽屉内容吸收空白区按压。
pub fn experiment_sheet(
    state: &AppState,
    t: &RattuneTokens,
    form_h: f32,
    compact: bool,
    width: f32,
) -> El {
    let mut content = vstack().gap(t.space.md).child(sheet_bar(t));
    content = if compact {
        content.w_full()
    } else {
        content.w(width)
    };
    if let Some(error) = state.error() {
        content = content.child(vstack().w_full().px(t.space.md).child(container::banner(
            error.to_string(),
            container::RattuneBannerTone::Warning,
        )));
    }
    content = content.child(
        layout::scroll()
            .h(form_h)
            .flex_basis(form_h)
            .child(form_fields(t, state)),
    );
    let position = if compact {
        RattunePopupPosition::Bottom
    } else {
        RattunePopupPosition::Center
    };
    let popup = feedback::popup(position, TITLE, content)
        .on_background_press(|_host: &mut RattuneAppHost<AppState>| {});
    feedback::overlay(popup)
        .key("experiment-sheet")
        .on_background_press(|host: &mut RattuneAppHost<AppState>| {
            dispatch(host, Action::CloseExperimentSheet);
        })
}

/// 抽屉标题栏：标题在左，取消与提交按钮在右。
fn sheet_bar(t: &RattuneTokens) -> El {
    hstack()
        .w_full()
        .px(t.space.md)
        .gap(t.space.sm)
        .center_y()
        .child(
            typography::text_with(
                TITLE,
                RattuneTextOptions::new().role(RattuneTextRole::Title),
            )
            .grow(1.0),
        )
        .child(
            controls::button(
                "取消",
                RattuneControlSize::Compact,
                |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::CloseExperimentSheet);
                },
            )
            .key("experiment-cancel"),
        )
        .child(
            controls::button(
                "提交实验组",
                RattuneControlSize::Compact,
                |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::StartExperiment);
                },
            )
            .key("experiment-submit"),
        )
}

fn form_fields(t: &RattuneTokens, state: &AppState) -> El {
    let form = state.train().experiment_form();
    let mut column = vstack()
        .w_full()
        .min_w(0.0)
        .gap(t.space.md)
        .padding(t.space.md)
        .child(section_label(t, "公共参数（各臂继承）"))
        .child(text_input(
            "组编号（留空自动生成）",
            "EXP_ID",
            form.group_id(),
            |host: &mut RattuneAppHost<AppState>| {
                host.state.train_mut().experiment_form_mut().group_id_mut()
            },
        ))
        .child(text_input(
            "势函数",
            "enhanced,rule",
            form.shaping(),
            |host: &mut RattuneAppHost<AppState>| {
                host.state.train_mut().experiment_form_mut().shaping_mut()
            },
        ))
        .child(text_input(
            "完整对局局数",
            "600",
            form.full_game_episodes(),
            |host: &mut RattuneAppHost<AppState>| {
                host.state
                    .train_mut()
                    .experiment_form_mut()
                    .full_game_episodes_mut()
            },
        ))
        .child(text_input(
            "验收种子数",
            "2000",
            form.seeds(),
            |host: &mut RattuneAppHost<AppState>| {
                host.state.train_mut().experiment_form_mut().seeds_mut()
            },
        ))
        .child(text_input(
            "KL 系数",
            "0.03",
            form.kl_coef(),
            |host: &mut RattuneAppHost<AppState>| {
                host.state.train_mut().experiment_form_mut().kl_coef_mut()
            },
        ))
        .child(section_label(
            t,
            "实验臂（每行一臂，只填覆盖参数，留空继承公共参数）",
        ));
    let arm_count = state.train().experiment_arm_count();
    for index in 0..arm_count {
        let arm = state.train().experiment_form().arm(index);
        let mut card = vstack()
            .w_full()
            .min_w(0.0)
            .gap(t.space.xs)
            .child(text_input(
                "臂标签",
                "baseline",
                arm.label(),
                move |host: &mut RattuneAppHost<AppState>| {
                    host.state
                        .train_mut()
                        .experiment_form_mut()
                        .arm_mut(index)
                        .label_mut()
                },
            ))
            .child(text_input(
                "覆盖势函数",
                "留空继承",
                arm.shaping(),
                move |host: &mut RattuneAppHost<AppState>| {
                    host.state
                        .train_mut()
                        .experiment_form_mut()
                        .arm_mut(index)
                        .shaping_mut()
                },
            ))
            .child(text_input(
                "覆盖 KL 系数",
                "留空继承",
                arm.kl_coef(),
                move |host: &mut RattuneAppHost<AppState>| {
                    host.state
                        .train_mut()
                        .experiment_form_mut()
                        .arm_mut(index)
                        .kl_coef_mut()
                },
            ))
            .child(text_input(
                "覆盖完整对局局数",
                "留空继承",
                arm.full_game_episodes(),
                move |host: &mut RattuneAppHost<AppState>| {
                    host.state
                        .train_mut()
                        .experiment_form_mut()
                        .arm_mut(index)
                        .full_game_episodes_mut()
                },
            ));
        if arm_count > 1 {
            card = card.child(
                controls::button(
                    "删除本臂",
                    RattuneControlSize::Compact,
                    move |host: &mut RattuneAppHost<AppState>| {
                        dispatch(host, Action::RemoveExperimentArm(index));
                    },
                )
                .key(format!("remove-arm-{index}")),
            );
        }
        column = column.child(container::card(card).key(format!("arm-row-{index}")));
    }
    column.child(
        controls::button(
            "新增一臂",
            RattuneControlSize::Compact,
            |host: &mut RattuneAppHost<AppState>| {
                dispatch(host, Action::AddExperimentArm);
            },
        )
        .key("add-arm"),
    )
}

fn section_label(t: &RattuneTokens, label: &str) -> El {
    typography::text(label)
        .font(t.text.label)
        .color(t.color.muted)
}

fn text_input(
    label: &str,
    placeholder: &str,
    edit: &TextEdit,
    on_edit: impl for<'a> Fn(&'a mut RattuneAppHost<AppState>) -> &'a mut TextEdit + 'static,
) -> El {
    feedback::form_row(
        label,
        controls::text_field(
            edit,
            label,
            placeholder,
            RattuneControlSize::Compact,
            on_edit,
        )
        .min_w(0.0),
    )
}
