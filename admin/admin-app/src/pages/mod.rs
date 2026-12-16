//! 页面：训练列表、训练记录、卡牌与设置。每页一个目录，四项目齐全。

pub mod cards;
pub mod settings;
pub mod train;
pub mod train_record;

use crate::rattune_rune::{Cx, El};
use crate::rattune_ui::RattuneTokens;

use crate::AppState;
use crate::state::Page;

/// 按页面身份构建视图；页面栈与二级页都由路由决定。
pub fn view(page: Page, state: &AppState, cx: &mut Cx<AppState>) -> El {
    let t = RattuneTokens::current();
    match page {
        Page::Train => train::view(state, cx, &t),
        Page::Record => train_record::view(state, cx, &t),
        Page::Cards => cards::view(state, cx, &t),
        Page::Settings => settings::view(state, &t),
    }
}
