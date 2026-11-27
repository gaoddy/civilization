//! 训练设备选择。
//!
//! 默认 CPU：candle 0.11 的 Metal f32 反向实测慢于 CPU（batch 越大差距越大），
//! 不能作为默认路径。启用 `metal` feature 后可用 `AI_TRAIN_DEVICE=metal` 显式切换；
//! Metal 后端缺 `layer-norm`/`sigmoid`（candle 0.11 未接线），训练侧已改用基础
//! 算子组合实现，推理侧本来就是纯 Rust 同构实现。

use candle_core::{Device, Result};

/// 是否启用 Metal 后端。
pub const METAL_ENABLED: bool = cfg!(feature = "metal");

/// 训练与优化器使用的设备。
///
/// - `metal` / `gpu`：要求用 Metal，feature 未启用时报错，不静默降级；
/// - `cpu` 或未设置：CPU（Metal f32 实测慢于 CPU，见模块注释）；
/// - 其他取值：报错，避免拼写错误被当成 CPU。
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
        Ok("cpu") => Ok(Device::Cpu),
        Ok(other) => Err(candle_core::Error::Msg(format!(
            "AI_TRAIN_DEVICE 只支持 cpu / metal / gpu：{other}"
        ))),
        Err(std::env::VarError::NotPresent) => Ok(Device::Cpu),
        Err(error) => Err(candle_core::Error::Msg(format!(
            "读取 AI_TRAIN_DEVICE 失败：{error}"
        ))),
    }
}
