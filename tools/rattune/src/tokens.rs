//! 设计令牌：颜色、间距、圆角、字体、尺寸与动效。

use rune::tok::{self, Theme};
use rune::{Color, Spring, TextStyle};

/// 一套设计令牌。当前只有深色与浅色两种系统外观，组件不自行切换。
#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    pub dark: bool,
    pub color: Colors,
    pub space: Space,
    pub radius: Radius,
    pub text: Typography,
    pub size: Sizes,
    pub motion: Spring,
}

impl Tokens {
    /// 按系统外观构造令牌。颜色沿用 Rune 的语义主题，尺寸与圆角是本项目自己的刻度。
    #[must_use]
    pub fn new(dark: bool) -> Self {
        let theme = tok::theme(dark);
        Self {
            dark,
            color: Colors {
                bg: theme.bg,
                surface: theme.card,
                border: theme.card_border,
                text: theme.text,
                muted: theme.text_secondary,
                accent: tok::accent(0, dark),
                danger: tok::accent(2, dark),
                shadow: theme.shadow,
                hover: theme.hover,
                press: theme.press,
            },
            space: Space {
                xs: 2.0,
                sm: 4.0,
                md: 8.0,
                lg: 12.0,
                xl: 16.0,
                xxl: 24.0,
            },
            radius: Radius {
                badge: 5.0,
                row: 4.0,
                sm: 6.0,
                chip: 10.0,
                md: 8.0,
                lg: 12.0,
                xl: 14.0,
                xxl: 16.0,
                sheet: 22.0,
            },
            text: Typography {
                body: tok::type_::BODY,
                label: tok::type_::LABEL,
                title: tok::type_::TITLE,
                section: tok::type_::SECTION,
                mono: tok::type_::MONO_CAPTION,
            },
            size: Sizes {
                control: 32.0,
                touch: 44.0,
                row: 34.0,
                phone_row: 64.0,
                tab_bar: 56.0,
                screen_pad: 16.0,
            },
            motion: tok::motion::SNAPPY,
        }
    }

    /// 原始主题，供确有需要时读取未映射的语义色。
    #[must_use]
    pub fn theme(&self) -> Theme {
        tok::theme(self.dark)
    }
}

/// 语义颜色。
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub bg: Color,
    pub surface: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub danger: Color,
    pub shadow: Color,
    pub hover: Color,
    pub press: Color,
}

/// 间距刻度。
#[derive(Clone, Copy, Debug)]
pub struct Space {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    pub xxl: f32,
}

/// 圆角刻度。
#[derive(Clone, Copy, Debug)]
pub struct Radius {
    pub badge: f32,
    pub row: f32,
    pub sm: f32,
    pub chip: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    pub xxl: f32,
    pub sheet: f32,
}

/// 字体样式。
#[derive(Clone, Copy, Debug)]
pub struct Typography {
    pub body: TextStyle,
    pub label: TextStyle,
    pub title: TextStyle,
    pub section: TextStyle,
    pub mono: TextStyle,
}

/// 控件尺寸。
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    pub control: f32,
    pub touch: f32,
    pub row: f32,
    pub phone_row: f32,
    pub tab_bar: f32,
    pub screen_pad: f32,
}
