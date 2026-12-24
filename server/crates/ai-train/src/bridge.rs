//! 训练批次的三缓冲共享内存：`run_dir/batch.bin` 映射为三个等长槽位。
//!
//! 三缓冲支持流水线并行：
//! - 槽位 A：采样线程写入新批次
//! - 槽位 B：训练线程正在处理
//! - 槽位 C：已完成，等待采样线程读取权重
//!
//! Rust 采样侧写满 `round % 3` 号槽位后翻转轮次；Python worker 异步处理稳定
//! 槽位。三个槽位互不覆盖，写入第 `r` 轮不会破坏第 `r - 1` 和 `r - 2` 轮的数据。
//!
//! 单槽长度取 [`Layout::byte_len`]（已向上补齐到 4 的倍数），因此
//! `index * slot_len` 恒为 4 的倍数，每个槽的 f32 列相对映射基址同样对齐。

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ai_core::{ACTION_FEATURE_DIM, ACTION_KIND_SLOTS, OBS_DIM};
use ai_model::Weights;
use memmap2::MmapMut;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::batch::{LAYOUT_VERSION, Layout};

/// 三缓冲共享内存（流水线并行优化）。
#[derive(Debug)]
pub struct TripleBuffer {
    #[allow(dead_code, reason = "持有 File 以维持 mmap 映射的生命周期")]
    file: File,
    map: MmapMut,
    layout: Layout,
}

impl TripleBuffer {
    /// 创建（或复用）`path` 并映射 `3 * slot_len` 字节。
    pub fn create(path: impl AsRef<Path>, layout: Layout) -> io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        Self::map(file, layout, true)
    }

    /// 打开已存在的三缓冲文件。
    pub fn open(path: impl AsRef<Path>, layout: Layout) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        Self::map(file, layout, false)
    }

    fn map(file: File, layout: Layout, resize: bool) -> io::Result<Self> {
        let slot_len = layout.byte_len();
        let needed = (3 * slot_len) as u64;
        let actual = file.metadata()?.len();
        if resize {
            if actual != needed {
                file.set_len(needed)?;
            }
        } else if actual < needed {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("三缓冲文件 {actual} 字节不足，至少需要 {needed} 字节"),
            ));
        }
        // SAFETY: 文件以读写打开且长度已校验；映射生命周期由 `map` 字段持有。
        let map = unsafe { MmapMut::map_mut(&file)? };
        Ok(Self { file, map, layout })
    }

    /// 布局。
    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// 单槽字节数。
    pub fn slot_len(&self) -> usize {
        self.layout.byte_len()
    }

    /// `round % 3` 号槽位的可变视图。
    pub fn slot(&mut self, round: u64) -> &mut [u8] {
        let index = (round % 3) as usize;
        let len = self.slot_len();
        let start = index * len;
        &mut self.map[start..start + len]
    }

    /// `round % 3` 号槽位的只读视图。
    pub fn slot_ref(&self, round: u64) -> &[u8] {
        let index = (round % 3) as usize;
        let len = self.slot_len();
        let start = index * len;
        &self.map[start..start + len]
    }

    /// 刷新映射到磁盘（同步语义）。
    pub fn flush(&self) -> io::Result<()> {
        self.map.flush()
    }
}

/// 双缓冲共享内存（向后兼容，新代码使用 TripleBuffer）。
#[derive(Debug)]
pub struct DoubleBuffer {
    file: File,
    map: MmapMut,
    layout: Layout,
}

impl DoubleBuffer {
    /// 创建（或复用）`path` 并映射 `2 * slot_len` 字节。
    ///
    /// 文件已存在时保留原内容（只按布局长度截断/扩展），因此重启进程可以
    /// 直接复用上一次的槽位。
    pub fn create(path: impl AsRef<Path>, layout: Layout) -> io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        Self::map(file, layout, true)
    }

    /// 打开已存在的双缓冲文件。
    pub fn open(path: impl AsRef<Path>, layout: Layout) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        Self::map(file, layout, false)
    }

    fn map(file: File, layout: Layout, resize: bool) -> io::Result<Self> {
        let slot_len = layout.byte_len();
        let needed = (2 * slot_len) as u64;
        let actual = file.metadata()?.len();
        if resize {
            if actual != needed {
                file.set_len(needed)?;
            }
        } else if actual < needed {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("双缓冲文件 {actual} 字节不足，至少需要 {needed} 字节"),
            ));
        }
        // SAFETY: 文件以读写打开且长度已校验；映射生命周期由 `map` 字段持有。
        let map = unsafe { MmapMut::map_mut(&file)? };
        Ok(Self { file, map, layout })
    }

    /// 布局。
    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// 单槽字节数。
    pub fn slot_len(&self) -> usize {
        self.layout.byte_len()
    }

    /// `round % 2` 号槽位的可变视图。
    pub fn slot(&mut self, round: u64) -> &mut [u8] {
        let index = (round % 2) as usize;
        let len = self.slot_len();
        let start = index * len;
        &mut self.map[start..start + len]
    }

    /// `round % 2` 号槽位的只读视图。
    pub fn slot_ref(&self, round: u64) -> &[u8] {
        let index = (round % 2) as usize;
        let len = self.slot_len();
        let start = index * len;
        &self.map[start..start + len]
    }

    /// 刷盘（`msync`），确保其它进程/重新打开可见。
    pub fn flush(&self) -> io::Result<()> {
        self.map.flush()?;
        self.file.sync_all()
    }
}

// ---------------------------------------------------------------------------
// UDS 控制协议与 Python 子进程（Task 9）
// ---------------------------------------------------------------------------

/// 训练 worker 的控制 socket 文件名；没有显式 `--socket` 时位于 `run_dir` 下。
pub const SOCKET_FILE: &str = "worker.sock";
/// 双缓冲批次文件名（与 [`DoubleBuffer`] 共用）。
pub const BATCH_FILE: &str = "batch.bin";
/// 每轮推理布局权重文件名（无 `model.` 前缀，可被 [`Weights::load`] 读取）。
pub const WEIGHTS_FILE: &str = "weights.safetensors";
/// 按轮次落盘的检查点文件名（带 `model.` / `optimizer.` 前缀）。
pub const CHECKPOINT_FILE: &str = "checkpoint.safetensors";
/// 错误信息里保留的 stderr 末尾行数。
pub const STDERR_TAIL_LINES: usize = 50;
/// 单帧 JSON 最大字节数；控制消息都是小对象，超限视为协议错误。
pub const MAX_FRAME_BYTES: usize = 1 << 20;
/// 等待一轮训练结果的默认超时。
pub const DEFAULT_RESPONSE_TIMEOUT: Duration = Duration::from_secs(300);

/// 握手的默认超时；Python 导入 MLX 需要一点时间。
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);
/// 发送 `stop` 后等待子进程退出的时间。
const STOP_TIMEOUT: Duration = Duration::from_secs(5);

/// 控制协议、子进程与权重读取错误。
#[derive(Debug)]
pub enum BridgeError {
    /// 控制通道读写失败。
    Io(io::Error),
    /// 控制帧 JSON 编解码失败。
    Json(serde_json::Error),
    /// 协议内容不符（缺字段、帧长错误、轮次非单调等）。
    Protocol(String),
    /// 等待响应超时。
    Timeout {
        /// 正在等待的操作。
        operation: &'static str,
        /// 超时毫秒数。
        millis: u128,
    },
    /// 子进程已退出；`stderr` 是末尾 [`STDERR_TAIL_LINES`] 行。
    ChildExited {
        /// 退出码；被信号终止时为 `None`。
        status: Option<i32>,
        /// stderr 末尾若干行。
        stderr: Vec<String>,
    },
    /// Python worker 主动返回了 `error` 帧。
    Worker(String),
    /// 握手版本不符。
    Version {
        /// 字段名。
        field: &'static str,
        /// 期望值。
        expected: u64,
        /// 实际值。
        found: u64,
    },
    /// 读取推理权重失败。
    Model(ai_model::ModelError),
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "控制通道读写失败：{error}"),
            Self::Json(error) => write!(formatter, "控制帧 JSON 解析失败：{error}"),
            Self::Protocol(message) => write!(formatter, "{message}"),
            Self::Timeout { operation, millis } => {
                write!(formatter, "{operation} 超时（{millis} 毫秒）")
            }
            Self::ChildExited { status, stderr } => {
                let status =
                    status.map_or_else(|| "被信号终止".to_string(), |code| code.to_string());
                write!(formatter, "训练子进程已退出（状态 {status}）")?;
                if !stderr.is_empty() {
                    writeln!(formatter, "；stderr 末尾 {} 行：", stderr.len())?;
                    for line in stderr {
                        writeln!(formatter, "{line}")?;
                    }
                }
                Ok(())
            }
            Self::Worker(message) => write!(formatter, "训练 worker 报错：{message}"),
            Self::Version {
                field,
                expected,
                found,
            } => write!(formatter, "{field} 不符：期望 {expected}，实际 {found}"),
            Self::Model(error) => write!(formatter, "读取训练权重失败：{error}"),
        }
    }
}

