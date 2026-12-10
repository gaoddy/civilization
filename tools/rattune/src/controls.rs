//! 控件：按钮、图标按钮、输入框、页签、芯片、徽章与列表行。

use rune::{Align, El, TextEdit, col, row, text, text_input};

use crate::Tokens;

/// 控件尺寸档位：紧凑用于桌面工具条，触控用于手机与主要操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlSize {
    Compact,
    Touch,
}

impl ControlSize {
    /// 该档位的最小高度。
    #[must_use]
    pub fn height(self, t: &Tokens) -> f32 {
        match self {
            Self::Compact => t.size.control,
            Self::Touch => t.size.touch,
        }
    }

    fn is_touch(self) -> bool {
        self == Self::Touch
    }
}

/// 页签形态：紧凑用于详情内页签，填充用于手机底部主切换。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabStyle {
    Compact,
    Fill,
}

/// 文本按钮。默认水平与垂直居中，`label` 同时作为无障碍名。
pub fn button<S: 'static>(
    t: &Tokens,
    label: impl Into<String>,
    size: ControlSize,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let label = label.into();
    text(label.clone())
        .role("button")
        .label(label)
        .font(t.text.label)
        .color(t.color.accent)
        .min_h(size.height(t))
        .px(if size.is_touch() {
            t.space.xl
        } else {
            t.space.lg
        })
        .center()
        .align(Align::Center)
        .align_y(Align::Center)
        .radius(t.radius.lg)
        .fill(t.color.surface)
        .border(1.0, t.color.border)
        .hover(t.color.hover)
        .press(t.color.press)
        .on_press(on_press)
}

/// 图标按钮：正方形触控目标，字形水平与垂直居中。
pub fn icon_button<S: 'static>(
    t: &Tokens,
    glyph: &str,
    accessible_label: &str,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    text(glyph)
        .role("button")
        .label(accessible_label)
        .font(t.text.title)
        .color(t.color.muted)
        .size(t.size.touch, t.size.touch)
        .center()
        .align(Align::Center)
        .align_y(Align::Center)
        .radius(t.radius.lg)
        .fill(t.color.surface)
        .border(1.0, t.color.border)
        .hover(t.color.hover)
        .press(t.color.press)
        .on_press(on_press)
}

/// 单行文本输入框。字形默认垂直居中，文本仍从左起排。
pub fn text_field<S: 'static, F>(
    t: &Tokens,
    edit: &TextEdit,
    label: &str,
    placeholder: &str,
    size: ControlSize,
    on_edit: F,
) -> El
where
    F: for<'a> Fn(&'a mut S) -> &'a mut TextEdit + 'static,
{
    text_input(edit, t.text.body)
        .label(label)
        .color(t.color.text)
        .placeholder(placeholder, t.color.muted)
        .caret(t.color.accent, t.color.accent.alpha(0.28))
        .on_edit(on_edit)
        .min_h(size.height(t))
        .px(t.space.lg)
        .py(if size.is_touch() { t.space.sm } else { 0.0 })
        .align_y(Align::Center)
        .radius(t.radius.lg)
        .fill(t.color.surface)
        .border(1.0, t.color.border)
}

/// 单个页签。
pub fn tab<S: 'static>(
    t: &Tokens,
    label: impl Into<String>,
    active: bool,
    style: TabStyle,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let label = label.into();
    let mut e = text(label)
        .role("tab")
        .a11y_selected(active)
        .font(t.text.label)
        .color(if active {
            t.color.accent
        } else {
            t.color.muted
        });
    e = match style {
        TabStyle::Compact => e.px(t.space.lg).py(t.space.xs).radius(t.radius.sm),
        TabStyle::Fill => e
            .grow(1.0)
            .h(t.size.touch)
            .center()
            .align(Align::Center)
            .align_y(Align::Center)
            .radius(t.radius.xl),
    };
    e.fill(if active { t.color.surface } else { t.color.bg })
        .border(
            1.0,
            if active {
                t.color.accent.alpha(0.5)
            } else {
                t.color.border
            },
        )
        .hover(t.color.hover)
        .press(t.color.press)
        .on_press(on_press)
}

