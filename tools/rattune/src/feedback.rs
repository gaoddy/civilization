//! 状态、空态、区块标题与字段行。

use rune::{El, col, row, text};

use crate::Tokens;

/// 状态文案的语义色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Muted,
    Error,
}

impl Tone {
    fn color(self, t: &Tokens) -> rune::Color {
        match self {
            Self::Normal => t.color.text,
            Self::Muted => t.color.muted,
            Self::Error => t.color.danger,
        }
    }
}

/// 单行或多行状态文案。
#[must_use]
pub fn status(t: &Tokens, message: impl Into<String>, tone: Tone, max_lines: usize) -> El {
    text(message.into())
        .font(t.text.label)
        .color(tone.color(t))
        .max_lines(max_lines)
}

/// 列表或详情为空时的居中提示。
#[must_use]
pub fn empty_state(t: &Tokens, message: impl Into<String>) -> El {
    col()
        .w_full()
        .grow(1.0)
        .center()
        .child(text(message.into()).font(t.text.body).color(t.color.muted))
}

/// 区块标题。
#[must_use]
pub fn section_title(t: &Tokens, label: impl Into<String>) -> El {
    text(label.into())
        .font(t.text.section)
        .color(t.color.text)
        .pt(t.space.sm)
}

/// 左标签右值的字段行。
#[must_use]
pub fn field_row(t: &Tokens, label: &str, value: &str) -> El {
    row()
        .w_full()
        .gap(t.space.md)
        .child(
            text(label.to_string())
                .font(t.text.label)
                .color(t.color.muted)
                .w(96.0),
        )
        .child(
            text(value.to_string())
                .font(t.text.body)
                .color(t.color.text)
                .grow(1.0),
        )
}

/// 详情尚未选择时的提示。
#[must_use]
pub fn placeholder(t: &Tokens, message: impl Into<String>) -> El {
    text(message.into()).font(t.text.body).color(t.color.muted)
}
