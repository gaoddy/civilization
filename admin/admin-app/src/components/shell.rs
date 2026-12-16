//! 应用外壳：所有平台统一为顶部模块导航 + 工作区。
//!
//! 顶部条同时是自绘标题栏：从窗口顶端起排，左侧留出 macOS 窗口按钮，
//! 空白处可拖动窗口。模块切换属应用级导航，组件只派发 `AppAction`。

use crate::rattune_rune::{Cx, El, text};
use crate::rattune_ui::RattuneTokens;
use crate::rattune_ui::background::paint_surface;
use crate::rattune_ui::controls::{self, RattuneTabStyle};
use crate::rattune_ui::layout::{hstack, vstack};
use rattune_app::RattuneAppHost;

use crate::AppState;
use crate::state::{AppAction, Module};

/// 组装应用外壳；`overlay` 是需要盖在整页之上的应用级浮层宿主。
pub fn shell(state: &AppState, cx: &mut Cx<AppState>, overlay: Option<El>, content: El) -> El {
    let t = RattuneTokens::current();
    // macOS 原生窗口按钮叠在自绘顶栏左侧，条内按它留出宽度；iOS 没有标题栏。
    let leading = if cfg!(target_os = "ios") {
        0.0
    } else {
        cx.titlebar_inset()
    };
    let mut root = vstack()
        .w_full()
        .h_full()
        .fill(t.color.bg)
        .child(app_bar(&t, state, leading))
        .child(
            vstack()
                .w_full()
                .grow(1.0)
                .min_w(0.0)
                .min_h(0.0)
                .child(content),
        );
    if let Some(overlay) = overlay {
        root = root.child(overlay);
    }
    root
}

/// 顶部模块条：品牌、模块页签与连接状态；整条同时是窗口拖动区。
fn app_bar(t: &RattuneTokens, state: &AppState, leading: f32) -> El {
    let mut bar = hstack()
        .w_full()
        .h(t.size.tab_bar + 8.0)
        .pl(leading.max(0.0) + t.space.lg)
        .pr(t.space.lg)
        .gap(t.space.lg)
        .center_y()
        .window_drag()
        .role("toolbar")
        .label("文明战旗管理平台")
        .child(text("文明战旗").font(t.text.title).color(t.color.text));
    for module in Module::ALL {
        let active = state.module() == module;
        bar = bar.child(
            controls::tab(
                module.label(),
                active,
                RattuneTabStyle::Compact,
                move |host: &mut RattuneAppHost<AppState>| {
                    host.state.dispatch_app(AppAction::SwitchModule(module));
                },
            )
            .key(format!("module-{}", module.key())),
        );
    }
    bar = bar
        .child(vstack().grow(1.0))
        .child(connection_text(t, state));
    paint_surface(bar, t)
}

fn connection_text(t: &RattuneTokens, state: &AppState) -> El {
    if state.connected() {
        text("● 已连接").font(t.text.label).color(t.color.accent)
    } else {
        text("○ 未连接").font(t.text.label).color(t.color.muted)
    }
}
