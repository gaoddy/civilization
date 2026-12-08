//! 批次共享内存布局：Rust 采样侧写入、Python worker 只读。
//!
//! 布局自描述：固定 32 字节头部 + 固定列序。Python 只依赖本模块文档中的
//! 字节表解析，不依赖 Rust 结构体内存布局——逐字段小端读写，没有整体
//! `#[repr(C)]` + `memcpy`。
//!
//! 容量约定：`N = n_cap` 是每批决策容量、`M = m_cap` 是每决策候选容量。
//! 所有候选列按 `[N, M, ...]` 定长行优先存放，`offsets` 给出每行有效前缀
//! `count_i = offsets[i + 1] - offsets[i]`；`m_cap` 与 `n_cap` 由控制协议
//! 的 `hello` 提供，头部只携带本批实际计数与维度（见下表）。
//!
//! # 头部（32 字节，全部小端）
//!
//! | 偏移 | 长度 | 类型 | 字段 | 说明 |
//! | --- | --- | --- | --- | --- |
//! | 0 | 8 | u64 | `magic` | `0x4349_5642_4154_4348`，LE 字节 `48 43 54 41 42 56 49 43` |
//! | 8 | 2 | u16 | `layout_version` | 当前 [`LAYOUT_VERSION`]（1） |
//! | 10 | 2 | u16 | `kind_slots` | 动作类别数（[`ACTION_KIND_SLOTS`] = 16） |
//! | 12 | 4 | u32 | `round` | 训练轮次，双缓冲按 `round % 2` 选槽 |
//! | 16 | 4 | u32 | `n_decisions` | 本批决策数 |
//! | 20 | 4 | u32 | `n_candidates` | 本批有效候选总数 = `offsets[n_decisions]` |
//! | 24 | 4 | u32 | `obs_dim` | 观测宽度 |
//! | 28 | 4 | u32 | `feature_dim` | 每候选特征宽度 |
//!
//! # 列（从偏移 32 开始，按此顺序连续、4 字节对齐）
//!
//! | 序 | 列 | 类型 | 元素数 | 行内索引 |
//! | --- | --- | --- | --- | --- |
//! | 0 | `obs` | f32 | `N * obs_dim` | 决策 `i` 的观测在 `i * obs_dim` |
//! | 1 | `features` | f32 | `N * M * feature_dim` | 决策 `i` 候选 `j` 在 `(i * M + j) * feature_dim` |
//! | 2 | `logps` | f32 | `N` | 决策 `i` |
//! | 3 | `values` | f32 | `N` | 决策 `i` |
//! | 4 | `advantages` | f32 | `N` | 决策 `i`，**原始**优势（Python 每批归一化一次） |
//! | 5 | `returns` | f32 | `N` | 决策 `i`，价值目标 |
//! | 6 | `cards` | i32 | `N * M` | 决策 `i` 候选 `j` 在 `i * M + j`，无效槽位 -1 |
//! | 7 | `heroes` | i32 | `N * M` | 同上，无效槽位 -1 |
//! | 8 | `skills` | i32 | `N * M` | 同上，无效槽位 -1 |
//! | 9 | `targets` | i32 | `N * M` | 同上，无效槽位 -1 |
//! | 10 | `kinds` | i32 | `N * M` | 同上，无效槽位 -1 |
//! | 11 | `offsets` | i32 | `N + 1` | `offsets[0] = 0`，单调不减 |
//! | 12 | `actions` | i32 | `N` | 动作在**组内**候选列表中的下标；`count_i == 0` 时 -1 |
//! | 13 | `masks` | u8 | `N * M` | 已写候选为 1；未写/无效为 0 |
//!
//! 写成顺序即上表顺序，[`Layout::spans`] 返回头部与各列的 `(start..end)`。
//! [`Layout::byte_len`] 把末列 `masks` 的结束偏移向上补齐到 4 的倍数，作为
//! 单槽长度，保证双缓冲第二槽起点也满足 `align_of::<f32>()`；补齐的尾部
//! padding 不属于任何列（`spans().last().end <= byte_len()`）。
//!
//! 跨语言校验约定：Python 侧**必须**用
//! `struct.unpack("<Q", header[:8])[0] == 0x4349564241544348` 比较常量，
//! 不要硬编码上面的 LE 字节串；本表的字节串仅供人工核对。
//!
//! 与设计 §5.2 的差异：`kinds` 用 i32（-1 表示无效槽位）而不是 `u8`，
//! 与 Python 契约 `[N, M] i32` 对齐；`masks` 与其它候选列同形
//! `[N, M] u8`，共享内存本就是定长行。

use std::fmt;
use std::ops::Range;

use ai_core::{ACTION_FEATURE_DIM, ACTION_KIND_SLOTS, ActionFeatures, OBS_DIM};

/// 头部字节数。
pub const HEADER_LEN: usize = 32;
/// 布局版本；与 [`ai_core::SCHEMA_VERSION`] 一起演进。
pub const LAYOUT_VERSION: u32 = 1;
/// 头部魔数；小端写出后的字节序列为 `48 43 54 41 42 56 49 43`。
///
/// Python 侧应按常量 `0x4349564241544348` 校验（`struct.unpack("<Q", …)`），
/// 不要硬编码字节串。
pub const MAGIC: u64 = 0x4349_5642_4154_4348;

