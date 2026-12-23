//! 应用外壳：自适应模块导航（宽屏侧边栏加工作区，紧凑屏底部导航加页面）与外壳框架。
//!
//! 模块切换属应用级导航，入口只派发 `AppAction`；外壳自身不写平台条件分支，
//! 形态由 Rattune 自适应导航按尺寸类别决定。

use crate::rattune_rune::{El, text};
use crate::rattune_ui::RattuneSizeClass;
use crate::rattune_ui::RattuneTokens;
use crate::rattune_ui::background::paint_window;
use crate::rattune_ui::icons::RattuneIcon;
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::navigation::{RattuneSideSection, RattuneSidebarState};
use rattune_app::RattuneAppHost;
use rattune_app::navigation::{RattuneAdaptiveNav, RattuneAdaptiveNavItem};

use crate::AppState;
use crate::state::{AppAction, Page};

/// 页面内容外边距：紧凑屏收窄，宽屏保持原有留白。
pub fn page_padding(t: &RattuneTokens) -> f32 {
    match RattuneSizeClass::current() {
        RattuneSizeClass::Compact => t.size.screen_pad,
        RattuneSizeClass::Regular => t.space.xl,
        RattuneSizeClass::Expanded => t.space.xxl,
    }
}

/// 当前工作区可用宽度：与 `navigation` 的侧边栏状态一致（默认展开）。
pub fn content_width() -> f32 {
    rattune_app::navigation::adaptive_content_width(RattuneSidebarState::expanded())
}

/// 自适应模块导航配置：品牌、模块入口与连接状态。
pub fn navigation(state: &AppState) -> RattuneAdaptiveNav<AppState, Page> {
    let t = RattuneTokens::current();
    let brand = hstack()
        .w_full()
        .h(t.size.tab_bar + t.space.sm)
        .center_y()
        .child(text("文明战旗").font(t.text.title).color(t.color.text));
    let status = connection_text(&t, state);
    RattuneAdaptiveNav::new(
        vec![
            RattuneAdaptiveNavItem::new("训练", RattuneIcon::CHART_BAR).key("module-train"),
            RattuneAdaptiveNavItem::new("卡牌", RattuneIcon::SQUARE_GRID_2X2).key("module-cards"),
            RattuneAdaptiveNavItem::new("设置", RattuneIcon::GEARSHAPE).key("module-settings"),
        ],
        |host: &mut RattuneAppHost<AppState>, page: &Page| {
            host.state
                .dispatch_app(AppAction::SwitchModule(page.module()));
        },
    )
    .sidebar_top(RattuneSideSection::new(brand))
    .sidebar_bottom(RattuneSideSection::new(status))
}

/// 外壳框架：铺窗口背景并挂上应用级浮层宿主。
pub fn frame(overlay: Option<El>, content: El) -> El {
    let t = RattuneTokens::current();
    let mut root = paint_window(vstack().w_full().h_full().fill(t.color.bg), &t).child(content);
    if let Some(overlay) = overlay {
        root = root.child(overlay);
    }
    root
}

/// 连接状态：侧边栏底部的当前连接指示。
fn connection_text(t: &RattuneTokens, state: &AppState) -> El {
    let (mark, label, color) = if state.connected() {
        ("●", "已连接", t.color.accent)
    } else {
        ("○", "未连接", t.color.muted)
    };
    hstack()
        .w_full()
        .padding(t.space.xs)
        .gap(t.space.xs)
        .center_y()
        .role("status")
        .label(label)
        .child(text(mark).font(t.text.label).color(color))
        .child(text(label).font(t.text.label).color(color))
}
