//! 文明战旗管理平台客户端：Rune 桌面应用，负责训练管理与卡牌浏览界面。
//!
//! 统计、报告、进程管理与卡牌数据全部在 `admin-server` 完成；本应用通过 HTTP 读取展示。
//! 应用装配、页面栈与外壳在这里；共享状态在 `state`，页面各自在 `pages/<page>/`。
//! 窗口、生命周期、令牌作用域、启动占位与错误界面由 `rattune_app::run` 的统一骨架接管。

pub mod api;
pub mod cards_api;
pub mod commands;
pub mod components;
pub mod labels;
pub mod pages;
pub mod state;

/// 组件库与 Rune 原语都经 `rattune-app` 重导出：Rune 原语走 `rattune_rune`，不直接依赖 `rune`。
pub(crate) use rattune_app::{rattune_rune, rattune_ui};

use crate::rattune_rune::{Cx, El, Key, KeyEvent, Tx, el};
use crate::rattune_ui::RattuneTokens;
use rattune_app::{RattuneApp, RattuneAppHost, RattunePreferences, navigation::tab_page_with};
use state::AppState;

/// 中文字体：与客户端共用同一份子集。
const CJK_FONT: &[u8] =
    include_bytes!("../../../client/assets/common/fonts/NotoSansSC-Regular-subset.ttf");

/// 整窗装配：应用外壳 + 页面栈；启动训练抽屉与删除确认框的浮层宿主挂在外壳上。
fn view(host: &RattuneAppHost<AppState>, cx: &mut Cx<RattuneAppHost<AppState>>) -> El {
    let state = &host.state;
    // 模块导航由外壳的侧边栏 / 顶部模块条承担，底栏留空。
    let stacked = tab_page_with(
        host,
        state.tabs(),
        cx,
        |host, page, cx| {
            // 页面按应用状态类型构建：重定型后事件处理器仍按 `AppState` 注册。
            let mut own = cx.retype::<AppState>();
            let element = pages::view(*page, &host.state, &mut own);
            cx.absorb(own);
            element
        },
        |_host| el(),
    );
    // 抽屉与确认框盖住整页内容，宿主必须挂在外壳而非页面内。
    let overlay = if state.train().start_sheet_open() {
        Some(("train-start-sheet-host", pages::train::data::START_SHEET))
    } else if state.record().delete_confirm_open() {
        Some((
            "run-delete-confirm-host",
            pages::train_record::data::DELETE_CONFIRM,
        ))
    } else {
        None
    }
    .map(|(key, target)| {
        el().key(key)
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .overlay_target(target)
    });
    let mut own = cx.retype::<AppState>();
    let root = components::shell::shell(state, &mut own, overlay, stacked);
    cx.absorb(own);
    root
}

impl RattuneApp for AppState {
    const TITLE: &'static str = "文明战旗管理平台";
    const SIZE: (f32, f32) = (1280.0, 860.0);
    const APP_ID: Option<&'static str> = Some("com.civilization.admin");
    const FONTS: &'static [&'static [u8]] = &[CJK_FONT];
    const FONT_FAMILIES: Option<(&'static str, &'static str)> =
        Some(("Noto Sans SC", "Noto Sans SC"));
    /// 应用没有快捷键命令。
    type Command = rattune_app::RattuneNoCommand;

    fn launch(_preferences: &RattunePreferences) -> Self {
        AppState::default()
    }

    fn view(host: &RattuneAppHost<Self>, cx: &mut Cx<RattuneAppHost<Self>>) -> El {
        view(host, cx)
    }

    /// 界面外观由设置页选择，令牌按当前明暗取用。
    fn tokens(&self, system_dark: bool) -> RattuneTokens {
        RattuneTokens::new(self.appearance().resolve(system_dark))
    }

    /// 导航交给模块 Tab 页面：返回与边缘返回都走当前模块的页面栈。
    fn router(&self) -> Option<&dyn rattune_app::navigation::RattuneRouterAccess> {
        Some(self.tabs())
    }

    fn router_mut(&mut self) -> Option<&mut dyn rattune_app::navigation::RattuneRouterAccess> {
        Some(self.tabs_mut())
    }

    /// 卡牌模块用方向键上下移动列表选中项；其他模块不拦截。
    fn key(
        &mut self,
        event: &KeyEvent,
        tx: &mut Tx,
        _shell: &mut rattune_app::RattuneShell,
    ) -> bool {
        if self.page() != state::Page::Cards {
            return false;
        }
        match &event.key {
            Key::Down => {
                pages::cards::data::move_selection(self, 1, tx);
                true
            }
            Key::Up => {
                pages::cards::data::move_selection(self, -1, tx);
                true
            }
            _ => false,
        }
    }

    fn poll(&mut self, _seconds: f64, tx: &mut Tx, _shell: &mut rattune_app::RattuneShell) -> bool {
        self.poll_updates(tx)
    }
}

pub fn start() {
    rattune_app::run::<AppState>();
}

/// SwiftUI / UIKit 宿主用的 C 工厂；返回 +1 持有的 `RuneView *`。
#[cfg(target_os = "ios")]
#[allow(
    unsafe_code,
    reason = "iOS C ABI 工厂按 Rune 约定由宿主调用，指针所有权由调用方持有"
)]
#[unsafe(no_mangle)]
pub extern "C" fn admin_app_create_view() -> *mut std::ffi::c_void {
    crate::rattune_rune::ios::view_app(rattune_app::app::<AppState>())
}