impl std::error::Error for BridgeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            Self::Model(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for BridgeError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for BridgeError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

impl From<ai_model::ModelError> for BridgeError {
    fn from(error: ai_model::ModelError) -> Self {
        Self::Model(error)
    }
}

/// 把一条 JSON 消息编码成「4 字节小端长度 + JSON」帧。
pub fn encode_frame(message: &Value) -> Result<Vec<u8>, BridgeError> {
    let body = serde_json::to_vec(message)?;
    if body.len() > MAX_FRAME_BYTES {
        return Err(BridgeError::Protocol(format!(
            "控制帧 {} 字节超过上限 {MAX_FRAME_BYTES}",
            body.len()
        )));
    }
    let length = u32::try_from(body.len())
        .map_err(|_| BridgeError::Protocol("控制帧长度超出 u32".to_string()))?;
    let mut frame = Vec::with_capacity(4 + body.len());
    frame.extend_from_slice(&length.to_le_bytes());
    frame.extend_from_slice(&body);
    Ok(frame)
}

/// 解析「4 字节小端长度 + JSON」帧，要求帧长严格匹配且内容是 JSON 对象。
pub fn decode_frame(bytes: &[u8]) -> Result<Value, BridgeError> {
    if bytes.len() < 4 {
        return Err(BridgeError::Protocol(format!(
            "控制帧短于 4 字节长度前缀：{} 字节",
            bytes.len()
        )));
    }
    let prefix: [u8; 4] = bytes
        .get(..4)
        .and_then(|slice| slice.try_into().ok())
        .ok_or_else(|| BridgeError::Protocol("控制帧长度前缀缺失".to_string()))?;
    let length = u32::from_le_bytes(prefix) as usize;
    if length == 0 {
        return Err(BridgeError::Protocol("控制帧长度为 0".to_string()));
    }
    if length > MAX_FRAME_BYTES {
        return Err(BridgeError::Protocol(format!(
            "控制帧 {length} 字节超过上限 {MAX_FRAME_BYTES}"
        )));
    }
    let payload = bytes.len() - 4;
    if payload != length {
        return Err(BridgeError::Protocol(format!(
            "控制帧声明 {length} 字节，实际 {payload} 字节"
        )));
    }
    let value: Value = serde_json::from_slice(&bytes[4..])?;
    if !value.is_object() {
        return Err(BridgeError::Protocol(
            "控制消息必须是 JSON 对象".to_string(),
        ));
    }
    Ok(value)
}

fn write_frame(stream: &mut UnixStream, message: &Value) -> Result<(), BridgeError> {
    stream.write_all(&encode_frame(message)?)?;
    stream.flush()?;
    Ok(())
}

fn read_frame(
    stream: &mut UnixStream,
    operation: &'static str,
    timeout: Duration,
) -> Result<Value, BridgeError> {
    stream.set_read_timeout(Some(timeout))?;
    let mut header = [0u8; 4];
    read_exact(stream, &mut header, operation, timeout)?;
    let length = u32::from_le_bytes(header) as usize;
    if length == 0 || length > MAX_FRAME_BYTES {
        return Err(BridgeError::Protocol(format!(
            "控制帧长度 {length} 不在 (0, {MAX_FRAME_BYTES}] 内"
        )));
    }
    let mut body = vec![0u8; length];
    read_exact(stream, &mut body, operation, timeout)?;
    let mut frame = Vec::with_capacity(4 + length);
    frame.extend_from_slice(&header);
    frame.extend_from_slice(&body);
    decode_frame(&frame)
}

fn read_exact(
    stream: &mut UnixStream,
    buffer: &mut [u8],
    operation: &'static str,
    timeout: Duration,
) -> Result<(), BridgeError> {
    match stream.read_exact(buffer) {
        Ok(()) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) =>
        {
            Err(BridgeError::Timeout {
                operation,
                millis: timeout.as_millis(),
            })
        }
        Err(error) => Err(error.into()),
    }
}

/// `hello` 消息：Rust 在启动 worker 后发送，Python 据此构造模型与批次布局。
///
/// 除简报列出的字段外，还携带三张嵌入表的条目数（`card_count` /
/// `hero_count` / `skill_count`）。Rust `Weights::load` 强制校验这三项，
/// Python 必须用它们重建嵌入表并写进 `weights.safetensors` metadata。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    /// 批次布局版本；与 [`crate::batch::LAYOUT_VERSION`] 一致。
    pub layout_version: u32,
    /// 观测/动作 schema 版本；与 `ai_core::SCHEMA_VERSION` 一致。
    pub schema_version: u32,
    /// 权重布局版本；与 `ai_model::WEIGHTS_VERSION` 一致。
    pub weights_version: u32,
    /// 观测宽度。
    pub obs_dim: usize,
    /// 每候选特征宽度。
    pub feature_dim: usize,
    /// 动作类别数。
    pub kind_slots: usize,
    /// 隐藏宽度。
    pub hidden: usize,
    /// 主干层数。
    pub layers: usize,
    /// 嵌入宽度。
    pub card_emb: usize,
    /// 目录指纹；Python 原样写入产物 metadata，不解释。
    pub catalog_hash: String,
    /// 每批决策容量。
    pub n_cap: usize,
    /// 每决策候选容量。
    pub m_cap: usize,
    /// 卡牌嵌入表条目数。
    pub card_count: usize,
    /// 英雄嵌入表条目数。
    pub hero_count: usize,
    /// 技能嵌入表条目数。
    pub skill_count: usize,
    /// 检查点频率（轮）；缺省由 Python 取 20。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoint_every: Option<usize>,
    /// PPO 裁剪半径；缺省由 Python 取 0.2。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<f32>,
    /// 价值裁剪半径；缺省由 Python 取 0.2。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_clip: Option<f32>,
    /// 每次 PPO 更新的 epoch 数；缺省由 Python 取 4。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epochs: Option<usize>,
    /// 初始学习率；缺省由 Python 取 3e-4。每轮可在 `train` 消息里覆盖。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr: Option<f32>,
    /// 初始熵奖励系数；缺省由 Python 取 0.01。每轮可在 `train` 消息里覆盖。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entropy: Option<f32>,
    /// 熵奖励系数下限比例；缺省由 Python 取 0.1（R18）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entropy_floor_ratio: Option<f32>,
    /// 全局梯度范数裁剪阈值；缺省由 Python 取 0.5（R17）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grad_clip: Option<f32>,
    /// 一次更新的最小决策数；不足时跳过参数更新（R19）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_update_decisions: Option<usize>,
    /// 行为克隆参考策略的 KL 系数；`Some(> 0)` 时 worker 读取
    /// `run_dir/reference.safetensors` 并在 PPO 损失里加 KL 正则。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kl_coef: Option<f32>,
}

impl Default for Hello {
    fn default() -> Self {
        Self {
            layout_version: LAYOUT_VERSION,
            schema_version: ai_core::SCHEMA_VERSION,
            weights_version: ai_model::WEIGHTS_VERSION,
            obs_dim: OBS_DIM,
            feature_dim: ACTION_FEATURE_DIM,
            kind_slots: ACTION_KIND_SLOTS,
            hidden: 512,
            layers: 4,
            card_emb: 32,
            catalog_hash: String::new(),
            n_cap: 0,
            m_cap: 0,
            card_count: 0,
            hero_count: 0,
            skill_count: 0,
            checkpoint_every: None,
            clip: None,
            value_clip: None,
            epochs: None,
            lr: None,
            entropy: None,
            entropy_floor_ratio: None,
            grad_clip: None,
            min_update_decisions: None,
            kl_coef: None,
        }
    }
}

