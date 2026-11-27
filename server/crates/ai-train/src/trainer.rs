//! 训练编排：把一轮采样批次写进共享内存、提交给 Python/MLX worker、读回权重。
//!
//! Rust 只负责采样、优势计算与进程编排；参数更新、优化器状态与检查点都在
//! Python worker 里。每轮提交严格递增，批次超过单槽容量时按决策数切块，
//! 每块是一轮独立提交（各自一次优化器批量）。
//!
//! 权重刷新约定：每次提交成功都从 `run_dir/weights.safetensors` 重新读取，
//! 后续采样一定使用 Python 刚写完的策略，而不是 Rust 侧过期的副本。

use std::path::{Path, PathBuf};

use ai_model::{ModelError, Weights};

use crate::batch::{BatchError, BatchWriter, Layout};
use crate::bridge::{BATCH_FILE, BridgeError, DoubleBuffer, Hello, TrainRequest, Worker};
use crate::ppo::{Batch, Metrics};

/// 单槽决策容量。
///
/// 生产批次的决策数随对局长度波动，按 4500 切块；C2 一轮八局约 1.6 万条，
/// 会切成四块提交。
pub const BATCH_DECISIONS: usize = 4500;

/// 单槽每决策候选容量。
///
/// 实测训练候选上限 73（预算 2 次站位 + 结果棋盘去重，12 局 20748 条决策），
/// 原始上限 77；96 留出余量。超出时 [`Trainer::submit`] 直接报错，不静默截断。
pub const BATCH_CANDIDATES: usize = 96;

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
}

/// 一次 [`Trainer::submit`] 的汇总结果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubmitOutcome {
    /// 各块指标的平均值；跳过路径的 `null` 按 0 计。
    pub metrics: Metrics,
    /// 任一块被 worker 跳过（决策数不足或梯度非有限）。
    pub skipped: bool,
    /// worker 报告的优化器更新次数（最后一块之后）。
    pub optimizer_step: u64,
    /// 实际提交的块数。
    pub updates: usize,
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
#[derive(Debug)]
pub struct Trainer {
    worker: Worker,
    buffer: DoubleBuffer,
    layout: Layout,
    weights: Weights,
    run_dir: PathBuf,
    round: u64,
}

impl Trainer {
    /// 写初始权重、创建双缓冲并启动 worker，随后读取 worker 的当前权重。
    ///
    /// worker 若发现 `run_dir/checkpoint.safetensors` 会优先续训，此时
    /// `init` 只是首次启动的起点；返回的权重始终以 worker 为准。
    pub fn start(
        python: &Path,
        run_dir: &Path,
        hello: &Hello,
        init: &Weights,
        layout: Layout,
    ) -> Result<Self, TrainerError> {
        hello.validate(&layout)?;
        std::fs::create_dir_all(run_dir)?;
        init.save(&run_dir.join(INIT_FILE))?;
        let buffer = DoubleBuffer::create(run_dir.join(BATCH_FILE), layout)?;
        let worker = Worker::spawn(python, run_dir, hello, &layout)?;
        let weights = worker.weights()?;
        Ok(Self {
            worker,
            buffer,
            layout,
            weights,
            run_dir: run_dir.to_path_buf(),
            round: 0,
        })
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
        let mut skipped = false;
        let mut metrics = Metrics::default();
        let mut optimizer_step = 0u64;
        while offset < batch.len() {
            let end = (offset + self.layout.n_cap).min(batch.len());
            let (n_decisions, n_candidates) = self.write_chunk(batch, objective, offset, end)?;
            self.buffer.flush()?;
            let round = u32::try_from(self.round)
                .map_err(|_| TrainerError::Protocol(format!("训练轮次 {} 超出 u32", self.round)))?;
            let result = self.worker.submit(TrainRequest {
                round: u64::from(round),
                slot: (self.round % 2) as u8,
                n_decisions,
                n_candidates,
                checkpoint_every: options.checkpoint_every,
                lr: options.lr,
                entropy: options.entropy,
            })?;
            let step = Metrics::from_json(&result.metrics);
            metrics.policy_loss += step.policy_loss;
            metrics.value_loss += step.value_loss;
            metrics.entropy += step.entropy;
            metrics.clip_fraction += step.clip_fraction;
            skipped |= result.metrics["skipped"].as_bool().unwrap_or(false);
            optimizer_step = result
                .metrics
                .get("optimizer_step")
                .and_then(serde_json::Value::as_f64)
                .map_or(optimizer_step, |value| value.max(0.0) as u64);
            self.weights = self.worker.weights()?;
            self.round += 1;
            updates += 1;
            offset = end;
        }
        if updates > 1 {
            let count = updates as f32;
            metrics.policy_loss /= count;
            metrics.value_loss /= count;
            metrics.entropy /= count;
            metrics.clip_fraction /= count;
        }
        Ok(SubmitOutcome {
            metrics,
            skipped,
            optimizer_step,
            updates,
        })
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
