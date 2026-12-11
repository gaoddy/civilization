//! AI 训练管理客户端：Rune 桌面应用，只负责界面与操作。
//!
//! 统计、报告与进程管理全部在 `hub-server` 完成；本应用通过 HTTP 读取展示。

pub mod api;
pub mod state;
pub mod view;

use rune::{App, AppSpec, Tx};
use state::State;

/// 中文字体：与客户端共用同一份子集。
const CJK_FONT: &[u8] =
    include_bytes!("../../../client/assets/common/fonts/NotoSansSC-Regular-subset.ttf");

pub fn app() -> App<State> {
    rune::set_app_id("com.civilization.trainhub");
    let cjk_families = rune::text::add_static_font(CJK_FONT);
    let spec = AppSpec {
        poll: Some(poll),
        ..AppSpec::new("AI 训练管理", (1180.0, 820.0), State::default, view::view)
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

pub fn start() {
    app().run();
}
