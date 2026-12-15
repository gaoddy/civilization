//! 设置页数据：服务端连接、本机自动拉起与界面外观。
//!
//! 设置项都落在应用根共享状态里（地址与令牌同时供卡牌模块使用），本页不持有私有状态；
//! `Action` 只把用户操作翻译成应用级动作，写入口仍是 `AppState::dispatch_app`。

use rattune_app::RattuneAppHost;

use crate::AppState;
use crate::state::{AppAction, Appearance};

/// 设置页的 Action。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// 连接服务端。
    Connect,
    /// 本机重启 admin-server。
    Restart,
    /// 切换界面外观。
    SetAppearance(Appearance),
    /// 切换本机自动拉起。
    SetAutoLaunch(bool),
}

/// 设置页的写入口。
pub fn dispatch(host: &mut RattuneAppHost<AppState>, action: Action) {
    let app = match action {
        Action::Connect => AppAction::Connect,
        Action::Restart => AppAction::Restart,
        Action::SetAppearance(appearance) => AppAction::SetAppearance(appearance),
        Action::SetAutoLaunch(enabled) => AppAction::SetAutoLaunch(enabled),
    };
    host.state.dispatch_app(app);
}
