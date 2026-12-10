//! 布局与容器：整页、工具条、面板、设置层、滚动区与分栏。

use rune::{El, ScrollSpec, col, row};

use crate::Tokens;

/// 整页骨架：铺满、背景色与默认间距。安全区由 app 计算后叠加。
#[must_use]
pub fn screen(t: &Tokens) -> El {
    col().w_full().h_full().gap(t.space.md).fill(t.color.bg)
}

/// 工具条：单行、触控高度与统一间距。
#[must_use]
pub fn bar(t: &Tokens) -> El {
    row().w_full().h(t.size.touch).gap(t.space.md).center_y()
}

/// 面板：表面色、1pt 边框与默认圆角。
#[must_use]
pub fn panel(t: &Tokens) -> El {
    col()
        .radius(t.radius.lg)
        .fill(t.color.surface)
        .border(1.0, t.color.border)
}

/// 设置层/底部抽屉的容器。
#[must_use]
pub fn sheet(t: &Tokens) -> El {
    col()
        .radius(t.radius.sheet)
        .fill(t.color.surface)
        .border(1.0, t.color.border)
        .motion(t.motion)
}

/// 可滚动区域：占满剩余高度并按需滚动。
#[must_use]
pub fn scroll(t: &Tokens) -> El {
    let _ = t;
    col()
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
}

/// 桌面左右分栏，手机上下分栏。
#[must_use]
pub fn split(t: &Tokens, left: El, detail: El, wide: bool) -> El {
    if wide {
        row()
            .w_full()
            .grow(1.0)
            .gap(t.space.lg)
            .child(left)
            .child(col().h_full().grow(1.0).child(detail))
    } else {
        col()
            .w_full()
            .grow(1.0)
            .gap(t.space.md)
            .child(left)
            .child(detail.grow(1.0))
    }
}
