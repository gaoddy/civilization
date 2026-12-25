//! 站位候选防护已迁到 `ai-core::rearrange`，训练、评测与线上解码共用一份实现。
//! 这里保留模块路径，避免既有 `crate::rearrange::*` 调用点改动。

pub use ai_core::rearrange::*;