/// 批次布局参数（容量与维度）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// 每批决策容量 `N`。
    pub n_cap: usize,
    /// 每决策候选容量 `M`。
    pub m_cap: usize,
    /// 观测宽度。
    pub obs_dim: usize,
    /// 每候选特征宽度。
    pub feature_dim: usize,
    /// 动作类别数。
    pub kind_slots: usize,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            n_cap: 0,
            m_cap: 0,
            obs_dim: 0,
            feature_dim: 0,
            kind_slots: ACTION_KIND_SLOTS,
        }
    }
}

impl Layout {
    /// 生产布局：`obs_dim`/`feature_dim`/`kind_slots` 取 `ai-core` 常量。
    pub fn production(n_cap: usize, m_cap: usize) -> Self {
        Self {
            n_cap,
            m_cap,
            obs_dim: OBS_DIM,
            feature_dim: ACTION_FEATURE_DIM,
            kind_slots: ACTION_KIND_SLOTS,
        }
    }

    /// 单槽字节数：末列结束偏移向上补齐到 4 的倍数。
    ///
    /// `n_cap * m_cap` 不必是 4 的倍数，`masks` 末列可能停在非对齐偏移；
    /// 补齐让双缓冲第二个槽起点仍按 4 字节对齐（全局约束为所有数组按
    /// `align_of::<f32>()` 对齐）。
    pub fn byte_len(&self) -> usize {
        align4(self.fields().masks.end)
    }

    /// 头部与各列的 `(start..end)`，按写入顺序；首段是头部。
    pub fn spans(&self) -> Vec<Range<usize>> {
        let fields = self.fields();
        vec![
            fields.header,
            fields.obs,
            fields.features,
            fields.logps,
            fields.values,
            fields.advantages,
            fields.returns,
            fields.cards,
            fields.heroes,
            fields.skills,
            fields.targets,
            fields.kinds,
            fields.offsets,
            fields.actions,
            fields.masks,
        ]
    }

    fn fields(&self) -> Columns {
        let header = 0..HEADER_LEN;
        let mut cursor = HEADER_LEN;
        let candidates = self.n_cap * self.m_cap;
        Columns {
            header,
            obs: take(&mut cursor, self.n_cap * self.obs_dim * 4),
            features: take(&mut cursor, candidates * self.feature_dim * 4),
            logps: take(&mut cursor, self.n_cap * 4),
            values: take(&mut cursor, self.n_cap * 4),
            advantages: take(&mut cursor, self.n_cap * 4),
            returns: take(&mut cursor, self.n_cap * 4),
            cards: take(&mut cursor, candidates * 4),
            heroes: take(&mut cursor, candidates * 4),
            skills: take(&mut cursor, candidates * 4),
            targets: take(&mut cursor, candidates * 4),
            kinds: take(&mut cursor, candidates * 4),
            offsets: take(&mut cursor, (self.n_cap + 1) * 4),
            actions: take(&mut cursor, self.n_cap * 4),
            masks: take(&mut cursor, candidates),
        }
    }
}

/// 各列在单槽中的字节区间。
#[derive(Debug, Clone)]
struct Columns {
    header: Range<usize>,
    obs: Range<usize>,
    features: Range<usize>,
    logps: Range<usize>,
    values: Range<usize>,
    advantages: Range<usize>,
    returns: Range<usize>,
    cards: Range<usize>,
    heroes: Range<usize>,
    skills: Range<usize>,
    targets: Range<usize>,
    kinds: Range<usize>,
    offsets: Range<usize>,
    actions: Range<usize>,
    masks: Range<usize>,
}

fn take(cursor: &mut usize, len: usize) -> Range<usize> {
    let start = align4(*cursor);
    let end = start + len;
    *cursor = end;
    start..end
}

/// 向上补齐到 4 的倍数。
fn align4(value: usize) -> usize {
    (value + 3) & !3
}

/// 批次写入/解析错误。`push` 把错误转成 panic（编程错误），`try_push`
/// 原样返回，供 Task 9 的 `submit` 上报 `error` 帧。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchError {
    /// 缓冲区不足。
    BufferTooSmall { needed: usize, actual: usize },
    /// 魔数不符。
    BadMagic { found: u64 },
    /// 布局版本不符。
    UnsupportedLayoutVersion { found: u16 },
    /// 头部维度与调用方 `Layout` 不一致。
    LayoutMismatch {
        field: &'static str,
        expected: usize,
        found: usize,
    },
    /// 决策数超出容量。
    TooManyDecisions { capacity: usize },
    /// 候选数超出容量。
    TooManyCandidates { capacity: usize },
    /// 观测宽度不符。
    ObsWidthMismatch { expected: usize, actual: usize },
    /// `Layout::feature_dim` 超过 [`ActionFeatures::values`] 长度。
    FeatureWidthExceedsValues { max: usize, actual: usize },
    /// `actions[i]` 不在 `[0, count_i)`，或空候选未写 -1。
    ActionOutOfRange { action: i32, count: usize },
}

impl fmt::Display for BatchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BufferTooSmall { needed, actual } => {
                write!(
                    formatter,
                    "缓冲区 {actual} 字节不足，至少需要 {needed} 字节"
                )
            }
            Self::BadMagic { found } => {
                write!(formatter, "批次 magic 不匹配：{found:#018x}")
            }
            Self::UnsupportedLayoutVersion { found } => write!(
                formatter,
                "不支持的批次布局版本 {found}（期望 {LAYOUT_VERSION}）"
            ),
            Self::LayoutMismatch {
                field,
                expected,
                found,
            } => write!(
                formatter,
                "头部 {field} 不符：期望 {expected}，实际 {found}"
            ),
            Self::TooManyDecisions { capacity } => write!(formatter, "决策数超出容量 {capacity}"),
            Self::TooManyCandidates { capacity } => write!(formatter, "候选数超出容量 {capacity}"),
            Self::ObsWidthMismatch { expected, actual } => {
                write!(formatter, "obs 宽度不符：期望 {expected}，实际 {actual}")
            }
            Self::FeatureWidthExceedsValues { max, actual } => {
                write!(
                    formatter,
                    "feature_dim {actual} 超出 ActionFeatures 的 {max}"
                )
            }
            Self::ActionOutOfRange { action, count } => {
                write!(formatter, "动作下标 {action} 超出候选数 {count}")
            }
        }
    }
}

