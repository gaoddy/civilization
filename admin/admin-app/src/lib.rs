//! 文明战旗管理平台客户端：Rune 桌面应用，负责训练管理与卡牌浏览界面。
//!
//! 统计、报告、进程管理与卡牌数据全部在 `admin-server` 完成；本应用通过 HTTP 读取展示。
//! 窗口、生命周期、令牌作用域、启动占位与错误界面由 `rattune_app::run` 的统一骨架接管。

pub mod api;
pub mod cards;
pub mod cards_api;
pub mod state;
pub mod view;

/// 组件库与 Rune 都经 `rattune-app` 重导出，应用清单只声明 `rattune-app`。
pub(crate) use rattune_app::{rattune_ui, rune};

use crate::rattune_ui::RattuneTokens;
use crate::rune::{Cx, El, Key, KeyEvent, Tx};
use rattune_app::{RattuneApp, RattuneAppHost, RattunePreferences};
use state::{Module, State};

/// 中文字体：与客户端共用同一份子集。
const CJK_FONT: &[u8] =
    include_bytes!("../../../client/assets/common/fonts/NotoSansSC-Regular-subset.ttf");

impl RattuneApp for State {
    const TITLE: &'static str = "文明战旗管理平台";
    const SIZE: (f32, f32) = (1280.0, 860.0);
    const APP_ID: Option<&'static str> = Some("com.civilization.admin");
    const FONTS: &'static [&'static [u8]] = &[CJK_FONT];
    const FONT_FAMILIES: Option<(&'static str, &'static str)> =
        Some(("Noto Sans SC", "Noto Sans SC"));

    fn launch(_preferences: &RattunePreferences) -> Self {
        State::default()
    }

    fn view(host: &RattuneAppHost<Self>, cx: &mut Cx<RattuneAppHost<Self>>) -> El {
        view::view(host, cx)
    }

    /// 界面外观由设置页选择，令牌按当前明暗取用。
    fn tokens(&self, system_dark: bool) -> RattuneTokens {
        RattuneTokens::new(self.appearance.resolve(system_dark))
    }

    /// 导航交给模块页面栈：返回与边缘返回都走路由。
    fn router(&self) -> Option<&dyn rattune_app::navigation::RattuneRouterAccess> {
        Some(&self.router)
    }

    fn router_mut(&mut self) -> Option<&mut dyn rattune_app::navigation::RattuneRouterAccess> {
        Some(&mut self.router)
    }

    /// 卡牌模块用方向键上下移动列表选中项；其他模块不拦截。
    fn key(
        &mut self,
        event: &KeyEvent,
        tx: &mut Tx,
        _shell: &mut rattune_app::RattuneShell,
    ) -> bool {
        if self.module() != Module::Cards {
            return false;
        }
        match &event.key {
            Key::Down => {
                self.cards_move_selection(1, tx);
                true
            }
            Key::Up => {
                self.cards_move_selection(-1, tx);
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
    rattune_app::run::<State>();
}

/// SwiftUI / UIKit 宿主用的 C 工厂；返回 +1 持有的 `RuneView *`。
#[cfg(target_os = "ios")]
#[allow(
    unsafe_code,
    reason = "iOS C ABI 工厂按 Rune 约定由宿主调用，指针所有权由调用方持有"
)]
#[unsafe(no_mangle)]
pub extern "C" fn admin_app_create_view() -> *mut std::ffi::c_void {
    crate::rune::ios::view_app(rattune_app::app::<State>())
}