/// 页签条目。
pub struct TabItem<S> {
    pub label: String,
    pub active: bool,
    pub on_press: Box<dyn Fn(&mut S) + 'static>,
}

impl<S> TabItem<S> {
    #[must_use]
    pub fn new(
        label: impl Into<String>,
        active: bool,
        on_press: impl Fn(&mut S) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            active,
            on_press: Box::new(on_press),
        }
    }
}

/// 一组页签；`Fill` 会占满整行。
pub fn tab_bar<S: 'static>(t: &Tokens, style: TabStyle, items: Vec<TabItem<S>>) -> El {
    let mut bar = if style == TabStyle::Fill {
        row().w_full().h(t.size.tab_bar).gap(t.space.sm)
    } else {
        row().gap(t.space.sm)
    };
    for item in items {
        bar = bar.child(tab(t, item.label, item.active, style, item.on_press));
    }
    bar
}

/// 筛选芯片；`touch` 时最小高度提高到触控目标。
pub fn chip<S: 'static>(
    t: &Tokens,
    label: impl Into<String>,
    active: bool,
    touch: bool,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let label = label.into();
    let mut e = text(label).font(t.text.label).color(if active {
        t.color.accent
    } else {
        t.color.muted
    });
    if touch {
        e = e
            .min_h(t.size.touch)
            .center()
            .align_y(Align::Center)
            .radius(t.radius.chip);
    } else {
        e = e.py(t.space.xs).radius(t.radius.sm);
    }
    e.px(t.space.lg)
        .fill(if active { t.color.surface } else { t.color.bg })
        .border(
            1.0,
            if active {
                t.color.accent.alpha(0.5)
            } else {
                t.color.border
            },
        )
        .hover(t.color.hover)
        .press(t.color.press)
        .on_press(on_press)
}

/// 数值徽章。
#[must_use]
pub fn badge(t: &Tokens, label: impl Into<String>) -> El {
    // 7/2 是徽章的固定内边距，不参与全局间距刻度。
    text(label.into())
        .font(t.text.label)
        .color(t.color.muted)
        .px(7.0)
        .py(2.0)
        .radius(t.radius.badge)
        .fill(t.color.surface)
}

/// 可点行的外观骨架；内容由调用方追加子元素。
pub fn row_surface<S: 'static>(
    t: &Tokens,
    selected: bool,
    height: f32,
    radius: f32,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    row()
        .w_full()
        .h(height)
        .px(t.space.sm)
        .gap(t.space.md)
        .center_y()
        .radius(radius)
        .fill(if selected {
            t.color.surface
        } else {
            t.color.bg
        })
        .hover(t.color.hover)
        .press(t.color.press)
        .on_press(on_press)
}

/// 标准列表行：标题、副标题、尾部信息与手机端 `›`。
pub fn list_row<S: 'static>(
    t: &Tokens,
    title: &str,
    meta: &str,
    trailing: &str,
    selected: bool,
    touch: bool,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let height = if touch { t.size.phone_row } else { t.size.row };
    let mut e = row_surface(t, selected, height, t.radius.lg, on_press)
        .child(
            col()
                .grow(1.0)
                .gap(3.0)
                .child(
                    text(title.to_string())
                        .font(t.text.body)
                        .color(t.color.text)
                        .max_lines(1),
                )
                .child(
                    text(meta.to_string())
                        .font(t.text.label)
                        .color(t.color.muted)
                        .max_lines(1),
                ),
        )
        .child(
            text(trailing.to_string())
                .font(t.text.label)
                .color(t.color.muted)
                .max_lines(1),
        );
    if touch {
        e = e.child(text("›").font(t.text.body).color(t.color.muted));
    }
    e
}