impl Hello {
    /// 批次布局参数；容量与维度都来自握手。
    pub fn layout(&self) -> Layout {
        Layout {
            n_cap: self.n_cap,
            m_cap: self.m_cap,
            obs_dim: self.obs_dim,
            feature_dim: self.feature_dim,
            kind_slots: self.kind_slots,
        }
    }

    /// 校验版本、生产常量与调用方传入的布局。
    ///
    /// 版本不符时错误信息同时带期望值与实际值；Python 侧会做同样的检查，
    /// 两边都不接受不一致的握手。
    pub fn validate(&self, layout: &Layout) -> Result<(), BridgeError> {
        check_version(
            "schema_version",
            self.schema_version,
            ai_core::SCHEMA_VERSION,
        )?;
        check_version(
            "weights_version",
            self.weights_version,
            ai_model::WEIGHTS_VERSION,
        )?;
        check_version("layout_version", self.layout_version, LAYOUT_VERSION)?;
        check_exact("obs_dim", self.obs_dim, OBS_DIM)?;
        check_exact("feature_dim", self.feature_dim, ACTION_FEATURE_DIM)?;
        check_exact("kind_slots", self.kind_slots, ACTION_KIND_SLOTS)?;
        for (field, value) in [
            ("hidden", self.hidden),
            ("layers", self.layers),
            ("card_emb", self.card_emb),
            ("n_cap", self.n_cap),
            ("m_cap", self.m_cap),
            ("card_count", self.card_count),
            ("hero_count", self.hero_count),
            ("skill_count", self.skill_count),
        ] {
            if value == 0 {
                return Err(BridgeError::Protocol(format!("hello {field} 必须为正")));
            }
        }
        if self.catalog_hash.trim().is_empty() {
            return Err(BridgeError::Protocol(
                "hello catalog_hash 不能为空".to_string(),
            ));
        }
        if let Some(every) = self.checkpoint_every
            && every == 0
        {
            return Err(BridgeError::Protocol(
                "hello checkpoint_every 必须为正".to_string(),
            ));
        }
        if let Some(epochs) = self.epochs
            && epochs == 0
        {
            return Err(BridgeError::Protocol("hello epochs 必须为正".to_string()));
        }
        for (field, value) in [
            ("clip", self.clip),
            ("value_clip", self.value_clip),
            ("lr", self.lr),
            ("entropy", self.entropy),
            ("kl_coef", self.kl_coef),
        ] {
            if let Some(value) = value
                && !value.is_finite()
            {
                return Err(BridgeError::Protocol(format!("hello {field} 必须是有限值")));
            }
        }
        if let Some(value) = self.kl_coef
            && value < 0.0
        {
            return Err(BridgeError::Protocol(format!(
                "hello kl_coef 必须为非负数：{value}"
            )));
        }
        check_exact("layout.obs_dim", layout.obs_dim, self.obs_dim)?;
        check_exact("layout.feature_dim", layout.feature_dim, self.feature_dim)?;
        check_exact("layout.kind_slots", layout.kind_slots, self.kind_slots)?;
        check_exact("layout.n_cap", layout.n_cap, self.n_cap)?;
        check_exact("layout.m_cap", layout.m_cap, self.m_cap)?;
        Ok(())
    }
}

fn check_version(field: &'static str, found: u32, expected: u32) -> Result<(), BridgeError> {
    if found == expected {
        Ok(())
    } else {
        Err(BridgeError::Version {
            field,
            expected: u64::from(expected),
            found: u64::from(found),
        })
    }
}

fn check_exact(field: &'static str, found: usize, expected: usize) -> Result<(), BridgeError> {
    if found == expected {
        Ok(())
    } else {
        Err(BridgeError::Protocol(format!(
            "{field} 不符：期望 {expected}，实际 {found}"
        )))
    }
}

/// 一轮采样的稳定性统计（R20）；由编排侧填，缺失项写 `null`。
///
/// 该对象只出现在 ai-train ⇄ worker 的内部 `train` 消息里，不进
/// `protocol/schema/v1/`。Python 侧兼容整个对象缺失，四项都写 `null`。
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct UpdateStats {
    /// 本轮八人完整对局截断局 / 八人完整对局局数；本轮没有八人完整对局局时为 `None`。
    pub truncation_rate: Option<f64>,
    /// 被选中的站位决策里不改变棋盘的比例；没有站位决策时为 `None`。
    pub no_op_rearrange_rate: Option<f64>,
    /// 本轮对手最终名次的标准差；没有可用的八人完整对局名次时为 `None`。
    pub opponent_rank_spread: Option<f64>,
    /// 对手平均名次减学习者名次（正数表示学习者排名更靠前）。
    pub rank_advantage: Option<f64>,
    /// 本轮启发式座位的总决策数；没有启发式座位时为 `None`。
    pub heuristic_decisions: Option<usize>,
    /// 本轮启发式座位的平均名次；没有启发式座位完成的对局时为 `None`。
    pub heuristic_mean_placement: Option<f64>,
}

/// 一轮训练请求；由采样侧在写满槽位后提交。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrainRequest {
    /// 训练轮次；必须严格大于上一轮。
    pub round: u64,
    /// 批次所在槽位（`0` 或 `1`）。
    pub slot: u8,
    /// 本批决策数。
    pub n_decisions: usize,
    /// 本批有效候选总数。
    pub n_candidates: usize,
    /// 本轮检查点频率覆盖（轮）；`None` 时用 hello 的值或默认 20。
    pub checkpoint_every: Option<usize>,
    /// 本轮学习率覆盖（已完成余弦退火的绝对值）；`None` 时用 hello 的值或默认。
    pub lr: Option<f32>,
    /// 本轮熵奖励系数覆盖（已完成退火的绝对值）；`None` 时用 hello 的值或默认。
    pub entropy: Option<f32>,
    /// 本轮采样温度；worker 用它计算 `logp_new` 与熵，必须与采样端一致。
    /// `None` 或 1.0 表示不缩放。
    pub sample_temperature: Option<f32>,
    /// 本轮稳定性统计；`None` 时 Python 把四个字段都写 `null`。
    pub stats: Option<UpdateStats>,
    /// 本轮更新对应的已完成训练局数；worker 写进检查点 metadata，续训据此对齐进度。
    pub episodes_done: Option<usize>,
    /// 请求 Python 返回 forward / backward / optimizer 三段耗时；正式训练为假。
    pub timing: bool,
}

/// 一轮训练的返回值。
#[derive(Debug, Clone, PartialEq)]
pub struct RoundResult {
    /// 训练轮次。
    pub round: u64,
    /// 训练轮次（与 `round` 相同；`done.step` 的原样透传）。
    pub step: u64,
    /// PPO 指标；数值项在失败/跳过路径可能是 `null`。
    pub metrics: Value,
}

/// 待处理的训练请求记录（用于异步流水线）。
#[derive(Debug)]
struct PendingTrain {
    #[allow(dead_code, reason = "记录请求轮次，供流水线按轮次定位，当前未读取")]
    round: u64,
    #[allow(dead_code, reason = "记录请求占用的槽位，供流水线定位，当前未读取")]
    slot: u8,
}

#[derive(Debug)]
struct StderrTail {
    lines: Arc<Mutex<VecDeque<String>>>,
    thread: Option<JoinHandle<()>>,
}

impl StderrTail {
    fn spawn(stderr: ChildStderr) -> Self {
        let lines = Arc::new(Mutex::new(VecDeque::new()));
        let target = Arc::clone(&lines);
        let thread = std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines() {
                let Ok(line) = line else { break };
                let mut tail = target
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if tail.len() == STDERR_TAIL_LINES {
                    tail.pop_front();
                }
                tail.push_back(line);
            }
        });
        Self {
            lines,
            thread: Some(thread),
        }
    }

    /// 非阻塞快照：不等待读线程结束，只复制当前已有的末尾行。
    fn snapshot(&self) -> Vec<String> {
        self.lines
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .cloned()
            .collect()
    }

    /// 等待读线程结束并返回当前末尾行。
    ///
    /// 只能在子进程已经退出（管道 EOF）后调用，否则会阻塞。
    fn tail(&mut self) -> Vec<String> {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.snapshot()
    }
}

