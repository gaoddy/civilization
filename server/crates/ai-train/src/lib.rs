//! 训练侧：三个环境、PPO、联盟与 CLI。
//!
//! `candle` 依赖放在可选 feature `train` 后，`cargo test --workspace` 默认不编译它；
//! 二进制始终可编译，只有训练子命令需要 `--features train`。

pub mod candidates;
pub mod data_c0;
#[cfg(feature = "train")]
pub mod device;
pub mod env;
pub mod env_full;
pub mod env_recruit;
pub mod eval;
pub mod eval_full;
#[cfg(feature = "train")]
pub mod golden;
pub mod league;
#[cfg(feature = "train")]
pub mod model;
#[cfg(feature = "train")]
pub mod ppo;
pub mod random_policy;
pub mod rearrange;
pub mod strategy_version;
#[cfg(feature = "train")]
pub mod train_c0;
#[cfg(feature = "train")]
pub mod train_c1;
#[cfg(feature = "train")]
pub mod train_c2;

/// 训练功能所在的 feature 名。
pub const TRAIN_FEATURE: &str = "train";