impl std::error::Error for BatchError {}

/// 把一条决策写进一个槽位。
pub struct BatchWriter<'a> {
    buf: &'a mut [u8],
    layout: Layout,
    columns: Columns,
    n_decisions: usize,
    n_candidates: usize,
    round: u32,
}

impl<'a> BatchWriter<'a> {
    /// 在 `buf` 上写入一个槽位；`buf` 至少要有 [`Layout::byte_len`] 字节。
    ///
    /// 构造时清零整个槽位，并把索引列的无效槽位填成 -1，因此复用同一块
    /// 共享内存不会读到上一轮残留。
    pub fn new(buf: &'a mut [u8], layout: Layout) -> Self {
        let needed = layout.byte_len();
        assert!(
            buf.len() >= needed,
            "缓冲区 {} 字节不足，至少需要 {needed} 字节",
            buf.len()
        );
        let buf = &mut buf[..needed];
        buf.fill(0);
        let columns = layout.fields();
        for column in [
            &columns.cards,
            &columns.heroes,
            &columns.skills,
            &columns.targets,
            &columns.kinds,
        ] {
            buf[column.start..column.end].fill(0xFF);
        }
        Self {
            buf,
            layout,
            columns,
            n_decisions: 0,
            n_candidates: 0,
            round: 0,
        }
    }

    /// 设置写进头部的训练轮次。
    pub fn set_round(&mut self, round: u32) {
        self.round = round;
    }

    /// 已写入的决策数。
    pub fn n_decisions(&self) -> usize {
        self.n_decisions
    }

    /// 已写入的候选总数。
    pub fn n_candidates(&self) -> usize {
        self.n_candidates
    }

    /// 写入一条决策；参数非法时 panic（编程错误）。
    ///
    /// `done` 仅用于与采样侧 `ppo::Batch` 的调用形态对齐：Python 契约用
    /// `advantages`/`returns` 表达时序结构，不需要 `dones` 列，因此不落盘。
    ///
    /// 只供测试构造批次使用；生产路径必须走 [`Self::try_push`] 以便把错误
    /// 传播给调用方。
    #[cfg(test)]
    #[allow(
        clippy::too_many_arguments,
        reason = "与 ppo::Batch 的 push 形态对齐，逐列写入训练数据"
    )]
    pub fn push(
        &mut self,
        obs: &[f32],
        candidates: &[ActionFeatures],
        action: i32,
        logp: f32,
        value: f32,
        advantage: f32,
        returns: f32,
        done: bool,
    ) {
        if let Err(error) = self.try_push(
            obs, candidates, action, logp, value, advantage, returns, done,
        ) {
            panic!("{error}");
        }
    }

    /// 写入一条决策；参数非法时返回错误。
    #[allow(
        clippy::too_many_arguments,
        reason = "与 push 保持同一参数形态，逐列写入训练数据"
    )]
    pub fn try_push(
        &mut self,
        obs: &[f32],
        candidates: &[ActionFeatures],
        action: i32,
        logp: f32,
        value: f32,
        advantage: f32,
        returns: f32,
        _done: bool,
    ) -> Result<(), BatchError> {
        if obs.len() != self.layout.obs_dim {
            return Err(BatchError::ObsWidthMismatch {
                expected: self.layout.obs_dim,
                actual: obs.len(),
            });
        }
        if self.layout.feature_dim > ACTION_FEATURE_DIM {
            return Err(BatchError::FeatureWidthExceedsValues {
                max: ACTION_FEATURE_DIM,
                actual: self.layout.feature_dim,
            });
        }
        if self.n_decisions >= self.layout.n_cap {
            return Err(BatchError::TooManyDecisions {
                capacity: self.layout.n_cap,
            });
        }
        if candidates.len() > self.layout.m_cap {
            return Err(BatchError::TooManyCandidates {
                capacity: self.layout.m_cap,
            });
        }
        let action_in_range = if candidates.is_empty() {
            action == -1
        } else {
            action >= 0 && (action as usize) < candidates.len()
        };
        if !action_in_range {
            return Err(BatchError::ActionOutOfRange {
                action,
                count: candidates.len(),
            });
        }

        let decision = self.n_decisions;
        let m_cap = self.layout.m_cap;
        let feature_dim = self.layout.feature_dim;

        write_f32_slice(
            self.buf,
            &self.columns.obs,
            decision * self.layout.obs_dim,
            obs,
        );
        for (offset, candidate) in candidates.iter().enumerate() {
            let flat = decision * m_cap + offset;
            write_f32_slice(
                self.buf,
                &self.columns.features,
                flat * feature_dim,
                &candidate.values[..feature_dim],
            );
            write_i32_at(self.buf, &self.columns.cards, flat, candidate.card);
            write_i32_at(self.buf, &self.columns.heroes, flat, candidate.hero);
            write_i32_at(self.buf, &self.columns.skills, flat, candidate.skill);
            write_i32_at(self.buf, &self.columns.targets, flat, candidate.target_card);
            write_i32_at(
                self.buf,
                &self.columns.kinds,
                flat,
                i32::from(candidate.kind),
            );
            let mask = self.columns.masks.start + flat;
            self.buf[mask] = 1;
        }

        let total_before = i32::try_from(self.n_candidates).expect("候选总数必须能用 i32 表示");
        write_i32_at(self.buf, &self.columns.offsets, decision, total_before);
        self.n_candidates += candidates.len();
        let total_after = i32::try_from(self.n_candidates).expect("候选总数必须能用 i32 表示");
        write_i32_at(self.buf, &self.columns.offsets, decision + 1, total_after);

        write_i32_at(self.buf, &self.columns.actions, decision, action);
        write_f32_at(self.buf, &self.columns.logps, decision, logp);
        write_f32_at(self.buf, &self.columns.values, decision, value);
        write_f32_at(self.buf, &self.columns.advantages, decision, advantage);
        write_f32_at(self.buf, &self.columns.returns, decision, returns);

        self.n_decisions += 1;
        Ok(())
    }

    /// 收尾：补齐 `offsets` 尾部、写头部，并返回只读视图。
    pub fn finish(mut self) -> BatchView<'a> {
        let total = i32::try_from(self.n_candidates).expect("候选总数必须能用 i32 表示");
        for index in self.n_decisions..=self.layout.n_cap {
            write_i32_at(self.buf, &self.columns.offsets, index, total);
        }
        self.write_header();
        BatchView::new(self.buf, self.layout).expect("刚写入的批次必须可解析")
    }

    fn write_header(&mut self) {
        let mut header = [0u8; HEADER_LEN];
        header[0..8].copy_from_slice(&MAGIC.to_le_bytes());
        header[8..10].copy_from_slice(
            &u16::try_from(LAYOUT_VERSION)
                .expect("布局版本必须能用 u16 表示")
                .to_le_bytes(),
        );
        header[10..12].copy_from_slice(
            &u16::try_from(self.layout.kind_slots)
                .expect("kind_slots 必须能用 u16 表示")
                .to_le_bytes(),
        );
        header[12..16].copy_from_slice(&self.round.to_le_bytes());
        header[16..20].copy_from_slice(
            &u32::try_from(self.n_decisions)
                .expect("决策数必须能用 u32 表示")
                .to_le_bytes(),
        );
        header[20..24].copy_from_slice(
            &u32::try_from(self.n_candidates)
                .expect("候选数必须能用 u32 表示")
                .to_le_bytes(),
        );
        header[24..28].copy_from_slice(
            &u32::try_from(self.layout.obs_dim)
                .expect("obs_dim 必须能用 u32 表示")
                .to_le_bytes(),
        );
        header[28..32].copy_from_slice(
            &u32::try_from(self.layout.feature_dim)
                .expect("feature_dim 必须能用 u32 表示")
                .to_le_bytes(),
        );
        self.buf[..HEADER_LEN].copy_from_slice(&header);
    }
}

