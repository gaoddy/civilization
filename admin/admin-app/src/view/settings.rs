//! 设置模块：服务端地址与令牌、本机自动拉起、外观与连接状态。

use rattune::controls::{self, ControlSize, TabStyle};
use rattune::feedback::{self, Tone};
use rattune::{Tokens, container, layout};
use rune::{El, col, row};

use crate::state::{Appearance, State};

const APPEARANCE_ITEMS: [(&str, &str, Appearance); 3] = [
    ("appearance-system", "系统", Appearance::System),
    ("appearance-light", "浅色", Appearance::Light),
    ("appearance-dark", "深色", Appearance::Dark),
];

pub fn page(state: &State, t: &Tokens) -> El {
    let mut page = col()
        .w_full()
        .grow(1.0)
        .padding(t.size.screen_pad)
        .gap(t.space.lg);
    if let Some(error) = &state.error {
        page = page.child(container::banner(
            t,
            error.clone(),
            container::BannerTone::Warning,
        ));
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
                        ControlSize::Compact,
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
                        ControlSize::Compact,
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
                    controls::button(t, "连接", ControlSize::Touch, |state: &mut State| {
                        state.connect();
                    }),
                )),
        )
        .child(feedback::section_title(t, "外观"))
        .child(appearance_tabs(state, t))
        .child(feedback::section_title(t, "状态"))
        .child(feedback::status(t, state.status.clone(), Tone::Normal, 4))
        .child(feedback::status(
            t,
            format!("当前地址：{}", state.base()),
            Tone::Muted,
            2,
        ));
    layout::scroll(t).child(page)
}

fn appearance_tabs(state: &State, t: &Tokens) -> El {
    row().gap(t.space.sm).children(
        APPEARANCE_ITEMS
            .into_iter()
            .map(|(key, label, appearance)| {
                controls::tab(
                    t,
                    label,
                    state.appearance == appearance,
                    TabStyle::Compact,
                    move |state: &mut State| state.set_appearance(appearance),
                )
                .key(key)
            }),
    )
}

#[cfg(test)]
mod tests {
    use crate::state::{Appearance, Module, State};
    use rune::{Env, Runtime};

    #[test]
    fn appearance_tabs_switch_the_palette() {
        let state = State {
            module: Module::Settings,
            ..State::default()
        };
        let mut rt = Runtime::new(
            state,
            crate::view::view,
            (1280.0, 860.0),
            Env::new(true, 2.0),
        );
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        rt.click("appearance-light");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.appearance, Appearance::Light);
    }
}
