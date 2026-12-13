//! 文明战旗管理平台客户端：Rune 桌面应用，负责训练管理与卡牌浏览界面。
//!
//! 统计、报告、进程管理与卡牌数据全部在 `admin-server` 完成；本应用通过 HTTP 读取展示。

pub mod api;
pub mod cards;
pub mod cards_api;
pub mod state;
pub mod view;

/// 组件库与 Rune 都经 `rattune-app` 重导出，应用清单只声明 `rattune-app`。
pub(crate) use rattune_app::{rattune_ui, rune};

use crate::rune::{App, AppSpec, Key, KeyEvent, Tx};
use state::{Module, State};

/// 中文字体：与客户端共用同一份子集。
const CJK_FONT: &[u8] =
    include_bytes!("../../../client/assets/common/fonts/NotoSansSC-Regular-subset.ttf");

pub fn app() -> App<State> {
    crate::rune::set_app_id("com.civilization.admin");
    let cjk_families = crate::rune::text::add_static_font(CJK_FONT);
    let spec = AppSpec {
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new(
            "文明战旗管理平台",
            (1280.0, 860.0),
            State::default,
            view::view,
        )
    };
    let mut app = App::new(spec);
    for family in &cjk_families {
        app = app.script_fallback(*b"Hani", family);
    }
    let handle = app.handle();
    app.init(move || State {
        handle: Some(handle),
        ..State::default()
    })
}

fn poll(state: &mut State, _time: f64, _tx: &mut Tx) -> bool {
    state.tick();
    false
}

/// 卡牌模块用方向键上下移动列表选中项；其他模块不拦截。
fn on_key(state: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if state.module != Module::Cards {
        return false;
    }
    match &event.key {
        Key::Down => {
            state.cards_move_selection(1, tx);
            true
        }
        Key::Up => {
            state.cards_move_selection(-1, tx);
            true
        }
        _ => false,
    }
}

pub fn start() {
    app().run();
}

/// SwiftUI / UIKit 宿主用的 C 工厂；返回 +1 持有的 `RuneView *`。
#[cfg(target_os = "ios")]
#[allow(
    unsafe_code,
    reason = "iOS C ABI 工厂按 Rune 约定由宿主调用，指针所有权由调用方持有"
)]
#[unsafe(no_mangle)]
pub extern "C" fn admin_app_create_view() -> *mut std::ffi::c_void {
    crate::rune::ios::view_app(app())
}