/// 一个正在运行的 Python 训练 worker。
#[derive(Debug)]
pub struct Worker {
    child: Option<Child>,
    stream: UnixStream,
    run_dir: PathBuf,
    /// 控制 socket 的短路径；子进程退出后由 `shutdown` / `Drop` 删除。
    socket_path: PathBuf,
    response_timeout: Duration,
    last_round: Option<u64>,
    /// 握手时 worker 恢复到的训练轮次（新训练为 0）。
    start_step: u64,
    /// 握手时 worker 恢复到的优化器更新次数（新训练为 0）。
    optimizer_step: u64,
    /// 握手时 worker 恢复的检查点记载的已完成局数；旧检查点没有该记录时为 `None`。
    checkpoint_episodes: Option<usize>,
    stderr: Option<StderrTail>,
    /// 待处理的异步训练请求（流水线并行）。
    pending_requests: std::collections::HashMap<u64, PendingTrain>,
}

impl Worker {
    /// 启动 `python -m train.worker --run-dir <run_dir> --socket <path>` 并完成握手。
    ///
    /// `layout` 是调用方实际用于 `DoubleBuffer` 的布局，与 hello 交叉校验，
    /// 避免握手通过、读写槽位却错位。`PYTHONPATH` 固定为仓库根。socket 放在
    /// 系统临时目录：`output/train-data/<分支>/sweep-...` 这类长路径会超过
    /// macOS 的 104 字节 UDS 上限，而训练产物仍留在 run_dir。握手失败、版本
    /// 不符或子进程退出都直接返回错误，不会留下一个看似可用但未握手的 worker。
    pub fn spawn(
        python: impl AsRef<Path>,
        run_dir: impl AsRef<Path>,
        hello: &Hello,
        layout: &Layout,
    ) -> Result<Self, BridgeError> {
        hello.validate(layout)?;
        let run_dir = run_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&run_dir)?;
        let socket_path = socket_path_for(&run_dir);
        remove_socket(&socket_path)?;

