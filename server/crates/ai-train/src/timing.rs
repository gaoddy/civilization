//! R28 分段计时：按决策累加 encode / candidates / forward / apply / batch 五段样本，
//! 每次更新输出 p50 / p95。
//!
//! 计时值一律是纳秒；采样线程只把 `Instant::elapsed` 追加进本地 [`Segments`]，
//! 每局结束后合并到主线程的汇总器，热路径里不分配字符串、不做格式化。
//!
//! 百分位口径是 nearest-rank：升序排序后取第 `ceil(p/100 * n)` 个样本（1 起算），
//! 因此 `p50 <= p95` 恒成立，且结果一定落在样本区间内。

use std::time::Instant;

/// 五个逐决策计时段 + 两个每轮提交段（传输 / 等待）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Segment {
    /// `env.observe` / 观测编码。
    Encode,
    /// 候选动作枚举、预算过滤与站位去重。
    Candidates,
    /// Rust 前向打分（`ai_model::forward`）。
    Forward,
    /// `env.step` 引擎推进。
    Apply,
    /// 写入批次记账（`record` / 轨迹收集）。
    Batch,
    /// 每轮各块 `write_chunk + buffer.flush` 之和：只含 Rust 侧序列化与刷盘，
    /// 不含 worker 执行。
    SubmitTransport,
    /// 每轮各块 `worker.submit` 阻塞时间之和：含 Python forward/backward/optimizer
    /// 与队列等待，是墙钟总量。
    ///
    /// 它与 `python_*` 三段重叠，**不能相加**；表注与 JSON 都按此口径输出。
    SubmitWait,
}

impl Segment {
    /// 稳定名字，用于 JSON 键与表格列。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Encode => "encode",
            Self::Candidates => "candidates",
            Self::Forward => "forward",
            Self::Apply => "apply",
            Self::Batch => "batch",
            Self::SubmitTransport => "submit_transport",
            Self::SubmitWait => "submit_wait",
        }
    }

    /// 五个逐决策段 + 两个每轮提交段；JSON 与表格都用它。
    pub const ALL: [Self; 7] = [
        Self::Encode,
        Self::Candidates,
        Self::Forward,
        Self::Apply,
        Self::Batch,
        Self::SubmitTransport,
        Self::SubmitWait,
    ];
}

/// 一组按段分开的计时样本。
///
/// `count` 是 `push` 调用次数（一次决策会为经过的每个段各加一，两个提交段
/// 每轮各加一），不是决策数；表与 JSON 都用各段自己的样本数。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Segments {
    pub encode_ns: Vec<u64>,
    pub candidates_ns: Vec<u64>,
    pub forward_ns: Vec<u64>,
    pub apply_ns: Vec<u64>,
    pub batch_ns: Vec<u64>,
    pub submit_transport_ns: Vec<u64>,
    pub submit_wait_ns: Vec<u64>,
    pub count: usize,
}

impl Segments {
    /// 用一组样本构造，样本落在 batch 段；其余段为空。
    ///
    /// 这是百分位口径的工具构造器：一组「整批耗时」样本就可以验证
    /// `p50 <= p95` 与边界。生产路径按段 [`Self::push`] 样本。
    pub fn from_samples(samples: &[u64]) -> Self {
        Self {
            batch_ns: samples.to_vec(),
            count: samples.len(),
            ..Self::default()
        }
    }

    /// 追加一个样本；`count` 同步自增（push 调用次数，不是决策数）。
    pub fn push(&mut self, segment: Segment, ns: u64) {
        self.samples_mut(segment).push(ns);
        self.count += 1;
    }

    /// 某段的样本切片。
    pub fn samples(&self, segment: Segment) -> &[u64] {
        match segment {
            Segment::Encode => &self.encode_ns,
            Segment::Candidates => &self.candidates_ns,
            Segment::Forward => &self.forward_ns,
            Segment::Apply => &self.apply_ns,
            Segment::Batch => &self.batch_ns,
            Segment::SubmitTransport => &self.submit_transport_ns,
            Segment::SubmitWait => &self.submit_wait_ns,
        }
    }

    fn samples_mut(&mut self, segment: Segment) -> &mut Vec<u64> {
        match segment {
            Segment::Encode => &mut self.encode_ns,
            Segment::Candidates => &mut self.candidates_ns,
            Segment::Forward => &mut self.forward_ns,
            Segment::Apply => &mut self.apply_ns,
            Segment::Batch => &mut self.batch_ns,
            Segment::SubmitTransport => &mut self.submit_transport_ns,
            Segment::SubmitWait => &mut self.submit_wait_ns,
        }
    }

