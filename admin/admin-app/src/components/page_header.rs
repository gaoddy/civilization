//! 页面页头：展示标题、副标题与右侧操作。

use crate::rattune_rune::El;
use crate::rattune_ui::RattuneTokens;
use crate::rattune_ui::layout::{hstack, vstack};
use crate::rattune_ui::typography::{self, RattuneTextOptions, RattuneTextRole};

/// 页面页头：可选前置入口、大标题、可选副标题与右侧操作。
///
/// 标题使用 `Display` 角色（`heading` 语义），副标题取正文与弱化色；
/// 页头自身带底部间距，内容与页头之间不再另行加间隔。
pub fn page_header(
    title: &str,
    subtitle: Option<&str>,
    leading: Option<El>,
    actions: impl IntoIterator<Item = El>,
) -> El {
    let t = RattuneTokens::current();
    let mut heading = vstack().grow(1.0).min_w(0.0).gap(t.space.xs).child(
        typography::text_with(
            title,
            RattuneTextOptions::new().role(RattuneTextRole::Display),
        )
        .max_lines(1),
    );
    if let Some(subtitle) = subtitle {
        heading = heading.child(
            typography::text_with(
                subtitle,
                RattuneTextOptions::new().role(RattuneTextRole::Body),
            )
            .color(t.color.muted)
            .max_lines(2),
        );
    }
    let mut bar = hstack().w_full().gap(t.space.md).center_y();
    if let Some(leading) = leading {
        bar = bar.child(leading);
    }
    bar = bar.child(heading);
    for action in actions {
        bar = bar.child(action);
    }
    bar.pb(t.space.md)
}