/// 一个槽位的只读视图。
pub struct BatchView<'a> {
    buf: &'a [u8],
    /// 调用方提供的容量布局（`n_cap`/`m_cap` 来自 `hello`）。
    pub layout: Layout,
    /// 写进头部的训练轮次。
    pub round: u32,
    /// 本批决策数。
    pub n_decisions: usize,
    /// 本批有效候选总数。
    pub n_candidates: usize,
    columns: Columns,
}

impl fmt::Debug for BatchView<'_> {
    /// 只打印元数据：视图持有整槽 `&[u8]`（生产约 228 MB），派生 `Debug`
    /// 会把整个缓冲区打进日志。
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BatchView")
            .field("n_decisions", &self.n_decisions)
            .field("n_candidates", &self.n_candidates)
            .field("obs_dim", &self.layout.obs_dim)
            .field("feature_dim", &self.layout.feature_dim)
            .field("kind_slots", &self.layout.kind_slots)
            .finish()
    }
}

impl<'a> BatchView<'a> {
    /// 解析一个槽位；`layout` 必须与写入端一致。
    pub fn new(buf: &'a [u8], layout: Layout) -> Result<Self, BatchError> {
        if buf.len() < HEADER_LEN {
            return Err(BatchError::BufferTooSmall {
                needed: HEADER_LEN,
                actual: buf.len(),
            });
        }
        let magic = read_u64(buf, 0);
        if magic != MAGIC {
            return Err(BatchError::BadMagic { found: magic });
        }
        let version = read_u16(buf, 8);
        if u32::from(version) != LAYOUT_VERSION {
            return Err(BatchError::UnsupportedLayoutVersion { found: version });
        }
        let kind_slots = usize::from(read_u16(buf, 10));
        let round = read_u32(buf, 12);
        let n_decisions = read_u32(buf, 16) as usize;
        let n_candidates = read_u32(buf, 20) as usize;
        let obs_dim = read_u32(buf, 24) as usize;
        let feature_dim = read_u32(buf, 28) as usize;

        let needed = layout.byte_len();
        if buf.len() < needed {
            return Err(BatchError::BufferTooSmall {
                needed,
                actual: buf.len(),
            });
        }
        for (field, expected, found) in [
            ("obs_dim", layout.obs_dim, obs_dim),
            ("feature_dim", layout.feature_dim, feature_dim),
            ("kind_slots", layout.kind_slots, kind_slots),
        ] {
            if expected != found {
                return Err(BatchError::LayoutMismatch {
                    field,
                    expected,
                    found,
                });
            }
        }
        if n_decisions > layout.n_cap {
            return Err(BatchError::TooManyDecisions {
                capacity: layout.n_cap,
            });
        }
        if n_candidates > layout.n_cap * layout.m_cap {
            return Err(BatchError::TooManyCandidates {
                capacity: layout.n_cap * layout.m_cap,
            });
        }

        Ok(Self {
            buf,
            layout,
            round,
            n_decisions,
            n_candidates,
            columns: layout.fields(),
        })
    }

