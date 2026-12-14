//! 管理平台外壳：macOS 侧边栏 + 工作区，iOS/窄窗口为顶部两级页签。
//!
//! 一级模块为训练、卡牌与设置；模块内部页签由各模块自己渲染。

mod cards;
mod settings;
mod train;

use crate::rattune_ui::controls::{self, RattuneTabStyle};
use crate::rattune_ui::{RattuneTokens, RattuneTokensCx, navigation};
use crate::rune::{Cx, El, col, el, row, text};

use crate::state::{Module, State};

pub fn view(state: &State, cx: &mut Cx<State>) -> El {
    let t = RattuneTokens::new(state.appearance.resolve(cx.system_dark()));
    // 组件从作用域读令牌；同一作用域跨帧复用，虚拟列表据此缓存行。
    state.tokens.sync(t);
    cx.with_scope(&state.tokens, |cx| shell(state, cx, &t))
}

fn shell(state: &State, cx: &mut Cx<State>, t: &RattuneTokens) -> El {
    let [top, right, bottom, left] = cx.safe_area();
    // macOS 的透明标题栏不提供安全区，给红绿灯留出固定高度。
    let top_inset = if cfg!(target_os = "ios") {
        top
    } else {
        top.max(28.0)
    };
    let content = match state.module {
        Module::Train => train::page(state, cx, t),
        Module::Cards => cards::page(state, cx, t),
        Module::Settings => settings::page(state, t),
    };
    let root = if !cfg!(target_os = "ios") && cx.window_size().0 >= 760.0 {
        row()
            .w_full()
            .h_full()
            .pt(top_inset)
            .pb(bottom)
            .pl(left)
            .pr(right)
            .fill(t.color.bg)
            .child(sidebar(t, state))
            .child(col().grow(1.0).h_full().child(content))
    } else {
        col()
            .w_full()
            .h_full()
            .pt(top_inset)
            .pb(bottom)
            .pl(left)
            .pr(right)
            .fill(t.color.bg)
            .child(module_bar(t, state))
            .child(col().w_full().grow(1.0).child(content))
    };
    let mut root = root;
    if state.start_sheet {
        // 弹层宿主铺满窗口，训练启动抽屉经 portal 移入这里，覆盖侧边栏与整页内容。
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
            navigation::row_surface(state.module == module, move |state: &mut State| {
                state.set_module(module)
            })
            .role("tab")
            .a11y_selected(state.module == module)
            .key(format!("module-{}", module.key()))
            .child(
                text(module.label())
                    .font(t.text.body)
                    .color(if state.module == module {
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
                        state.module == module,
                        move |state: &mut State| state.set_module(module),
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
