//! 机器人子模块：只读视图决策 [`brain`] 与真实 WebSocket 客户端 [`client`]。

pub mod brain;
pub mod client;
pub mod dev;

/// 开发与压测机器人的固定账号密码；满足 8–32 位且同时包含字母和数字。
pub const DEV_PASSWORD: &str = "Test12345";
