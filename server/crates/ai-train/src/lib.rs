//! 训练侧：三个环境、PPO、联盟与 CLI。
//!
//! `candle` 依赖放在可选 feature `train` 后，`cargo test --workspace` 默认不编译它；
//! 二进制始终可编译，只有训练子命令需要 `--features train`。

#[cfg(feature = "train")]
pub mod batch;
#[cfg(feature = "train")]
pub mod bridge;
#[cfg(feature = "train")]
pub mod c1_data;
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

/// C0 数据集（`pairs.jsonl` + `obs.bin`）的 schema 版本；字段变更时递增。
///
/// 2：pair 行增加 `obs_a`/`obs_b` 行号，表头补齐 `obs_dim`、`samples`、
/// `strategy_version` 与权重元数据所需的卡表计数。
pub const DATA_SCHEMA_VERSION: u32 = 2;
