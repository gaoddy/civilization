//! Rattune：文明战旗在 Rune 之上的组件系统。
//!
//! 所有组件都是自由函数，第一个参数是 [`Tokens`]；返回值仍是 Rune 的 [`El`]，
//! 调用方可以继续链式设置 key、宽度与事件。控件默认负责主题外观、触控尺寸、
//! 文本对齐与无障碍语义，app 不再直接拼裸控件样式。

pub mod controls;
pub mod feedback;
pub mod layout;
pub mod tokens;

pub use tokens::Tokens;

/// 重导出 Rune，保证 app 与组件使用同一份 `El`、`Color` 与文本类型。
pub use rune;
