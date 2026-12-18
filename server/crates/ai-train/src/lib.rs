//! 训练侧：环境、采样、优势计算与 Python/MLX worker 编排。
//!
//! 参数更新由 Python/MLX worker 承担，本 crate 只保留环境、采样、优势计算与
//! 进程编排；`train` feature 门控这些需要启动子进程的模块。

pub mod ablation;
#[cfg(feature = "train")]
pub mod batch;
#[cfg(feature = "train")]
pub mod behavior_cloning;
pub mod board_pairs;
#[cfg(feature = "train")]
pub mod board_value;
#[cfg(feature = "train")]
pub mod bridge;
pub mod candidates;
pub mod control_pairs;
#[cfg(feature = "train")]
pub mod demos_bin;
pub mod env;
pub mod env_full;
pub mod env_recruit;
pub mod eval;
pub mod eval_full;
pub mod game_detail;
#[cfg(feature = "train")]
pub mod golden;
pub mod heroes;
pub mod league;
pub mod pairs_batches;
#[cfg(feature = "train")]
pub mod pairs_dataset;
#[cfg(feature = "train")]
pub mod ppo;
pub mod progress;
pub mod random_policy;
pub mod rearrange;
pub mod relations;
#[cfg(feature = "train")]
pub mod search_teacher;
#[cfg(feature = "train")]
pub mod seat_strategy;
pub mod self_play;
pub mod shaping;
pub mod strategy_version;
#[cfg(feature = "train")]
pub mod teacher;
#[cfg(feature = "train")]
pub mod timing;
#[cfg(feature = "train")]
pub mod train_full_game;
#[cfg(feature = "train")]
pub mod train_recruit;
#[cfg(feature = "train")]
pub mod trainer;
pub mod value_diag;
pub mod weak_greedy;
#[cfg(feature = "train")]
pub mod weights_init;

/// 训练功能所在的 feature 名。
pub const TRAIN_FEATURE: &str = "train";

/// 棋盘估值数据集（`pairs.jsonl` + `obs.bin`）的 schema 版本；字段变更时递增。
///
/// 2：pair 行增加 `obs_a`/`obs_b` 行号，表头补齐 `obs_dim`、`samples`、
/// `strategy_version` 与权重元数据所需的卡表计数。
/// 4：观测写入样本真实 `turn`，棋盘对只在同一采样回合内配对。
pub const DATA_SCHEMA_VERSION: u32 = 4;

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// 训练栈已迁移到 Python/MLX：crate 清单里不得再出现旧的 Rust 张量后端依赖。
    ///
    /// 关键字拆开拼接，避免扫描器把自己命中也算进去。
    #[test]
    fn trainer_dependency_is_python_only() {
        let legacy = concat!("can", "dle");
        let manifest = include_str!("../../ai-train/Cargo.toml");
        assert!(!manifest.contains(legacy), "Cargo.toml 仍在引用旧训练后端");
    }

    /// 源码与测试里也不得残留旧训练后端的类型或说明。
    #[test]
    fn sources_have_no_legacy_trainer_references() {
        let legacy = concat!("can", "dle");
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        for directory in ["src", "tests"] {
            let directory = root.join(directory);
            for entry in std::fs::read_dir(&directory).expect("读取源码目录") {
                let path = entry.expect("目录项").path();
                if path.extension().is_some_and(|extension| extension == "rs") {
                    let text = std::fs::read_to_string(&path).expect("读取源码");
                    assert!(
                        !text.contains(legacy),
                        "{} 仍包含旧训练后端引用",
                        path.display()
                    );
                }
            }
        }
    }
}
