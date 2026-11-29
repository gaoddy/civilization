//! 纯 Rust 模型：结构配置、权重格式与前向计算。
//!
//! 训练侧用同一套张量；推理侧只用本 crate，不引入 ML 运行时。

pub mod config;
pub mod forward;
pub mod forward_batch;
pub mod weights;

use std::fmt;

pub use config::ModelConfig;
pub use forward::{ATTN_HEADS, Scores, board_value, forward, forward_hero, forward_scored};
pub use forward_batch::{DecisionInput, DecisionOutput, forward_batch};
pub use weights::{WEIGHTS_FILE, WEIGHTS_VERSION, Weights};

/// 加载或前向过程中的错误。
#[derive(Debug)]
pub enum ModelError {
    Io(std::io::Error),
    Json(serde_json::Error),
    /// 权重布局版本不符。
    Version(u32),
    /// 观测/候选 schema 版本不符：权重布局与当前目录不兼容。
    SchemaVersion(u32),
    /// 文件不是合法的 safetensors（例如旧版 JSON 清单）。
    Format(String),
    MissingTensor(String),
    Shape(String),
    Index {
        table: String,
        index: i32,
    },
    /// 张量含 NaN/无穷：训练发散或文件损坏，不能当成模型用。
    NonFinite(String),
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "读写失败：{error}"),
            Self::Json(error) => write!(f, "清单解析失败：{error}"),
            Self::Version(version) => write!(
                f,
                "权重版本 {version} 不受支持（当前 {}），需要重新导出",
                crate::WEIGHTS_VERSION
            ),
            Self::SchemaVersion(version) => write!(
                f,
                "权重 schema 版本 {version} 不受支持（当前 {}），需要重新导出",
                ai_core::SCHEMA_VERSION
            ),
            Self::Format(message) => write!(f, "{message}"),
            Self::MissingTensor(name) => write!(f, "缺少张量 {name}"),
            Self::Shape(message) => write!(f, "形状不匹配：{message}"),
            Self::Index { table, index } => write!(f, "{table} 索引越界：{index}"),
            Self::NonFinite(name) => write!(f, "张量 {name} 含非有限值"),
        }
    }
}

impl std::error::Error for ModelError {}

impl From<std::io::Error> for ModelError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for ModelError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

#[cfg(test)]
mod tests {
    /// 观测布局一变，旧的 `trunk.*` 输入维度就不再匹配：
    /// 版本必须递增，否则加载端会按错位维度静默读错权重。
    #[test]
    fn weights_version_tracks_observation_layout() {
        assert_eq!(super::WEIGHTS_VERSION, 5);
    }
}
