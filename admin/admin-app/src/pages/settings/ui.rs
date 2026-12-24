//! 设置页 UI：页头、服务器地址与令牌、外观与连接状态。

use crate::rattune_rune::El;
use crate::rattune_ui::controls::{self, RattuneControlSize, RattuneTabStyle};
use crate::rattune_ui::feedback::{self, RattuneTone};
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::theme::RattunePreset;
use crate::rattune_ui::{RattuneTokens, container, layout, typography};
use rattune_app::RattuneAppHost;

use crate::AppState;
use crate::components::page_header::page_header;
use crate::components::shell::page_padding;
use crate::state::{Appearance, preset_key};

use super::data::{Action, dispatch};

const APPEARANCE_ITEMS: [(&str, &str, Appearance); 3] = [
    ("appearance-system", "系统", Appearance::System),
    ("appearance-light", "浅色", Appearance::Light),
    ("appearance-dark", "深色", Appearance::Dark),
];

/// 设置页。
pub fn view(state: &AppState, t: &RattuneTokens) -> El {
    let header = page_header(
        "设置",
        Some("服务器连接、界面外观与运行状态"),
        None,
        [actions(state, t)],
    );
    let mut body = vstack().w_full().gap(t.space.lg);
    if let Some(error) = state.error() {
        body = body.child(container::banner(
            error.to_string(),
            container::RattuneBannerTone::Warning,
        ));
    }
    if let Some(notice) = state.settings_notice() {
        body = body.child(container::banner(
            notice.to_string(),
            container::RattuneBannerTone::Info,
        ));
    }
    body = body
        .child(feedback::section_title("服务器"))
        .child(container::card({
            let token_placeholder = if state.local_server_supported() {
                "留空时读取本机 endpoint.json"
            } else {
                "粘贴 Mac 上 admin-server 的访问令牌"
            };
            let mut card = vstack()
                .w_full()
                .child(feedback::form_row(
                    "服务器地址",
                    controls::text_field(
                        state.server(),
                        "服务器地址",
                        "http://mac.sgponte:8790",
                        RattuneControlSize::Compact,
                        |host: &mut RattuneAppHost<AppState>| host.state.server_mut(),
                    )
                    .key("settings-server"),
                ))
                .child(feedback::form_row(
                    "访问令牌",
                    controls::text_field(
                        state.token(),
                        "访问令牌",
                        token_placeholder,
                        RattuneControlSize::Compact,
                        |host: &mut RattuneAppHost<AppState>| host.state.token_mut(),
                    )
                    .key("settings-token"),
                ));
            if state.local_server_supported() {
                card = card.child(feedback::form_row(
                    "本机自动拉起",
                    hstack().gap(t.space.sm).children(
                        [(true, "开"), (false, "关")]
                            .into_iter()
                            .map(|(value, label)| {
                                controls::chip(
                                    label,
                                    state.auto_launch() == value,
                                    false,
                                    move |host: &mut RattuneAppHost<AppState>| {
                                        dispatch(host, Action::SetAutoLaunch(value));
                                    },
                                )
                            }),
                    ),
                ));
            }
            card
        }))
        .child(feedback::section_title("外观"))
        .child(appearance_tabs(state, t))
        .child(feedback::section_title("主题"))
        .child(theme_picker(state, t))
        .child(
            typography::text(format!(
                "当前主题：{} · {}",
                state.theme().name(),
                state.theme().summary()
            ))
            .font(t.text.caption)
            .color(t.color.muted),
        )
        .child(feedback::section_title("状态"))
        .child(feedback::status(
            state.status().to_string(),
            RattuneTone::Normal,
            4,
        ))
        .child(feedback::status(
            format!("当前地址：{}", state.base()),
            RattuneTone::Muted,
            2,
        ));
    layout::scroll().child(
        vstack().w_full().padding(page_padding(t)).child(
            hstack().w_full().justify_center().child(
                vstack()
                    .w_full()
                    .max_w(720.0)
                    .gap(t.space.lg)
                    .child(header)
                    .child(body),
            ),
        ),
    )
}

/// 页头操作：保存、连接与（macOS 回环地址时的）重启服务器。
fn actions(state: &AppState, t: &RattuneTokens) -> El {
    let mut bar = hstack()
        .gap(t.space.sm)
        .center_y()
        .child(
            controls::button(
                "保存",
                RattuneControlSize::Compact,
                |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::Save),
            )
            .key("save-settings"),
        )
        .child(
            controls::button(
                "连接",
                RattuneControlSize::Compact,
                |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::Connect),
            )
            .key("connect-server"),
        );
    if state.restarting() {
        bar = bar.child(feedback::status("正在重启服务器…", RattuneTone::Normal, 1));
    } else if state.can_restart() {
        bar = bar.child(
            controls::button(
                "重启服务器",
                RattuneControlSize::Compact,
                |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::Restart),
            )
            .key("restart-server"),
        );
    }
    bar
}

/// 主题预设选择：二十套预设自动换行，选中即时生效并写入偏好。
fn theme_picker(state: &AppState, t: &RattuneTokens) -> El {
    hstack()
        .w_full()
        .flex_wrap()
        .gap(t.space.sm)
        .children(RattunePreset::ALL.into_iter().map(|preset| {
            let selected = state.theme() == preset;
            controls::chip(
                preset.name(),
                selected,
                false,
                move |host: &mut RattuneAppHost<AppState>| {
                    dispatch(host, Action::SetTheme(preset));
                },
            )
            .key(format!("theme-{}", preset_key(preset)))
        }))
}

fn appearance_tabs(state: &AppState, t: &RattuneTokens) -> El {
    hstack()
        .gap(t.space.sm)
        .children(
            APPEARANCE_ITEMS
                .into_iter()
                .map(|(key, label, appearance)| {
                    let selected = state.appearance() == appearance;
                    controls::tab(
                        label,
                        selected,
                        RattuneTabStyle::Compact,
                        move |host: &mut RattuneAppHost<AppState>| {
                            dispatch(host, Action::SetAppearance(appearance));
                        },
                    )
                    .key(key)
                }),
        )
}
