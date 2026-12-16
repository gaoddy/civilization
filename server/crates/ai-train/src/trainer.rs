//! 训练编排：把一轮采样批次写进共享内存、提交给 Python/MLX worker、读回权重。
//!
//! Rust 只负责采样、优势计算与进程编排；参数更新、优化器状态与检查点都在
//! Python worker 里。每轮提交严格递增，批次超过单槽容量时按决策数切块，
//! 每块是一轮独立提交（各自一次优化器批量）。
//!
//! 权重刷新约定：每次提交成功都从 `run_dir/weights.safetensors` 重新读取，
//! 后续采样一定使用 Python 刚写完的策略，而不是 Rust 侧过期的副本。

use std::path::{Path, PathBuf};
use std::time::Instant;

use ai_model::{ModelError, Weights};

use crate::batch::{BatchError, BatchWriter, Layout};
use crate::bridge::{
    BATCH_FILE, BridgeError, CHECKPOINT_FILE, Hello, RoundResult, TrainRequest, TripleBuffer,
    UpdateStats, Worker,
};
use crate::ppo::{Batch, Metrics};
use crate::timing::elapsed_ns;

/// 单槽决策容量。
///
/// 生产批次的决策数随对局长度波动，按 4500 切块；八人完整对局一轮八局约 1.6 万条，
/// 会切成四块提交。
pub const BATCH_DECISIONS: usize = 4500;

/// 单槽每决策候选容量。
///
/// 依据：教师演示 18829 条决策实测每决策候选数上限 122（其中 124 行超过旧值
/// 96）；八人完整对局 12 局采样（20748 条决策）实测上限 77。候选数只由状态的
/// `legal_actions` 决定，任何训练轨迹都可能进入宽状态，因此取 256（约 2×
/// 实测上限），且是 4 的倍数，与批次列的 4 字节对齐一致。超出时
/// [`Trainer::submit`] 仍显式报 `TooManyCandidates`，不静默截断。
pub const BATCH_CANDIDATES: usize = 256;

/// Python worker 的初始权重文件名；布局与推理权重一致。
pub const INIT_FILE: &str = "init.safetensors";

/// 生产批次布局。
pub fn production_layout() -> Layout {
    Layout::production(BATCH_DECISIONS, BATCH_CANDIDATES)
}

/// 一次提交的覆盖参数；`None` 表示沿用 hello 或 worker 默认值。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SubmitOptions {
    /// 检查点频率（轮）。
    pub checkpoint_every: Option<usize>,
    /// 本轮学习率（已完成退火的绝对值）。
    pub lr: Option<f32>,
    /// 本轮熵奖励系数（已完成退火的绝对值）。
    pub entropy: Option<f32>,
    /// 本轮采样温度；`None` 表示不缩放（1.0），必须与采样端一致。
    pub sample_temperature: Option<f32>,
    /// 本轮稳定性统计（R20）；`None` 时 worker 把四项写 `null`。
    pub stats: Option<UpdateStats>,
    /// 本轮更新对应的已完成训练局数；worker 写进检查点 metadata，续训据此对齐进度。
    pub episodes_done: Option<usize>,
    /// 请求 worker 返回 Python 三段耗时（R28）；只有 profile 打开。
    pub timing: bool,
}

/// Python 侧一次更新（可能含多个 epoch）的三段耗时，单位微秒。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PythonTiming {
    pub forward_us: f64,
    pub backward_us: f64,
    pub optimizer_us: f64,
}

impl PythonTiming {
    fn add(&mut self, other: Self) {
        self.forward_us += other.forward_us;
        self.backward_us += other.backward_us;
        self.optimizer_us += other.optimizer_us;
    }

    /// 从 `done.metrics` 读取三个可选键；全部缺失时返回 `None`。
    fn from_metrics(metrics: &serde_json::Value) -> Option<Self> {
        let read = |key: &str| metrics.get(key).and_then(serde_json::Value::as_f64);
        let forward = read("python_forward_us");
        let backward = read("python_backward_us");
        let optimizer = read("python_optimizer_us");
        if forward.is_none() && backward.is_none() && optimizer.is_none() {
            return None;
        }
        Some(Self {
            forward_us: forward.unwrap_or(0.0),
            backward_us: backward.unwrap_or(0.0),
            optimizer_us: optimizer.unwrap_or(0.0),
        })
    }
}

