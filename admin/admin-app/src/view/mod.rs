//! 管理平台外壳：macOS 侧边栏 + 工作区，iOS/窄窗口为顶部两级页签。
//!
//! 一级模块为训练、卡牌与设置；模块内部的页面由 `RattuneRouter` 页面栈承载。
//! 令牌、安全区、启动占位与错误界面由 `rattune_app::run` 的骨架负责，这里只装配外壳与页面。

mod cards;
mod settings;
mod train;

use crate::rattune_ui::controls::{self, RattuneTabStyle};
use crate::rattune_ui::{RattuneTokens, navigation};
use crate::rune::{Cx, El, col, el, row, text};
use rattune_app::{RattuneAppHost, navigation::page_stack_with};

use crate::state::{Module, Page, State};

pub fn view(host: &RattuneAppHost<State>, cx: &mut Cx<RattuneAppHost<State>>) -> El {
    let stacked = page_stack_with(host, &host.state.router, cx, |host, page, cx| {
        // 页面按应用状态类型构建：重定型后事件处理器仍按 `State` 注册。
        let mut own = cx.retype::<State>();
        let element = page_element(page, &host.state, &mut own);
        cx.absorb(own);
        element
    });
    let mut own = cx.retype::<State>();
    let root = shell(&host.state, &mut own, stacked);
    cx.absorb(own);
    root
}

fn page_element(page: &Page, state: &State, cx: &mut Cx<State>) -> El {
    let t = RattuneTokens::current();
    match *page {
        // 训练入口的根页是记录列表，压栈后的记录二级页由同一页面函数按导航状态分派。
        Page::Train | Page::Record => train::page(state, cx, &t),
        Page::Cards => cards::page(state, cx, &t),
        Page::Settings => settings::page(state, &t),
    }
}

fn shell(state: &State, cx: &mut Cx<State>, content: El) -> El {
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
    if state.start_sheet {
        // 启动训练抽屉经 portal 移入这里，覆盖侧边栏与整页内容。
        root = root.child(
            el().key("train-start-sheet-host")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .overlay_target(train::START_SHEET),
        );
    }
    root
}

fn sidebar(t: &RattuneTokens, state: &State) -> El {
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
        rail = rail.child(
            navigation::row_surface(
                state.module() == module,
                move |host: &mut RattuneAppHost<State>| host.state.set_module(module),
            )
            .role("tab")
            .a11y_selected(state.module() == module)
            .key(format!("module-{}", module.key()))
            .child(
                text(module.label())
                    .font(t.text.body)
                    .color(if state.module() == module {
                        t.color.accent
                    } else {
                        t.color.text
                    }),
            ),
        );
    }
    rail.child(col().grow(1.0)).child(
        text("数据分析与内容浏览")
            .font(t.text.label)
            .color(t.color.muted),
    )
}

fn module_bar(t: &RattuneTokens, state: &State) -> El {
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
                    controls::RattuneTabItem::new(
                        module.label(),
                        state.module() == module,
                        move |host: &mut RattuneAppHost<State>| host.state.set_module(module),
                    )
                })
                .collect(),
        ))
}

fn connection_text(t: &RattuneTokens, state: &State) -> El {
    if state.connected {
        text("● 已连接").font(t.text.label).color(t.color.accent)
    } else {
        text("○ 未连接").font(t.text.label).color(t.color.muted)
    }
}
