//! 设置页 UI：服务端地址与令牌、本机自动拉起、外观与连接状态。

use crate::rattune_ui::controls::{self, RattuneControlSize, RattuneTabStyle};
use crate::rattune_ui::feedback::{self, RattuneTone};
use crate::rattune_ui::{RattuneTokens, container, layout};
use crate::rune::{El, col, row};
use rattune_app::RattuneAppHost;

use crate::AppState;
use crate::state::Appearance;

use super::data::{Action, dispatch};

const APPEARANCE_ITEMS: [(&str, &str, Appearance); 3] = [
    ("appearance-system", "系统", Appearance::System),
    ("appearance-light", "浅色", Appearance::Light),
    ("appearance-dark", "深色", Appearance::Dark),
];

/// 设置页。
pub fn view(state: &AppState, t: &RattuneTokens) -> El {
    let mut page = col()
        .w_full()
        .grow(1.0)
        .padding(t.size.screen_pad)
        .gap(t.space.lg);
    if let Some(error) = state.error() {
        page = page.child(container::banner(
            error.to_string(),
            container::RattuneBannerTone::Warning,
        ));
    }
    let mut actions =
        row()
            .w_full()
            .gap(t.space.md)
            .child(col().grow(1.0))
            .child(controls::button(
                "连接",
                RattuneControlSize::Touch,
                |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::Connect),
            ));
    if state.restarting() {
        actions = actions.child(feedback::status("正在重启服务器…", RattuneTone::Normal, 1));
    } else if state.can_restart() {
        actions = actions.child(
            controls::button(
                "重启服务器",
                RattuneControlSize::Touch,
                |host: &mut RattuneAppHost<AppState>| dispatch(host, Action::Restart),
            )
            .key("restart-server"),
        );
    }
    page = page
        .child(feedback::section_title("服务器"))
        .child(
            container::card()
                .child(feedback::form_row(
                    "服务器地址",
                    controls::text_field(
                        state.server(),
                        "服务器地址",
                        "http://127.0.0.1:8790",
                        RattuneControlSize::Compact,
                        |host: &mut RattuneAppHost<AppState>| host.state.server_mut(),
                    ),
                ))
                .child(feedback::form_row(
                    "访问令牌",
                    controls::text_field(
                        state.token(),
                        "访问令牌",
                        "留空时读取本机 endpoint.json",
                        RattuneControlSize::Compact,
                        |host: &mut RattuneAppHost<AppState>| host.state.token_mut(),
                    ),
                ))
                .child(feedback::form_row(
                    "本机自动拉起",
                    row()
                        .gap(t.space.sm)
                        .children([(true, "开"), (false, "关")].into_iter().map(
                            |(value, label)| {
                                controls::chip(
                                    label,
                                    state.auto_launch() == value,
                                    false,
                                    move |host: &mut RattuneAppHost<AppState>| {
                                        dispatch(host, Action::SetAutoLaunch(value));
                                    },
                                )
                            },
                        )),
                ))
                .child(actions),
        )
        .child(feedback::section_title("外观"))
        .child(appearance_tabs(state, t))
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
    layout::scroll().child(page)
}

fn appearance_tabs(state: &AppState, t: &RattuneTokens) -> El {
    row().gap(t.space.sm).children(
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