    /// 决策 `decision` 的观测。
    pub fn obs(&self, decision: usize) -> Vec<f32> {
        self.assert_decision(decision);
        self.f32_slice(
            &self.columns.obs,
            decision * self.layout.obs_dim,
            self.layout.obs_dim,
        )
    }

    /// 决策 `decision` 整行的候选特征（容量 `M * feature_dim`）。
    pub fn features(&self, decision: usize) -> Vec<f32> {
        self.assert_decision(decision);
        self.f32_slice(
            &self.columns.features,
            decision * self.layout.m_cap * self.layout.feature_dim,
            self.layout.m_cap * self.layout.feature_dim,
        )
    }

    /// 决策 `decision` 的第 `candidate` 个候选特征。
    pub fn feature(&self, decision: usize, candidate: usize) -> Vec<f32> {
        self.assert_candidate(decision, candidate);
        self.f32_slice(
            &self.columns.features,
            (decision * self.layout.m_cap + candidate) * self.layout.feature_dim,
            self.layout.feature_dim,
        )
    }

    /// 卡牌嵌入下标。
    pub fn card(&self, decision: usize, candidate: usize) -> i32 {
        self.index_at(&self.columns.cards, decision, candidate)
    }

    /// 英雄嵌入下标。
    pub fn hero(&self, decision: usize, candidate: usize) -> i32 {
        self.index_at(&self.columns.heroes, decision, candidate)
    }

    /// 技能嵌入下标。
    pub fn skill(&self, decision: usize, candidate: usize) -> i32 {
        self.index_at(&self.columns.skills, decision, candidate)
    }

    /// 目标卡牌嵌入下标。
    pub fn target(&self, decision: usize, candidate: usize) -> i32 {
        self.index_at(&self.columns.targets, decision, candidate)
    }

    /// 动作类别下标。
    pub fn kind(&self, decision: usize, candidate: usize) -> i32 {
        self.index_at(&self.columns.kinds, decision, candidate)
    }

    /// 第 `index` 个偏移（`0..=n_decisions`）。
    pub fn offset(&self, index: usize) -> i32 {
        assert!(
            index <= self.layout.n_cap,
            "偏移下标 {index} 超出容量 {}",
            self.layout.n_cap
        );
        self.i32_at(&self.columns.offsets, index)
    }

    /// 有效偏移前缀 `[0, n_decisions]`。
    pub fn offsets(&self) -> Vec<i32> {
        (0..=self.n_decisions)
            .map(|index| self.offset(index))
            .collect()
    }

    /// 组内候选下标。
    pub fn action(&self, decision: usize) -> i32 {
        self.i32_at(&self.columns.actions, decision)
    }

    /// 采样时动作对数概率。
    pub fn logp(&self, decision: usize) -> f32 {
        self.f32_at(&self.columns.logps, decision)
    }

    /// 采样时状态价值。
    pub fn value(&self, decision: usize) -> f32 {
        self.f32_at(&self.columns.values, decision)
    }

    /// 原始优势。
    pub fn advantage(&self, decision: usize) -> f32 {
        self.f32_at(&self.columns.advantages, decision)
    }

    /// 价值目标。
    pub fn returns(&self, decision: usize) -> f32 {
        self.f32_at(&self.columns.returns, decision)
    }

    /// 候选掩码：已写候选为 1，未写/无效为 0。
    pub fn mask(&self, decision: usize, candidate: usize) -> u8 {
        self.assert_candidate(decision, candidate);
        self.buf[self.columns.masks.start + decision * self.layout.m_cap + candidate]
    }

    fn assert_decision(&self, decision: usize) {
        assert!(
            decision < self.n_decisions,
            "决策 {decision} 超出已写决策数 {}",
            self.n_decisions
        );
    }

    fn assert_candidate(&self, decision: usize, candidate: usize) {
        self.assert_decision(decision);
        assert!(
            candidate < self.layout.m_cap,
            "候选 {candidate} 超出容量 {}",
            self.layout.m_cap
        );
    }

    fn index_at(&self, column: &Range<usize>, decision: usize, candidate: usize) -> i32 {
        self.assert_candidate(decision, candidate);
        self.i32_at(column, decision * self.layout.m_cap + candidate)
    }

    fn f32_slice(&self, column: &Range<usize>, element_offset: usize, len: usize) -> Vec<f32> {
        (0..len)
            .map(|index| self.f32_at(column, element_offset + index))
            .collect()
    }

    fn f32_at(&self, column: &Range<usize>, index: usize) -> f32 {
        let at = column.start + index * 4;
        f32::from_le_bytes(self.buf[at..at + 4].try_into().expect("f32 切片"))
    }

    fn i32_at(&self, column: &Range<usize>, index: usize) -> i32 {
        let at = column.start + index * 4;
        i32::from_le_bytes(self.buf[at..at + 4].try_into().expect("i32 切片"))
    }
}