        let mut child = Command::new(python.as_ref())
            .args(["-m", "train.worker", "--run-dir"])
            .arg(&run_dir)
            .arg("--socket")
            .arg(&socket_path)
            .env("PYTHONPATH", repo_root())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| {
                BridgeError::Protocol(format!(
                    "启动 Python worker 失败（{}）：{error}",
                    python.as_ref().display()
                ))
            })?;
        let mut stderr = child.stderr.take().map(StderrTail::spawn);

        let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
        let stream = loop {
            match UnixStream::connect(&socket_path) {
                Ok(stream) => break stream,
                Err(error) => {
                    if let Some(status) = child.try_wait()? {
                        let lines = stderr.as_mut().map(StderrTail::tail).unwrap_or_default();
                        return Err(BridgeError::ChildExited {
                            status: status.code(),
                            stderr: lines,
                        });
                    }
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(BridgeError::Protocol(format!(
                            "连接 {} 超时：{error}",
                            socket_path.display()
                        )));
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        };

        let mut worker = Self {
            child: Some(child),
            stream,
            run_dir,
            socket_path: socket_path.clone(),
            response_timeout: DEFAULT_RESPONSE_TIMEOUT,
            last_round: None,
            start_step: 0,
            optimizer_step: 0,
            checkpoint_episodes: None,
            stderr,
            pending_requests: std::collections::HashMap::new(),
        };
        let mut message = serde_json::to_value(hello)?;
        message["type"] = json!("hello");
        worker.write_message(&message)?;
        let response = worker.read_response("握手", HANDSHAKE_TIMEOUT)?;
        match response["type"].as_str() {
            Some("ready") => {
                worker.start_step = response["step"].as_u64().unwrap_or(0);
                worker.optimizer_step = response["optimizer_step"].as_u64().unwrap_or(0);
                worker.checkpoint_episodes = response["episodes_done"]
                    .as_u64()
                    .and_then(|value| usize::try_from(value).ok());
                Ok(worker)
            }
            Some("error") => Err(BridgeError::Worker(worker_message(&response))),
            other => Err(BridgeError::Protocol(format!(
                "握手响应类型不符：{other:?}"
            ))),
        }
    }

    /// 握手时 worker 恢复到的训练轮次；新训练为 0。
    pub fn start_step(&self) -> u64 {
        self.start_step
    }

    /// worker 报告的最新优化器更新次数；新训练握手后为 0。
    pub fn optimizer_step(&self) -> u64 {
        self.optimizer_step
    }

    /// 握手时检查点记载的已完成局数；旧检查点或新训练为 `None`。
    pub fn checkpoint_episodes(&self) -> Option<usize> {
        self.checkpoint_episodes
    }

    /// 尚未收到 `done` 的异步训练请求数（含 worker 正在处理的那一轮）。
    pub fn pending_count(&self) -> usize {
        self.pending_requests.len()
    }

    /// 测试用：直接包一个已有的控制连接，不启动子进程。
    #[cfg(test)]
    fn for_test(
        stream: UnixStream,
        run_dir: PathBuf,
        socket_path: PathBuf,
        response_timeout: Duration,
    ) -> Self {
        Self {
            child: None,
            stream,
            run_dir,
            socket_path,
            response_timeout,
            last_round: None,
            start_step: 0,
            optimizer_step: 0,
            checkpoint_episodes: None,
            stderr: None,
            pending_requests: std::collections::HashMap::new(),
        }
    }

    /// 本轮目录。
    pub fn run_dir(&self) -> &Path {
        &self.run_dir
    }

    /// 提交一轮训练并阻塞等待 `done`。
    ///
    /// 轮次必须严格递增；重复或回退的轮次在发送前就被拒绝。超时返回
    /// [`BridgeError::Timeout`]；若 worker 已有 stderr 输出，错误会转成携带
    /// stderr 末尾的 [`BridgeError::Protocol`]（见 `error_with_stderr`）。
    /// worker 返回 `error` 时透传消息。
    pub fn submit(&mut self, request: TrainRequest) -> Result<RoundResult, BridgeError> {
        if let Some(last) = self.last_round
            && request.round <= last
        {
            return Err(BridgeError::Protocol(format!(
                "轮次 {} 非单调：上一轮为 {last}",
                request.round
            )));
        }
        let mut message = json!({
            "type": "train",
            "round": request.round,
            "slot": request.slot,
            "n_decisions": request.n_decisions,
            "n_candidates": request.n_candidates,
        });
        if let Some(every) = request.checkpoint_every {
            message["checkpoint_every"] = json!(every);
        }
        if let Some(lr) = request.lr {
            message["lr"] = json!(lr);
        }
        if let Some(entropy) = request.entropy {
            message["entropy"] = json!(entropy);
        }
        if let Some(temperature) = request.sample_temperature {
            message["sample_temperature"] = json!(temperature);
        }
        if let Some(stats) = request.stats {
            message["stats"] = serde_json::to_value(stats)?;
        }
        if let Some(episodes_done) = request.episodes_done {
            message["episodes_done"] = json!(episodes_done);
        }
        if request.timing {
            message["timing"] = json!(true);
        }
        self.write_message(&message)?;
        let response = self.read_control("训练轮次")?;
        match response["type"].as_str() {
            Some("done") => {
                let round = response["round"]
                    .as_u64()
                    .ok_or_else(|| BridgeError::Protocol("done 缺少 round".to_string()))?;
                if round != request.round {
                    return Err(BridgeError::Protocol(format!(
                        "done round={round} 与请求 {} 不符",
                        request.round
                    )));
                }
                let step = response["step"].as_u64().unwrap_or(request.round);
                let metrics = response.get("metrics").cloned().unwrap_or(Value::Null);
                if let Some(optimizer_step) = metrics.get("optimizer_step").and_then(Value::as_f64)
                {
                    self.optimizer_step = optimizer_step.max(0.0) as u64;
                }
                self.last_round = Some(round);
                Ok(RoundResult {
                    round,
                    step,
                    metrics,
                })
            }
            Some("error") => Err(BridgeError::Worker(worker_message(&response))),
            other => Err(BridgeError::Protocol(format!(
                "训练响应类型不符：{other:?}"
            ))),
        }
    }

    /// 异步提交训练请求（流水线并行）：发送训练消息但不等待完成。
    ///
    /// 轮次必须严格递增。调用后需通过 `poll_completion` 轮询完成状态。
    pub fn submit_async(&mut self, request: TrainRequest) -> Result<(), BridgeError> {
        if let Some(last) = self.last_round
            && request.round <= last
        {
            return Err(BridgeError::Protocol(format!(
                "轮次 {} 非单调：上一轮为 {last}",
                request.round
            )));
        }
        let mut message = json!({
            "type": "train",
            "round": request.round,
            "slot": request.slot,
            "n_decisions": request.n_decisions,
            "n_candidates": request.n_candidates,
        });
        if let Some(every) = request.checkpoint_every {
            message["checkpoint_every"] = json!(every);
        }
        if let Some(lr) = request.lr {
            message["lr"] = json!(lr);
        }
        if let Some(entropy) = request.entropy {
            message["entropy"] = json!(entropy);
        }
        if let Some(temperature) = request.sample_temperature {
            message["sample_temperature"] = json!(temperature);
        }
        if let Some(stats) = request.stats {
            message["stats"] = serde_json::to_value(stats)?;
        }
        if let Some(episodes_done) = request.episodes_done {
            message["episodes_done"] = json!(episodes_done);
        }
        if request.timing {
            message["timing"] = json!(true);
        }
        self.write_message(&message)?;
        self.pending_requests.insert(
            request.round,
            PendingTrain {
                round: request.round,
                slot: request.slot,
            },
        );
        self.last_round = Some(request.round);
        Ok(())
    }

    /// 轮询训练完成状态（非阻塞）：检查是否有训练完成的响应。
    ///
    /// 返回 `Ok(Some(result))` 表示有训练完成；`Ok(None)` 表示无响应；
    /// `Err` 表示协议错误或连接失败。
    pub fn poll_completion(&mut self) -> Result<Option<RoundResult>, BridgeError> {
        // 设置非阻塞模式读取
        self.stream.set_nonblocking(true)?;
        let result = read_frame(&mut self.stream, "轮询完成", Duration::from_millis(1));
        self.stream.set_nonblocking(false)?;

        match result {
            Ok(response) => match response["type"].as_str() {
                Some("done") => {
                    let round = response["round"]
                        .as_u64()
                        .ok_or_else(|| BridgeError::Protocol("done 缺少 round".to_string()))?;
                    self.pending_requests.remove(&round);
                    let step = response["step"].as_u64().unwrap_or(round);
                    let metrics = response.get("metrics").cloned().unwrap_or(Value::Null);
                    if let Some(optimizer_step) =
                        metrics.get("optimizer_step").and_then(Value::as_f64)
                    {
                        self.optimizer_step = optimizer_step.max(0.0) as u64;
                    }
                    Ok(Some(RoundResult {
                        round,
                        step,
                        metrics,
                    }))
                }
                Some("error") => Err(BridgeError::Worker(worker_message(&response))),
                other => Err(BridgeError::Protocol(format!(
                    "训练响应类型不符：{other:?}"
                ))),
            },
            Err(BridgeError::Timeout { .. }) => Ok(None),
            Err(BridgeError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(self.error_with_stderr(e)),
        }
    }

    /// 阻塞等待所有待处理的训练完成。
    pub fn drain_pending(&mut self) -> Result<Vec<RoundResult>, BridgeError> {
        let mut results = Vec::new();
        while !self.pending_requests.is_empty() {
            if let Some(result) = self.poll_completion()? {
                results.push(result);
            } else {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        Ok(results)
    }

    /// 读取 worker 每轮写出的推理布局权重。
    pub fn weights(&self) -> Result<Weights, BridgeError> {
        Ok(Weights::load(&self.run_dir.join(WEIGHTS_FILE))?)
    }

    /// 发送 `stop` 并等待子进程正常退出；超时则强杀。
    pub fn shutdown(&mut self) -> Result<(), BridgeError> {
        let result = self.stop_child();
        // 子进程退出后 socket 文件仍留在临时目录；成功、失败与重复调用都清理，
        // 避免 `/tmp` 里堆积 `ai-train-<pid>-<hash>.sock`。
        let _ = remove_socket(&self.socket_path);
        result
    }

    fn stop_child(&mut self) -> Result<(), BridgeError> {
        if self.child.is_none() {
            return Ok(());
        }
        // 先写 stop 再接管子进程：写失败时 `child` 仍可用 `try_wait` 判断存活，
        // `error_with_stderr` 不会把「已被接管」误当成「已退出」而卡在 stderr 读线程上。
        let _ = self.write_message(&json!({"type": "stop"}));
        let Some(mut child) = self.child.take() else {
            return Ok(());
        };
        let deadline = Instant::now() + STOP_TIMEOUT;
        loop {
            match child.try_wait()? {
                Some(status) => {
                    let stderr = self
                        .stderr
                        .as_mut()
                        .map(StderrTail::tail)
                        .unwrap_or_default();
                    if status.success() {
                        return Ok(());
                    }
                    return Err(BridgeError::ChildExited {
                        status: status.code(),
                        stderr,
                    });
                }
                None if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                None => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let stderr = self
                        .stderr
                        .as_mut()
                        .map(StderrTail::tail)
                        .unwrap_or_default();
                    return Err(BridgeError::ChildExited {
                        status: None,
                        stderr,
                    });
                }
            }
        }
    }

    fn write_message(&mut self, message: &Value) -> Result<(), BridgeError> {
        match write_frame(&mut self.stream, message) {
            Ok(()) => Ok(()),
            Err(error) => Err(self.error_with_stderr(error)),
        }
    }

    fn read_response(
        &mut self,
        operation: &'static str,
        timeout: Duration,
    ) -> Result<Value, BridgeError> {
        match read_frame(&mut self.stream, operation, timeout) {
            Ok(value) => Ok(value),
            Err(BridgeError::Io(error)) if error.kind() == io::ErrorKind::UnexpectedEof => {
                Err(self.connection_lost())
            }
            Err(error) => Err(self.error_with_stderr(error)),
        }
    }

    fn read_control(&mut self, operation: &'static str) -> Result<Value, BridgeError> {
        let timeout = self.response_timeout;
        self.read_response(operation, timeout)
    }

    fn connection_lost(&mut self) -> BridgeError {
        let mut status = self
            .child
            .as_mut()
            .and_then(|child| child.try_wait().ok().flatten());
        // 管道 EOF 与子进程被回收之间可能有一个很短的窗口；稍等再判定，
        // 避免把明确的崩溃报成「进程仍在运行」而丢掉 stderr 末尾。
        if status.is_none() && self.child.is_some() {
            let deadline = Instant::now() + Duration::from_millis(500);
            while Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
                status = self
                    .child
                    .as_mut()
                    .and_then(|child| child.try_wait().ok().flatten());
                if status.is_some() {
                    break;
                }
            }
        }
        match status {
            Some(status) => {
                let stderr = self
                    .stderr
                    .as_mut()
                    .map(StderrTail::tail)
                    .unwrap_or_default();
                BridgeError::ChildExited {
                    status: status.code(),
                    stderr,
                }
            }
            None if self.child.is_none() => {
                BridgeError::Protocol("控制连接已关闭（无子进程）".to_string())
            }
            None => BridgeError::Protocol("训练 worker 关闭了控制连接（进程仍在运行）".to_string()),
        }
    }

    /// 给 IO / 超时错误补上 worker stderr 末尾，便于直接看到 Python 栈。
    ///
    /// `ChildExited` 已携带 stderr，这里只处理 `Io` 与 `Timeout`：不新增枚举变体，
    /// 而是把 stderr 拼进 `io::Error` 的消息；超时转成携带原消息的 `Protocol`（调用方
    /// 只在 `poll_completion` 里把 `Timeout` 当作「暂无结果」，那条路径不经过这里）。
    /// 子进程已退出时等读线程收尾再取末尾；仍在运行时只取非阻塞快照，避免 `tail()`
    /// 卡在管道上。`child` 为 `None`（已被 `stop_child` 接管）时按仍在运行处理：
    /// 此时进程可能还活着，`tail()` 会永久等待 stderr EOF。
    fn error_with_stderr(&mut self, error: BridgeError) -> BridgeError {
        if !matches!(error, BridgeError::Io(_) | BridgeError::Timeout { .. }) {
            return error;
        }
        let Some(stderr) = self.stderr.as_mut() else {
            return error;
        };
        let exited = self
            .child
            .as_mut()
            .and_then(|child| child.try_wait().ok().flatten())
            .is_some();
        let lines = if exited {
            stderr.tail()
        } else {
            stderr.snapshot()
        };
        if lines.is_empty() {
            return error;
        }
        let suffix = format!(
            "\nworker stderr 末尾 {} 行：\n{}",
            lines.len(),
            lines.join("\n")
        );
        match error {
            BridgeError::Io(error) => {
                BridgeError::Io(io::Error::new(error.kind(), format!("{error}{suffix}")))
            }
            BridgeError::Timeout { operation, millis } => {
                BridgeError::Protocol(format!("{operation} 超时（{millis} 毫秒）{suffix}"))
            }
            other => other,
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

/// 控制 socket 的短路径：临时目录 + 进程号 + run_dir 哈希。
///
/// Unix domain socket 路径有长度上限（macOS 104 字节），按分支分层的训练目录
/// 很容易超限，因此 socket 不落在 run_dir；哈希只用于避免同进程多 worker 碰撞。
fn socket_path_for(run_dir: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    run_dir.hash(&mut hasher);
    std::env::temp_dir().join(format!(
        "ai-train-{}-{:016x}.sock",
        std::process::id(),
        hasher.finish()
    ))
}

fn remove_socket(path: &Path) -> Result<(), BridgeError> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn worker_message(response: &Value) -> String {
    response
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("worker 未提供错误信息")
        .to_string()
}

/// 仓库根：`CARGO_MANIFEST_DIR` 是 `server/crates/ai-train`。
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("ai-train 位于 <repo>/server/crates/ai-train")
        .to_path_buf()
}

/// 训练栈使用的 Python 解释器。
///
/// 优先 `AI_TRAIN_PYTHON`，否则取 `make ai-python-setup` 建好的
/// `<仓库根>/output/ai-venv/bin/python`。只返回路径，不负责安装环境。
pub fn python_interpreter() -> PathBuf {
    if let Some(path) = std::env::var_os("AI_TRAIN_PYTHON") {
        return PathBuf::from(path);
    }
    repo_root().join("output/ai-venv/bin/python")
}

/// 仓库根目录（供 CLI 解析默认产物路径）。
pub fn repository_root() -> PathBuf {
    repo_root()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Read, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use ai_core::{ACTION_FEATURE_DIM, ACTION_KIND_SLOTS, ActionFeatures, OBS_DIM};
    use serde_json::json;

    use super::*;
    use crate::batch::{BatchView, BatchWriter};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// 按分支分层的 run_dir 会超过 macOS 104 字节 UDS 上限，socket 必须另放短路径。
    #[test]
    fn worker_socket_path_stays_within_unix_limit() {
        let run_dir = Path::new(
            "output/train-data/feature-ai-train-python-stack/sweep-20261128-034232/full-game-baseline/run",
        );
        let socket = socket_path_for(run_dir);
        assert!(
            socket.as_os_str().len() < 104,
            "socket 路径过长：{}",
            socket.display()
        );
        assert_ne!(
            socket,
            socket_path_for(Path::new("output/models/full-game/run"))
        );
    }

    /// 同一 run_dir 重复启动时 socket 路径可稳定复用作清理目标；名字里带进程号，
    /// 不同进程的 worker 不会撞到同一个文件。
    #[test]
    fn worker_socket_path_is_deterministic_and_pid_scoped() {
        let run_dir = Path::new("output/models/full-game/run");
        let first = socket_path_for(run_dir);
        assert_eq!(first, socket_path_for(run_dir));
        let name = first.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("ai-train-"), "{name}");
        assert!(name.contains(&std::process::id().to_string()), "{name}");
    }

    /// worker 关闭时必须删掉自己的控制 socket，不能把文件留在系统临时目录。
    #[test]
    fn worker_shutdown_removes_its_socket_file() {
        let dir = TempDir::new();
        let socket = dir.path().join(SOCKET_FILE);
        fs::write(&socket, b"stale").expect("伪造 socket 文件");
        let (client, _server) = UnixStream::pair().expect("socketpair");
        let mut worker = Worker::for_test(
            client,
            dir.path().to_path_buf(),
            socket.clone(),
            Duration::from_millis(10),
        );
        worker.shutdown().expect("没有子进程时 shutdown 仍应成功");
        assert!(!socket.exists(), "shutdown 应删除 {}", socket.display());
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir()
                .join(format!("ai-train-bridge-{}-{counter}", std::process::id()));
            fs::create_dir_all(&dir).expect("创建测试目录");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn layout() -> Layout {
        Layout {
            n_cap: 2,
            m_cap: 3,
            obs_dim: 3,
            feature_dim: 2,
            ..Layout::default()
        }
    }

    fn candidate(seed: i32) -> ActionFeatures {
        let mut values = [0.0f32; ACTION_FEATURE_DIM];
        for (index, value) in values.iter_mut().enumerate() {
            *value = seed as f32 + index as f32 / 100.0;
        }
        ActionFeatures {
            kind: u8::try_from(seed).expect("kind 非负"),
            card: seed,
            target_card: -1,
            skill: seed + 10,
            hero: seed + 20,
            values,
        }
    }

    fn write_batch(buffer: &mut DoubleBuffer, round: u64, obs: f32) {
        let layout = buffer.layout();
        let mut writer = BatchWriter::new(buffer.slot(round), layout);
        writer.set_round(u32::try_from(round).expect("轮次可表示"));
        writer.push(
            &[obs; 3],
            &[candidate(1), candidate(2)],
            1,
            0.0,
            0.0,
            0.0,
            0.0,
            false,
        );
        let _ = writer.finish();
    }

    fn obs_of(buffer: &DoubleBuffer, round: u64) -> Vec<f32> {
        BatchView::new(buffer.slot_ref(round), buffer.layout())
            .expect("槽位可解析")
            .obs(0)
    }

    #[test]
    fn alternates_slots_by_round_parity() {
        let dir = TempDir::new();
        let path = dir.path().join("batch.bin");
        let mut buffer = DoubleBuffer::create(&path, layout()).expect("创建双缓冲");

        write_batch(&mut buffer, 0, 1.0);
        write_batch(&mut buffer, 1, 2.0);
        assert_eq!(obs_of(&buffer, 0), [1.0; 3]);
        assert_eq!(obs_of(&buffer, 1), [2.0; 3]);

        // 第 2 轮与第 0 轮同槽，覆盖后不影响第 1 轮。
        write_batch(&mut buffer, 2, 3.0);
        assert_eq!(obs_of(&buffer, 0), [3.0; 3]);
        assert_eq!(obs_of(&buffer, 1), [2.0; 3]);
    }

    #[test]
    fn persists_across_reopen() {
        let dir = TempDir::new();
        let path = dir.path().join("batch.bin");
        {
            let mut buffer = DoubleBuffer::create(&path, layout()).expect("创建双缓冲");
            write_batch(&mut buffer, 0, 4.0);
            buffer.flush().expect("刷盘");
        }
        let buffer = DoubleBuffer::open(&path, layout()).expect("重新打开");
        assert_eq!(obs_of(&buffer, 0), [4.0; 3]);
    }

    #[test]
    fn file_length_is_two_slots() {
        let dir = TempDir::new();
        let path = dir.path().join("batch.bin");
        let layout = layout();
        let _buffer = DoubleBuffer::create(&path, layout).expect("创建双缓冲");
        let len = fs::metadata(&path).expect("文件元数据").len();
        assert_eq!(len, (2 * layout.byte_len()) as u64);
    }

    #[test]
    fn slot_len_is_four_byte_aligned() {
        let dir = TempDir::new();
        let path = dir.path().join("batch.bin");
        let layout = layout();
        let buffer = DoubleBuffer::create(&path, layout).expect("创建双缓冲");
        assert_eq!(buffer.slot_len(), 284);
        assert_eq!(buffer.slot_len() % 4, 0);
        let len = fs::metadata(&path).expect("文件元数据").len();
        assert_eq!(len, 568);
    }

    #[test]
    fn open_rejects_short_file() {
        let dir = TempDir::new();
        let path = dir.path().join("batch.bin");
        fs::write(&path, [0u8; 4]).expect("写短文件");
        DoubleBuffer::open(&path, layout()).expect_err("长度不足必须报错");
    }

    // -----------------------------------------------------------------
    // Task 9：控制协议、握手校验、子进程与端到端冒烟
    // -----------------------------------------------------------------

    fn hello() -> Hello {
        Hello {
            obs_dim: OBS_DIM,
            feature_dim: ACTION_FEATURE_DIM,
            kind_slots: ACTION_KIND_SLOTS,
            hidden: 16,
            layers: 1,
            card_emb: 8,
            catalog_hash: "test-catalog".to_string(),
            n_cap: 512,
            m_cap: 2,
            card_count: 32,
            hero_count: 32,
            skill_count: 32,
            checkpoint_every: Some(1),
            ..Hello::default()
        }
    }

    /// 端到端测试需要带 MLX 的训练环境；缺失时明确失败，不静默跳过。
    fn real_python() -> PathBuf {
        let path = python_interpreter();
        assert!(
            path.is_file(),
            "端到端测试需要 {}；先运行 make ai-python-setup（或设置 AI_TRAIN_PYTHON）",
            path.display()
        );
        path
    }

    #[test]
    fn frame_round_trips() {
        let message = json!({"type": "hello", "obs_dim": 560});
        let bytes = encode_frame(&message).expect("编码");
        let decoded = decode_frame(&bytes).expect("解析");
        assert_eq!(decoded["obs_dim"], 560);
    }

    #[test]
    fn frame_prefix_is_little_endian_length() {
        let bytes = encode_frame(&json!({"type": "ready"})).expect("编码");
        let length = u32::from_le_bytes(bytes[..4].try_into().expect("帧头")) as usize;
        assert_eq!(length, bytes.len() - 4);
        assert_eq!(
            decode_frame(&bytes).expect("解析"),
            json!({"type": "ready"})
        );
    }

    #[test]
    fn decode_frame_rejects_truncated_and_inconsistent_frames() {
        assert!(decode_frame(&[]).is_err());
        assert!(decode_frame(&[1, 0, 0]).is_err());
        assert!(decode_frame(&[5, 0, 0, 0, b'{', b'}']).is_err());
        assert!(decode_frame(&[0, 0, 0, 0]).is_err());
        let mut trailing = encode_frame(&json!({"type": "ready"})).expect("编码");
        trailing.push(0);
        assert!(decode_frame(&trailing).is_err());
    }

    #[test]
    fn rejects_mismatched_schema() {
        let hello = Hello {
            schema_version: 5,
            ..Hello::default()
        };
        let error = hello.validate(&Layout::default()).expect_err("必须拒绝");
        let message = error.to_string();
        assert!(message.contains("schema"), "{message}");
        assert!(message.contains('5'), "{message}");
        assert!(
            message.contains(&ai_core::SCHEMA_VERSION.to_string()),
            "{message}"
        );
    }

    #[test]
    fn accepts_production_hello() {
        let hello = hello();
        hello
            .validate(&hello.layout())
            .expect("生产 hello 必须通过");
    }

    #[test]
    fn rejects_mismatched_weights_and_layout_versions() {
        let weights = Hello {
            weights_version: ai_model::WEIGHTS_VERSION + 1,
            ..hello()
        };
        let message = weights
            .validate(&weights.layout())
            .expect_err("权重版本必须拒绝")
            .to_string();
        assert!(message.contains("weights_version"), "{message}");

        let layout_version = Hello {
            layout_version: crate::batch::LAYOUT_VERSION + 1,
            ..hello()
        };
        let message = layout_version
            .validate(&layout_version.layout())
            .expect_err("布局版本必须拒绝")
            .to_string();
        assert!(message.contains("layout_version"), "{message}");
    }

    #[test]
    fn rejects_hello_layout_mismatch() {
        let hello = hello();
        let mut other = hello.layout();
        other.obs_dim += 1;
        let message = hello
            .validate(&other)
            .expect_err("维度不符必须拒绝")
            .to_string();
        assert!(message.contains("obs_dim"), "{message}");
    }

    #[test]
    fn spawn_reports_child_exit_with_stderr_tail() {
        let dir = TempDir::new();
        let script = dir.path().join("fake-python");
        let mut file = fs::File::create(&script).expect("创建假解释器");
        writeln!(file, "#!/usr/bin/env python3").expect("shebang");
        writeln!(file, "import sys").expect("import");
        for index in 1..=60 {
            writeln!(file, "print('stderr line {index}', file=sys.stderr)").expect("写 stderr");
        }
        writeln!(file, "sys.exit(3)").expect("退出码");
        drop(file);
        let mut permissions = fs::metadata(&script).expect("元数据").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).expect("可执行权限");

        let error = Worker::spawn(&script, dir.path().join("run"), &hello(), &hello().layout())
            .expect_err("子进程退出必须报错");
        match error {
            BridgeError::ChildExited { status, stderr } => {
                assert_eq!(status, Some(3));
                assert_eq!(stderr.len(), STDERR_TAIL_LINES);
                assert_eq!(stderr.first().map(String::as_str), Some("stderr line 11"));
                assert_eq!(stderr.last().map(String::as_str), Some("stderr line 60"));
            }
            other => panic!("应为 ChildExited，实际 {other:?}"),
        }
    }

    /// 起一个假 worker：把给定行写到 stderr 后退出，返回可读末尾的 `StderrTail`。
    fn exited_stderr_tail(lines: &[&str]) -> StderrTail {
        let dir = TempDir::new();
        let script = dir.path().join("fake-worker");
        let mut file = fs::File::create(&script).expect("创建假 worker");
        writeln!(file, "#!/usr/bin/env python3").expect("shebang");
        writeln!(file, "import sys").expect("import");
        for line in lines {
            writeln!(file, "print({line:?}, file=sys.stderr)").expect("写 stderr");
        }
        drop(file);
        let mut permissions = fs::metadata(&script).expect("元数据").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).expect("可执行权限");

        let mut child = Command::new(&script)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("启动假 worker");
        let tail = child
            .stderr
            .take()
            .map(StderrTail::spawn)
            .expect("捕获 stderr");
        let status = child.wait().expect("等待假 worker");
        assert!(status.success(), "假 worker 应正常退出");
        tail
    }

    fn test_worker_with_stderr(tail: StderrTail) -> Worker {
        let dir = TempDir::new();
        let (client, _server) = UnixStream::pair().expect("socketpair");
        let mut worker = Worker::for_test(
            client,
            dir.path().to_path_buf(),
            dir.path().join(SOCKET_FILE),
            Duration::from_millis(10),
        );
        worker.stderr = Some(tail);
        worker
    }

    /// IO 错误要带上 worker stderr 末尾：Python 崩溃时不再只剩 Broken pipe。
    #[test]
    fn io_error_includes_worker_stderr_tail() {
        let mut worker = test_worker_with_stderr(exited_stderr_tail(&[
            "Traceback (most recent call last):",
            "ValueError: boom",
        ]));
        let error = worker.error_with_stderr(BridgeError::Io(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "Broken pipe",
        )));
        let message = error.to_string();
        assert!(message.contains("Broken pipe"), "{message}");
        assert!(
            message.contains("Traceback (most recent call last):"),
            "{message}"
        );
        assert!(message.contains("ValueError: boom"), "{message}");
        assert!(
            matches!(error, BridgeError::Io(_)),
            "保持 Io 变体：{error:?}"
        );
    }

    /// stderr 为空时不拼空块，错误消息保持原样。
    #[test]
    fn io_error_without_stderr_stays_unchanged() {
        let mut worker = test_worker_with_stderr(exited_stderr_tail(&[]));
        let error = worker.error_with_stderr(BridgeError::Io(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "Broken pipe",
        )));
        let message = error.to_string();
        assert_eq!(message, "控制通道读写失败：Broken pipe");
        assert!(!message.contains("stderr"), "{message}");
    }

    /// 子进程存活但已被 `stop_child` 接管时，错误只取 stderr 非阻塞快照；
    /// 若把「无 child 句柄」当作已退出去 `tail()`，会在进程持有 stderr 时永久阻塞。
    #[test]
    fn live_child_without_handle_does_not_block_on_stderr() {
        let mut child = Command::new("sleep")
            .arg("60")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("启动 sleep");
        let tail = child
            .stderr
            .take()
            .map(StderrTail::spawn)
            .expect("捕获 stderr");
        let mut worker = test_worker_with_stderr(tail);
        assert!(worker.child.is_none(), "夹具应模拟已被接管的状态");

        let error = worker.error_with_stderr(BridgeError::Timeout {
            operation: "读取响应",
            millis: 10,
        });
        assert!(
            matches!(error, BridgeError::Timeout { .. }),
            "stderr 为空时保持原错误：{error:?}"
        );
        assert!(error.to_string().contains("超时"), "{error}");

        let _ = child.kill();
        let _ = child.wait();
    }

    /// `stop_child` 必须先写 stop 再接管子进程：控制连接已断开时写失败，
    /// 若此时 child 已被 take，就会把「仍存活」误判成「已退出」并卡在 stderr 读线程。
    #[test]
    fn stop_child_does_not_block_when_control_socket_closed() {
        let (client, server) = UnixStream::pair().expect("socketpair");
        drop(server);
        let mut child = Command::new("sleep")
            .arg("30")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("启动 sleep");
        let tail = child
            .stderr
            .take()
            .map(StderrTail::spawn)
            .expect("捕获 stderr");
        let dir = TempDir::new();
        let mut worker = Worker::for_test(
            client,
            dir.path().to_path_buf(),
            dir.path().join(SOCKET_FILE),
            Duration::from_millis(10),
        );
        worker.child = Some(child);
        worker.stderr = Some(tail);

        let started = std::time::Instant::now();
        let error = worker
            .stop_child()
            .expect_err("sleep 不响应 stop，超时后强杀");
        assert!(
            matches!(error, BridgeError::ChildExited { .. }),
            "{error:?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "接管顺序错误会卡在 stderr 读线程：{:?}",
            started.elapsed()
        );
    }

    /// 子进程退出但 stderr 为空时，展示不出现「stderr 末尾 0 行」空块。
    #[test]
    fn child_exited_display_omits_empty_stderr_block() {
        let error = BridgeError::ChildExited {
            status: Some(1),
            stderr: Vec::new(),
        };
        let message = error.to_string();
        assert!(!message.contains("stderr"), "{message}");
    }

    #[test]
    fn submit_times_out_without_response() {
        let dir = TempDir::new();
        let (client, mut server) = UnixStream::pair().expect("socketpair");
        let server_thread = std::thread::spawn(move || {
            let mut frame = Vec::new();
            let mut header = [0u8; 4];
            server.read_exact(&mut header).expect("帧头");
            frame.extend_from_slice(&header);
            let length = u32::from_le_bytes(header) as usize;
            let mut body = vec![0u8; length];
            server.read_exact(&mut body).expect("帧体");
            frame.extend_from_slice(&body);
            let message = decode_frame(&frame).expect("train 帧");
            assert_eq!(message["type"], "train");
            std::thread::sleep(Duration::from_millis(300));
        });
        let mut worker = Worker::for_test(
            client,
            dir.path().to_path_buf(),
            dir.path().join(SOCKET_FILE),
            Duration::from_millis(80),
        );
        let error = worker
            .submit(TrainRequest {
                round: 0,
                slot: 0,
                n_decisions: 1,
                n_candidates: 1,
                checkpoint_every: None,
                lr: None,
                entropy: None,
                sample_temperature: None,
                stats: None,
                episodes_done: None,
                timing: false,
            })
            .expect_err("必须超时");
        assert!(matches!(error, BridgeError::Timeout { .. }), "{error:?}");
        drop(worker);
        server_thread.join().expect("服务线程");
    }

    #[test]
    fn worker_end_to_end_one_round() {
        let python = real_python();
        let dir = TempDir::new();
        let run_dir = dir.path().join("run");
        fs::create_dir_all(&run_dir).expect("创建运行目录");
        let hello = hello();
        let layout = hello.layout();
        {
            let mut buffer =
                DoubleBuffer::create(run_dir.join(BATCH_FILE), layout).expect("创建双缓冲");
            {
                let mut writer = BatchWriter::new(buffer.slot(0), layout);
                writer.set_round(1);
                for decision in 0..layout.n_cap {
                    let mut obs = vec![0.01 * (decision as f32 + 1.0); OBS_DIM];
                    // 观测第 3 位是英雄下标编码 `(hero + 1) / 64`，估值路径会解析它。
                    // 合成观测不能落在这一位，否则会解码出越界下标。0 表示未选英雄。
                    obs[3] = 0.0;
                    let candidates = [candidate(0), candidate(1)];
                    writer.push(
                        &obs,
                        &candidates,
                        (decision % 2) as i32,
                        -0.5,
                        0.2,
                        0.1,
                        0.3,
                        false,
                    );
                }
                let view = writer.finish();
                assert_eq!(view.n_decisions, 512);
                assert_eq!(view.n_candidates, 1024);
            }
            buffer.flush().expect("刷盘");
        }

        let mut worker =
            Worker::spawn(&python, &run_dir, &hello, &layout).expect("启动 Python worker");
        let startup = worker.weights().expect("握手完成时权重必须已落盘");
        assert_eq!(startup.card_count, 32);
        let result = worker
            .submit(TrainRequest {
                round: 1,
                slot: 0,
                n_decisions: 512,
                n_candidates: 1024,
                checkpoint_every: Some(1),
                lr: None,
                entropy: None,
                sample_temperature: None,
                stats: None,
                episodes_done: None,
                timing: false,
            })
            .expect("训练一轮");
        assert_eq!(result.round, 1);
        assert_eq!(result.step, 1);
        assert_eq!(result.metrics["skipped"], json!(false));
        assert!(
            result.metrics["loss"].as_f64().is_some_and(f64::is_finite),
            "loss 必须为有限值：{:?}",
            result.metrics
        );
        assert!(
            result.metrics["optimizer_step"]
                .as_f64()
                .is_some_and(|value| value > 0.0),
            "应报告优化器更新次数：{:?}",
            result.metrics
        );

        let weights = worker.weights().expect("读回推理权重");
        assert_eq!(weights.card_count, 32);
        assert_eq!(weights.hero_count, 32);
        assert_eq!(weights.skill_count, 32);
        assert!(weights.get("trunk.0.weight").is_some(), "缺少主干权重");
        assert!(weights.get("card.emb").is_some(), "缺少卡牌嵌入");
        assert!(
            run_dir.join(CHECKPOINT_FILE).is_file(),
            "checkpoint_every=1 时应写检查点"
        );

        let duplicate = worker
            .submit(TrainRequest {
                round: 1,
                slot: 0,
                n_decisions: 512,
                n_candidates: 1024,
                checkpoint_every: None,
                lr: None,
                entropy: None,
                sample_temperature: None,
                stats: None,
                episodes_done: None,
                timing: false,
            })
            .expect_err("重复轮次必须拒绝");
        assert!(duplicate.to_string().contains("轮次"), "{duplicate}");

        worker.shutdown().expect("正常停止 worker");

        // 重启：worker 应从检查点恢复，并在 `ready` 里报告恢复到的轮次与优化器步。
        let mut resumed = Worker::spawn(&python, &run_dir, &hello, &layout)
            .expect("同一 run 目录应能从检查点重启");
        assert_eq!(resumed.start_step(), 1, "第 1 轮写入的检查点");
        assert!(
            resumed.optimizer_step() > 0,
            "续训握手必须报告恢复的优化器步：{}",
            resumed.optimizer_step()
        );
        resumed.shutdown().expect("停止续训 worker");
    }
}
