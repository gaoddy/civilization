//! 训练设备选择。
//!
//! 默认 CPU；设置 `AI_TRAIN_DEVICE=metal` 且启用 `metal` feature 时用 Apple GPU。
//! Metal 后端缺 `layer-norm`/`sigmoid`（candle 0.11 未接线），训练侧已改用
//! 基础算子组合实现，推理侧本来就是纯 Rust 同构实现。

use candle_core::{Device, Result};

/// 训练与优化器使用的设备。
pub fn train_device() -> Result<Device> {
    match std::env::var("AI_TRAIN_DEVICE").as_deref() {
        Ok("metal") | Ok("gpu") => {
            #[cfg(feature = "metal")]
            {
                Device::new_metal(0)
            }
            #[cfg(not(feature = "metal"))]
            {
                Err(candle_core::Error::Msg(
                    "AI_TRAIN_DEVICE=metal 需要编译时启用 `metal` feature".to_string(),
                ))
            }
        }
        _ => Ok(Device::Cpu),
    }
}
