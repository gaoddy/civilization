//! 设置模块：服务端地址与令牌、本机自动拉起、外观与连接状态。

use crate::rattune_ui::controls::{self, RattuneControlSize, RattuneTabStyle};
use crate::rattune_ui::feedback::{self, RattuneTone};
use crate::rattune_ui::{RattuneTokens, container, layout};
use crate::rune::{El, col, row};

use crate::state::{Appearance, State};
use rattune_app::RattuneAppHost;

const APPEARANCE_ITEMS: [(&str, &str, Appearance); 3] = [
    ("appearance-system", "系统", Appearance::System),
    ("appearance-light", "浅色", Appearance::Light),
    ("appearance-dark", "深色", Appearance::Dark),
];

pub fn page(state: &State, t: &RattuneTokens) -> El {
    let mut page = col()
        .w_full()
        .grow(1.0)
        .padding(t.size.screen_pad)
        .gap(t.space.lg);
    if let Some(error) = &state.error {
        page = page.child(container::banner(
            error.clone(),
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
                |host: &mut RattuneAppHost<State>| {
                    host.state.connect();
                },
            ));
    if state.restarting {
        actions = actions.child(feedback::status("正在重启服务器…", RattuneTone::Normal, 1));
    } else if crate::api::is_loopback(&state.base()) {
        actions = actions.child(
            controls::button(
                "重启服务器",
                RattuneControlSize::Touch,
                |host: &mut RattuneAppHost<State>| {
                    host.state.restart();
                },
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
                        &state.server,
                        "服务器地址",
                        "http://127.0.0.1:8790",
                        RattuneControlSize::Compact,
                        |host: &mut RattuneAppHost<State>| &mut host.state.server,
                    ),
                ))
                .child(feedback::form_row(
                    "访问令牌",
                    controls::text_field(
                        &state.token,
                        "访问令牌",
                        "留空时读取本机 endpoint.json",
                        RattuneControlSize::Compact,
                        |host: &mut RattuneAppHost<State>| &mut host.state.token,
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
                                    state.auto_launch == value,
                                    false,
                                    move |host: &mut RattuneAppHost<State>| {
                                        host.state.auto_launch = value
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
            state.status.clone(),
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

fn appearance_tabs(state: &State, t: &RattuneTokens) -> El {
    row().gap(t.space.sm).children(
        APPEARANCE_ITEMS
            .into_iter()
            .map(|(key, label, appearance)| {
                controls::tab(
                    label,
                    state.appearance == appearance,
                    RattuneTabStyle::Compact,
                    move |host: &mut RattuneAppHost<State>| host.state.set_appearance(appearance),
                )
                .key(key)
            }),
    )
}

#[cfg(test)]
mod tests {
    use crate::rune::{Env, Runtime, TextEdit};
    use crate::state::{Appearance, Module, State};
    use rattune_app::{RattuneAppHost, RattuneMemoryStore};

    fn runtime(state: State) -> Runtime<RattuneAppHost<State>> {
        let mut host = RattuneAppHost::with_state(state, Box::new(RattuneMemoryStore::new()));
        host.shell.finish_launching();
        let mut rt = Runtime::new(
            host,
            crate::view::view,
            (1280.0, 860.0),
            Env::new(true, 2.0),
        );
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        rt
    }

    fn settings_state() -> State {
        let mut state = State::default();
        state.set_module(Module::Settings);
        state
    }

    #[test]
    fn restart_button_only_for_loopback() {
        let rt = runtime(settings_state());
        assert!(rt.find("restart-server").is_some());

        let rt = runtime(State {
            server: TextEdit::new("http://10.0.0.2:8790"),
            ..settings_state()
        });
        assert!(rt.find("restart-server").is_none());
    }

    #[test]
    fn appearance_tabs_switch_the_palette() {
        let mut rt = runtime(settings_state());
        rt.click("appearance-light");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.state.appearance, Appearance::Light);
    }
}
