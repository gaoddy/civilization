//! 应用外壳：macOS 侧边栏 + 工作区，iOS/窄窗口为顶部模块条。
//!
//! 模块切换属应用级导航，组件只派发 `AppAction`，不直接改状态。

use crate::rattune_ui::controls::{self, RattuneTabStyle};
use crate::rattune_ui::{RattuneTokens, navigation};
use crate::rune::{Cx, El, col, row, text};
use rattune_app::RattuneAppHost;

use crate::AppState;
use crate::state::{AppAction, Module};

/// 组装应用外壳；`overlay` 是需要盖在整页之上的应用级浮层宿主。
pub fn shell(state: &AppState, cx: &mut Cx<AppState>, overlay: Option<El>, content: El) -> El {
    let t = RattuneTokens::current();
    let top_inset = if cfg!(target_os = "ios") {
        0.0
    } else {
        cx.titlebar_inset()
    };
    let mut root = if !cfg!(target_os = "ios") && cx.window_size().0 >= 760.0 {
        row()
            .w_full()
            .h_full()
            .pt(top_inset)
            .fill(t.color.bg)
            .child(sidebar(&t, state))
            .child(
                col()
                    .grow(1.0)
                    .h_full()
                    .min_w(0.0)
                    .min_h(0.0)
                    .child(content),
            )
    } else {
        col()
            .w_full()
            .h_full()
            .pt(top_inset)
            .fill(t.color.bg)
            .child(module_bar(&t, state))
            .child(
                col()
                    .w_full()
                    .grow(1.0)
                    .min_w(0.0)
                    .min_h(0.0)
                    .child(content),
            )
    };
    if let Some(overlay) = overlay {
        root = root.child(overlay);
    }
    root
}

fn sidebar(t: &RattuneTokens, state: &AppState) -> El {
    let mut rail = col()
        .w(210.0)
        .h_full()
        .padding(t.space.md)
        .gap(t.space.sm)
        .fill(t.color.bg)
        .child(
            text("文明战旗管理平台")
                .font(t.text.title)
                .color(t.color.text),
        )
        .child(connection_text(t, state));
    for module in Module::ALL {
        let active = state.module() == module;
        rail = rail.child(
            navigation::row_surface(active, move |host: &mut RattuneAppHost<AppState>| {
                host.state.dispatch_app(AppAction::SwitchModule(module));
            })
            .role("tab")
            .a11y_selected(active)
            .key(format!("module-{}", module.key()))
            .child(text(module.label()).font(t.text.body).color(if active {
                t.color.accent
            } else {
                t.color.text
            })),
        );
    }
    rail.child(col().grow(1.0)).child(
        text("数据分析与内容浏览")
            .font(t.text.label)
            .color(t.color.muted),
    )
}

fn module_bar(t: &RattuneTokens, state: &AppState) -> El {
    col()
        .w_full()
        .padding(t.space.md)
        .gap(t.space.sm)
        .fill(t.color.surface)
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    text("文明战旗管理平台")
                        .font(t.text.title)
                        .color(t.color.text),
                )
                .child(col().grow(1.0))
                .child(connection_text(t, state)),
        )
        .child(controls::tab_bar(
            RattuneTabStyle::Fill,
            Module::ALL
                .into_iter()
                .map(|module| {
                    let active = state.module() == module;
                    controls::RattuneTabItem::new(
                        module.label(),
                        active,
                        move |host: &mut RattuneAppHost<AppState>| {
                            host.state.dispatch_app(AppAction::SwitchModule(module));
                        },
                    )
                })
                .collect(),
        ))
}

fn connection_text(t: &RattuneTokens, state: &AppState) -> El {
    if state.connected() {
        text("● 已连接").font(t.text.label).color(t.color.accent)
    } else {
        text("○ 未连接").font(t.text.label).color(t.color.muted)
    }
}