/// 一次 [`Trainer::submit`] 的汇总结果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubmitOutcome {
    /// 成功更新块的平均指标；跳过块不参与平均（没有成功块时全为 0）。
    pub metrics: Metrics,
    /// 任一块被 worker 跳过（决策数不足或梯度非有限）。
    pub skipped: bool,
    /// worker 报告的优化器更新次数（最后一块之后）。
    pub optimizer_step: u64,
    /// 实际产生优化器更新的块数；跳过块不计入。
    pub updates: usize,
    /// 被跳过的块数（决策数不足或梯度非有限，未推进优化器）。
    pub skipped_updates: usize,
    /// 实际进入梯度更新的决策数；跳过块的决策不计入。
    pub trained_decisions: usize,
    /// worker 报告的 Python 三段耗时；未开启计时或全部块跳过时为 `None`。
    pub python_timing: Option<PythonTiming>,
    /// 本轮各块 `write_chunk + buffer.flush` 之和（纳秒）；未开启计时为 0。
    pub transport_ns: u64,
    /// 本轮各块 `worker.submit` 阻塞时间之和（纳秒，含 Python 更新）；未开启
    /// 计时为 0。该值覆盖 `python_timing`，归因时不得与 Python 三段相加。
    pub wait_ns: u64,
}

/// 编排错误。
#[derive(Debug)]
pub enum TrainerError {
    Bridge(BridgeError),
    Batch(BatchError),
    Model(ModelError),
    Io(std::io::Error),
    /// 调用方给出的批次自身不一致（优势长度、轮次溢出等）。
    Protocol(String),
}