fn write_f32_slice(buf: &mut [u8], column: &Range<usize>, element_offset: usize, values: &[f32]) {
    let start = column.start + element_offset * 4;
    for (index, value) in values.iter().enumerate() {
        let at = start + index * 4;
        buf[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
}

fn write_f32_at(buf: &mut [u8], column: &Range<usize>, index: usize, value: f32) {
    let at = column.start + index * 4;
    buf[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn write_i32_at(buf: &mut [u8], column: &Range<usize>, index: usize, value: i32) {
    let at = column.start + index * 4;
    buf[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn read_u16(buf: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(buf[at..at + 2].try_into().expect("u16 切片"))
}

fn read_u32(buf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(buf[at..at + 4].try_into().expect("u32 切片"))
}

fn read_u64(buf: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(buf[at..at + 8].try_into().expect("u64 切片"))
}

#[cfg(test)]
mod tests {
    use ai_core::{ACTION_FEATURE_DIM, ACTION_KIND_SLOTS, ActionFeatures};

    use super::*;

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

    fn layout(n_cap: usize, m_cap: usize) -> Layout {
        Layout {
            n_cap,
            m_cap,
            obs_dim: 3,
            feature_dim: 2,
            ..Layout::default()
        }
    }

    fn buffer(layout: Layout) -> Vec<u8> {
        vec![0u8; layout.byte_len()]
    }

    #[test]
    fn buffer_offsets_do_not_overlap_and_fit() {
        let layout = Layout {
            n_cap: 4,
            m_cap: 9,
            obs_dim: 3,
            feature_dim: 2,
            kind_slots: 16,
        };
        let spans = layout.spans();
        for window in spans.windows(2) {
            assert!(window[0].end <= window[1].start, "列区间重叠: {window:?}");
        }
        let last_end = spans.last().expect("末段").end;
        assert!(last_end <= layout.byte_len());
        assert_eq!(
            last_end,
            layout.byte_len(),
            "候选数被 4 整除时无尾部 padding"
        );
        assert_eq!(layout.byte_len() % 4, 0);
    }

    #[test]
    fn byte_len_rounds_up_for_unaligned_candidate_count() {
        // `2 * 3 = 6` 个候选：masks 末列止于 282，单槽补齐到 284。
        let layout = layout(2, 3);
        let masks_end = layout.spans().last().expect("末段").end;
        assert_eq!(masks_end, 282);
        assert_eq!(layout.byte_len(), 284);
        assert_eq!(layout.byte_len() % 4, 0);
        // 双缓冲两槽起点都 4 字节对齐。
        for slot in 0..2 {
            assert_eq!((slot * layout.byte_len()) % 4, 0);
        }
    }

    #[test]
    fn magic_le_bytes_are_documented() {
        assert_eq!(
            MAGIC.to_le_bytes(),
            [0x48, 0x43, 0x54, 0x41, 0x42, 0x56, 0x49, 0x43]
        );
    }

    #[test]
    fn header_is_32_bytes_and_columns_are_aligned() {
        assert_eq!(HEADER_LEN, 32);
        let layout = layout(4, 9);
        let spans = layout.spans();
        assert_eq!(spans[0].start, 0);
        assert_eq!(spans[0].end, HEADER_LEN);
        for span in &spans {
            assert_eq!(span.start % 4, 0, "列必须 4 字节对齐: {span:?}");
        }
    }

    #[test]
    fn byte_len_matches_column_sum() {
        let layout = layout(4, 9);
        let expected = HEADER_LEN
            + 4 * (layout.n_cap * layout.obs_dim)
            + 4 * (layout.n_cap * layout.m_cap * layout.feature_dim)
            + 4 * (4 * layout.n_cap)
            + 4 * (5 * layout.n_cap * layout.m_cap)
            + 4 * (layout.n_cap + 1)
            + 4 * layout.n_cap
            + layout.n_cap * layout.m_cap;
        assert_eq!(layout.byte_len(), expected);
    }

    #[test]
    fn default_layout_keeps_one_offset_entry() {
        let layout = Layout::default();
        assert_eq!(layout.kind_slots, ACTION_KIND_SLOTS);
        // `offsets` 恒有 `n_cap + 1` 项，零容量下仍有 `offsets[0] = 0`。
        assert_eq!(layout.byte_len(), HEADER_LEN + 4);
    }

    #[test]
    fn production_layout_fits_i32_candidate_counts() {
        // 生产布局：4500 决策 × 256 候选。单槽按列宽公式重算：
        // header 32
        // + obs 4500·560·4 = 10_080_000
        // + features 4500·256·42·4 = 193_536_000
        // + logps/values/advantages/returns 4·4500·4 = 72_000
        // + cards/heroes/skills/targets/kinds 5·4500·256·4 = 23_040_000
        // + offsets (4500+1)·4 = 18_004
        // + actions 4500·4 = 18_000
        // + masks 4500·256 = 1_152_000
        // = 227_916_036；已是 4 的倍数，无尾部 padding。
        let layout = Layout::production(4500, 256);
        assert!(layout.n_cap * layout.m_cap <= i32::MAX as usize);
        assert!(layout.byte_len() < 256 * 1024 * 1024, "单槽应约 228 MB");
        // 钉住生产布局的字节数（Python reader 按 hello 对拍）。
        assert_eq!(layout.byte_len(), 227_916_036);
    }

    #[test]
    fn debug_prints_metadata_not_payload() {
        let layout = layout(2, 3);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        writer.push(
            &[0.5, 0.25, 1.0],
            &[candidate(1), candidate(2)],
            1,
            0.0,
            0.0,
            0.0,
            0.0,
            false,
        );
        let view = writer.finish();
        let debug = format!("{view:?}");
        assert_eq!(
            debug,
            "BatchView { n_decisions: 1, n_candidates: 2, obs_dim: 3, feature_dim: 2, kind_slots: 16 }"
        );
        assert!(debug.len() < 128, "Debug 不应打印整槽缓冲区: {debug}");
    }

    #[test]
    fn writer_round_trips_one_batch() {
        let layout = layout(2, 3);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        let first = candidate(1);
        let second = candidate(2);
        writer.push(
            &[0.5, 0.25, 1.0],
            &[first, second],
            1,
            -0.3,
            0.7,
            0.2,
            1.1,
            false,
        );
        let view = writer.finish();
        assert_eq!(view.n_decisions, 1);
        assert_eq!(view.n_candidates, 2);
        assert_eq!(view.obs(0), [0.5, 0.25, 1.0]);
        assert_eq!(view.action(0), 1);
        assert_eq!(view.logp(0), -0.3);
        assert_eq!(view.value(0), 0.7);
        assert_eq!(view.advantage(0), 0.2);
        assert_eq!(view.returns(0), 1.1);
        assert_eq!(view.feature(0, 0), first.values[..2].to_vec());
        assert_eq!(view.feature(0, 1), second.values[..2].to_vec());
        assert_eq!(view.card(0, 0), 1);
        assert_eq!(view.hero(0, 1), 22);
        assert_eq!(view.kind(0, 0), 1);
        assert_eq!(view.mask(0, 0), 1);
        assert_eq!(view.mask(0, 1), 1);
    }

    #[test]
    fn zero_decisions_round_trips() {
        let layout = layout(2, 3);
        let mut buf = buffer(layout);
        let writer = BatchWriter::new(&mut buf, layout);
        let view = writer.finish();
        assert_eq!(view.n_decisions, 0);
        assert_eq!(view.n_candidates, 0);
        assert_eq!(view.offsets(), [0]);
    }

    #[test]
    fn zero_candidate_decision_round_trips() {
        let layout = layout(2, 3);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        writer.push(&[0.1, 0.2, 0.3], &[], -1, 0.0, 0.0, 0.0, 0.0, false);
        let view = writer.finish();
        assert_eq!(view.n_decisions, 1);
        assert_eq!(view.n_candidates, 0);
        assert_eq!(view.action(0), -1);
        assert_eq!(view.offsets(), [0, 0]);
    }

    #[test]
    fn single_candidate_round_trips() {
        let layout = layout(2, 1);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        let only = candidate(7);
        writer.push(&[1.0, 2.0, 3.0], &[only], 0, -0.1, 0.9, -0.4, 0.5, false);
        let view = writer.finish();
        assert_eq!(view.n_decisions, 1);
        assert_eq!(view.n_candidates, 1);
        assert_eq!(view.feature(0, 0), only.values[..2].to_vec());
        assert_eq!(view.mask(0, 0), 1);
    }

    #[test]
    fn offsets_are_monotonic_and_tail_filled() {
        let layout = layout(3, 3);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        writer.push(
            &[0.0; 3],
            &[candidate(1), candidate(2)],
            1,
            0.0,
            0.0,
            0.0,
            0.0,
            false,
        );
        writer.push(&[0.0; 3], &[], -1, 0.0, 0.0, 0.0, 0.0, false);
        writer.push(&[0.0; 3], &[candidate(3)], 0, 0.0, 0.0, 0.0, 0.0, false);
        let view = writer.finish();
        assert_eq!(view.offsets(), [0, 2, 2, 3]);
        assert_eq!(view.n_candidates, 3);
    }

    #[test]
    fn masks_mark_only_written_candidates() {
        let layout = layout(2, 3);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        writer.push(
            &[0.0; 3],
            &[candidate(1), candidate(2)],
            0,
            0.0,
            0.0,
            0.0,
            0.0,
            false,
        );
        writer.push(&[1.0; 3], &[candidate(3)], 0, 0.0, 0.0, 0.0, 0.0, false);
        let view = writer.finish();
        assert_eq!(
            [view.mask(0, 0), view.mask(0, 1), view.mask(0, 2)],
            [1, 1, 0]
        );
        assert_eq!(
            [view.mask(1, 0), view.mask(1, 1), view.mask(1, 2)],
            [1, 0, 0]
        );
    }

    #[test]
    fn unwritten_candidate_slots_are_minus_one() {
        let layout = layout(1, 3);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        writer.push(&[0.0; 3], &[candidate(1)], 0, 0.0, 0.0, 0.0, 0.0, false);
        let view = writer.finish();
        for slot in 1..3 {
            assert_eq!(view.card(0, slot), -1);
            assert_eq!(view.hero(0, slot), -1);
            assert_eq!(view.skill(0, slot), -1);
            assert_eq!(view.target(0, slot), -1);
            assert_eq!(view.kind(0, slot), -1);
        }
    }

    #[test]
    fn header_round_trips() {
        let layout = layout(1, 1);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        writer.set_round(7);
        writer.push(&[0.0; 3], &[candidate(1)], 0, 0.0, 0.0, 0.0, 0.0, false);
        let view = writer.finish();
        assert_eq!(view.round, 7);
        assert_eq!(view.layout, layout);
    }

    #[test]
    fn try_push_reports_obs_width_mismatch() {
        let layout = layout(1, 1);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        let error = writer
            .try_push(&[0.0; 2], &[candidate(1)], 0, 0.0, 0.0, 0.0, 0.0, false)
            .expect_err("宽度不符");
        assert!(
            matches!(
                error,
                BatchError::ObsWidthMismatch {
                    expected: 3,
                    actual: 2
                }
            ),
            "{error:?}"
        );
    }

    #[test]
    fn try_push_reports_decision_capacity_overflow() {
        let layout = layout(1, 2);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        writer
            .try_push(&[0.0; 3], &[candidate(1)], 0, 0.0, 0.0, 0.0, 0.0, false)
            .expect("第一条");
        let error = writer
            .try_push(&[0.0; 3], &[candidate(1)], 0, 0.0, 0.0, 0.0, 0.0, false)
            .expect_err("超出决策容量");
        assert!(
            matches!(error, BatchError::TooManyDecisions { capacity: 1 }),
            "{error:?}"
        );
    }

    #[test]
    fn try_push_reports_candidate_capacity_overflow() {
        let layout = layout(1, 2);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        let error = writer
            .try_push(
                &[0.0; 3],
                &[candidate(1), candidate(2), candidate(3)],
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                false,
            )
            .expect_err("超出候选容量");
        assert!(
            matches!(error, BatchError::TooManyCandidates { capacity: 2 }),
            "{error:?}"
        );
    }

    #[test]
    fn try_push_reports_action_out_of_range() {
        let layout = layout(1, 2);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        let error = writer
            .try_push(&[0.0; 3], &[candidate(1)], 1, 0.0, 0.0, 0.0, 0.0, false)
            .expect_err("动作下标越界");
        assert!(
            matches!(
                error,
                BatchError::ActionOutOfRange {
                    action: 1,
                    count: 1
                }
            ),
            "{error:?}"
        );

        let empty = writer
            .try_push(&[0.0; 3], &[], 0, 0.0, 0.0, 0.0, 0.0, false)
            .expect_err("空候选必须写 -1");
        assert!(
            matches!(
                empty,
                BatchError::ActionOutOfRange {
                    action: 0,
                    count: 0
                }
            ),
            "{empty:?}"
        );
    }

    #[test]
    fn try_push_rejects_feature_width_overflow() {
        let layout = Layout {
            n_cap: 1,
            m_cap: 1,
            obs_dim: 3,
            feature_dim: ACTION_FEATURE_DIM + 1,
            ..Layout::default()
        };
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        let error = writer
            .try_push(&[0.0; 3], &[candidate(1)], 0, 0.0, 0.0, 0.0, 0.0, false)
            .expect_err("特征宽度超限");
        assert!(
            matches!(
                error,
                BatchError::FeatureWidthExceedsValues {
                    max: ACTION_FEATURE_DIM,
                    actual
                } if actual == ACTION_FEATURE_DIM + 1
            ),
            "{error:?}"
        );
    }

    #[test]
    #[should_panic(expected = "obs 宽度不符")]
    fn push_panics_on_obs_width_mismatch() {
        let layout = layout(1, 1);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        writer.push(&[0.0; 2], &[candidate(1)], 0, 0.0, 0.0, 0.0, 0.0, false);
    }

    #[test]
    #[should_panic(expected = "超出容量")]
    fn push_panics_when_decisions_exceed_capacity() {
        let layout = layout(1, 1);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        for _ in 0..2 {
            writer.push(&[0.0; 3], &[candidate(1)], 0, 0.0, 0.0, 0.0, 0.0, false);
        }
    }

    #[test]
    fn view_rejects_bad_magic() {
        let layout = layout(1, 1);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        writer.push(&[0.0; 3], &[candidate(1)], 0, 0.0, 0.0, 0.0, 0.0, false);
        let _ = writer.finish();
        buf[0] ^= 0xFF;
        let error = BatchView::new(&buf, layout).expect_err("magic 必须校验");
        assert!(matches!(error, BatchError::BadMagic { .. }), "{error:?}");
    }

    #[test]
    fn view_rejects_unknown_layout_version() {
        let layout = layout(1, 1);
        let mut buf = buffer(layout);
        let mut writer = BatchWriter::new(&mut buf, layout);
        writer.push(&[0.0; 3], &[candidate(1)], 0, 0.0, 0.0, 0.0, 0.0, false);
        let _ = writer.finish();
        buf[8..10].copy_from_slice(&2u16.to_le_bytes());
        let error = BatchView::new(&buf, layout).expect_err("版本必须校验");
        assert!(
            matches!(error, BatchError::UnsupportedLayoutVersion { found: 2 }),
            "{error:?}"
        );
    }

    #[test]
    fn view_rejects_short_buffer() {
        let error = BatchView::new(&[0u8; 4], Layout::default()).expect_err("不足头部");
        assert!(
            matches!(
                error,
                BatchError::BufferTooSmall {
                    needed: HEADER_LEN,
                    actual: 4
                }
            ),
            "{error:?}"
        );
    }

    /// 钉住模块文档/`task-8-report.md` 的字节表，防止跨语言契约漂移。
    #[test]
    fn spans_pin_the_documented_byte_table() {
        let layout = Layout {
            n_cap: 4,
            m_cap: 9,
            obs_dim: 3,
            feature_dim: 2,
            kind_slots: 16,
        };
        let expected = [
            0..32,      // header
            32..80,     // obs
            80..368,    // features
            368..384,   // logps
            384..400,   // values
            400..416,   // advantages
            416..432,   // returns
            432..576,   // cards
            576..720,   // heroes
            720..864,   // skills
            864..1008,  // targets
            1008..1152, // kinds
            1152..1172, // offsets
            1172..1188, // actions
            1188..1224, // masks
        ];
        assert_eq!(layout.spans(), expected.to_vec());
        assert_eq!(layout.byte_len(), 1224);
    }
}
