//! 设置页数据：服务端连接、本机自动拉起与界面外观。
//!
//! 设置项都落在应用根共享状态里（地址与令牌同时供卡牌模块使用），本页不持有私有状态；
//! `Action` 只把用户操作翻译成应用级动作，写入口仍是 `AppState::dispatch_app`。

use rattune_app::RattuneAppHost;

use crate::AppState;
use crate::rattune_ui::theme::RattunePreset;
use crate::state::{AppAction, Appearance};

/// 设置页的 Action。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// 保存地址与令牌并立即重连。
    Save,
    /// 连接服务端。
    Connect,
    /// 本机重启 admin-server。
    Restart,
    /// 切换界面外观。
    SetAppearance(Appearance),
    /// 切换主题预设。
    SetTheme(RattunePreset),
    /// 切换本机自动拉起。
    SetAutoLaunch(bool),
}

/// 设置页的写入口。
pub fn dispatch(host: &mut RattuneAppHost<AppState>, action: Action) {
    match action {
        Action::Save => save(host),
        Action::Connect => {
            host.state.set_settings_notice(None);
            host.state.dispatch_app(AppAction::Connect);
        }
        Action::Restart => host.state.dispatch_app(AppAction::Restart),
        Action::SetAppearance(appearance) => {
            host.state
                .dispatch_app(AppAction::SetAppearance(appearance));
            let _ = host.persist();
        }
        Action::SetTheme(theme) => {
            host.state.dispatch_app(AppAction::SetTheme(theme));
            let _ = host.persist();
        }
        Action::SetAutoLaunch(enabled) => {
            host.state.dispatch_app(AppAction::SetAutoLaunch(enabled));
        }
    }
}

/// 保存连接设置：把草稿记为已保存值、写入偏好、提示并立即重连。
fn save(host: &mut RattuneAppHost<AppState>) {
    host.state.save_connection();
    let saved = host.persist();
    if saved {
        host.state.set_settings_notice(Some("已保存".to_string()));
        host.state.clear_error();
        host.state.set_status("正在连接…".to_string());
        host.state.dispatch_app(AppAction::Connect);
    } else {
        host.state.set_settings_notice(None);
        host.state.set_error("保存设置失败".to_string());
    }
}