    /// 把 `other` 的样本并进来并清空它；用于线程结束后合并。
    pub fn merge(&mut self, other: &mut Self) {
        self.encode_ns.append(&mut other.encode_ns);
        self.candidates_ns.append(&mut other.candidates_ns);
        self.forward_ns.append(&mut other.forward_ns);
        self.apply_ns.append(&mut other.apply_ns);
        self.batch_ns.append(&mut other.batch_ns);
        self.submit_transport_ns
            .append(&mut other.submit_transport_ns);
        self.submit_wait_ns.append(&mut other.submit_wait_ns);
        self.count += other.count;
        other.count = 0;
    }

    /// batch 段（`from_samples` 的样本）的 p50 / p95，单位纳秒。
    pub fn p50_p95(&self) -> (u64, u64) {
        percentile_pair(&self.batch_ns)
    }

    /// 指定段的 p50 / p95，单位纳秒。
    pub fn segment_p50_p95(&self, segment: Segment) -> (u64, u64) {
        percentile_pair(self.samples(segment))
    }

    /// 把 `start` 到现在的纳秒数追加进指定段。
    pub fn record_elapsed(&mut self, segment: Segment, start: Instant) {
        self.push(segment, elapsed_ns(start));
    }
}

/// `start` 到现在的纳秒数，饱和到 `u64`。
pub fn elapsed_ns(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// 空样本返回 `(0, 0)`；nearest-rank 取第 `ceil(p/100 * n)` 个样本。
pub fn percentile_pair(samples: &[u64]) -> (u64, u64) {
    if samples.is_empty() {
        return (0, 0);
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    (nearest_rank(&sorted, 50), nearest_rank(&sorted, 95))
}

fn nearest_rank(sorted: &[u64], percent: u64) -> u64 {
    debug_assert!(!sorted.is_empty());
    let length = sorted.len() as u64;
    // ceil(percent/100 * length) 的整数写法；再减 1 换成 0 起算下标。
    let rank = (length * percent).div_ceil(100).max(1);
    sorted[usize::try_from(rank - 1)
        .unwrap_or(usize::MAX)
        .min(sorted.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_are_monotonic() {
        let segments = Segments::from_samples(&[1, 2, 3, 4, 100]);
        let (p50, p95) = segments.p50_p95();
        assert!(p50 <= p95);
        assert!(p50 >= 1 && p95 <= 100);
    }

    #[test]
    fn empty_samples_are_zero() {
        assert_eq!(Segments::from_samples(&[]).p50_p95(), (0, 0));
    }

    #[test]
    fn single_sample_is_both_percentiles() {
        assert_eq!(Segments::from_samples(&[42]).p50_p95(), (42, 42));
    }

    #[test]
    fn identical_samples_are_stable() {
        assert_eq!(Segments::from_samples(&[7; 9]).p50_p95(), (7, 7));
    }

    #[test]
    fn p95_is_never_below_p50_across_inputs() {
        for samples in [
            vec![3, 1, 2],
            vec![10, 0, 100, 50, 25, 75],
            vec![5, 5, 5, 5, 6],
            vec![u64::MAX, 0],
        ] {
            let (p50, p95) = Segments::from_samples(&samples).p50_p95();
            assert!(p50 <= p95, "{samples:?} 的 p50={p50} p95={p95}");
            assert!(p95 <= *samples.iter().max().unwrap());
        }
    }

    #[test]
    fn segment_samples_merge_and_stay_separate() {
        let mut left = Segments::default();
        left.push(Segment::Encode, 10);
        left.push(Segment::Forward, 30);
        let mut right = Segments::default();
        right.push(Segment::Encode, 20);
        right.push(Segment::Batch, 5);

        left.merge(&mut right);
        assert_eq!(left.encode_ns, vec![10, 20]);
        assert_eq!(left.forward_ns, vec![30]);
        assert_eq!(left.batch_ns, vec![5]);
        assert_eq!(left.count, 4, "push 次数随合并累计");
        assert!(right.encode_ns.is_empty() && right.batch_ns.is_empty());
        assert_eq!(right.count, 0);
        assert_eq!(left.segment_p50_p95(Segment::Encode), (10, 20));
    }

    /// 两个提交段都是每轮样本，且传输与等待必须分开存放。
    #[test]
    fn submit_samples_are_kept_separate_and_counted() {
        let mut segments = Segments::default();
        segments.push(Segment::SubmitTransport, 2_000_000);
        segments.push(Segment::SubmitWait, 30_000_000);
        assert_eq!(segments.count, 2);
        assert_eq!(segments.submit_transport_ns, vec![2_000_000]);
        assert_eq!(segments.submit_wait_ns, vec![30_000_000]);
        assert!(segments.encode_ns.is_empty());
        assert_eq!(
            segments.segment_p50_p95(Segment::SubmitTransport),
            (2_000_000, 2_000_000)
        );
        assert_eq!(
            segments.segment_p50_p95(Segment::SubmitWait),
            (30_000_000, 30_000_000)
        );
    }
}