impl std::fmt::Display for TrainerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bridge(error) => write!(formatter, "{error}"),
            Self::Batch(error) => write!(formatter, "{error}"),
            Self::Model(error) => write!(formatter, "{error}"),
            Self::Io(error) => write!(formatter, "读写失败：{error}"),
            Self::Protocol(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for TrainerError {}

impl From<BridgeError> for TrainerError {
    fn from(error: BridgeError) -> Self {
        Self::Bridge(error)
    }
}

impl From<BatchError> for TrainerError {
    fn from(error: BatchError) -> Self {
        Self::Batch(error)
    }
}

impl From<ModelError> for TrainerError {
    fn from(error: ModelError) -> Self {
        Self::Model(error)
    }
}

impl From<std::io::Error> for TrainerError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// 一个已启动的 Python 训练 worker 与它的共享内存槽位。
///
/// 流水线并行优化：使用三缓冲区解耦采样与训练，消除 submit_wait 阻塞。
#[derive(Debug)]
pub struct Trainer {
    worker: Worker,
    buffer: TripleBuffer,
    layout: Layout,
    weights: Weights,
    run_dir: PathBuf,
    round: u64,
    optimizer_step: u64,
    /// 等待槽位时已消费的完成结果，`drain_pending` 一并返回，避免丢指标。
    completed: Vec<RoundResult>,
}

impl Trainer {
    /// 写初始权重、创建双缓冲并启动 worker，随后读取 worker 的当前权重。
    ///
    /// Python worker 发现 `run_dir/checkpoint.safetensors` 时会优先续训，因此
    /// 是否有检查点必须由这里显式控制：`resume == false` 且已有检查点直接报错，
    /// 避免新传入的初始权重被静默忽略；`resume == true` 时要求检查点存在，并且
    /// 不再写 `init.safetensors`。续训后 LR/熵退火进度由 worker 报告的
    /// [`Self::optimizer_step`] 初始化，不使用进程内轮次。
    pub fn start(
        python: &Path,
        run_dir: &Path,
        hello: &Hello,
        init: &Weights,
        layout: Layout,
        resume: bool,
    ) -> Result<Self, TrainerError> {
        hello.validate(&layout)?;
        std::fs::create_dir_all(run_dir)?;
        let checkpoint = run_dir.join(CHECKPOINT_FILE);
        let has_checkpoint = checkpoint.is_file();
        if has_checkpoint && !resume {
            return Err(TrainerError::Protocol(format!(
                "运行目录 {} 已有检查点 {}；默认不续训。要接着上次训练请显式传 --resume，\
                 或换一个 --out-dir 重新开始",
                run_dir.display(),
                checkpoint.display()
            )));
        }
        if resume && !has_checkpoint {
            return Err(TrainerError::Protocol(format!(
                "指定了 --resume，但运行目录 {} 没有 {}，没有可恢复的训练状态",
                run_dir.display(),
                checkpoint.display()
            )));
        }
        if !resume {
            init.save(&run_dir.join(INIT_FILE))?;
        }
        let buffer = TripleBuffer::create(run_dir.join(BATCH_FILE), layout)?;
        let worker = Worker::spawn(python, run_dir, hello, &layout)?;
        let weights = worker.weights()?;
        let optimizer_step = worker.optimizer_step();
        if resume {
            println!(
                "从检查点续训：训练轮次 {}，优化器步 {optimizer_step}",
                worker.start_step()
            );
        }
        Ok(Self {
            worker,
            buffer,
            layout,
            weights,
            run_dir: run_dir.to_path_buf(),
            round: 0,
            optimizer_step,
            completed: Vec::new(),
        })
    }

    /// worker 报告的优化器实际更新次数；续训时从检查点恢复。
    pub fn optimizer_step(&self) -> u64 {
        self.optimizer_step
    }

    /// 握手时检查点 metadata 记载的已完成局数；旧检查点或新训练为 `None`。
    pub fn checkpoint_episodes(&self) -> Option<usize> {
        self.worker.checkpoint_episodes()
    }

    /// 当前策略权重（来自最近一次提交后的 `weights.safetensors`）。
    pub fn weights(&self) -> &Weights {
        &self.weights
    }

    /// 已提交的轮次数。
    pub fn round(&self) -> u64 {
        self.round
    }

    /// 运行目录。
    pub fn run_dir(&self) -> &Path {
        &self.run_dir
    }

    /// 提交一批决策；批次必须自带优势与价值目标。
    ///
    /// 超过单槽容量时按 `n_cap` 切块，逐块写入、提交并刷新权重。每块是一次
    /// 独立的 worker 轮次，优势按原值写入（Python 每批归一化一次）。
    pub fn submit(
        &mut self,
        batch: &Batch,
        options: SubmitOptions,
    ) -> Result<SubmitOutcome, TrainerError> {
        let objective = batch
            .objective
            .as_ref()
            .ok_or_else(|| TrainerError::Protocol("提交批次缺少优势与价值目标".to_string()))?;
        if objective.advantages.len() != batch.len() || objective.returns.len() != batch.len() {
            return Err(TrainerError::Protocol(format!(
                "批次 {} 条决策，优势 {} 条、回报 {} 条",
                batch.len(),
                objective.advantages.len(),
                objective.returns.len()
            )));
        }
        if batch.candidates.len() != batch.len()
            || batch.actions.len() != batch.len()
            || batch.logps.len() != batch.len()
            || batch.values.len() != batch.len()
            || batch.dones.len() != batch.len()
        {
            return Err(TrainerError::Protocol("批次的决策列长度不一致".to_string()));
        }

        let mut offset = 0usize;
        let mut updates = 0usize;
        let mut skipped_updates = 0usize;
        let mut skipped = false;
        let mut trained_decisions = 0usize;
        let mut python_timing: Option<PythonTiming> = None;
        let mut metrics = Metrics::default();
        let mut transport_ns = 0u64;
        let mut wait_ns = 0u64;
        let mut optimizer_step = self.optimizer_step;
        while offset < batch.len() {
            let end = (offset + self.layout.n_cap).min(batch.len());
            let decisions = end - offset;
            let transport_started = options.timing.then(Instant::now);
            let (n_decisions, n_candidates) = self.write_chunk(batch, objective, offset, end)?;
            self.buffer.flush()?;
            if let Some(start) = transport_started {
                transport_ns += elapsed_ns(start);
            }
            let round = u32::try_from(self.round)
                .map_err(|_| TrainerError::Protocol(format!("训练轮次 {} 超出 u32", self.round)))?;
            let wait_started = options.timing.then(Instant::now);
            let result = self.worker.submit(TrainRequest {
                round: u64::from(round),
                slot: (self.round % 3) as u8,
                n_decisions,
                n_candidates,
                checkpoint_every: options.checkpoint_every,
                lr: options.lr,
                entropy: options.entropy,
                sample_temperature: options.sample_temperature,
                stats: options.stats,
                episodes_done: options.episodes_done,
                timing: options.timing,
            })?;
            if let Some(start) = wait_started {
                wait_ns += elapsed_ns(start);
            }
            if let Some(found) = PythonTiming::from_metrics(&result.metrics) {
                python_timing
                    .get_or_insert_with(PythonTiming::default)
                    .add(found);
            }
            let step_skipped = result
                .metrics
                .get("skipped")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            skipped |= step_skipped;
            optimizer_step = result
                .metrics
                .get("optimizer_step")
                .and_then(serde_json::Value::as_f64)
                .map_or(optimizer_step, |value| value.max(0.0) as u64);
            if step_skipped {
                // 跳过块没有推进优化器：不计入更新数、指标平均与梯度决策数。
                skipped_updates += 1;
            } else {
                let step = Metrics::from_json(&result.metrics);
                metrics.policy_loss += step.policy_loss;
                metrics.value_loss += step.value_loss;
                metrics.entropy += step.entropy;
                metrics.clip_fraction += step.clip_fraction;
                trained_decisions += decisions;
                updates += 1;
            }
            self.weights = self.worker.weights()?;
            self.round += 1;
            offset = end;
        }
        if updates > 1 {
            let count = updates as f32;
            metrics.policy_loss /= count;
            metrics.value_loss /= count;
            metrics.entropy /= count;
            metrics.clip_fraction /= count;
        }
        self.optimizer_step = optimizer_step;
        Ok(SubmitOutcome {
            metrics,
            skipped,
            optimizer_step,
            updates,
            skipped_updates,
            trained_decisions,
            python_timing,
            transport_ns,
            wait_ns,
        })
    }

    /// 异步提交训练批次（流水线并行）：写入共享内存并异步发起训练，不等待完成。
    ///
    /// 调用后需通过 `sync_weights_if_ready` 周期性同步权重。
    pub fn submit_async(
        &mut self,
        batch: &Batch,
        objective: &crate::ppo::BatchObjective,
        options: SubmitOptions,
    ) -> Result<(), TrainerError> {
        if batch.candidates.len() != batch.len()
            || batch.actions.len() != batch.len()
            || batch.logps.len() != batch.len()
            || batch.values.len() != batch.len()
            || batch.dones.len() != batch.len()
        {
            return Err(TrainerError::Protocol("批次的决策列长度不一致".to_string()));
        }

        let mut offset = 0usize;
        while offset < batch.len() {
            // 三缓冲只有在旧槽位已被消费后才能复用；先等在途降到 2 再写。
            self.wait_for_slot_capacity()?;
            let end = (offset + self.layout.n_cap).min(batch.len());
            let (n_decisions, n_candidates) = self.write_chunk(batch, objective, offset, end)?;
            self.buffer.flush()?;
            let round = u32::try_from(self.round)
                .map_err(|_| TrainerError::Protocol(format!("训练轮次 {} 超出 u32", self.round)))?;
            self.worker.submit_async(TrainRequest {
                round: u64::from(round),
                slot: (self.round % 3) as u8,
                n_decisions,
                n_candidates,
                checkpoint_every: options.checkpoint_every,
                lr: options.lr,
                entropy: options.entropy,
                sample_temperature: options.sample_temperature,
                stats: options.stats,
                episodes_done: options.episodes_done,
                timing: options.timing,
            })?;
            self.round += 1;
            offset = end;
        }
        Ok(())
    }

    /// 同步权重（非阻塞）：检查是否有训练完成，若有则加载新权重。
    ///
    /// 返回 `Ok(Some(result))` 表示有训练完成并已更新权重；`Ok(None)` 表示无更新。
    pub fn sync_weights_if_ready(&mut self) -> Result<Option<RoundResult>, TrainerError> {
        if let Some(result) = self.worker.poll_completion()? {
            self.weights = self.worker.weights()?;
            self.optimizer_step = result
                .metrics
                .get("optimizer_step")
                .and_then(serde_json::Value::as_f64)
                .map_or(self.optimizer_step, |v| v.max(0.0) as u64);
            Ok(Some(result))
        } else {
            Ok(None)
        }
    }

    /// 阻塞等待所有待处理训练完成并同步权重。
    pub fn drain_pending(&mut self) -> Result<Vec<RoundResult>, TrainerError> {
        let mut results = std::mem::take(&mut self.completed);
        results.extend(self.worker.drain_pending()?);
        if !results.is_empty() {
            self.weights = self.worker.weights()?;
            if let Some(last) = results.last() {
                self.optimizer_step = last
                    .metrics
                    .get("optimizer_step")
                    .and_then(serde_json::Value::as_f64)
                    .map_or(self.optimizer_step, |v| v.max(0.0) as u64);
            }
        }
        Ok(results)
    }

    /// 三缓冲最多容纳 3 轮：写 `round` 的槽位前，`round - 3` 必须已被消费，
    /// 因此在途请求达到 3 轮时先收一个 `done`。
    fn wait_for_slot_capacity(&mut self) -> Result<(), TrainerError> {
        while self.worker.pending_count() >= 3 {
            if let Some(result) = self.worker.poll_completion()? {
                self.completed.push(result);
            } else {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        Ok(())
    }

    fn write_chunk(
        &mut self,
        batch: &Batch,
        objective: &crate::ppo::BatchObjective,
        start: usize,
        end: usize,
    ) -> Result<(usize, usize), TrainerError> {
        let mut writer = BatchWriter::new(self.buffer.slot(self.round), self.layout);
        writer
            .set_round(u32::try_from(self.round).map_err(|_| {
                TrainerError::Protocol(format!("训练轮次 {} 超出 u32", self.round))
            })?);
        for index in start..end {
            let action = i32::try_from(batch.actions[index]).map_err(|_| {
                TrainerError::Protocol(format!(
                    "第 {index} 条决策的动作下标 {} 超出 i32",
                    batch.actions[index]
                ))
            })?;
            writer.try_push(
                &batch.obs[index].to_vec(),
                &batch.candidates[index],
                action,
                batch.logps[index],
                batch.values[index],
                objective.advantages[index],
                objective.returns[index],
                batch.dones[index],
            )?;
        }
        let view = writer.finish();
        Ok((view.n_decisions, view.n_candidates))
    }

    /// 停止 worker；`Drop` 也会兜底调用，这里显式调用以便上报错误。
    pub fn shutdown(&mut self) -> Result<(), TrainerError> {
        Ok(self.worker.shutdown()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use ai_core::{ACTION_FEATURE_DIM, ActionFeatures, OBS_DIM, Observation};
    use ai_model::ModelConfig;

    use crate::batch::BatchWriter;
    use crate::ppo::BatchObjective;
    use crate::weights_init::seeded_weights;

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir()
                .join(format!("ai-train-trainer-{}-{counter}", std::process::id()));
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

    fn test_hello() -> Hello {
        Hello {
            hidden: 16,
            layers: 1,
            card_emb: 8,
            catalog_hash: "test-catalog".to_string(),
            n_cap: 600,
            m_cap: 2,
            card_count: 4,
            hero_count: 2,
            skill_count: 2,
            epochs: Some(1),
            ..Hello::default()
        }
    }

    fn model_config() -> ModelConfig {
        ModelConfig {
            obs_dim: OBS_DIM,
            card_emb: 8,
            hidden: 16,
            layers: 1,
        }
    }

    fn init_weights(hello: &Hello) -> Weights {
        seeded_weights(
            &model_config(),
            hello.card_count,
            hello.hero_count,
            hello.skill_count,
            0,
        )
    }

    fn candidate() -> ActionFeatures {
        ActionFeatures {
            kind: 0,
            card: 0,
            target_card: -1,
            skill: 0,
            hero: 0,
            values: [0.0; ACTION_FEATURE_DIM],
        }
    }

    fn wide_candidate(seed: i32) -> ActionFeatures {
        ActionFeatures {
            kind: u8::try_from(seed).expect("kind 非负"),
            card: seed,
            target_card: -1,
            skill: seed + 100,
            hero: seed + 200,
            values: [seed as f32; ACTION_FEATURE_DIM],
        }
    }

    fn batch(decisions: usize) -> Batch {
        Batch {
            obs: vec![Observation::default(); decisions],
            actions: vec![0; decisions],
            masks: vec![vec![true; 2]; decisions],
            logps: vec![0.0; decisions],
            values: vec![0.0; decisions],
            rewards: vec![0.0; decisions],
            dones: vec![false; decisions],
            candidates: vec![vec![candidate(); 2]; decisions],
            objective: Some(BatchObjective {
                advantages: vec![0.0; decisions],
                returns: vec![0.0; decisions],
            }),
        }
    }

    /// 生产布局必须与 Python reader 对拍：改容量时同步更新这个钉住值。
    #[test]
    fn production_layout_size_is_pinned() {
        // 单槽字节数按列宽公式重算：
        // header 32
        // + obs 4500·567·4 = 10_206_000
        // + features 4500·256·42·4 = 193_536_000
        // + logps/values/advantages/returns 4·4500·4 = 72_000
        // + cards/heroes/skills/targets/kinds 5·4500·256·4 = 23_040_000
        // + offsets (4500+1)·4 = 18_004
        // + actions 4500·4 = 18_000
        // + masks 4500·256 = 1_152_000
        // = 228_042_036；已是 4 的倍数，无尾部 padding。
        let layout = production_layout();
        assert_eq!(layout.n_cap, 4500);
        assert_eq!(layout.m_cap, 256);
        assert_eq!(
            layout.byte_len(),
            228_042_036,
            "单槽字节数变化需同步 Python"
        );
        assert_eq!(3 * layout.byte_len(), 684_126_108, "三缓冲总字节数");
    }

    /// `byte_len()` 必须与 `batch.rs` 的列宽公式一致（防止容量与列序漂移）。
    #[test]
    fn production_layout_matches_column_formula() {
        let layout = production_layout();
        assert_eq!(layout.n_cap, 4500);
        assert_eq!(layout.m_cap, 256);
        let n = layout.n_cap;
        let m = layout.m_cap;
        let summed = crate::batch::HEADER_LEN
            + 4 * (n * layout.obs_dim)
            + 4 * (n * m * layout.feature_dim)
            + 4 * (4 * n)
            + 4 * (5 * n * m)
            + 4 * (n + 1)
            + 4 * n
            + n * m;
        let expected = (summed + 3) & !3;
        assert_eq!(layout.byte_len(), expected);
    }

    /// 教师演示 18829 条决策实测每决策候选上限 122；256 容量必须能原样写入读回。
    #[test]
    fn wide_decision_with_122_candidates_round_trips() {
        let layout = Layout::production(1, production_layout().m_cap);
        let mut buf = vec![0u8; layout.byte_len()];
        let mut writer = BatchWriter::new(&mut buf, layout);
        let candidates: Vec<ActionFeatures> = (0..122).map(wide_candidate).collect();
        writer.push(
            &vec![0.25f32; layout.obs_dim],
            &candidates,
            121,
            -0.5,
            0.75,
            0.1,
            0.9,
            false,
        );
        let view = writer.finish();
        assert_eq!(view.n_decisions, 1);
        assert_eq!(view.n_candidates, 122);
        assert_eq!(view.offsets(), [0, 122]);
        assert_eq!(view.feature(0, 0), candidates[0].values.to_vec());
        assert_eq!(view.feature(0, 121), candidates[121].values.to_vec());
        assert_eq!(view.card(0, 121), 121);
        assert_eq!(view.skill(0, 121), 221);
        assert_eq!(view.kind(0, 121), 121);
        assert_eq!(view.mask(0, 121), 1);
        assert_eq!(view.mask(0, 122), 0);
    }

    /// 已有检查点但未传 `--resume`：必须报错，不能静默把新初始权重丢掉。
    #[test]
    fn start_rejects_existing_checkpoint_without_resume() {
        let dir = TempDir::new();
        fs::write(dir.path().join(CHECKPOINT_FILE), b"stub").expect("写检查点占位");
        let hello = test_hello();
        let layout = hello.layout();
        let error = Trainer::start(
            Path::new("/nonexistent/python"),
            dir.path(),
            &hello,
            &init_weights(&hello),
            layout,
            false,
        )
        .expect_err("已有检查点且未续训必须报错");
        let message = error.to_string();
        assert!(
            message.contains("--resume"),
            "报错要提示 --resume：{message}"
        );
        assert!(
            message.contains(CHECKPOINT_FILE),
            "报错要指出检查点：{message}"
        );
    }

    /// 传了 `--resume` 但没有检查点：明确报错，不能悄悄从新权重开始。
    #[test]
    fn start_requires_checkpoint_when_resume_requested() {
        let dir = TempDir::new();
        let hello = test_hello();
        let layout = hello.layout();
        let error = Trainer::start(
            Path::new("/nonexistent/python"),
            dir.path(),
            &hello,
            &init_weights(&hello),
            layout,
            true,
        )
        .expect_err("--resume 无检查点必须报错");
        let message = error.to_string();
        assert!(message.contains("--resume"), "{message}");
        assert!(message.contains(CHECKPOINT_FILE), "{message}");
    }

    /// 端到端测试需要带 MLX 的训练环境；缺失时明确失败，不静默跳过。
    fn real_python() -> PathBuf {
        let path = crate::bridge::python_interpreter();
        assert!(
            path.is_file(),
            "端到端测试需要 {}；先运行 make ai-python-setup（或设置 AI_TRAIN_PYTHON）",
            path.display()
        );
        path
    }

    /// 被 worker 跳过的块不推进优化器步数、不参与指标平均，也不计梯度决策数。
    #[test]
    fn skipped_round_does_not_advance_optimizer_step() {
        let python = real_python();
        let dir = TempDir::new();
        let run_dir = dir.path().join("run");
        let hello = test_hello();
        let layout = hello.layout();
        let mut trainer = Trainer::start(
            &python,
            &run_dir,
            &hello,
            &init_weights(&hello),
            layout,
            false,
        )
        .expect("启动训练 worker");
        assert_eq!(trainer.optimizer_step(), 0);

        // 2 < min_update_decisions(512)：worker 跳过，不碰模型与优化器。
        let skipped = trainer
            .submit(&batch(2), SubmitOptions::default())
            .expect("提交跳过批次");
        assert!(skipped.skipped);
        assert_eq!(skipped.updates, 0);
        assert_eq!(skipped.skipped_updates, 1);
        assert_eq!(skipped.trained_decisions, 0);
        assert_eq!(skipped.optimizer_step, 0);
        assert_eq!(skipped.metrics, Metrics::default());
        assert_eq!(trainer.optimizer_step(), 0);
        assert_eq!(trainer.round(), 1, "跳过块仍消耗一个 worker 轮次");

        let trained = trainer
            .submit(&batch(512), SubmitOptions::default())
            .expect("提交足量批次");
        assert!(!trained.skipped);
        assert_eq!(trained.updates, 1);
        assert_eq!(trained.skipped_updates, 0);
        assert_eq!(trained.trained_decisions, 512);
        assert!(trained.optimizer_step >= 1);
        assert_eq!(trainer.optimizer_step(), trained.optimizer_step);

        trainer.shutdown().expect("停止 worker");
    }

    /// 三缓冲只允许两个在途批次：写新槽位前必须等最老轮次完成，
    /// 否则 `round % 3` 会覆盖 worker 尚未读取的槽位。
    #[test]
    fn submit_async_keeps_pending_within_three_slots() {
        let python = real_python();
        let dir = TempDir::new();
        let run_dir = dir.path().join("run");
        let hello = test_hello();
        let layout = hello.layout();
        let mut trainer = Trainer::start(
            &python,
            &run_dir,
            &hello,
            &init_weights(&hello),
            layout,
            false,
        )
        .expect("启动训练 worker");
        let sample = batch(600);
        let objective = sample.objective.clone().expect("测试批次带 objective");
        for index in 0..5 {
            trainer
                .submit_async(&sample, &objective, SubmitOptions::default())
                .expect("异步提交");
            assert!(
                trainer.worker.pending_count() <= 3,
                "第 {index} 次提交后在途 {} 轮，超过三缓冲上限",
                trainer.worker.pending_count()
            );
        }
        trainer.drain_pending().expect("等待剩余训练");
        trainer.shutdown().expect("停止 worker");
    }

    /// 检查点保存的是累计优化器步数；续训必须把它交给全局退火分母。
    ///
    /// 用相同计划（本次会话再走与上次相同的步数）续训时，首个更新的进度应是
    /// `start / (start + 本次计划)`，与不中断训练在同一全局 step 上一致；只按
    /// 本次计划归一则会直接到 1.0。
    #[test]
    fn resume_restores_optimizer_step_for_global_annealing() {
        let python = real_python();
        let dir = TempDir::new();
        let run_dir = dir.path().join("run");
        let hello = test_hello();
        let layout = hello.layout();
        let mut first = Trainer::start(
            &python,
            &run_dir,
            &hello,
            &init_weights(&hello),
            layout,
            false,
        )
        .expect("启动训练 worker");
        let options = SubmitOptions {
            // 从第二轮起落检查点（round 0 是首轮，不写），模拟「训练到一半 →
            // 保存 → 续训」。
            checkpoint_every: Some(1),
            ..SubmitOptions::default()
        };
        let first_round = first.submit(&batch(512), options).expect("提交首批");
        assert!(
            !run_dir.join(CHECKPOINT_FILE).is_file(),
            "round 0 不写检查点"
        );
        let outcome = first.submit(&batch(512), options).expect("提交第二批");
        let saved_step = first.optimizer_step();
        assert_eq!(saved_step, outcome.optimizer_step);
        assert_eq!(
            saved_step,
            first_round.optimizer_step + 1,
            "两轮各推进一次优化器"
        );
        assert!(saved_step > 0, "首批必须真正推进优化器");
        first.shutdown().expect("停止 worker");
        assert!(run_dir.join(CHECKPOINT_FILE).is_file(), "检查点应已落盘");

        let mut resumed = Trainer::start(
            &python,
            &run_dir,
            &hello,
            &init_weights(&hello),
            layout,
            true,
        )
        .expect("从检查点续训");
        assert_eq!(
            resumed.optimizer_step(),
            saved_step,
            "续训必须恢复累计优化器步数，而不是从 0 开始"
        );

        // 本次会话计划与上次相同（各 saved_step 步）；全局分母含起点步数。
        let total = crate::ppo::total_planned_optimizer_steps(saved_step, saved_step);
        let progress = crate::ppo::annealing_progress(resumed.optimizer_step(), total);
        assert!(
            (progress - 0.5).abs() < 1e-6,
            "相同计划续训时首个更新应处于全局进度一半，实际 {progress}"
        );
        assert_eq!(
            crate::ppo::annealing_progress(saved_step, saved_step),
            1.0,
            "起点步数被置 0 时分母只剩余本次计划，进度到终点"
        );
        resumed.shutdown().expect("停止 worker");
    }

    /// 续训握手回报检查点 metadata 的局数：旧检查点没有该键时为 `None`，
    /// 新检查点写入后能原样读回，供上层把进度对齐到检查点。
    #[test]
    fn resume_reports_episodes_done_recorded_in_checkpoint() {
        let python = real_python();
        let dir = TempDir::new();
        let run_dir = dir.path().join("run");
        let hello = test_hello();
        let layout = hello.layout();
        let checkpoint_options = SubmitOptions {
            checkpoint_every: Some(1),
            episodes_done: Some(1552),
            ..SubmitOptions::default()
        };
        let mut first = Trainer::start(
            &python,
            &run_dir,
            &hello,
            &init_weights(&hello),
            layout,
            false,
        )
        .expect("启动训练 worker");
        assert_eq!(
            first.checkpoint_episodes(),
            None,
            "新训练没有检查点，局数为 None"
        );
        first
            .submit(&batch(512), SubmitOptions::default())
            .expect("首批");
        first
            .submit(
                &batch(512),
                SubmitOptions {
                    episodes_done: None,
                    ..checkpoint_options
                },
            )
            .expect("第二批");
        first.shutdown().expect("停止 worker");

        let mut resumed = Trainer::start(
            &python,
            &run_dir,
            &hello,
            &init_weights(&hello),
            layout,
            true,
        )
        .expect("从旧检查点续训");
        assert_eq!(
            resumed.checkpoint_episodes(),
            None,
            "旧检查点没有 episodes_done，应回报 None"
        );

        resumed
            .submit(&batch(512), SubmitOptions::default())
            .expect("续训首批");
        resumed
            .submit(&batch(512), checkpoint_options)
            .expect("续训第二批");
        resumed.shutdown().expect("停止 worker");

        let mut again = Trainer::start(
            &python,
            &run_dir,
            &hello,
            &init_weights(&hello),
            layout,
            true,
        )
        .expect("从新检查点续训");
        assert_eq!(
            again.checkpoint_episodes(),
            Some(1552),
            "握手必须回报检查点写入的已完成局数"
        );
        again.shutdown().expect("停止 worker");
    }

    /// `submit_wait` 覆盖 Python 更新等待，`submit_transport` 只含写块与刷盘。
    ///
    /// 把 wait 误归到 transport 时，`transport_ns < python_ns` 会失败；这条测试
    /// 就是防止 `submit` 行再次退化成不可归因的墙钟总量。
    #[test]
    fn submit_timing_keeps_python_wait_out_of_transport() {
        let python = real_python();
        let dir = TempDir::new();
        let run_dir = dir.path().join("run");
        let hello = test_hello();
        let layout = hello.layout();
        let mut trainer = Trainer::start(
            &python,
            &run_dir,
            &hello,
            &init_weights(&hello),
            layout,
            false,
        )
        .expect("启动训练 worker");

        let outcome = trainer
            .submit(
                &batch(600),
                SubmitOptions {
                    timing: true,
                    ..SubmitOptions::default()
                },
            )
            .expect("提交计时批次");
        let timing = outcome.python_timing.expect("计时应返回 Python 三段");
        let python_ns =
            ((timing.forward_us + timing.backward_us + timing.optimizer_us) * 1000.0) as u64;
        assert!(python_ns > 0, "构造批次应产生真实 Python 耗时");
        assert!(
            outcome.wait_ns >= python_ns,
            "wait {} 应覆盖 Python {}",
            outcome.wait_ns,
            python_ns
        );
        assert!(
            outcome.transport_ns < python_ns,
            "transport {} 不应包含 Python 等待 {}",
            outcome.transport_ns,
            python_ns
        );

        trainer.shutdown().expect("停止 worker");
    }
}
