//! 八人完整对局训练：8 人完整对局 + 联盟自博弈，并按 `recruit_mix` 每批选择环境
//! （整批同一环境，单座位构筑局与完整对局不再逐局混编）。
//!
//! 演员从单座位构筑权重初始化，critic 的价值头从棋盘估值权重初始化；每局有 N 个 `current`
//! 座位按局轮换、各用一个势函数，其余座位由联盟抽对手（当前策略 / 快照 / 锚点 / 随机）。采样打分走
//! `ai_model::forward`，优势按局算好后由 Python/MLX worker 更新参数。

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use ai_core::{Action, ActionFeatures, CardIndex, Observation};
use ai_model::{ModelConfig, Weights, forward};
use rule_engine::candidates::allocate_candidates;
use rule_engine::data::Catalog;
use rule_engine::error::EngineError;
use rule_engine::playstyles;
use rule_engine::state::{GameState, MinionInstance, Seat};

use crate::board_pairs::BoardSample;
use crate::bridge::{Hello, RoundResult, UpdateStats};
use crate::build_guide::BuildGuide;
use crate::candidates::{CandidateFilter, select_filter};
use crate::env::{PLAYER_COUNT, placement_reward};
use crate::env_full::FullEnv;
use crate::env_recruit::{LEARNING_SEAT, RecruitEnv, RewardMode};
use crate::eval::DECISIONS_PER_TURN;
use crate::game_detail::{GameDetail, GameTracker, SeatEconomy, SeatRole, build_detail};
use crate::league::{League, PolicyId};
use crate::ppo::{
    Batch, BatchObjective, Metrics, Objective, PpoConfig, annealed_entropy, annealing_progress,
    cosine_lr, gae_objective, grpo_advantages, log_prob, masked_probs, monte_carlo_returns,
    sample_action, scaled_logits,
};
use crate::random_policy::RandomPolicy;
use crate::rearrange::{RearrangeGate, board_key, keep_flags, resulting_key};
use crate::seat_strategy::{SeatStrategy, SeatStrategyConfig, pool_rng};
use crate::shaping::{Shaping, ShapingKind, ShapingSet};
use crate::timing::{Segment, Segments, elapsed_ns, percentile_pair};
use crate::trainer::{PythonTiming, SubmitOptions, Trainer, TrainerError, production_layout};
use crate::weights_init::seeded_weights;

/// 单局最多推进的决策数；正常对局远小于这个上限，超过视为异常并截断。
const EPISODE_GUARD: usize = 200_000;

/// 学习者每个非 `End` 决策扣掉的时间成本。
pub const STEP_COST: f32 = 0.0005;

/// 学习者一步的奖励：名次奖励与塑形照旧，非 `End` 决策再扣一点时间成本。
///
/// 站位、刷新、冻结都是零成本且可逆的动作。没有时间成本时策略会在一个回合里反复
/// 挪位置直到 `DECISIONS_PER_TURN` 上限——实测八人完整对局每回合 40 次决策里八成是
/// `Rearrange`，训练数据被无效动作淹没。正常回合十几次决策、打转回合四十次，一局
/// 下来差约 0.2 回报，约等于一到两个名次档；成本小到不会改变「买牌优于不买」这类
/// 真实偏好。
pub fn decision_reward(terminal_reward: f32, is_end: bool) -> f32 {
    if is_end {
        terminal_reward
    } else {
        terminal_reward - STEP_COST
    }
}

/// 一局从哪个环境采样。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvMix {
    /// 单座位构筑局。
    Recruit,
    /// 八人完整对局。
    FullGame,
}

/// 按 `recruit_mix` 交替选择环境的确定性配比器，每批调用一次。
///
/// 用累加器而不是每次独立掷骰：任意前缀内的单座位构筑批次数都贴着配置值，
/// 训练中不会出现连续多个批次全是八人完整对局的偏斜。整批共用同一环境，
/// 单座位构筑批才能靠整批局数达到 `min_update_decisions`。
pub struct MixSampler {
    ratio: f32,
    acc: f32,
}

impl MixSampler {
    pub fn new(ratio: f32) -> Self {
        Self {
            ratio: ratio.clamp(0.0, 1.0),
            acc: 0.0,
        }
    }

    pub fn pick(&mut self) -> EnvMix {
        self.acc += self.ratio;
        if self.acc >= 1.0 {
            self.acc -= 1.0;
            EnvMix::Recruit
        } else {
            EnvMix::FullGame
        }
    }
}

/// 八人完整对局训练配置。
#[derive(Debug, Clone)]
pub struct FullGameConfig {
    /// 单座位构筑局在总对局中的占比。
    pub recruit_mix: f32,
    /// 联盟保留的快照数。
    pub league_size: usize,
    /// 每多少**局**加一份联盟快照；0 表示自动按总局数四等分。
    ///
    /// 旧实现按更新次数记账，短链（如 200 局只有 9 次更新）永远命中不了 20 次
    /// 的间隔，导致没有中途快照可选。按局数记账后，短链也能留下 3–4 份快照。
    pub snapshot_every: usize,
    /// 检查点根目录；`None` 表示不落盘。
    pub checkpoint_dir: Option<PathBuf>,
    /// 并行采样线程数；0 表示按可用 CPU 核数自动取。
    pub sample_threads: usize,
    /// 每多少**局**写一份检查点；0 表示跟随 `snapshot_every`。
    ///
    /// 只存权重（`<dir>/<局数进度>/deploy.safetensors`），不存优化器状态：崩了以后
    /// 可以从最近检查点接着评测或继续训练，但不是一个逐位可复现的续训点。
    pub checkpoint_every: usize,
    /// 对局种子池；按对局序号循环取用。
    pub seeds: Range<u64>,
    /// 单局最多推进的决策数；超过视为截断，该局不计入名次与回报。
    pub max_steps_per_episode: usize,
    /// 训练采样时每座位每回合允许的站位次数，见 `ai_core::MAX_REARRANGE_PER_TURN`。
    pub max_rearrange: usize,
    /// 是否剪掉「棋盘未满时的卖牌」候选；默认关闭，开启后只影响候选集合。
    pub candidate_prune: bool,
    /// 是否按「结果棋盘行为键」去重站位候选；默认开启。
    ///
    /// 只影响站位候选的保留与丢弃：非站位原样保留，关闭时轨迹与改动前逐位一致。
    pub rearrange_dedupe: bool,
    /// 是否置零 R1–R6 扩展观测/候选特征（消融实验）；默认关闭。
    ///
    /// 只作用于喂给网络的观测与候选特征；消融不改变基础名次奖励，
    /// 网络输入、`LearnedShaping` 与单座位构筑价值奖励读消融观测，`RuleShaping` 读未消融观测。
    pub ablate_features: bool,
    /// 学习率余弦退火的下限倍率：最后一个更新降到 `lr * lr_floor`。
    pub lr_floor: f32,
    /// 熵系数的终点：最后一个更新降到该值（默认 0，即不再探索）。
    pub entropy_final: f32,
    /// 训练采样温度：按 `softmax(logits / temperature)` 采样。
    ///
    /// 1.0 是默认（不缩放）。小于 1 让采样更集中，但 200 局对照显示它会把
    /// 训练分布也推向「每回合结束」的退化模式（评测优势 −2.29 → −3.51），
    /// 因此只作为实验开关，不默认启用。采样、log-prob 与 worker 的
    /// `logp_new` 用同一温度，重要性采样不变。
    pub sample_temperature: f32,
    pub episodes: usize,
    pub batch_episodes: usize,
    pub model: ModelConfig,
    pub ppo: PpoConfig,
    pub seed: u64,
    /// 是否从 `run_dir/checkpoint.safetensors` 续训；默认关闭，已有检查点时报错。
    /// 续训只补 `run/progress.json` 记录的剩余局数；没有进度记录时报错。
    pub resume: bool,
    /// 按座位的势函数列表：列表长度即默认 `current` 座位数，每个座位各用一个。
    ///
    /// 内置默认三项（增强规则型 / 规则型 / 学习型）；单值写法等价于只有一个 `current` 座位。
    pub shaping: Vec<ShapingKind>,
    /// 分段计时日志；`Some` 时打开 R28 计时并把每轮 p50/p95 追加到该文件。
    /// 只有 `profile` 子命令设置，正式训练保持 `None`。
    pub timing_log: Option<PathBuf>,
    /// 达到该更新次数后提前停止；`None` 表示跑完 `episodes`。
    pub max_updates: Option<usize>,
    /// worker 自己的检查点频率（`run_dir/checkpoint.safetensors`）；`None` 表示用
    /// Python 默认。`profile` 只关心计时，不该在运行目录留下检查点，因此设为
    /// `usize::MAX` 关闭；这不是正式训练的续训开关。
    pub worker_checkpoint_every: Option<usize>,
    /// 联赛里固定放几个启发式对手座位（从非学习者座位里取编号最大的几个）。
    ///
    /// 默认 1：至少保留一个外部固定锚点，防止自博弈策略族没有参照地一起漂移；
    /// 设 0 可关闭，全部座位按联盟抽样。这些座位不消耗联盟随机流，也不进 PFSP 池。
    /// `seat_strategies` 显式配置过的座位不占用这个计数。
    pub heuristic_seats: usize,
    /// 按座位覆盖对手策略；未配置的座位沿用 `heuristic_seats` + 联盟 PFSP 的默认安排。
    pub seat_strategies: SeatStrategyConfig,
    /// KL 正则参考策略权重路径；`kl_coef > 0` 时必填。
    pub reference_weights: Option<PathBuf>,
    /// 相对参考策略的经济动作类别下限惩罚系数；`0` 表示关闭。
    pub kl_coef: f32,
    /// 构筑指引 JSON 路径；`shaping` 含 `guide` 时必填。
    pub build_guide: Option<PathBuf>,
    /// 逐局明细输出路径；`Some` 时主线程按局序追加 `train-games.jsonl`。
    pub detail_out: Option<PathBuf>,
    /// 写入逐局明细的 run 标识。
    pub detail_run_id: String,
}

impl Default for FullGameConfig {
    fn default() -> Self {
        Self {
            recruit_mix: 0.3,
            league_size: 32,
            snapshot_every: 0,
            checkpoint_dir: None,
            checkpoint_every: 0,
            seeds: 0..100_000,
            max_steps_per_episode: EPISODE_GUARD,
            max_rearrange: ai_core::MAX_REARRANGE_PER_TURN,
            candidate_prune: false,
            rearrange_dedupe: true,
            ablate_features: false,
            lr_floor: 0.1,
            entropy_final: 0.0,
            sample_temperature: 1.0,
            episodes: 1000,
            batch_episodes: 8,
            model: ModelConfig {
                obs_dim: ai_core::OBS_DIM,
                card_emb: 32,
                hidden: 512,
                layers: 4,
            },
            ppo: PpoConfig::default(),
            seed: 0,
            sample_threads: 0,
            resume: false,
            shaping: ShapingKind::DEFAULT_SEAT_SHAPINGS.to_vec(),
            timing_log: None,
            max_updates: None,
            worker_checkpoint_every: None,
            heuristic_seats: 1,
            seat_strategies: SeatStrategyConfig::default(),
            reference_weights: None,
            kl_coef: 0.0,
            build_guide: None,
            detail_out: None,
            detail_run_id: String::new(),
        }
    }
}

impl FullGameConfig {
    /// 联盟快照间隔（局）；`snapshot_every=0` 时按总局数四等分，至少 1 局。
    pub fn snapshot_stride(&self) -> usize {
        if self.snapshot_every > 0 {
            self.snapshot_every
        } else {
            (self.episodes / 4).max(1)
        }
    }

    /// 检查点间隔（局）；`checkpoint_every=0` 时跟随快照间隔。
    pub fn checkpoint_stride(&self) -> usize {
        if self.checkpoint_every > 0 {
            self.checkpoint_every
        } else {
            self.snapshot_stride()
        }
    }
}

/// 汇总一个同步窗口内的真实更新；跳过结果（数值为 null、`skipped=true`）不计入平均。
///
/// worker 跳过更新时把四项数值写成 `null`；旧实现把它们当 0 计入分母，控制台熵与
/// 价值损失因此被稀释。`decisions` 只累计真实更新训练到的决策数。
fn average_trained(results: &[RoundResult]) -> Option<Metrics> {
    let trained: Vec<Metrics> = results
        .iter()
        .map(|result| Metrics::from_json(&result.metrics))
        .filter(|metrics| !metrics.skipped)
        .collect();
    if trained.is_empty() {
        return None;
    }
    let count = trained.len() as f32;
    Some(Metrics {
        policy_loss: trained.iter().map(|m| m.policy_loss).sum::<f32>() / count,
        value_loss: trained.iter().map(|m| m.value_loss).sum::<f32>() / count,
        entropy: trained.iter().map(|m| m.entropy).sum::<f32>() / count,
        clip_fraction: trained.iter().map(|m| m.clip_fraction).sum::<f32>() / count,
        skipped: false,
        decisions: trained.iter().map(|m| m.decisions).sum(),
    })
}

/// 训练产物。
#[derive(Debug)]
pub struct FullGameOutput {
    pub weights: Weights,
    pub episodes: usize,
    /// 实际完成的更新轮数（至少有一个提交产生了梯度更新）；跳过轮不计。
    /// `max_updates` 是上限，不保证达到：局数预算先耗尽时会在下面报错。
    pub updates: usize,
    /// 实际进过梯度更新的决策数；远小于「局数 × 决策数」说明批次在丢样本。
    pub transitions: usize,
    pub mean_placement: f32,
    pub mean_return: f32,
    pub snapshots: usize,
    /// 被步数上限截断、未跑完的对局数；这些局不计入 `mean_placement` 与 `mean_return`。
    pub truncated_episodes: usize,
    pub last_metrics: Metrics,
    /// R28 计时汇总；未开启计时时为 `None`。
    pub timing: Option<TimingReport>,
    /// 座位策略与势函数的覆盖统计。
    pub coverage: Coverage,
}

/// 一次 profile 运行累计的 Rust 五段与 Python 三段计时。
#[derive(Debug, Clone, Default)]
pub struct TimingReport {
    pub rust: Segments,
    pub python_forward_us: Vec<u64>,
    pub python_backward_us: Vec<u64>,
    pub python_optimizer_us: Vec<u64>,
}

/// 一轮内各次 worker 提交的 Python 三段耗时；按提交保留样本，不预先求和。
#[derive(Debug, Clone, Default)]
struct PythonRound {
    forward_us: Vec<u64>,
    backward_us: Vec<u64>,
    optimizer_us: Vec<u64>,
}

impl PythonRound {
    #[allow(dead_code, reason = "保留采集耗时样本的入口，当前调度未使用")]
    fn push(&mut self, timing: PythonTiming) {
        // 被 R19 跳过的块 worker 会回三个 0；那不是耗时样本，混进百分位会把
        // p50 拉到 0。只要有一段非零就说明真的做了更新。
        if timing.forward_us.max(0.0) == 0.0
            && timing.backward_us.max(0.0) == 0.0
            && timing.optimizer_us.max(0.0) == 0.0
        {
            return;
        }
        let round = |value: f64| value.max(0.0).round() as u64;
        self.forward_us.push(round(timing.forward_us));
        self.backward_us.push(round(timing.backward_us));
        self.optimizer_us.push(round(timing.optimizer_us));
    }

    fn is_empty(&self) -> bool {
        self.forward_us.is_empty() && self.backward_us.is_empty() && self.optimizer_us.is_empty()
    }
}

impl TimingReport {
    /// 打印分段表：五段 Rust + 每轮 submit_transport/submit_wait + 三段 Python，
    /// 各带样本数与 p50/p95（微秒）。
    ///
    /// Rust 样本是纳秒，Python 样本本来就是微秒；两条路径先统一到微秒再格式化，
    /// 不能对 Python 再除一次 1000。两个提交段都是每轮一条，不是逐决策样本：
    /// `submit_transport` 只含 `write_chunk + flush`，`submit_wait` 是含 Python
    /// 更新的墙钟等待，和 `python_*` 重叠，表注里明确不可相加。
    pub fn table(&self) -> String {
        let mut out = String::from("segment                 count        p50_us        p95_us\n");
        let mut row = |name: &str, samples: &[u64], divisor: f64| {
            let (p50, p95) = percentile_pair(samples);
            out.push_str(&format!(
                "{name:<20} {:>8} {:>12.1} {:>12.1}\n",
                samples.len(),
                p50 as f64 / divisor,
                p95 as f64 / divisor
            ));
        };
        for segment in [
            Segment::Encode,
            Segment::Candidates,
            Segment::Forward,
            Segment::Apply,
            Segment::Batch,
        ] {
            row(segment.as_str(), self.rust.samples(segment), 1000.0);
        }
        row(
            Segment::SubmitTransport.as_str(),
            self.rust.samples(Segment::SubmitTransport),
            1000.0,
        );
        row(
            Segment::SubmitWait.as_str(),
            self.rust.samples(Segment::SubmitWait),
            1000.0,
        );
        row("python_forward", &self.python_forward_us, 1.0);
        row("python_backward", &self.python_backward_us, 1.0);
        row("python_optimizer", &self.python_optimizer_us, 1.0);
        out.push_str(
            "注：submit_transport 只含 write_chunk + flush；submit_wait 含 Python forward/backward/optimizer 与队列等待，和 python_* 重叠，不可相加。\n",
        );
        out
    }
}

/// 每局采样侧统计：只统计受控（进梯度）的决策。
#[derive(Debug, Clone, Copy, PartialEq)]
struct SampleStats {
    decisions: usize,
    rearranges: usize,
    no_op_rearranges: usize,
    /// 启发式座位的总决策数（所有启发式座位合计）。
    heuristic_decisions: usize,
    /// 启发式座位的平均名次（完成局的均值，未完成时为 0.0）。
    heuristic_mean_placement: f32,
}

impl Default for SampleStats {
    fn default() -> Self {
        Self {
            decisions: 0,
            rearranges: 0,
            no_op_rearranges: 0,
            heuristic_decisions: 0,
            heuristic_mean_placement: 0.0,
        }
    }
}

impl SampleStats {
    /// 记录一条已选中动作的决策；站位是否空转按「执行后棋盘行为键不变」判定。
    fn observe(&mut self, action: &Action, board: &[MinionInstance]) {
        self.decisions += 1;
        if let Action::Rearrange { from, to } = action {
            self.rearranges += 1;
            if resulting_key(board, usize::from(*from), usize::from(*to)) == board_key(board) {
                self.no_op_rearranges += 1;
            }
        }
    }
}

/// 只在开启计时时启动的单调时钟；热路径不多做一次 `Instant::now`。
struct Clock(Option<Instant>);

impl Clock {
    fn start(active: bool) -> Self {
        Self(active.then(Instant::now))
    }

    fn stop(self, timing: &mut Option<&mut Segments>, segment: Segment) {
        if let (Some(start), Some(segments)) = (self.0, timing.as_deref_mut()) {
            segments.push(segment, elapsed_ns(start));
        }
    }
}

/// 一轮采样的 R20 统计累计器；只统计本轮八人完整对局局的名次与受控决策。
#[derive(Debug, Default)]
struct RoundStatsAccumulator {
    full_game_episodes: usize,
    truncated: usize,
    rearranges: usize,
    no_op_rearranges: usize,
    heuristic_decisions: usize,
    heuristic_placements_sum: f32,
    heuristic_placements_count: usize,
    learner_placements: Vec<f32>,
    opponent_placements: Vec<f32>,
}

impl RoundStatsAccumulator {
    fn observe(&mut self, outcome: &EpisodeOutcome) {
        if outcome.kind != EnvMix::FullGame {
            return;
        }
        self.full_game_episodes += 1;
        if outcome.placement.is_none() {
            self.truncated += 1;
        }
        self.rearranges += outcome.stats.rearranges;
        self.no_op_rearranges += outcome.stats.no_op_rearranges;
        self.heuristic_decisions += outcome.stats.heuristic_decisions;
        if outcome.stats.heuristic_mean_placement > 0.0 {
            self.heuristic_placements_sum += outcome.stats.heuristic_mean_placement;
            self.heuristic_placements_count += 1;
        }
        if outcome.placement.is_none() {
            return;
        }
        // 学习方 = 本局全部受控座位，对手 = 其余座位；主学习者只用于逐局统计。
        for (index, place) in outcome.placements.iter().enumerate() {
            let Some(place) = place else {
                continue;
            };
            if outcome.controlled.get(index).copied().unwrap_or(false) {
                self.learner_placements.push(f32::from(*place));
            } else {
                self.opponent_placements.push(f32::from(*place));
            }
        }
    }

    fn stats(&self) -> UpdateStats {
        let rate = |numerator: usize, denominator: usize| {
            (denominator > 0).then(|| numerator as f64 / denominator as f64)
        };
        let mean = |values: &[f32]| values.iter().copied().sum::<f32>() / values.len() as f32;
        let spread = if self.opponent_placements.is_empty() {
            None
        } else {
            let average = mean(&self.opponent_placements) as f64;
            let variance = self
                .opponent_placements
                .iter()
                .map(|value| {
                    let delta = f64::from(*value) - average;
                    delta * delta
                })
                .sum::<f64>()
                / self.opponent_placements.len() as f64;
            Some(variance.sqrt())
        };
        UpdateStats {
            truncation_rate: rate(self.truncated, self.full_game_episodes),
            no_op_rearrange_rate: rate(self.no_op_rearranges, self.rearranges),
            opponent_rank_spread: spread,
            rank_advantage: if self.learner_placements.is_empty()
                || self.opponent_placements.is_empty()
            {
                None
            } else {
                Some(f64::from(
                    mean(&self.opponent_placements) - mean(&self.learner_placements),
                ))
            },
            heuristic_decisions: (self.heuristic_decisions > 0).then_some(self.heuristic_decisions),
            heuristic_mean_placement: (self.heuristic_placements_count > 0).then(|| {
                f64::from(self.heuristic_placements_sum / self.heuristic_placements_count as f32)
            }),
        }
    }
}

/// 启发式座位统计的日志片段；没有样本时返回空串，便于直接拼进既有日志行。
fn heuristic_log(places: &[f32], wins: usize, games: usize) -> String {
    if places.is_empty() || games == 0 {
        return String::new();
    }
    let mean = places.iter().sum::<f32>() / places.len() as f32;
    format!(
        "，启发式名次 {mean:.2}，胜率 {:.2}",
        wins as f64 / games as f64
    )
}

/// 把本轮 Rust 计时样本与 Python 三段耗时写成一行 timing JSON，并并入累计报告。
fn flush_timing(
    log: &Path,
    round: &mut usize,
    sink: &Arc<Mutex<Segments>>,
    report: &mut TimingReport,
    python: &mut Option<PythonRound>,
) -> Result<(), FullGameError> {
    let mut segments =
        std::mem::take(&mut *sink.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
    let mut timing = python.take().unwrap_or_default();
    let has_rust = Segment::ALL
        .iter()
        .any(|segment| !segments.samples(*segment).is_empty());
    // 首轮采样之前与空轮不写行：全零 p50/p95 不是可用的分段样本。
    if !has_rust && timing.is_empty() {
        return Ok(());
    }
    let mut p50 = serde_json::Map::new();
    let mut p95 = serde_json::Map::new();
    for segment in Segment::ALL {
        let (middle, tail) = segments.segment_p50_p95(segment);
        p50.insert(
            segment.as_str().to_string(),
            serde_json::json!(middle as f64 / 1000.0),
        );
        p95.insert(
            segment.as_str().to_string(),
            serde_json::json!(tail as f64 / 1000.0),
        );
    }
    let mut insert_python = |name: &str, samples: &[u64]| {
        let (middle, tail) = percentile_pair(samples);
        let value = |micros: u64| {
            if samples.is_empty() {
                serde_json::Value::Null
            } else {
                serde_json::json!(micros)
            }
        };
        p50.insert(name.to_string(), value(middle));
        p95.insert(name.to_string(), value(tail));
    };
    insert_python("python_forward", &timing.forward_us);
    insert_python("python_backward", &timing.backward_us);
    insert_python("python_optimizer", &timing.optimizer_us);
    let line = serde_json::json!({
        "kind": "timing",
        "round": *round,
        "p50_us": serde_json::Value::Object(p50),
        "p95_us": serde_json::Value::Object(p95),
    });
    if let Some(parent) = log.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|error| FullGameError::Trainer(TrainerError::Io(error)))?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .map_err(|error| FullGameError::Trainer(TrainerError::Io(error)))?;
    writeln!(file, "{line}").map_err(|error| FullGameError::Trainer(TrainerError::Io(error)))?;
    report.rust.merge(&mut segments);
    report.python_forward_us.append(&mut timing.forward_us);
    report.python_backward_us.append(&mut timing.backward_us);
    report.python_optimizer_us.append(&mut timing.optimizer_us);
    *round += 1;
    Ok(())
}

/// 八人完整对局训练错误。
#[derive(Debug)]
pub enum FullGameError {
    Trainer(TrainerError),
    Engine(EngineError),
    Model(ai_model::ModelError),
    /// 初始化时缺少必需的张量。
    MissingTensor(String),
    Shape(String),
    NoData(String),
    /// 训练中途出现 NaN/无穷：观测、logit 或权重。
    NonFinite(String),
    /// 运行目录读写失败（如退火计划文件）。
    Io(String),
    /// 计划阶段参数错误。
    Plan(String),
}

impl std::fmt::Display for FullGameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Trainer(error) => write!(f, "训练失败：{error}"),
            Self::Engine(error) => write!(f, "环境失败：{}", error.0),
            Self::Model(error) => write!(f, "模型失败：{error}"),
            Self::MissingTensor(name) => write!(f, "缺少张量：{name}"),
            Self::Shape(message) => write!(f, "张量形状不符：{message}"),
            Self::NoData(message) => write!(f, "没有可用数据：{message}"),
            Self::NonFinite(message) => write!(f, "出现非有限值：{message}"),
            Self::Io(message) => write!(f, "文件操作失败：{message}"),
            Self::Plan(message) => write!(f, "计划错误：{message}"),
        }
    }
}

impl std::error::Error for FullGameError {}

impl From<TrainerError> for FullGameError {
    fn from(error: TrainerError) -> Self {
        Self::Trainer(error)
    }
}

impl From<EngineError> for FullGameError {
    fn from(error: EngineError) -> Self {
        Self::Engine(error)
    }
}

impl From<ai_model::ModelError> for FullGameError {
    fn from(error: ai_model::ModelError) -> Self {
        Self::Model(error)
    }
}

/// 把单座位构筑权重装进演员：主干与候选头必须齐全，价值头留给棋盘估值。
///
/// 缺张量或形状不符时报错并指出张量名，避免静默半初始化。
pub fn load_actor(weights: &mut Weights, actor: &Weights) -> Result<(), FullGameError> {
    let names: Vec<String> = weights
        .tensors
        .keys()
        .filter(|name| !name.starts_with("value."))
        .cloned()
        .collect();
    for name in names {
        let expected = weights.tensors[&name].len();
        match actor.tensors.get(&name) {
            Some(found) if found.len() == expected => {
                weights.tensors.insert(name, found.clone());
            }
            Some(found) => {
                return Err(FullGameError::Shape(format!(
                    "{name} 长度 {} 与模型 {expected} 不符",
                    found.len()
                )));
            }
            None => return Err(FullGameError::MissingTensor(name)),
        }
    }
    Ok(())
}

/// 把棋盘估值权重里的价值头装进演员；主干沿用演员的。
pub fn load_critic(weights: &mut Weights, board_value: &Weights) -> Result<(), FullGameError> {
    let names: Vec<String> = weights
        .tensors
        .keys()
        .filter(|name| name.starts_with("value."))
        .cloned()
        .collect();
    if names.is_empty() {
        return Err(FullGameError::NoData("模型里没有价值头".to_string()));
    }
    for name in names {
        let expected = weights.tensors[&name].len();
        match board_value.tensors.get(&name) {
            Some(found) if found.len() == expected => {
                weights.tensors.insert(name, found.clone());
            }
            Some(found) => {
                return Err(FullGameError::Shape(format!(
                    "{name} 长度 {} 与模型 {expected} 不符",
                    found.len()
                )));
            }
            // 只装 value.*；直接整体复制会把同名主干一并覆盖成棋盘估值的随机权重。
            None => return Err(FullGameError::MissingTensor(name)),
        }
    }
    Ok(())
}

/// 联盟给某个座位抽到的对手。
#[derive(Debug)]
enum Opponent {
    Current,
    Weights(Box<(Weights, ModelConfig)>),
    Random,
    /// 固定座位的启发式机器人：与评测锚点、线上 `BOT_POLICY=heuristic` 同一套
    /// `plan` + blocked 重试语义。
    Heuristic,
    /// 固定座位的弱贪心机器人：与评测 `weak_greedy` 锚点同一套规则。
    WeakGreedy,
}

fn resolve_opponent(league: &League, policy: PolicyId) -> Result<Opponent, FullGameError> {
    Ok(match policy {
        PolicyId::Current => Opponent::Current,
        PolicyId::Random => Opponent::Random,
        PolicyId::Snapshot(_) | PolicyId::Anchor(_) => {
            let weights = league
                .weights(policy)
                .cloned()
                .ok_or_else(|| FullGameError::NoData(format!("联盟缺少对手 {policy:?}")))?;
            let model = ModelConfig::from_weights(&weights)?;
            Opponent::Weights(Box::new((weights, model)))
        }
    })
}

#[allow(
    clippy::too_many_arguments,
    reason = "一次决策需要观测、候选、动作与价值各列一并写入"
)]
fn record(
    batch: &mut Batch,
    obs: Observation,
    choice: usize,
    mask: Vec<bool>,
    logp: f32,
    value: f32,
    reward: f32,
    done: bool,
    features: Vec<ActionFeatures>,
) {
    batch.obs.push(obs);
    batch.actions.push(choice);
    batch.masks.push(mask);
    batch.logps.push(logp);
    batch.values.push(value);
    batch.rewards.push(reward);
    batch.dones.push(done);
    batch.candidates.push(features);
}

fn empty_batch() -> Batch {
    Batch {
        obs: Vec::new(),
        actions: Vec::new(),
        masks: Vec::new(),
        logps: Vec::new(),
        values: Vec::new(),
        rewards: Vec::new(),
        dones: Vec::new(),
        candidates: Vec::new(),
        objective: None,
    }
}

/// 站位预算过滤 + 结果棋盘去重，作用在候选上、不进引擎。
///
/// 开关关闭时只做原有的预算过滤，顺序与数量都不变；开启时再按结果棋盘行为键
/// 去掉同批重复与已访问结果，只保留第一个。单座位构筑训练（`train_recruit`）
/// 的采样循环也走这里，两边的站位防护保持同一口径。
pub(crate) fn prepare_candidates(
    candidates: Vec<(Action, ActionFeatures)>,
    board: &[MinionInstance],
    gate: &RearrangeGate,
    used: usize,
    max_rearrange: usize,
    dedupe: bool,
) -> Vec<(Action, ActionFeatures)> {
    let candidates: Vec<(Action, ActionFeatures)> = candidates
        .into_iter()
        .filter(|(action, _)| ai_core::rearrange_within_limit(action, used, max_rearrange))
        .collect();
    if !dedupe {
        return candidates;
    }
    let actions: Vec<Action> = candidates
        .iter()
        .map(|(action, _)| action.clone())
        .collect();
    let keep = keep_flags(&actions, board, gate);
    candidates
        .into_iter()
        .zip(keep)
        .filter_map(|(candidate, keep)| keep.then_some(candidate))
        .collect()
}

/// 决策输入与打分结果必须是有限值。
///
/// NaN 一旦进入前向就会污染整批梯度，最终全体权重变 NaN；在这里按决策拦截，
/// 报错里带上是第几局、哪个座位、第几回合，才能定位到触发它的对局状态。
fn check_decision(
    obs: &Observation,
    logits: &[f32],
    value: f32,
    context: &str,
) -> Result<(), FullGameError> {
    let features = obs.to_vec();
    if let Some(index) = features.iter().position(|item| !item.is_finite()) {
        return Err(FullGameError::NonFinite(format!(
            "{context} 观测第 {index} 项 = {}",
            features[index]
        )));
    }
    if let Some(index) = logits.iter().position(|logit| !logit.is_finite()) {
        return Err(FullGameError::NonFinite(format!(
            "{context} logit 第 {index} 项 = {}",
            logits[index]
        )));
    }
    if !value.is_finite() {
        return Err(FullGameError::NonFinite(format!(
            "{context} 价值 = {value}"
        )));
    }
    Ok(())
}

/// 权重里不能有非有限值；一个 NaN 参数会让之后所有决策都是 NaN。
fn check_weights(weights: &Weights, context: &str) -> Result<(), FullGameError> {
    for (name, values) in &weights.tensors {
        if let Some(index) = values.iter().position(|value| !value.is_finite()) {
            return Err(FullGameError::NonFinite(format!(
                "{context} 权重张量 {name} 第 {index} 项 = {}",
                values[index]
            )));
        }
    }
    Ok(())
}

/// 跑一局单座位构筑局，把学习者的决策写进批次。
#[allow(
    clippy::too_many_arguments,
    reason = "构筑回合需要环境、权重、对局配置与统计量"
)]
fn run_recruit_episode(
    env: &mut RecruitEnv,
    weights: &Weights,
    model: &ModelConfig,
    filter: &dyn CandidateFilter,
    distribution: &[BoardSample],
    heroes: &[String],
    episode_index: usize,
    seed: u64,
    rng: &mut RandomPolicy,
    batch: &mut Batch,
    max_rearrange: usize,
    rearrange_dedupe: bool,
    mut timing: Option<&mut Segments>,
) -> Result<(f32, SampleStats), FullGameError> {
    let opponent = &distribution[episode_index % distribution.len()];
    let hero = heroes[rng.below(heroes.len() as u64) as usize].clone();
    env.reset(seed.wrapping_add(episode_index as u64), &hero, opponent)?;

    let mut stats = SampleStats::default();
    let mut episode_return = 0.0f32;
    let mut steps = 0usize;
    let mut turn = env.turn();
    let mut per_turn = 0usize;
    let mut rearrange_used = 0usize;
    let learning_seat = usize::from(LEARNING_SEAT);
    let mut gate = RearrangeGate::new(&env.state().players[learning_seat].board);
    while !env.is_done() && steps < EPISODE_GUARD {
        if env.turn() != turn {
            turn = env.turn();
            per_turn = 0;
            rearrange_used = 0;
            gate.reset(&env.state().players[learning_seat].board);
        }
        let clock = Clock::start(timing.is_some());
        let obs = env.observe();
        clock.stop(&mut timing, Segment::Encode);
        let clock = Clock::start(timing.is_some());
        let board = &env.state().players[learning_seat].board;
        let mut candidates = prepare_candidates(
            env.action_candidates_filtered(filter),
            board,
            &gate,
            rearrange_used,
            max_rearrange,
            rearrange_dedupe,
        );
        if candidates.is_empty() {
            // 剪枝把候选清空时回退到不剪枝：无动作可选会让采样除零。
            candidates = prepare_candidates(
                env.action_candidates(),
                board,
                &gate,
                rearrange_used,
                max_rearrange,
                rearrange_dedupe,
            );
        }
        clock.stop(&mut timing, Segment::Candidates);
        if candidates.is_empty() {
            break;
        }
        let features: Vec<ActionFeatures> =
            candidates.iter().map(|(_, feature)| *feature).collect();
        let clock = Clock::start(timing.is_some());
        let (logits, value) = forward(weights, model, &obs, &features)?;
        clock.stop(&mut timing, Segment::Forward);
        check_decision(
            &obs,
            &logits,
            value,
            &format!("单座位构筑第 {episode_index} 局第 {} 回合", env.turn()),
        )?;
        let mask = vec![true; features.len()];
        let forced = if per_turn >= DECISIONS_PER_TURN {
            candidates
                .iter()
                .position(|(candidate, _)| matches!(candidate, Action::End))
        } else {
            None
        };
        let choice = forced.unwrap_or_else(|| sample_action(&masked_probs(&logits, &mask), rng));
        let logp = log_prob(&logits, &mask, choice);
        let action = candidates[choice].0.clone();
        let is_end = matches!(action, Action::End);
        let is_rearrange = action.is_rearrange();
        // 只在动作真实执行时记结果键；强制路径只会选 `End`，不会误记站位。
        let rearrange_key = match &action {
            Action::Rearrange { from, to } if rearrange_dedupe => {
                Some(resulting_key(board, usize::from(*from), usize::from(*to)))
            }
            _ => None,
        };
        stats.observe(&action, board);
        let clock = Clock::start(timing.is_some());
        let stepped = env.step(action)?;
        clock.stop(&mut timing, Segment::Apply);
        if is_rearrange {
            rearrange_used += 1;
        }
        if let Some(key) = rearrange_key {
            gate.record(key);
        }
        let reward = decision_reward(stepped.reward, is_end);
        episode_return += reward;
        let clock = Clock::start(timing.is_some());
        record(
            batch,
            obs,
            choice,
            mask,
            logp,
            value,
            reward,
            stepped.done,
            features,
        );
        clock.stop(&mut timing, Segment::Batch);
        steps += 1;
        per_turn += 1;
    }
    Ok((episode_return, stats))
}

/// 一个受当前策略控制的座位在一局里的记账。
struct SeatTrace {
    batch: Batch,
    episode_return: f32,
    /// 该座位最后一次写入 batch 的下标；对局在别人手里结束时，就地给它补终局标记。
    last_index: Option<usize>,
    recorded_done: bool,
}

impl SeatTrace {
    fn new() -> Self {
        Self {
            batch: empty_batch(),
            episode_return: 0.0,
            last_index: None,
            recorded_done: false,
        }
    }
}

/// 对局结束时，把尚未标终局的最后一条决策就地改写成终局 transition。
///
/// 同一决策不能被重复记录：前一条已经以 `done=false` 进入 batch，这里只追加
/// 名次奖励并置 `done=true`，让 GAE 把它当成同一个动作的真实终局。
fn finalize_terminal_trace(trace: &mut SeatTrace, reward: f32) {
    if trace.recorded_done {
        return;
    }
    let Some(row) = trace.last_index else {
        return;
    };
    trace.episode_return += reward;
    trace.batch.rewards[row] += reward;
    trace.batch.dones[row] = true;
    trace.recorded_done = true;
}

/// 按配置预建本轮的势函数集合。
///
/// 生产路径的唯一入口：只从 `cfg.shaping` 取实现，避免调用点各自写死。
///
/// 调用方必须先通过 [`FullGameConfig::validate`]；空列表会让受控座位取不到势函数。
fn shaping_for<'a>(
    cfg: &'a FullGameConfig,
    weights: Option<&'a Weights>,
    game: &'a rule_engine::data::GameConfig,
    guide: Option<&'a BuildGuide>,
) -> ShapingSet<'a> {
    ShapingSet::new(&cfg.shaping, weights, &cfg.model, game, guide)
}

/// 训练全程的座位策略与势函数覆盖：按座位计划统计的「座位局数」。
///
/// 统计发生在主线程生成座位计划时，截断局也计入；用于确认各策略与各势函数确实都出现过。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Coverage {
    /// 策略名 → 座位局数；联盟座位按 `league` 记，不论本局抽到的是不是当前策略。
    pub strategies: BTreeMap<String, usize>,
    /// 势函数名 → 受控座位局数。
    pub shapings: BTreeMap<String, usize>,
    /// 受控座位局数合计。
    pub controlled_seats: usize,
    /// 统计覆盖的八人完整对局局数。
    pub episodes: usize,
}

impl Coverage {
    fn record(&mut self, plan: &FullGamePlan, shapings: &[ShapingKind]) {
        self.episodes += 1;
        for index in 0..PLAYER_COUNT {
            *self
                .strategies
                .entry(plan.seat_strategies[index].as_str().to_string())
                .or_default() += 1;
            if let Some(shaping) = plan.seat_shapings[index] {
                let name = shapings[shaping % shapings.len()].as_str();
                *self.shapings.entry(name.to_string()).or_default() += 1;
                self.controlled_seats += 1;
            }
        }
    }
}

impl FullGameConfig {
    /// 训练开始前的配置校验：只拦会让采样无法进行的情况。
    pub fn validate(&self) -> Result<(), FullGameError> {
        if self.shaping.is_empty() {
            return Err(FullGameError::Plan(
                "势函数列表为空：至少需要一个势函数".to_string(),
            ));
        }
        if self.shaping.len() > PLAYER_COUNT {
            return Err(FullGameError::Plan(format!(
                "势函数个数 {} 超过上限 {PLAYER_COUNT}（8 人里最多 8 个 current 座位）",
                self.shaping.len()
            )));
        }
        Ok(())
    }
}

/// 势函数列表的展示串：逗号分隔，与 `--shaping` 的写法一致。
pub fn shaping_list(kinds: &[ShapingKind]) -> String {
    kinds
        .iter()
        .map(|kind| kind.as_str())
        .collect::<Vec<_>>()
        .join(",")
}

/// 势函数塑形项：`γΦ(s') − Φ(s)`。
///
/// 终局没有后继状态，塑形必须为 0，否则会把「对局结束」当成一次势函数跳变。
pub fn shaping_reward(before: f32, after: f32, gamma: f32, done: bool) -> f32 {
    if done { 0.0 } else { gamma * after - before }
}

/// 把本局所有受控座位的轨迹并进本轮批次，并写好这一批的优势与价值目标。
///
/// 座位轨迹必须每局并完就清空：否则下一次更新只剩最后一局的轨迹，前面的局被静默丢样本。
fn finish_full_game_episode(traces: &mut [SeatTrace], cfg: &PpoConfig, target: &mut Batch) {
    // 组员信息要在清空轨迹前收集：座位的局回报与决策数。
    let members: Vec<(f32, usize)> = traces
        .iter()
        .filter(|trace| !trace.batch.is_empty())
        .map(|trace| (trace.episode_return, trace.batch.len()))
        .collect();
    let mut episode = empty_batch();
    for trace in traces.iter_mut() {
        let batch = std::mem::replace(&mut trace.batch, empty_batch());
        append_batch(&mut episode, batch);
    }
    if episode.is_empty() {
        return;
    }
    episode.objective = Some(episode_objective(&members, &episode, cfg));
    append_batch(target, episode);
}

/// 一局的优势与价值目标。
///
/// GRPO 按同一开局里受控座位的组内相对回报；组里只有一份轨迹时没有可比较的对象，
/// 与 PPO 一样走 GAE。PPO 路径写**原始** GAE 优势，由 Python 每批归一化一次。
fn episode_objective(members: &[(f32, usize)], batch: &Batch, cfg: &PpoConfig) -> BatchObjective {
    if cfg.objective == Objective::Grpo && members.len() >= 2 {
        let returns: Vec<f32> = members
            .iter()
            .map(|(episode_return, _)| *episode_return)
            .collect();
        let advantages: Vec<f32> = members
            .iter()
            .zip(grpo_advantages(&returns))
            .flat_map(|((_, len), advantage)| std::iter::repeat_n(advantage, *len))
            .collect();
        return BatchObjective {
            advantages,
            returns: monte_carlo_returns(batch, cfg),
        };
    }
    gae_objective(batch, cfg)
}

/// 把 `source` 追加到 `target`；外部优势与价值目标同步拼接。
fn append_batch(target: &mut Batch, mut source: Batch) {
    if source.is_empty() {
        return;
    }
    if target.is_empty() {
        *target = source;
        return;
    }
    if let Some(source_objective) = source.objective.take() {
        match &mut target.objective {
            Some(target_objective) => {
                target_objective
                    .advantages
                    .extend(source_objective.advantages);
                target_objective.returns.extend(source_objective.returns);
            }
            None => target.objective = Some(source_objective),
        }
    }
    target.obs.append(&mut source.obs);
    target.actions.append(&mut source.actions);
    target.masks.append(&mut source.masks);
    target.logps.append(&mut source.logps);
    target.values.append(&mut source.values);
    target.rewards.append(&mut source.rewards);
    target.dones.append(&mut source.dones);
    target.candidates.append(&mut source.candidates);
}

/// 一局八人完整对局的固定输入：由主线程按局序从联盟抽样，保证并行执行的随机序列
/// 与线程数无关。
#[derive(Debug)]
struct FullGamePlan {
    /// 主学习者座位：默认 `current` 座位里编号最小的受控座位，否则取编号最小的
    /// 受控座位，用于逐局统计与学习者角色标记。
    learner: Seat,
    seat_policies: [PolicyId; PLAYER_COUNT],
    opponents: Vec<Option<Opponent>>,
    /// 每个座位本局解析后的策略；配置覆盖全部 8 个座位（含默认 `current` 座位）。
    seat_strategies: [SeatStrategy; PLAYER_COUNT],
    /// 每个受控座位本局使用的势函数下标；非受控座位为 `None`。
    seat_shapings: [Option<usize>; PLAYER_COUNT],
    /// 本局受当前策略控制（采样进批次）的座位。
    controlled: [bool; PLAYER_COUNT],
    /// 本局固定为启发式对手的座位；这些座位不抽样、不进 PFSP、不采样批次。
    heuristic_seats: Vec<Seat>,
}

/// 固定给启发式的座位：非学习者座位里编号最大的 `count` 个，升序返回。
///
/// 只保留给测试作为默认口径参照；生产路径的座位计划还会排除已配置策略的座位。
#[cfg(test)]
fn heuristic_seats_for(learner: Seat, count: usize) -> Vec<Seat> {
    let mut seats: Vec<Seat> = (0..PLAYER_COUNT as Seat)
        .filter(|seat| *seat != learner)
        .rev()
        .take(count)
        .collect();
    seats.reverse();
    seats
}

/// 主线程抽样：每个座位的策略安排与受控座位的势函数。
///
/// 已配置座位按策略池以（局种子、局序号、座位）确定性抽取策略，配置优先于默认安排，
/// 覆盖全部 8 个座位。
///
/// 没有按座位配置时沿用多 `current` 默认：第 `e` 局有 `current_count` 个 `current` 座位，
/// 第 `k` 个是座位 `(e + k) mod 8`。有按座位配置时未配置座位保持既有语义：只有 1 个
/// 轮换 `current` 座位 `(e mod 8)`，`current_count` 不生效。两种情况下其余未配置座位里
/// 编号最大的 `heuristic_count` 个（跳过已配置座位）固定启发式，剩下走联盟 PFSP 抽样。
///
/// 受控座位的势函数下标按固定顺序分配：显式配置的 `current` 座位按座位号升序，默认
/// `current` 座位按轮换偏移 `k`，联盟抽到当前策略的座位按座位号升序；超过 `shaping_count`
/// 时循环取。没有显式配置时每个默认 `current` 座位固定用第 `k` 个势函数，8 局里每个座位
/// 把每个势函数各用一遍。本局没有任何座位受当前策略控制时报错。
fn plan_full_game_episode(
    env: &mut FullEnv,
    episode_index: usize,
    seed: u64,
    heuristic_count: usize,
    current_count: usize,
    strategies: &SeatStrategyConfig,
    shaping_count: usize,
) -> Result<FullGamePlan, FullGameError> {
    if heuristic_count > 7 {
        return Err(FullGameError::Plan(format!(
            "heuristic_seats={heuristic_count} 超过上限 7（8 人里最多 7 个对手）"
        )));
    }
    if current_count > PLAYER_COUNT {
        return Err(FullGameError::Plan(format!(
            "current 座位数 {current_count} 超过上限 {PLAYER_COUNT}"
        )));
    }
    if shaping_count == 0 {
        return Err(FullGameError::Plan(
            "势函数列表为空：至少需要一个势函数".to_string(),
        ));
    }
    // 默认 `current` 座位：按局轮换，第 `k` 个是座位 `(e + k) mod 8`；有按座位配置时
    // 保持既有语义，只有 1 个轮换 `current` 座位。
    let current_count = if strategies.is_empty() {
        current_count
    } else {
        1
    };
    let default_current_seats: Vec<Seat> = (0..current_count as Seat)
        .map(|offset| ((episode_index + usize::from(offset)) % PLAYER_COUNT) as Seat)
        .collect();
    // 未配置策略的非学习者座位里，取编号最大的 `heuristic_count` 个作为默认启发式座位。
    let default_heuristic_seats: Vec<Seat> = {
        let mut seats: Vec<Seat> = (0..PLAYER_COUNT as Seat)
            .filter(|seat| !default_current_seats.contains(seat) && strategies.get(*seat).is_none())
            .rev()
            .take(heuristic_count)
            .collect();
        seats.reverse();
        seats
    };
    let mut seat_policies = [PolicyId::Current; PLAYER_COUNT];
    let mut opponents = (0..PLAYER_COUNT).map(|_| None).collect::<Vec<_>>();
    let mut seat_strategies = [SeatStrategy::League; PLAYER_COUNT];
    let mut controlled = [false; PLAYER_COUNT];
    for seat in 0..PLAYER_COUNT as Seat {
        let strategy = match strategies.get(seat) {
            Some(pool) => pool.pick(&mut pool_rng(seed, episode_index, seat)),
            None if default_current_seats.contains(&seat) => SeatStrategy::Current,
            None if default_heuristic_seats.contains(&seat) => SeatStrategy::Heuristic,
            None => SeatStrategy::League,
        };
        seat_strategies[usize::from(seat)] = strategy;
        match strategy {
            SeatStrategy::Current => {
                seat_policies[usize::from(seat)] = PolicyId::Current;
                controlled[usize::from(seat)] = true;
            }
            SeatStrategy::League => {
                let policy = env.sample_policy(seat);
                seat_policies[usize::from(seat)] = policy;
                if policy == PolicyId::Current {
                    controlled[usize::from(seat)] = true;
                } else {
                    opponents[usize::from(seat)] = Some(resolve_opponent(env.league(), policy)?);
                }
            }
            SeatStrategy::Heuristic => {
                seat_policies[usize::from(seat)] = PolicyId::Random;
                opponents[usize::from(seat)] = Some(Opponent::Heuristic);
            }
            SeatStrategy::WeakGreedy => {
                seat_policies[usize::from(seat)] = PolicyId::Random;
                opponents[usize::from(seat)] = Some(Opponent::WeakGreedy);
            }
            SeatStrategy::Random => {
                seat_policies[usize::from(seat)] = PolicyId::Random;
                opponents[usize::from(seat)] = Some(Opponent::Random);
            }
        }
    }
    // 受控座位的势函数下标：显式 current（座位号升序）→ 默认 current（轮换偏移）→
    // 联盟抽到当前策略的座位（座位号升序），按顺序循环取。
    let mut ordered: Vec<Seat> = (0..PLAYER_COUNT as Seat)
        .filter(|seat| controlled[usize::from(*seat)] && strategies.get(*seat).is_some())
        .collect();
    ordered.extend(
        default_current_seats
            .iter()
            .copied()
            .filter(|seat| controlled[usize::from(*seat)] && strategies.get(*seat).is_none()),
    );
    let league_current: Vec<Seat> = (0..PLAYER_COUNT as Seat)
        .filter(|seat| controlled[usize::from(*seat)] && !ordered.contains(seat))
        .collect();
    ordered.extend(league_current);
    let mut seat_shapings = [None; PLAYER_COUNT];
    for (position, seat) in ordered.into_iter().enumerate() {
        seat_shapings[usize::from(seat)] = Some(position % shaping_count);
    }
    let learner = default_current_seats
        .iter()
        .copied()
        .find(|seat| controlled[usize::from(*seat)])
        .or_else(|| {
            (0..PLAYER_COUNT as Seat).find(|seat| controlled[usize::from(*seat)])
        })
        .ok_or_else(|| {
            FullGameError::Plan(format!(
                "第 {episode_index} 局没有任何座位受当前策略控制：请至少配置一个 current 或 league 座位，或不要覆盖全部座位"
            ))
        })?;
    let heuristic_seats: Vec<Seat> = (0..PLAYER_COUNT as Seat)
        .filter(|seat| seat_strategies[usize::from(*seat)] == SeatStrategy::Heuristic)
        .collect();
    Ok(FullGamePlan {
        learner,
        seat_policies,
        opponents,
        seat_strategies,
        seat_shapings,
        controlled,
        heuristic_seats,
    })
}

/// 跑一局八人完整对局，学习者座位轮换，其余座位按联盟对手出招。
///
/// 当前策略控制的座位（显式 `current`、默认 `current` 与联盟抽到 `Current` 的座位）
/// 全部入批次；开着塑形时，每个受控座位的奖励再加 `γΦ(s') − Φ(s)`。
/// 单局入口；并行训练走 `run_full_game_episode_planned`，这里保留给单测。
#[cfg(test)]
#[allow(
    clippy::too_many_arguments,
    reason = "完整对局需要目录、环境、权重与对局配置"
)]
fn run_full_game_episode(
    catalog: &Catalog,
    env: &mut FullEnv,
    weights: &Weights,
    model: &ModelConfig,
    filter: &dyn CandidateFilter,
    shapings: &ShapingSet<'_>,
    gamma: f32,
    episode_index: usize,
    seed: u64,
    rng: &mut RandomPolicy,
    traces: &mut [SeatTrace],
    max_steps: usize,
    max_rearrange: usize,
    rearrange_dedupe: bool,
) -> Result<(f32, Option<u8>), FullGameError> {
    let plan = plan_full_game_episode(
        env,
        episode_index,
        seed,
        0,
        1,
        &SeatStrategyConfig::default(),
        shapings.len(),
    )?;
    let (episode_return, placement, outcomes, _stats, _economy) = run_full_game_episode_planned(
        catalog,
        env,
        weights,
        model,
        filter,
        shapings,
        gamma,
        episode_index,
        seed,
        rng,
        traces,
        max_steps,
        max_rearrange,
        rearrange_dedupe,
        // 包装函数只给测试与计时用，保持旧采样（T=1）。
        1.0,
        &plan,
        false,
        None,
    )?;
    // PFSP 记账留在抽样线程：worker 只跑对局，不碰共享联盟统计。
    for (policy, won) in outcomes {
        env.league_mut().record_outcome(policy, won);
    }
    Ok((episode_return, placement))
}

/// 塑形势函数读取的观测：按塑形类型选择口径。
///
/// 学习型价值头在消融数据上训练，开臂必须用消融观测；规则型累加
/// `Slot::value`，该字段在消融面内，必须始终用未消融观测，否则势恒为 0。
/// 关闭消融时 `observe` 与未消融观测逐位相同，两者都与改动前一致。
fn shaping_observation(env: &FullEnv, seat: Seat, shaping: &dyn Shaping) -> Observation {
    if shaping.uses_unablated_observation() {
        env.observe_unablated(seat)
    } else {
        env.observe(seat)
    }
}

/// 一局八人完整对局的执行结果：回报、名次、PFSP 逐对手胜负与受控决策统计。
type EpisodeResult = (
    f32,
    Option<u8>,
    Vec<(PolicyId, bool)>,
    SampleStats,
    Vec<SeatEconomy>,
);

/// 按预先抽好的座位策略跑一局；返回回报、名次、PFSP 逐对手胜负与决策统计。
#[allow(
    clippy::too_many_arguments,
    reason = "规划式对局需要目录、环境、权重与规划配置"
)]
fn run_full_game_episode_planned(
    catalog: &Catalog,
    env: &mut FullEnv,
    weights: &Weights,
    model: &ModelConfig,
    filter: &dyn CandidateFilter,
    shapings: &ShapingSet<'_>,
    gamma: f32,
    episode_index: usize,
    seed: u64,
    rng: &mut RandomPolicy,
    traces: &mut [SeatTrace],
    max_steps: usize,
    max_rearrange: usize,
    rearrange_dedupe: bool,
    sample_temperature: f32,
    plan: &FullGamePlan,
    track_detail: bool,
    mut timing: Option<&mut Segments>,
) -> Result<EpisodeResult, FullGameError> {
    let candidates = allocate_candidates(seed, &playstyles::draw(seed), catalog);
    env.reset(seed, &candidates)?;
    let learner = plan.learner;
    let mut detail_tracker = track_detail.then(|| GameTracker::new(env.state()));

    let controlled = plan.controlled;
    for trace in traces.iter_mut() {
        *trace = SeatTrace::new();
    }

    let mut steps = 0usize;
    let mut stats = SampleStats::default();
    let mut turn = env.turn();
    let mut per_turn = vec![0usize; PLAYER_COUNT];
    let mut rearrange_used = vec![0usize; PLAYER_COUNT];
    // 每个座位一份站位记录；回合开始（全员同时）按各自棋盘重置。
    let mut gates: Vec<RearrangeGate> = env
        .state()
        .players
        .iter()
        .map(|player| RearrangeGate::new(&player.board))
        .collect();
    while !env.is_done() && steps < max_steps {
        let Some(seat) = env.current_seat() else {
            break;
        };
        let index = usize::from(seat);
        if env.turn() != turn {
            turn = env.turn();
            per_turn = vec![0usize; PLAYER_COUNT];
            rearrange_used = vec![0usize; PLAYER_COUNT];
            for (gate, player) in gates.iter_mut().zip(env.state().players.iter()) {
                gate.reset(&player.board);
            }
        }
        let clock = Clock::start(timing.is_some());
        let obs = env.observe(seat);
        clock.stop(&mut timing, Segment::Encode);
        let clock = Clock::start(timing.is_some());
        let board = &env.state().players[index].board;
        let mut options = prepare_candidates(
            env.action_candidates_filtered(seat, filter),
            board,
            &gates[index],
            rearrange_used[index],
            max_rearrange,
            rearrange_dedupe,
        );
        if options.is_empty() {
            // 剪枝把候选清空时回退到不剪枝：无动作可选会让采样除零。
            options = prepare_candidates(
                env.action_candidates(seat),
                board,
                &gates[index],
                rearrange_used[index],
                max_rearrange,
                rearrange_dedupe,
            );
        }
        clock.stop(&mut timing, Segment::Candidates);
        if options.is_empty() {
            break;
        }
        let features: Vec<ActionFeatures> = options.iter().map(|(_, feature)| *feature).collect();
        let forced = if per_turn[index] >= DECISIONS_PER_TURN {
            options
                .iter()
                .position(|(candidate, _)| matches!(candidate, Action::End))
        } else {
            None
        };

        let clock = Clock::start(timing.is_some());
        let (choice, pending) = if controlled[index] {
            let mask = vec![true; features.len()];
            let (logits, value) = forward(weights, model, &obs, &features)?;
            check_decision(
                &obs,
                &logits,
                value,
                &format!(
                    "八人完整对局第 {episode_index} 局座位 {seat} 第 {} 回合",
                    env.turn()
                ),
            )?;
            // 采样与 log-prob 都用温度缩放后的 logits：行为分布与 PPO 的重要性
            // 采样口径保持一致，否则 ratio 会偏离实际采样概率。
            let scaled = scaled_logits(&logits, sample_temperature);
            let choice =
                forced.unwrap_or_else(|| sample_action(&masked_probs(&scaled, &mask), rng));
            let logp = log_prob(&scaled, &mask, choice);
            (choice, Some((mask, logp, value)))
        } else {
            let opponent = plan.opponents[index]
                .as_ref()
                .ok_or_else(|| FullGameError::NoData("对手未初始化".to_string()))?;
            let choice = opponent_choice(
                opponent, env, seat, &obs, &options, weights, model, forced, rng,
            )?;
            // 启发式座位的决策数累加到 heuristic_decisions。
            if plan.heuristic_seats.contains(&seat) {
                stats.heuristic_decisions += 1;
            }
            (choice, None)
        };
        clock.stop(&mut timing, Segment::Forward);

        let action = options[choice].0.clone();
        let is_end = matches!(action, Action::End);
        let is_rearrange = action.is_rearrange();
        // 只在动作真实执行时记结果键；强制路径只会选 `End`，不会误记站位。
        let rearrange_key = match &action {
            Action::Rearrange { from, to } if rearrange_dedupe => {
                Some(resulting_key(board, usize::from(*from), usize::from(*to)))
            }
            _ => None,
        };
        // 受控座位用自己的势函数；计划里没有下标时退回第一个，只在测试夹具里出现。
        let shaping = match plan.seat_shapings[index] {
            Some(shaping_index) => shapings.get(shaping_index),
            None => shapings.get(0),
        };
        let before = if pending.is_some() {
            // 塑形观测按实现选择口径（`shaping_observation`）：网络输入与
            // `LearnedShaping` 读消融观测，`RuleShaping` 读未消融观测；
            // 消融不改变基础名次奖励。
            shaping.potential(&shaping_observation(env, seat, shaping))?
        } else {
            0.0
        };
        if pending.is_some() {
            stats.observe(&action, board);
        }
        let detail_action = detail_tracker.as_ref().map(|_| action.clone());
        if let Some(tracker) = detail_tracker.as_mut() {
            tracker.begin_step(env.state());
        }
        let clock = Clock::start(timing.is_some());
        let stepped = env.step(action)?;
        clock.stop(&mut timing, Segment::Apply);
        if let (Some(tracker), Some(action)) = (detail_tracker.as_mut(), detail_action.as_ref()) {
            tracker.record_action(seat, action, env.turn());
        }
        if is_rearrange {
            rearrange_used[index] += 1;
        }
        if let Some(key) = rearrange_key {
            gates[index].record(key);
        }

        // 只有受控决策会写入批次；非受控座位不采样 batch 段，否则会给这一
        // 段灌进大量接近 0 的样本，把 p50 拉到没有意义的量级。
        let clock = Clock::start(timing.is_some() && pending.is_some());
        if let Some((mask, logp, value)) = pending {
            let terminal = if stepped.done {
                stepped.terminal_reward[index]
            } else {
                0.0
            };
            let base_reward = decision_reward(terminal, is_end);
            let trace = &mut traces[index];
            // 对局回报只统计售卖与名次本身，塑形只进训练奖励，保证跨轮次可比。
            trace.episode_return += base_reward;
            // 势函数塑形；终局不取后继势（`shaping_reward` 在 done 时恒为 0）。
            let after = if stepped.done {
                0.0
            } else {
                shaping.potential(&shaping_observation(env, seat, shaping))?
            };
            let reward = base_reward + shaping_reward(before, after, gamma, stepped.done);
            trace.recorded_done = stepped.done;
            trace.last_index = Some(trace.batch.len());
            record(
                &mut trace.batch,
                obs,
                choice,
                mask,
                logp,
                value,
                reward,
                stepped.done,
                features,
            );
        }
        clock.stop(&mut timing, Segment::Batch);

        steps += 1;
        per_turn[index] += 1;
    }
    // 受控座位多半不是最后一个行动者：对局结束后必须为每个座位把最后一条决策
    // 改成带名次奖励的终局 transition，否则它的轨迹永远 `done = false`，GAE
    // 会跨局 bootstrap；但不能再重复写一条同样的决策。
    if env.is_done() {
        for (index, trace) in traces.iter_mut().enumerate() {
            let reward = env
                .placement(index as Seat)
                .map(placement_reward)
                .unwrap_or(0.0);
            finalize_terminal_trace(trace, reward);
        }
    }
    // PFSP 记账数据：学习座位名次优于某个对手座位就算「我们赢了它」。
    let mut outcomes = Vec::new();
    if let Some(learner_place) = env.placement(learner) {
        for seat in 0..PLAYER_COUNT as Seat {
            let policy = plan.seat_policies[usize::from(seat)];
            if !matches!(policy, PolicyId::Snapshot(_) | PolicyId::Anchor(_)) {
                continue;
            }
            if let Some(place) = env.placement(seat) {
                outcomes.push((policy, learner_place < place));
            }
        }
    }
    // 计算启发式座位的平均名次。
    if !plan.heuristic_seats.is_empty() {
        let mut heuristic_placements = Vec::new();
        for &seat in &plan.heuristic_seats {
            if let Some(place) = env.placement(seat) {
                heuristic_placements.push(place);
            }
        }
        if !heuristic_placements.is_empty() {
            let sum: u32 = heuristic_placements.iter().map(|&p| u32::from(p)).sum();
            stats.heuristic_mean_placement = sum as f32 / heuristic_placements.len() as f32;
        }
    }
    if let Some(tracker) = detail_tracker.as_mut() {
        tracker.finish(env.state());
    }
    let economy = detail_tracker
        .as_ref()
        .map(|tracker| tracker.economy().to_vec())
        .unwrap_or_default();
    Ok((
        traces[usize::from(learner)].episode_return,
        env.placement(learner),
        outcomes,
        stats,
        economy,
    ))
}

#[allow(
    clippy::too_many_arguments,
    reason = "对手决策需要对手策略、环境与搜索上下文"
)]
fn opponent_choice(
    opponent: &Opponent,
    env: &FullEnv,
    seat: Seat,
    obs: &Observation,
    candidates: &[(Action, ActionFeatures)],
    weights: &Weights,
    model: &ModelConfig,
    forced: Option<usize>,
    rng: &mut RandomPolicy,
) -> Result<usize, FullGameError> {
    if let Some(forced) = forced {
        return Ok(forced);
    }
    Ok(match opponent {
        Opponent::Current => {
            let features: Vec<ActionFeatures> =
                candidates.iter().map(|(_, feature)| *feature).collect();
            let (logits, _) = forward(weights, model, obs, &features)?;
            let mask = vec![true; features.len()];
            sample_action(&masked_probs(&logits, &mask), rng)
        }
        Opponent::Weights(boxed) => {
            let features: Vec<ActionFeatures> =
                candidates.iter().map(|(_, feature)| *feature).collect();
            let (weights, cfg) = &**boxed;
            let (logits, _) = forward(weights, cfg, obs, &features)?;
            let mask = vec![true; features.len()];
            sample_action(&masked_probs(&logits, &mask), rng)
        }
        Opponent::Random => rng.below(candidates.len() as u64) as usize,
        // 与评测锚点、线上同语义：意图映射不进（被过滤的）候选时 blocked 重试，
        // 候选耗尽才退回 `End`。
        Opponent::Heuristic => choose_rule_opponent(candidates, |blocked| {
            bot_ai::plan(env.state(), seat, env.engine(), blocked)
        }),
        Opponent::WeakGreedy => choose_rule_opponent(candidates, |blocked| {
            crate::weak_greedy::choose(env.state(), seat, env.engine(), blocked)
        }),
    })
}

/// 规则对手在候选列表里取意图；候选耗尽时退回 `End`。
fn choose_rule_opponent(
    candidates: &[(Action, ActionFeatures)],
    plan: impl FnMut(&[rule_engine::intent::Intent]) -> Option<rule_engine::intent::Intent>,
) -> usize {
    let actions: Vec<Action> = candidates
        .iter()
        .map(|(action, _)| action.clone())
        .collect();
    bot_ai::choose_on_candidates(plan, &actions)
        .map(|(index, _)| index)
        .unwrap_or_else(|| {
            candidates
                .iter()
                .position(|(action, _)| matches!(action, Action::End))
                .unwrap_or(0)
        })
}

/// 一局采样的固定输入，主线程按局序生成。
struct EpisodeTask {
    kind: EnvMix,
    episode_index: usize,
    seed: u64,
    /// 八人完整对局才有：座位策略与对手在抽样阶段就固定下来。
    plan: Option<FullGamePlan>,
}

/// 一局采样的产物；合并顺序与线程调度无关。
struct EpisodeOutcome {
    kind: EnvMix,
    batch: Batch,
    episode_return: f32,
    completed: bool,
    placement: Option<u8>,
    outcomes: Vec<(PolicyId, bool)>,
    /// 受控决策统计（R20）；单座位构筑只有学习者一个座位。
    stats: SampleStats,
    /// 八人完整对局才有：按座位索引的最终名次（未完成时为空）。
    placements: Vec<Option<u8>>,
    /// 八人完整对局才有：按座位索引的「本局由当前策略控制」标记；用于把
    /// 学习方名次与对手名次分开。
    controlled: Vec<bool>,
    /// 八人完整对局才有：本局固定为启发式对手的座位。
    heuristic_seats: Vec<Seat>,
    /// 逐局明细；未配置 `detail_out` 时为 `None`。
    details: Option<GameDetail>,
}

/// 采样 worker：独立环境、独立随机流、独立的权重快照。
///
/// 权重只在主线程提交后更新；worker 每批克隆一份快照，保证采样时
/// 不会与训练线程共享任何可变状态。
struct SampleWorker<'a> {
    catalog: &'a Catalog,
    distribution: &'a [BoardSample],
    heroes: &'a [String],
    cfg: &'a FullGameConfig,
    /// 候选过滤器；由配置的开关在 worker 创建时固定，worker 内只读。
    filter: Box<dyn CandidateFilter>,
    /// 按座位的势函数集合；worker 内只读。
    shapings: &'a ShapingSet<'a>,
    full_game_env: FullEnv,
    recruit_env: RecruitEnv,
    weights: Weights,
    traces: Vec<SeatTrace>,
    /// 本 worker 的计时样本；每局结束后并入 `timing_sink`。
    timing: Option<Segments>,
    timing_sink: Option<Arc<Mutex<Segments>>>,
}

impl<'a> SampleWorker<'a> {
    /// 构造参数与 worker 持有的共享数据一一对应；拆成结构体只会多一层无意义包装。
    #[allow(
        clippy::too_many_arguments,
        reason = "采样器构造需要目录、分布与并行配置"
    )]
    fn new(
        catalog: &'a Catalog,
        distribution: &'a [BoardSample],
        heroes: &'a [String],
        board_value: Option<&Weights>,
        cfg: &'a FullGameConfig,
        shapings: &'a ShapingSet<'a>,
        weights: &Weights,
        timing_sink: Option<Arc<Mutex<Segments>>>,
    ) -> Result<Self, FullGameError> {
        let mut recruit_env = RecruitEnv::new(catalog, board_value.cloned(), cfg.model);
        recruit_env.set_ablation(cfg.ablate_features);
        // 构筑混训批与单座位构筑默认口径一致：用真实战斗胜负。估值价值头作
        // 奖励会被策略利用，混训批会把同样的偏差带进完整对局。
        recruit_env.set_reward_mode(RewardMode::Combat);
        let mut full_game_env = FullEnv::new(catalog, League::new(0, 0));
        full_game_env.set_ablation(cfg.ablate_features);
        Ok(Self {
            catalog,
            distribution,
            heroes,
            cfg,
            filter: select_filter(cfg.candidate_prune),
            shapings,
            full_game_env,
            recruit_env,
            weights: weights.clone(),
            traces: (0..PLAYER_COUNT).map(|_| SeatTrace::new()).collect(),
            timing: timing_sink.as_ref().map(|_| Segments::default()),
            timing_sink,
        })
    }

    fn run(&mut self, task: &EpisodeTask) -> Result<EpisodeOutcome, FullGameError> {
        // 每局独立随机流：同一 seed 下结果与线程数、调度顺序无关。
        let mut rng = RandomPolicy::new(self.cfg.seed ^ task.episode_index as u64);
        let outcome = match task.kind {
            EnvMix::Recruit => {
                let mut batch = empty_batch();
                let (episode_return, stats) = run_recruit_episode(
                    &mut self.recruit_env,
                    &self.weights,
                    &self.cfg.model,
                    self.filter.as_ref(),
                    self.distribution,
                    self.heroes,
                    task.episode_index,
                    task.seed,
                    &mut rng,
                    &mut batch,
                    self.cfg.max_rearrange,
                    self.cfg.rearrange_dedupe,
                    self.timing.as_mut(),
                )?;
                EpisodeOutcome {
                    kind: EnvMix::Recruit,
                    batch,
                    episode_return,
                    completed: true,
                    placement: None,
                    outcomes: Vec::new(),
                    stats,
                    placements: Vec::new(),
                    controlled: Vec::new(),
                    heuristic_seats: Vec::new(),
                    details: None,
                }
            }
            EnvMix::FullGame => {
                let plan = task.plan.as_ref().ok_or_else(|| {
                    FullGameError::NoData("八人完整对局任务缺少座位计划".to_string())
                })?;
                let (episode_return, placement, outcomes, stats, economy) =
                    run_full_game_episode_planned(
                        self.catalog,
                        &mut self.full_game_env,
                        &self.weights,
                        &self.cfg.model,
                        self.filter.as_ref(),
                        self.shapings,
                        self.cfg.ppo.gamma,
                        task.episode_index,
                        task.seed,
                        &mut rng,
                        &mut self.traces,
                        self.cfg.max_steps_per_episode,
                        self.cfg.max_rearrange,
                        self.cfg.rearrange_dedupe,
                        self.cfg.sample_temperature,
                        plan,
                        self.cfg.detail_out.is_some(),
                        self.timing.as_mut(),
                    )?;
                let mut batch = empty_batch();
                finish_full_game_episode(&mut self.traces, &self.cfg.ppo, &mut batch);
                let placements: Vec<Option<u8>> = (0..PLAYER_COUNT)
                    .map(|index| self.full_game_env.placement(index as Seat))
                    .collect();
                let details = build_episode_detail(
                    self.catalog,
                    self.full_game_env.state(),
                    self.cfg,
                    plan,
                    &economy,
                    &placements,
                    task,
                );
                EpisodeOutcome {
                    kind: EnvMix::FullGame,
                    batch,
                    episode_return,
                    completed: placement.is_some(),
                    placement,
                    outcomes,
                    stats,
                    placements,
                    controlled: plan.controlled.to_vec(),
                    heuristic_seats: plan.heuristic_seats.clone(),
                    details,
                }
            }
        };
        if let (Some(local), Some(sink)) = (self.timing.as_mut(), &self.timing_sink) {
            let mut shared = sink.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            shared.merge(local);
        }
        Ok(outcome)
    }
}

/// 组装一局训练明细；未开启明细时返回 `None`。
#[allow(
    clippy::too_many_arguments,
    reason = "明细组装需要目录、终局状态、配置、座位计划与经济累计"
)]
fn build_episode_detail(
    catalog: &Catalog,
    state: &GameState,
    cfg: &FullGameConfig,
    plan: &FullGamePlan,
    economy: &[SeatEconomy],
    placements: &[Option<u8>],
    task: &EpisodeTask,
) -> Option<GameDetail> {
    cfg.detail_out.as_ref()?;
    let economy: [SeatEconomy; PLAYER_COUNT] =
        std::array::from_fn(|index| economy.get(index).cloned().unwrap_or_default());
    let placements: [Option<u8>; PLAYER_COUNT] =
        std::array::from_fn(|index| placements.get(index).copied().flatten());
    // `current` 座位的轨迹进 batch，角色记为学习方；`league` 座位按计划记 league
    // （抽到当前策略时仍属联盟抽样）。
    let roles: [SeatRole; PLAYER_COUNT] =
        std::array::from_fn(|index| match plan.seat_strategies[index] {
            SeatStrategy::Current => SeatRole::Learner,
            SeatStrategy::Heuristic => SeatRole::Heuristic,
            SeatStrategy::WeakGreedy => SeatRole::WeakGreedy,
            SeatStrategy::Random => SeatRole::Random,
            SeatStrategy::League => SeatRole::League,
        });
    Some(build_detail(
        catalog,
        state,
        &economy,
        &roles,
        &placements,
        "train",
        &cfg.detail_run_id,
        None,
        None,
        task.seed,
        Some(plan.learner),
        Some(task.episode_index as u64),
        Some(plan.heuristic_seats.as_slice()),
        Some(placements[usize::from(plan.learner)].is_some()),
        placements[usize::from(plan.learner)].is_none(),
    ))
}

/// 并行跑完一批对局，结果按局序返回。
#[allow(
    clippy::too_many_arguments,
    reason = "并行回合需要目录、分布、权重与并行配置"
)]
fn run_episodes_parallel(
    catalog: &Catalog,
    distribution: &[BoardSample],
    heroes: &[String],
    board_value: Option<&Weights>,
    cfg: &FullGameConfig,
    shapings: &ShapingSet<'_>,
    tasks: &[EpisodeTask],
    weights: &Weights,
    timing_sink: Option<Arc<Mutex<Segments>>>,
) -> Result<Vec<EpisodeOutcome>, FullGameError> {
    let threads = crate::ppo::sample_threads(cfg.sample_threads, tasks.len());
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::with_capacity(tasks.len()));
    let failure = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let worker = || -> Result<(), FullGameError> {
                    let mut worker = SampleWorker::new(
                        catalog,
                        distribution,
                        heroes,
                        board_value,
                        cfg,
                        shapings,
                        weights,
                        timing_sink.clone(),
                    )?;
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        if index >= tasks.len() {
                            break;
                        }
                        let outcome = worker.run(&tasks[index])?;
                        results.lock().expect("结果锁").push((index, outcome));
                    }
                    Ok(())
                };
                if let Err(error) = worker() {
                    let mut slot = failure.lock().expect("错误锁");
                    if slot.is_none() {
                        *slot = Some(error);
                    }
                }
            });
        }
    });
    if let Some(error) = failure.into_inner().expect("错误锁") {
        return Err(error);
    }
    let mut collected = results.into_inner().expect("结果锁");
    collected.sort_by_key(|(index, _)| *index);
    Ok(collected.into_iter().map(|(_, outcome)| outcome).collect())
}

/// 八人完整对局的 hello：结构、目录计数与批次容量都来自本次配置。
fn hello_for(cfg: &FullGameConfig, catalog: &Catalog, index: &CardIndex) -> Hello {
    let layout = production_layout();
    Hello {
        hidden: cfg.model.hidden,
        layers: cfg.model.layers,
        card_emb: cfg.model.card_emb,
        catalog_hash: ai_core::catalog_hash(catalog),
        n_cap: layout.n_cap,
        m_cap: layout.m_cap,
        card_count: index.card_count(),
        hero_count: index.hero_count(),
        skill_count: index.skill_count(),
        // 落盘检查点由 Rust 按 `checkpoint_dir` 自己写；run_dir 里的
        // worker 检查点只用于续训，默认取 Python 频率，`profile` 可显式关闭。
        checkpoint_every: cfg.worker_checkpoint_every,
        clip: Some(cfg.ppo.clip),
        value_clip: Some(cfg.ppo.value_clip),
        epochs: Some(cfg.ppo.epochs),
        lr: Some(cfg.ppo.lr),
        entropy: Some(cfg.ppo.entropy),
        entropy_floor_ratio: Some(cfg.ppo.entropy_floor_ratio),
        grad_clip: Some(cfg.ppo.grad_clip),
        min_update_decisions: Some(cfg.ppo.min_update_decisions),
        kl_coef: (cfg.kl_coef > 0.0).then_some(cfg.kl_coef),
        ..Hello::default()
    }
}

/// 同步节拍只看已提交批次数。
///
/// 跳过块不推进 `updates`（成功更新数），用它计算余数会卡在非零值上，
/// 之后再也不触发同步；按累计提交数计算则每 `sync_every` 批稳定同步一次。
fn sync_due(submitted: usize, sync_every: usize) -> bool {
    submitted.is_multiple_of(sync_every)
}

/// 一批的环境类型：整批共用一次配比结果，`wanted` 局全部相同。
///
/// 单座位构筑批必须靠整批 8 局凑够 `min_update_decisions`；逐局重抽会让两类批次
/// 都不足阈值而被整批丢弃，所以这里只允许调用一次 `MixSampler::pick`。
fn batch_env_kinds(mix: &mut MixSampler, wanted: usize) -> Vec<EnvMix> {
    vec![mix.pick(); wanted]
}

/// 训练八人完整对局策略；`python` 是训练环境解释器，`run_dir` 存放批次、权重与检查点。
pub fn train_full_game(
    catalog: &Catalog,
    distribution: &[BoardSample],
    board_value: Option<&Weights>,
    recruit: Option<&Weights>,
    cfg: &FullGameConfig,
    python: &Path,
    run_dir: &Path,
) -> Result<FullGameOutput, FullGameError> {
    cfg.validate()?;
    let span = cfg.seeds.end.saturating_sub(cfg.seeds.start);
    if span == 0 {
        return Err(FullGameError::NoData("种子池为空".to_string()));
    }
    if cfg.recruit_mix > 0.0 && distribution.is_empty() {
        return Err(FullGameError::NoData(
            "单座位构筑混训需要棋盘分布".to_string(),
        ));
    }
    let heroes: Vec<String> = crate::heroes::enabled_heroes(catalog);
    if heroes.is_empty() {
        return Err(FullGameError::NoData("目录里没有英雄".to_string()));
    }
    // 剪枝只影响候选集合；日志与 manifest 都要能看出本次是否开启，便于归因。
    println!(
        "候选剪枝：{}",
        if cfg.candidate_prune {
            "开启（棋盘未满不卖牌）"
        } else {
            "关闭"
        }
    );
    // 站位去重同样只影响候选集合；日志与 manifest 记录开关，便于归因。
    println!(
        "站位去重：{}",
        if cfg.rearrange_dedupe {
            "开启（按结果棋盘行为键）"
        } else {
            "关闭"
        }
    );
    // 势函数选择直接改变训练奖励口径，必须写进日志与 manifest，便于消融归因。
    println!(
        "势函数：{}（{} 个 current 座位各用一个）",
        shaping_list(&cfg.shaping),
        cfg.shaping.len()
    );
    if cfg.shaping.contains(&ShapingKind::Learned) {
        println!(
            "注意：学习型塑形（tanh 价值头读数）在 S14 消融中单独使用时崩坏；本次与其他势函数同局混用，是否拖垮整体尚无数据。"
        );
    }
    if cfg.shaping.contains(&ShapingKind::Guide) && cfg.build_guide.is_none() {
        return Err(FullGameError::Plan(
            "势函数包含 guide 时需要 --build-guide 指定构筑指引文件".to_string(),
        ));
    }
    // 特征消融只改变网络输入，打印出来便于在长日志里确认本次训练口径。
    println!(
        "特征消融：{}",
        if cfg.ablate_features {
            "开启（R1–R6 扩展特征置零）"
        } else {
            "关闭"
        }
    );
    let index = CardIndex::build(catalog);
    let build_guide = match cfg.build_guide.as_deref() {
        Some(path) => Some(BuildGuide::load(path, catalog, &index).map_err(FullGameError::Plan)?),
        None => None,
    };
    if let Some(guide) = build_guide.as_ref() {
        println!(
            "构筑指引：{} 条核心组合（{}）",
            guide.core_count(),
            cfg.build_guide
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_default()
        );
    }
    let mut weights = seeded_weights(
        &cfg.model,
        index.card_count(),
        index.hero_count(),
        index.skill_count(),
        cfg.seed,
    );
    if let Some(recruit) = recruit {
        load_actor(&mut weights, recruit)?;
    }
    if let Some(board_value) = board_value {
        load_critic(&mut weights, board_value)?;
    }

    let mut league = League::new(cfg.seed ^ 0x1EA6_0E01, cfg.league_size);
    if let Some(recruit) = recruit {
        league.set_anchor(recruit.clone());
    }
    let mut env = FullEnv::new(catalog, league);

    // 续训从进度文件接着跑：只补剩余局数。没有进度记录时明确报错，
    // 不退回「再跑满全部局数」的旧行为；检查放在启动 worker 之前，失败不必拉起 Python。
    let saved_progress = if cfg.resume {
        let Some(saved) = crate::progress::load(run_dir).map_err(|error| {
            FullGameError::Io(format!(
                "读取训练进度 {} 失败：{error}",
                crate::progress::progress_path(run_dir).display()
            ))
        })?
        else {
            return Err(FullGameError::Plan(format!(
                "续训需要 {}，但运行目录 {} 没有进度记录；旧运行目录请用「重跑本阶段」",
                crate::progress::PROGRESS_FILE,
                run_dir.display()
            )));
        };
        if saved.episodes_done > cfg.episodes {
            return Err(FullGameError::Plan(format!(
                "进度记录已完成 {} 局，超过本次总预算 {} 局；请调大 --episodes 或换运行目录",
                saved.episodes_done, cfg.episodes
            )));
        }
        println!(
            "从进度续训：已完成 {} / {} 局，更新 {} 次",
            saved.episodes_done, cfg.episodes, saved.updates
        );
        Some(saved)
    } else {
        None
    };

    if !cfg.kl_coef.is_finite() || cfg.kl_coef < 0.0 {
        return Err(FullGameError::Plan(format!(
            "kl_coef 必须为非负有限数：{}",
            cfg.kl_coef
        )));
    }
    if cfg.kl_coef > 0.0 {
        let reference_path = cfg.reference_weights.as_ref().ok_or_else(|| {
            FullGameError::Plan("开启 kl_coef 需要提供参考策略权重路径".to_string())
        })?;
        let reference = Weights::load(reference_path)?;
        std::fs::create_dir_all(run_dir)
            .map_err(|error| FullGameError::Io(format!("创建运行目录失败：{error}")))?;
        reference.save(&run_dir.join(crate::trainer::REFERENCE_FILE))?;
    }
    let hello = hello_for(cfg, catalog, &index);
    let layout = production_layout();
    let mut trainer = Trainer::start(python, run_dir, &hello, &weights, layout, cfg.resume)?;
    if saved_progress.is_none() {
        // 只有全新运行才清旧进度；`Trainer::start` 已保证没有可续训的检查点。
        crate::progress::clear(run_dir)
            .map_err(|error| FullGameError::Io(format!("清理旧进度失败：{error}")))?;
    }

    let mut mix = MixSampler::new(cfg.recruit_mix);
    let mut coverage = Coverage::default();
    let mut returns = Vec::with_capacity(cfg.episodes);
    let mut placements = Vec::new();
    // 启发式座位的累计名次与学习者对它的胜率（Phase 1 A/B 用）；未启用时为空。
    let mut heuristic_places: Vec<f32> = Vec::new();
    let mut heuristic_games = 0usize;
    let mut heuristic_wins = 0usize;
    let mut episodes = match saved_progress.as_ref() {
        None => 0,
        Some(saved) => {
            let start =
                crate::progress::resume_start(saved.episodes_done, trainer.checkpoint_episodes());
            if start.episodes < start.saved {
                println!(
                    "从检查点续训：进度记录 {} 局领先检查点的 {} 局，回退到检查点补跑中间 {} 局",
                    start.saved,
                    start.episodes,
                    start.saved - start.episodes
                );
            } else if start.episodes > start.saved {
                println!(
                    "从检查点续训：检查点 {} 局领先进度记录的 {} 局，以检查点为准",
                    start.episodes, start.saved
                );
            }
            start.episodes
        }
    };
    let mut updates = saved_progress
        .as_ref()
        .map(|progress| progress.updates)
        .unwrap_or(0);
    crate::progress::print_progress(
        "八人完整对局",
        episodes,
        cfg.episodes,
        "局",
        Some(&format!("更新 {updates}")),
    );
    // 已提交批次数（含被 worker 跳过的块）；同步节拍用它推进，不能用 updates。
    let mut submitted = 0usize;
    let mut truncated_episodes = 0usize;
    let mut last_metrics = Metrics::default();
    // 真实更新训练到的决策总数；异步模式下由 worker 的 `decision_count` 累计。
    let mut transitions = 0usize;
    let shaping = shaping_for(cfg, board_value, &catalog.config, build_guide.as_ref());
    // R28：只有 profile 设置 `timing_log`；正式训练保持 None，没有额外时钟与锁。
    let timing_sink: Option<Arc<Mutex<Segments>>> = cfg
        .timing_log
        .as_ref()
        .map(|_| Arc::new(Mutex::new(Segments::default())));
    let mut timing_report = cfg.timing_log.as_ref().map(|_| TimingReport::default());
    let mut timing_round = 0usize;
    let mut pending_python: Option<PythonRound> = None;
    // 快照与检查点按局数进度触发：短链也保证有多种进度可选，不再依赖更新次数。
    let snapshot_stride = cfg.snapshot_stride();
    let checkpoint_stride = cfg.checkpoint_stride();
    let mut next_snapshot = snapshot_stride;
    let mut next_checkpoint = checkpoint_stride;
    while next_snapshot <= episodes {
        next_snapshot += snapshot_stride;
    }
    while next_checkpoint <= episodes {
        next_checkpoint += checkpoint_stride;
    }
    while episodes < cfg.episodes {
        // 每批采样前先落进度：中断时最多重跑最后一批，不会跳过未训练的局。
        crate::progress::save(
            run_dir,
            &crate::progress::RunProgress::new(episodes, updates),
        )
        .map_err(|error| FullGameError::Io(format!("写入训练进度失败：{error}")))?;
        // 检查更新上限前，先完成所有待处理的异步训练
        if let Some(max_updates) = cfg.max_updates {
            if updates >= max_updates {
                break;
            }
            // 如果接近上限，先 drain 所有待处理批次确保 updates 计数准确
            if updates + 3 >= max_updates {
                let results = trainer.drain_pending()?;
                if let Some(metrics) = average_trained(&results) {
                    last_metrics = metrics;
                    transitions += metrics.decisions as usize;
                    updates += 1;
                    check_weights(trainer.weights(), &format!("第 {updates} 次更新"))?;
                    let mean_placement = if placements.is_empty() {
                        0.0
                    } else {
                        placements.iter().sum::<f32>() / placements.len() as f32
                    };
                    let heuristic =
                        heuristic_log(&heuristic_places, heuristic_wins, heuristic_games);
                    let detail = format!(
                        "更新 {updates}，名次 {mean_placement:.2}，策略损失 {:.4}，价值损失 {:.4}，熵 {:.3}，clip {:.2}，决策 {:.0}{heuristic}",
                        last_metrics.policy_loss,
                        last_metrics.value_loss,
                        last_metrics.entropy,
                        last_metrics.clip_fraction,
                        last_metrics.decisions
                    );
                    crate::progress::print_progress(
                        "八人完整对局",
                        episodes,
                        cfg.episodes,
                        "局",
                        Some(&detail),
                    );
                    if episodes >= next_snapshot {
                        env.league_mut().add_snapshot(trainer.weights().clone());
                        while next_snapshot <= episodes {
                            next_snapshot += snapshot_stride;
                        }
                    }
                    if let Some(dir) = &cfg.checkpoint_dir
                        && episodes >= next_checkpoint
                    {
                        trainer.weights().save(
                            &dir.join(format!("{episodes:05}"))
                                .join(ai_model::WEIGHTS_FILE),
                        )?;
                        while next_checkpoint <= episodes {
                            next_checkpoint += checkpoint_stride;
                        }
                    }
                }
                if updates >= max_updates {
                    break;
                }
            }
        }
        // 上一轮的样本在本轮开始时落盘：跳过的轮次也能留下计时行。
        if let (Some(log), Some(sink), Some(report)) = (
            cfg.timing_log.as_deref(),
            timing_sink.as_ref(),
            timing_report.as_mut(),
        ) {
            flush_timing(log, &mut timing_round, sink, report, &mut pending_python)?;
        }
        let wanted = cfg.batch_episodes.min(cfg.episodes - episodes);
        // 先按局序固定每局的环境类型、种子与座位策略：联盟抽样只发生在主线程，
        // worker 只读预先算好的计划，随机序列与线程数无关。
        let mut tasks = Vec::with_capacity(wanted);
        // 整批共用一种环境：单座位构筑批必须靠整批 8 局凑够 `min_update_decisions`，
        // 逐局混入会让两类批次都不足阈值而被整批丢弃。
        let kinds = batch_env_kinds(&mut mix, wanted);
        for (offset, kind) in kinds.iter().copied().enumerate() {
            let episode_index = episodes + offset;
            let seed = cfg.seeds.start + (episode_index as u64 % span);
            let plan = match kind {
                EnvMix::Recruit => None,
                EnvMix::FullGame => {
                    let plan = plan_full_game_episode(
                        &mut env,
                        episode_index,
                        seed,
                        cfg.heuristic_seats,
                        cfg.shaping.len(),
                        &cfg.seat_strategies,
                        cfg.shaping.len(),
                    )?;
                    coverage.record(&plan, &cfg.shaping);
                    Some(plan)
                }
            };
            tasks.push(EpisodeTask {
                kind,
                episode_index,
                seed,
                plan,
            });
        }
        episodes += wanted;
        let snapshot = trainer.weights().clone();
        let outcomes = run_episodes_parallel(
            catalog,
            distribution,
            &heroes,
            board_value,
            cfg,
            &shaping,
            &tasks,
            &snapshot,
            timing_sink.clone(),
        )?;
        // 批次属于本轮更新：单座位构筑样本不能跨更新累积，否则旧策略数据被反复重训。
        let mut recruit_batch = empty_batch();
        let mut full_game_batch = empty_batch();
        let mut round_stats = RoundStatsAccumulator::default();
        for outcome in outcomes {
            round_stats.observe(&outcome);
            let detail = cfg
                .detail_out
                .as_ref()
                .and_then(|_| outcome.details.clone());
            match outcome.kind {
                EnvMix::Recruit => append_batch(&mut recruit_batch, outcome.batch),
                EnvMix::FullGame => {
                    append_batch(&mut full_game_batch, outcome.batch);
                    for (policy, won) in outcome.outcomes {
                        env.league_mut().record_outcome(policy, won);
                    }
                }
            }
            if outcome.completed {
                returns.push(outcome.episode_return);
            }
            match outcome.placement {
                Some(place) => placements.push(f32::from(place)),
                // 截断局没有名次，也没有终点奖励：回报与名次都不计入均值，
                // 只记数，避免统计被半局样本拉低。
                None if outcome.kind == EnvMix::FullGame => truncated_episodes += 1,
                None => {}
            }
            if let Some(learner_place) = outcome.placement {
                for seat in &outcome.heuristic_seats {
                    if let Some(Some(place)) = outcome.placements.get(usize::from(*seat)).copied() {
                        heuristic_places.push(f32::from(place));
                        heuristic_games += 1;
                        if learner_place < place {
                            heuristic_wins += 1;
                        }
                    }
                }
            }
            if let (Some(path), Some(detail)) = (&cfg.detail_out, detail.as_ref()) {
                crate::game_detail::append_detail(path, detail).map_err(|error| {
                    FullGameError::NoData(format!(
                        "写入训练逐局明细失败 {}：{error}",
                        path.display()
                    ))
                })?;
            }
        }
        let mut batches: Vec<&mut Batch> = Vec::new();
        if !full_game_batch.is_empty() {
            batches.push(&mut full_game_batch);
        }
        if !recruit_batch.is_empty() {
            recruit_batch.objective = Some(gae_objective(&recruit_batch, &cfg.ppo));
            batches.push(&mut recruit_batch);
        }
        if !batches.is_empty() {
            // 退火按已完成局数走：批次超过 worker 容量被切块时优化器步数会多出
            // 不少，按名义优化步数做分母会让退火提前到 floor；续训时 episodes
            // 从进度记录恢复，与不中断路径在同一局数处得到同一进度。
            let progress = annealing_progress(episodes as u64, cfg.episodes as u64);
            let options = SubmitOptions {
                checkpoint_every: None,
                lr: Some(cosine_lr(cfg.ppo.lr, cfg.lr_floor, progress)),
                entropy: Some(annealed_entropy(
                    cfg.ppo.entropy,
                    cfg.entropy_final,
                    progress,
                )),
                // worker 用同一温度计算 log-prob 与熵，保持重要性采样一致。
                sample_temperature: Some(cfg.sample_temperature),
                stats: Some(round_stats.stats()),
                episodes_done: Some(episodes),
                timing: timing_sink.is_some(),
            };
            // 一次逻辑更新只提交一批（整批同一环境）：八人完整对局按轨迹各自算好
            // 优势后整批提交，单座位构筑局单独成批；批次超过 worker 容量时在其内部
            // 切块，各块共享同一优化器状态。跳过块不计入指标平均、梯度决策数与
            // 更新计数，退火进度也不会因它推进。

            // 异步提交所有批次
            for batch in batches {
                let objective = batch
                    .objective
                    .as_ref()
                    .ok_or_else(|| FullGameError::NoData("批次缺少 objective".to_string()))?;
                trainer.submit_async(batch, objective, options)?;
                submitted += 1;
            }

            // 每 3 次提交同步一次权重，或在训练结束时。
            // 同步节拍按 submitted 推进：跳过块不增加 updates，用 updates 计算
            // 会停在非零余数上，之后再也不同步，采样权重冻结。
            let sync_every = 3;
            let should_sync = sync_due(submitted, sync_every) || episodes >= cfg.episodes;

            if !should_sync {
                continue;
            }
            // 等待所有待处理批次完成
            let results = trainer.drain_pending()?;
            let mean_placement = if placements.is_empty() {
                0.0
            } else {
                placements.iter().sum::<f32>() / placements.len() as f32
            };
            let Some(metrics) = average_trained(&results) else {
                println!("更新跳过：局 {episodes}（决策数不足或梯度非有限）");
                continue;
            };
            last_metrics = metrics;
            transitions += metrics.decisions as usize;
            updates += 1;
            check_weights(trainer.weights(), &format!("第 {updates} 次更新"))?;
            let heuristic = heuristic_log(&heuristic_places, heuristic_wins, heuristic_games);
            let detail = format!(
                "更新 {updates}，名次 {mean_placement:.2}，策略损失 {:.4}，价值损失 {:.4}，熵 {:.3}，clip {:.2}，决策 {:.0}{heuristic}",
                last_metrics.policy_loss,
                last_metrics.value_loss,
                last_metrics.entropy,
                last_metrics.clip_fraction,
                last_metrics.decisions
            );
            crate::progress::print_progress(
                "八人完整对局",
                episodes,
                cfg.episodes,
                "局",
                Some(&detail),
            );
            if episodes >= next_snapshot {
                env.league_mut().add_snapshot(trainer.weights().clone());
                while next_snapshot <= episodes {
                    next_snapshot += snapshot_stride;
                }
            }
            if let Some(dir) = &cfg.checkpoint_dir
                && episodes >= next_checkpoint
            {
                trainer.weights().save(
                    &dir.join(format!("{episodes:05}"))
                        .join(ai_model::WEIGHTS_FILE),
                )?;
                while next_checkpoint <= episodes {
                    next_checkpoint += checkpoint_stride;
                }
            }
        }
    }

    // 训练循环结束后，等待所有剩余的待处理批次（如果最后几轮不满 3 轮倍数）
    let _pending_results = trainer.drain_pending()?;
    crate::progress::save(
        run_dir,
        &crate::progress::RunProgress::new(episodes, updates),
    )
    .map_err(|error| FullGameError::Io(format!("写入训练进度失败：{error}")))?;
    // 循环内已按真实更新累计 transitions；这里只确保 worker 完成，剩余批次
    // 不计入 updates 与指标（与循环内口径一致）。

    let mean = |values: &[f32]| {
        if values.is_empty() {
            0.0
        } else {
            values.iter().sum::<f32>() / values.len() as f32
        }
    };
    if let (Some(log), Some(sink), Some(report)) = (
        cfg.timing_log.as_deref(),
        timing_sink.as_ref(),
        timing_report.as_mut(),
    ) {
        flush_timing(log, &mut timing_round, sink, report, &mut pending_python)?;
    }
    let weights = trainer.weights().clone();
    trainer.shutdown()?;
    // `max_updates` 只是上限：局数预算可能先耗尽（跳过的轮次同样消耗局数），
    // 此时不能把「少跑了若干次更新」静默当成成功。
    if let Some(max_updates) = cfg.max_updates
        && updates < max_updates
    {
        return Err(FullGameError::NoData(format!(
            "更新预算未达成：实际完成 {updates} 次，要求 {max_updates} 次；局数预算 {episodes} 已用完"
        )));
    }
    Ok(FullGameOutput {
        weights,
        episodes,
        updates,
        transitions,
        mean_placement: mean(&placements),
        mean_return: mean(&returns),
        snapshots: env.league().snapshot_count(),
        truncated_episodes,
        last_metrics,
        timing: timing_report,
        coverage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candidates::KeepAll;
    use crate::shaping::{ShapingKind, ShapingSet};

    /// 同步节拍不能被跳过块卡死：每轮提交 2 批时也要周期性触发。
    ///
    /// 旧公式 `(updates + batch_count) % 3` 在 updates 停滞后余数固定为 2，
    /// 从此不再同步；这里用累计提交数覆盖该场景。
    #[test]
    fn sync_due_advances_with_submitted_batches() {
        let mut submitted = 0;
        let mut syncs = 0;
        for _ in 0..9 {
            submitted += 2;
            if sync_due(submitted, 3) {
                syncs += 1;
            }
        }
        assert_eq!(syncs, 3, "累计提交 {submitted} 批应同步 3 次");
    }

    /// 配比器每批调用一次：10 个批次里 3 个单座位构筑批次。
    #[test]
    fn mix_sampler_recruits_three_of_ten_batches() {
        let mut mix = MixSampler::new(0.3);
        let recruits = (0..10).filter(|_| mix.pick() == EnvMix::Recruit).count();
        assert_eq!(recruits, 3, "10 个批次里 3 个单座位构筑批次");
    }

    /// 每批的环境类型只取一次配比结果：整批 8 局同环境，不能逐局重抽。
    #[test]
    fn batch_env_kinds_repeat_one_pick_per_batch() {
        let mut mix = MixSampler::new(0.3);
        let batches: Vec<Vec<EnvMix>> = (0..10).map(|_| batch_env_kinds(&mut mix, 8)).collect();
        for batch in &batches {
            assert_eq!(batch.len(), 8);
            assert!(
                batch.iter().all(|kind| *kind == batch[0]),
                "同一批内环境必须一致：{batch:?}"
            );
        }
        let recruits = batches
            .iter()
            .filter(|batch| batch[0] == EnvMix::Recruit)
            .count();
        assert_eq!(recruits, 3, "批次序列与直接调用配比器一致");
    }

    /// 跳过结果（数值为 null）不得以 0 参与平均：否则控制台熵被稀释，
    /// 与 `metrics.jsonl` 里的真实值不一致。
    #[test]
    fn average_trained_ignores_skipped_results() {
        use crate::bridge::RoundResult;

        let trained = RoundResult {
            round: 0,
            step: 0,
            metrics: serde_json::json!({
                "skipped": false, "decision_count": 600.0,
                "policy_loss": 0.5, "value_loss": 300.0,
                "entropy": 1.4, "clip_fraction": 0.1
            }),
        };
        let skipped = RoundResult {
            round: 1,
            step: 1,
            metrics: serde_json::json!({
                "skipped": true, "decision_count": 170.0,
                "policy_loss": null, "value_loss": null,
                "entropy": null, "clip_fraction": null
            }),
        };
        let metrics = average_trained(&[trained, skipped]).expect("有真实更新");
        assert!((metrics.entropy - 1.4).abs() < 1e-6, "跳过项不得拉低熵");
        assert!((metrics.value_loss - 300.0).abs() < 1e-6);
        assert!(
            (metrics.decisions - 600.0).abs() < 1e-6,
            "决策数只累计真实更新的"
        );

        let all_skipped = average_trained(&[RoundResult {
            round: 0,
            step: 0,
            metrics: serde_json::json!({"skipped": true}),
        }]);
        assert!(all_skipped.is_none(), "全部跳过必须返回 None");
    }

    /// 默认结构锁在 512x4x32：CLI、配置与真实训练都以这一份默认值为起点，
    /// 改动默认结构时必须同步三处，这个测试负责先报错。
    #[test]
    fn default_model_is_512_by_4() {
        let cfg = FullGameConfig::default();
        assert_eq!(cfg.model.hidden, 512);
        assert_eq!(cfg.model.layers, 4);
        assert_eq!(cfg.model.card_emb, 32);
    }

    /// 单元测试用小模型：默认规模只留给真实训练。
    fn small_model() -> ModelConfig {
        ModelConfig {
            obs_dim: ai_core::OBS_DIM,
            card_emb: 4,
            hidden: 16,
            layers: 1,
        }
    }

    fn catalog() -> Catalog {
        Catalog::from_json(
            include_str!("../../../data/current/cards.json"),
            include_str!("../../../data/current/heroes.json"),
            include_str!("../../../data/current/skills.json"),
            include_str!("../../../data/current/config.json"),
            include_str!("../../../data/current/taxonomy.json"),
        )
        .expect("卡表")
    }

    /// 棋盘估值只提供价值头；装载棋盘估值权重不得把演员（单座位构筑）主干覆盖成棋盘估值的随机主干。
    #[test]
    fn load_critic_keeps_actor_trunk() {
        let cfg = FullGameConfig {
            model: small_model(),
            ..FullGameConfig::default()
        };
        let index = ai_core::CardIndex::build(&catalog());
        let counts = (index.card_count(), index.hero_count(), index.skill_count());
        let mut actor = seeded_weights(&cfg.model, counts.0, counts.1, counts.2, 1);
        let board_value = seeded_weights(&cfg.model, counts.0, counts.1, counts.2, 999);
        assert_ne!(
            actor.tensors["trunk.0.weight"], board_value.tensors["trunk.0.weight"],
            "两个种子应产生不同主干"
        );
        let trunk = actor.tensors["trunk.0.weight"].clone();

        load_critic(&mut actor, &board_value).expect("装入价值头");
        assert_eq!(
            actor.tensors["trunk.0.weight"], trunk,
            "装载棋盘估值价值头不得覆盖演员主干"
        );
        for name in ["value.0.weight", "value.1.bias"] {
            assert_eq!(
                actor.tensors[name], board_value.tensors[name],
                "{name} 应来自棋盘估值"
            );
        }
    }

    /// 训练循环按「每座位每回合」限制站位：超过预算的站位不会成为候选。
    #[test]
    fn full_game_training_keeps_rearrange_within_budget() {
        use std::collections::BTreeMap;

        let catalog = catalog();
        let cfg = FullGameConfig {
            seeds: 0..8,
            model: small_model(),
            ..FullGameConfig::default()
        };
        let mut env = FullEnv::new(&catalog, League::new(cfg.seed, cfg.league_size));
        let index = ai_core::CardIndex::build(&catalog);
        let mut weights = seeded_weights(
            &cfg.model,
            index.card_count(),
            index.hero_count(),
            index.skill_count(),
            cfg.seed,
        );
        let mut rng = RandomPolicy::new(cfg.seed);
        let rearrange_kind = Action::Rearrange { from: 0, to: 0 }.kind_index();
        // 把类别头压向站位：否则初始策略可能整局都不选站位，用例就成了随机数运气的检验。
        let mut kind_bias = vec![0.0f32; ai_core::ACTION_KIND_SLOTS];
        kind_bias[usize::from(rearrange_kind)] = 1000.0;
        // 先站住棋盘：只偏好站位的话棋盘是空的，站位根本不会出现在候选里。
        kind_bias[usize::from(Action::Buy { slot: 0 }.kind_index())] = 900.0;
        weights.set("kind.bias", kind_bias);

        // 站位预算是「每座位每回合」的，所以每个座位必须单独计数，且逐局清零。
        let mut counted = false;
        let mut traces: Vec<SeatTrace> = (0..PLAYER_COUNT).map(|_| SeatTrace::new()).collect();
        for episode in 0..4usize {
            run_full_game_episode(
                &catalog,
                &mut env,
                &weights,
                &cfg.model,
                &KeepAll,
                &ShapingSet::disabled(),
                cfg.ppo.gamma,
                episode,
                episode as u64,
                &mut rng,
                &mut traces,
                cfg.max_steps_per_episode,
                cfg.max_rearrange,
                cfg.rearrange_dedupe,
            )
            .expect("对局应能跑完");
            let mut counts: BTreeMap<(u8, u8), usize> = BTreeMap::new();
            for trace in &traces {
                let batch = &trace.batch;
                for (row, choice) in batch.actions.iter().enumerate() {
                    if batch.candidates[row][*choice].kind != rearrange_kind {
                        continue;
                    }
                    let key = (batch.obs[row].turn, batch.obs[row].seat);
                    *counts.entry(key).or_default() += 1;
                }
            }
            for ((turn, seat), count) in counts {
                counted = true;
                assert!(
                    count <= ai_core::MAX_REARRANGE_PER_TURN,
                    "回合 {turn} 座位 {seat} 站位 {count} 次，超过预算"
                );
            }
        }
        assert!(counted, "短训练应出现站位决策");
    }

    /// 学习者不是最后行动者时，也必须恰有一条带名次奖励的终局 transition，
    /// 否则 GAE 会跨局 bootstrap，名次目标根本不进入损失。
    #[test]
    fn every_learner_episode_ends_with_one_terminal_transition() {
        let catalog = catalog();
        let cfg = FullGameConfig {
            seeds: 0..8,
            model: small_model(),
            ..FullGameConfig::default()
        };
        let mut env = FullEnv::new(&catalog, League::new(cfg.seed, cfg.league_size));
        let index = ai_core::CardIndex::build(&catalog);
        let weights = seeded_weights(
            &cfg.model,
            index.card_count(),
            index.hero_count(),
            index.skill_count(),
            cfg.seed,
        );
        let mut rng = RandomPolicy::new(cfg.seed);

        let mut traces: Vec<SeatTrace> = (0..PLAYER_COUNT).map(|_| SeatTrace::new()).collect();
        for episode in 0..8usize {
            let (episode_return, placement) = run_full_game_episode(
                &catalog,
                &mut env,
                &weights,
                &cfg.model,
                &KeepAll,
                &ShapingSet::disabled(),
                cfg.ppo.gamma,
                episode,
                episode as u64,
                &mut rng,
                &mut traces,
                cfg.max_steps_per_episode,
                cfg.max_rearrange,
                cfg.rearrange_dedupe,
            )
            .expect("对局应能跑完");
            let place = placement.expect("终局应有名次");
            let expected = (PLAYER_COUNT as f32 - f32::from(place)) / (PLAYER_COUNT as f32 - 1.0);
            // 空联盟下所有座位都归当前策略，每一份轨迹都要独立收尾。
            let mut nonempty = 0;
            for (seat, trace) in traces.iter().enumerate() {
                let batch = &trace.batch;
                if batch.is_empty() {
                    continue;
                }
                nonempty += 1;
                let dones: Vec<usize> = batch
                    .dones
                    .iter()
                    .enumerate()
                    .filter(|(_, done)| **done)
                    .map(|(row, _)| row)
                    .collect();
                assert_eq!(
                    dones.len(),
                    1,
                    "第 {episode} 局座位 {seat} 应恰有一条终局 transition"
                );
                assert_eq!(
                    dones[0],
                    batch.len() - 1,
                    "座位 {seat} 的终局 transition 应在最末"
                );
                let seat_place = env.placement(seat as Seat);
                let seat_expected = seat_place
                    .map(|place| {
                        (PLAYER_COUNT as f32 - f32::from(place)) / (PLAYER_COUNT as f32 - 1.0)
                    })
                    .unwrap_or(0.0);
                // 终局奖励就是名次奖励；若这一手不是 End，还要扣一次时间成本。
                let terminal = batch.rewards[dones[0]];
                assert!(
                    (terminal - seat_expected).abs() < 1e-6
                        || (terminal - (seat_expected - STEP_COST)).abs() < 1e-6,
                    "座位 {seat} 的终局奖励应为名次奖励（或再扣一次时间成本）：{terminal} vs {seat_expected}"
                );
                // 非终局决策只带时间成本：要么 0，要么 −STEP_COST。
                for reward in batch.rewards.iter().take(batch.len() - 1) {
                    assert!(
                        reward.abs() < 1e-6 || (*reward + STEP_COST).abs() < 1e-6,
                        "座位 {seat} 非终局决策的奖励只能是 0 或 −{STEP_COST}，实际 {reward}"
                    );
                }
                assert!(
                    trace.episode_return <= seat_expected + 1e-6,
                    "座位 {seat} 的对局回报不应高于终局奖励：{} vs {seat_expected}",
                    trace.episode_return
                );
                assert!(
                    trace.episode_return >= seat_expected - STEP_COST * batch.len() as f32 - 1e-6,
                    "座位 {seat} 的对局回报最多扣掉每个决策的时间成本：{} vs {seat_expected}",
                    trace.episode_return
                );
            }
            assert!(nonempty > 1, "空联盟下应有多个座位同时受控");

            assert!(
                episode_return <= expected + 1e-6,
                "学习者回报不应高于终局奖励：{episode_return} vs {expected}"
            );
        }
    }

    /// 非最后行动者的末决策只就地补终局奖励与 done，不重复追加一条 transition。
    #[test]
    fn finalizing_terminal_trace_rewrites_last_transition_in_place() {
        let mut trace = SeatTrace::new();
        for step in 0..2 {
            trace.last_index = Some(trace.batch.len());
            record(
                &mut trace.batch,
                Observation::default(),
                0,
                vec![true],
                -0.25,
                0.1,
                -0.0005 * step as f32,
                false,
                Vec::new(),
            );
        }
        assert_eq!(trace.batch.len(), 2);
        finalize_terminal_trace(&mut trace, 0.75);
        assert_eq!(trace.batch.len(), 2, "不得追加重复的末决策");
        assert_eq!(trace.batch.rewards, vec![0.0, 0.7495]);
        assert_eq!(trace.batch.dones, vec![false, true]);
        assert!((trace.episode_return - 0.75).abs() < 1e-6);
        // 再次收尾必须幂等：不能把名次奖励加两遍。
        finalize_terminal_trace(&mut trace, 0.75);
        assert_eq!(trace.batch.len(), 2);
        assert_eq!(trace.batch.rewards, vec![0.0, 0.7495]);
        assert!((trace.episode_return - 0.75).abs() < 1e-6);
    }

    /// 空联盟里的每个座位都抽到 `Current`：它们都在用同一份策略出招，
    /// 这些轨迹必须全部进 batch，否则样本量白白丢了一大半。
    #[test]
    fn all_current_policy_seats_contribute() {
        let catalog = catalog();
        let cfg = FullGameConfig {
            seeds: 0..8,
            model: small_model(),
            ..FullGameConfig::default()
        };
        let mut env = FullEnv::new(&catalog, League::new(cfg.seed, cfg.league_size));
        let index = ai_core::CardIndex::build(&catalog);
        let weights = seeded_weights(
            &cfg.model,
            index.card_count(),
            index.hero_count(),
            index.skill_count(),
            cfg.seed,
        );
        let mut rng = RandomPolicy::new(cfg.seed);
        let mut traces: Vec<SeatTrace> = (0..PLAYER_COUNT).map(|_| SeatTrace::new()).collect();

        run_full_game_episode(
            &catalog,
            &mut env,
            &weights,
            &cfg.model,
            &KeepAll,
            &ShapingSet::disabled(),
            cfg.ppo.gamma,
            0,
            0,
            &mut rng,
            &mut traces,
            cfg.max_steps_per_episode,
            cfg.max_rearrange,
            cfg.rearrange_dedupe,
        )
        .expect("对局应能跑完");

        let contributing: Vec<usize> = traces
            .iter()
            .enumerate()
            .filter(|(_, trace)| !trace.batch.is_empty())
            .map(|(seat, _)| seat)
            .collect();
        assert!(
            contributing.len() > 1,
            "空联盟下应有多个座位贡献样本，实际 {contributing:?}"
        );
        for seat in contributing {
            let dones = traces[seat]
                .batch
                .dones
                .iter()
                .filter(|done| **done)
                .count();
            assert_eq!(dones, 1, "座位 {seat} 的轨迹应恰有一条终局 transition");
        }
    }

    /// 采样用的初始权重：结构与目录计数来自配置，种子固定。
    fn initial_weights(cfg: &FullGameConfig, catalog: &Catalog) -> Weights {
        let index = ai_core::CardIndex::build(catalog);
        seeded_weights(
            &cfg.model,
            index.card_count(),
            index.hero_count(),
            index.skill_count(),
            cfg.seed,
        )
    }

    /// 直接跑一批八人完整对局采样（不经过 Python worker），用于采样侧的不变量测试。
    fn sample_episodes(
        catalog: &Catalog,
        cfg: &FullGameConfig,
        weights: &Weights,
        episodes: usize,
    ) -> Vec<EpisodeOutcome> {
        let heroes: Vec<String> = catalog.heroes.keys().cloned().collect();
        let mut env = FullEnv::new(catalog, League::new(0, 0));
        let mut tasks = Vec::with_capacity(episodes);
        for index in 0..episodes {
            let plan = plan_full_game_episode(
                &mut env,
                index,
                index as u64,
                cfg.heuristic_seats,
                cfg.shaping.len(),
                &cfg.seat_strategies,
                cfg.shaping.len(),
            )
            .expect("座位计划");
            tasks.push(EpisodeTask {
                kind: EnvMix::FullGame,
                episode_index: index,
                seed: index as u64,
                plan: Some(plan),
            });
        }
        run_episodes_parallel(
            catalog,
            &[],
            &heroes,
            None,
            cfg,
            &ShapingSet::disabled(),
            &tasks,
            weights,
            None,
        )
        .expect("采样应能跑完")
    }

    fn assert_same_samples(first: &[EpisodeOutcome], second: &[EpisodeOutcome]) {
        assert_eq!(first.len(), second.len(), "局数不一致");
        for (position, (a, b)) in first.iter().zip(second).enumerate() {
            assert_eq!(a.batch, b.batch, "第 {position} 局批次不一致");
            assert_eq!(
                a.episode_return.to_bits(),
                b.episode_return.to_bits(),
                "第 {position} 局回报不一致"
            );
            assert_eq!(a.placement, b.placement, "第 {position} 局名次不一致");
        }
    }

    /// 采样并行度只影响速度：同一 seed 下 1 线程与 4 线程必须得到完全相同的轨迹。
    ///
    /// 每局用自己的随机流、联盟抽样固定在主线程，worker 之间没有共享可变状态，
    /// 所以合并顺序与调度顺序都不影响结果。
    #[test]
    fn parallel_sampling_is_thread_count_invariant() {
        let catalog = catalog();
        let base = FullGameConfig {
            seeds: 0..2,
            episodes: 2,
            batch_episodes: 2,
            recruit_mix: 0.0,
            model: small_model(),
            sample_threads: 1,
            ..FullGameConfig::default()
        };
        let weights = initial_weights(&base, &catalog);
        let single = sample_episodes(&catalog, &base, &weights, 2);
        let multi = sample_episodes(
            &catalog,
            &FullGameConfig {
                sample_threads: 4,
                ..base.clone()
            },
            &weights,
            2,
        );
        assert_same_samples(&single, &multi);
    }

    /// 剪枝是纯过滤：同一 seed 下两次采样必须逐位一致，剪枝本身不引入随机性。
    #[test]
    fn candidate_prune_is_deterministic() {
        let catalog = catalog();
        let cfg = FullGameConfig {
            seeds: 0..2,
            episodes: 2,
            batch_episodes: 2,
            recruit_mix: 0.0,
            model: small_model(),
            sample_threads: 1,
            candidate_prune: true,
            ..FullGameConfig::default()
        };
        let weights = initial_weights(&cfg, &catalog);
        let first = sample_episodes(&catalog, &cfg, &weights, 2);
        let second = sample_episodes(&catalog, &cfg, &weights, 2);
        assert_same_samples(&first, &second);
    }

    /// 站位去重是纯过滤：同一 seed 下两次采样必须逐位一致，开关本身不引入随机性。
    #[test]
    fn rearrange_dedupe_is_deterministic() {
        let catalog = catalog();
        for dedupe in [true, false] {
            let cfg = FullGameConfig {
                seeds: 0..2,
                episodes: 2,
                batch_episodes: 2,
                recruit_mix: 0.0,
                model: small_model(),
                sample_threads: 1,
                rearrange_dedupe: dedupe,
                ..FullGameConfig::default()
            };
            let weights = initial_weights(&cfg, &catalog);
            let first = sample_episodes(&catalog, &cfg, &weights, 2);
            let second = sample_episodes(&catalog, &cfg, &weights, 2);
            assert_same_samples(&first, &second);
        }
    }

    /// 过滤器把候选清空时回退到不剪枝：不得 panic，也不得空转。
    #[test]
    fn empty_candidates_fall_back_to_unpruned() {
        struct DropAll;
        impl CandidateFilter for DropAll {
            fn keep(&self, _: &rule_engine::state::GameState, _: Seat, _: &Action) -> bool {
                false
            }
        }

        let catalog = catalog();
        let cfg = FullGameConfig {
            seeds: 0..2,
            model: small_model(),
            ..FullGameConfig::default()
        };
        let mut env = FullEnv::new(&catalog, League::new(cfg.seed, cfg.league_size));
        let weights = initial_weights(&cfg, &catalog);
        let mut rng = RandomPolicy::new(cfg.seed);
        let mut traces: Vec<SeatTrace> = (0..PLAYER_COUNT).map(|_| SeatTrace::new()).collect();

        run_full_game_episode(
            &catalog,
            &mut env,
            &weights,
            &cfg.model,
            &DropAll,
            &ShapingSet::disabled(),
            cfg.ppo.gamma,
            0,
            0,
            &mut rng,
            &mut traces,
            cfg.max_steps_per_episode,
            cfg.max_rearrange,
            cfg.rearrange_dedupe,
        )
        .expect("全丢弃过滤器应回退到不剪枝并跑完");

        assert!(
            traces.iter().any(|trace| !trace.batch.is_empty()),
            "回退后仍应有决策进入批次"
        );
    }

    /// `cfg.shaping` 必须真正决定奖励流。
    ///
    /// 同一 seed 下动作采样与 `select` 无关，两种模式只应差塑形项；若 `shaping_for`
    /// 写死学习型（或忽略 `cfg.shaping`），两条奖励流会逐项相同，本用例失败。
    #[test]
    fn config_shaping_kind_reaches_reward_stream() {
        let catalog = catalog();
        let learned_cfg = FullGameConfig {
            seeds: 0..1,
            model: small_model(),
            recruit_mix: 0.0,
            // 默认是三项列表，这里必须显式选单值，否则两条奖励流同源。
            shaping: vec![ShapingKind::Learned],
            ..FullGameConfig::default()
        };
        let rule_cfg = FullGameConfig {
            shaping: vec![ShapingKind::Rule],
            ..learned_cfg.clone()
        };
        let weights = initial_weights(&learned_cfg, &catalog);

        let rewards = |cfg: &FullGameConfig| {
            let mut env = FullEnv::new(&catalog, League::new(cfg.seed, cfg.league_size));
            let mut rng = RandomPolicy::new(cfg.seed);
            let mut traces: Vec<SeatTrace> = (0..PLAYER_COUNT).map(|_| SeatTrace::new()).collect();
            run_full_game_episode(
                &catalog,
                &mut env,
                &weights,
                &cfg.model,
                &KeepAll,
                &shaping_for(cfg, Some(&weights), &catalog.config, None),
                cfg.ppo.gamma,
                0,
                0,
                &mut rng,
                &mut traces,
                cfg.max_steps_per_episode,
                cfg.max_rearrange,
                cfg.rearrange_dedupe,
            )
            .expect("对局应能跑完");
            traces
                .iter()
                .flat_map(|trace| trace.batch.rewards.iter().copied())
                .collect::<Vec<f32>>()
        };

        let learned = rewards(&learned_cfg);
        let rule = rewards(&rule_cfg);
        assert_eq!(learned.len(), rule.len(), "同一 seed 下决策数应一致");
        assert!(
            learned.iter().zip(&rule).any(|(a, b)| (a - b).abs() > 1e-6),
            "规则型与学习型的奖励流不应完全相同"
        );
    }

    /// profile 通过 `worker_checkpoint_every` 关掉 worker 检查点；正式训练仍用默认频率。
    #[test]
    fn hello_for_uses_configured_worker_checkpoint_frequency() {
        let catalog = catalog();
        let index = ai_core::CardIndex::build(&catalog);
        let profile_cfg = FullGameConfig {
            model: small_model(),
            worker_checkpoint_every: Some(usize::MAX),
            ..FullGameConfig::default()
        };
        assert_eq!(
            hello_for(&profile_cfg, &catalog, &index).checkpoint_every,
            Some(usize::MAX)
        );
        let training_cfg = FullGameConfig {
            model: small_model(),
            ..FullGameConfig::default()
        };
        assert_eq!(
            hello_for(&training_cfg, &catalog, &index).checkpoint_every,
            None,
            "正式训练不应改变 worker 的默认检查点频率"
        );
    }

    fn unique_run_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("系统时钟")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "ai-train-full_game-{tag}-{}-{nanos}",
            std::process::id()
        ))
    }

    fn real_python() -> PathBuf {
        let path = crate::bridge::python_interpreter();
        assert!(
            path.is_file(),
            "端到端测试需要 {}；先运行 make ai-python-setup（或设置 AI_TRAIN_PYTHON）",
            path.display()
        );
        path
    }

    fn metrics_rows(run_dir: &Path) -> Vec<serde_json::Value> {
        let path = run_dir.join("metrics.jsonl");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("读取 {} 失败：{error}", path.display()));
        text.lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).expect("metrics 行应为 JSON"))
            .collect()
    }

    /// 快照与检查点间隔按局数记账：默认四等分总局数，显式值优先。
    #[test]
    fn snapshot_stride_scales_with_episodes() {
        let auto = FullGameConfig {
            episodes: 200,
            snapshot_every: 0,
            checkpoint_every: 0,
            ..FullGameConfig::default()
        };
        assert_eq!(auto.snapshot_stride(), 50, "200 局应每 50 局一份快照");
        assert_eq!(auto.checkpoint_stride(), 50, "检查点默认跟随快照");

        let explicit = FullGameConfig {
            episodes: 200,
            snapshot_every: 7,
            checkpoint_every: 3,
            ..FullGameConfig::default()
        };
        assert_eq!(explicit.snapshot_stride(), 7);
        assert_eq!(explicit.checkpoint_stride(), 3);
    }

    /// 续训退火按已完成局数计算，与不中断训练在同一局数处一致。
    ///
    /// 场景：首次跑 `episodes=4` 但在 `max_updates=2` 处停下（模拟训练到一半），
    /// 用同一份配置续训。续训首个批次的退火进度应为 `3/4`（已完成 3 局 / 计划 4 局），
    /// 与不中断路径在同一局数的进度一致；批次切块多出的优化器步数不影响退火。
    #[test]
    fn resume_keeps_annealing_progress_by_episodes() {
        let python = real_python();
        let root = unique_run_dir("plan");
        let run_dir = root.join("run");
        let catalog = catalog();
        let cfg = FullGameConfig {
            episodes: 4,
            batch_episodes: 1,
            recruit_mix: 0.0,
            league_size: 2,
            // 远离总局数，等价于关闭快照（0 现在是「自动四等分」）。
            snapshot_every: 100,
            seeds: 0..16,
            sample_threads: 1,
            model: small_model(),
            // 只验证编排与退火口径；把单局截短，避免每轮 1000+ 决策的采样成本。
            max_steps_per_episode: 64,
            max_updates: Some(2),
            worker_checkpoint_every: Some(1),
            ppo: PpoConfig {
                epochs: 1,
                min_update_decisions: 1,
                ..PpoConfig::default()
            },
            ..FullGameConfig::default()
        };
        train_full_game(&catalog, &[], None, None, &cfg, &python, &run_dir)
            .expect("首次训练应跑完更新预算");

        let before = metrics_rows(&run_dir);
        let first_lr = before[0]["lr"].as_f64().expect("metrics 行应带 lr") as f32;
        let expected_first = cosine_lr(cfg.ppo.lr, cfg.lr_floor, 1.0 / 4.0);
        assert!(
            (first_lr - expected_first).abs() < 1e-7,
            "首个批次按 1/4 局数进度退火：期望 {expected_first}，实际 {first_lr}"
        );

        let resumed_cfg = FullGameConfig {
            resume: true,
            // `max_updates` 是会话内绝对上限；首次运行已用掉 2 次，续训不再设上限。
            max_updates: None,
            ..cfg.clone()
        };
        let progress = crate::progress::load(&run_dir)
            .expect("读取进度")
            .expect("首次运行应写进度");
        assert_eq!(progress.episodes_done, 2, "首次运行因更新上限停在 2 局");
        train_full_game(&catalog, &[], None, None, &resumed_cfg, &python, &run_dir)
            .expect("续训应跑完剩余局数");
        assert_eq!(
            crate::progress::load(&run_dir)
                .expect("读取进度")
                .expect("续训后应有进度")
                .episodes_done,
            4,
            "续训只补剩余局数，结束时总进度等于总预算"
        );
        let after = metrics_rows(&run_dir);
        let resumed_row = after.get(before.len()).expect("续训应追加 metrics 行");
        let observed = resumed_row["lr"].as_f64().expect("metrics 行应带 lr") as f32;
        let expected = cosine_lr(cfg.ppo.lr, cfg.lr_floor, 3.0 / 4.0);
        assert!(
            (observed - expected).abs() < 1e-7,
            "续训首个批次按 3/4 局数进度退火：期望 {expected}，实际 {observed}"
        );
        let final_row = after.last().expect("续训应跑到结束");
        let final_lr = final_row["lr"].as_f64().expect("metrics 行应带 lr") as f32;
        let expected_final = cosine_lr(cfg.ppo.lr, cfg.lr_floor, 1.0);
        assert!(
            (final_lr - expected_final).abs() < 1e-7,
            "最后一个批次到达进度 1.0：期望 {expected_final}，实际 {final_lr}"
        );

        std::fs::remove_dir_all(&root).ok();
    }

    /// 续训缺少进度记录时直接报错，不拉起 Python worker。
    #[test]
    fn resume_without_progress_file_reports_plan_error() {
        let root = unique_run_dir("no-progress");
        let run_dir = root.join("run");
        std::fs::create_dir_all(&run_dir).expect("创建目录");
        let catalog = catalog();
        let cfg = FullGameConfig {
            episodes: 1,
            recruit_mix: 0.0,
            resume: true,
            sample_threads: 1,
            model: small_model(),
            max_steps_per_episode: 4,
            ..FullGameConfig::default()
        };
        let error = train_full_game(
            &catalog,
            &[],
            None,
            None,
            &cfg,
            Path::new("/nonexistent/python"),
            &run_dir,
        )
        .expect_err("缺少进度必须报错");
        assert!(error.to_string().contains("进度记录"), "{error}");
        std::fs::remove_dir_all(&root).ok();
    }

    /// 配置的弱贪心/启发式座位能实际跑完对局并写进逐局明细角色。
    #[test]
    fn configured_seat_strategies_run_and_record_roles() {
        let catalog = catalog();
        let mut seat_strategies = SeatStrategyConfig::default();
        seat_strategies
            .apply_assignment("1=weak_greedy")
            .expect("座位 1");
        seat_strategies
            .apply_assignment("2=heuristic")
            .expect("座位 2");
        let cfg = FullGameConfig {
            seeds: 0..2,
            episodes: 2,
            batch_episodes: 2,
            recruit_mix: 0.0,
            model: small_model(),
            sample_threads: 1,
            max_steps_per_episode: 64,
            heuristic_seats: 0,
            seat_strategies,
            detail_out: Some(unique_run_dir("seat-strategy-role").join("train-games.jsonl")),
            ..FullGameConfig::default()
        };
        let weights = initial_weights(&cfg, &catalog);
        let outcomes = sample_episodes(&catalog, &cfg, &weights, 2);
        let roles: Vec<String> = outcomes
            .iter()
            .filter_map(|outcome| outcome.details.as_ref())
            .flat_map(|detail| detail.seats.iter().map(|seat| seat.role.clone()))
            .collect();
        assert!(
            roles.iter().any(|role| role == "weak_greedy"),
            "配置的弱贪心座位应写入明细角色：{roles:?}"
        );
        assert!(
            roles.iter().any(|role| role == "heuristic"),
            "配置的启发式座位应写入明细角色：{roles:?}"
        );
    }
}

#[cfg(test)]
mod shaping_tests {
    use super::*;

    /// 终局没有后继状态，塑形项必须为 0；非终局才是 `γΦ(s') − Φ(s)`。
    #[test]
    fn shaping_reward_is_zero_for_terminal_states() {
        assert_eq!(shaping_reward(1.0, 2.0, 0.9, true), 0.0);
        let shaped = shaping_reward(1.0, 2.0, 0.9, false);
        assert!(
            (shaped - 0.8).abs() < 1e-6,
            "非终局塑形应为 0.8，实际 {shaped}"
        );
        let negative = shaping_reward(2.0, 1.0, 0.5, false);
        assert!(
            (negative + 1.5).abs() < 1e-6,
            "势函数下降应为负，实际 {negative}"
        );
    }
}

#[cfg(test)]
mod grpo_tests {
    use super::*;

    fn grpo_config() -> PpoConfig {
        PpoConfig {
            objective: Objective::Grpo,
            ..PpoConfig::default()
        }
    }

    /// 同一开局里由当前策略控制的座位成一组：组内相对优势铺到每条决策，
    /// 并完一遍后各座位轨迹清空（否则下一次更新只剩最后一局）。
    #[test]
    fn grpo_groups_current_seats_per_opening() {
        let mut traces: Vec<SeatTrace> = (0..PLAYER_COUNT).map(|_| SeatTrace::new()).collect();
        traces[0].episode_return = 3.0;
        traces[0].batch.obs = vec![Observation::default(); 2];
        traces[5].episode_return = 1.0;
        traces[5].batch.obs = vec![Observation::default(); 3];
        let mut target = empty_batch();

        finish_full_game_episode(&mut traces, &grpo_config(), &mut target);

        let objective = target.objective.as_ref().expect("应写入优势");
        assert_eq!(objective.advantages.len(), 5, "两个座位的决策都进批次");
        assert!(
            traces.iter().all(|trace| trace.batch.is_empty()),
            "并完必须清空"
        );
        let first = objective.advantages[0];
        let second = objective.advantages[2];
        assert!(
            (objective.advantages[0] - objective.advantages[1]).abs() < 1e-6
                && (objective.advantages[2] - objective.advantages[4]).abs() < 1e-6,
            "同一座位的每条决策共享一条组内优势"
        );
        assert!(
            first > 0.0 && second < 0.0,
            "回报高的座位优势为正：{first} vs {second}"
        );
        assert!(
            (first + second).abs() < 1e-6,
            "组内优势均值为 0，实际 {}",
            first + second
        );
    }

    /// 组里只有一份轨迹时没有可比较的对象，继续走 GAE（并单独归一化）。
    #[test]
    fn single_member_group_stays_on_gae() {
        let mut traces: Vec<SeatTrace> = (0..PLAYER_COUNT).map(|_| SeatTrace::new()).collect();
        traces[2].episode_return = 0.5;
        traces[2].batch.obs = vec![Observation::default(); 1];
        traces[2].batch.values = vec![0.5];
        traces[2].batch.rewards = vec![1.0];
        traces[2].batch.dones = vec![true];
        let mut target = empty_batch();
        let cfg = PpoConfig {
            gamma: 1.0,
            lambda: 1.0,
            ..grpo_config()
        };

        finish_full_game_episode(&mut traces, &cfg, &mut target);

        let objective = target.objective.as_ref().expect("GAE 也要写优势");
        assert_eq!(objective.advantages.len(), 1);
        // 单样本不做归一化，优势就是这一条的 GAE；价值目标仍是 GAE 回报 1.0。
        assert!(
            (objective.advantages[0] - 0.5).abs() < 1e-6,
            "优势 {}",
            objective.advantages[0]
        );
        assert!(
            (objective.returns[0] - 1.0).abs() < 1e-6,
            "回报 {}",
            objective.returns[0]
        );
    }

    /// 跳过块的三个 0 不是耗时样本，不能把 Python 百分位拉到 0。
    #[test]
    fn skipped_python_timing_is_not_recorded_as_sample() {
        let mut round = PythonRound::default();
        round.push(PythonTiming::default());
        assert!(round.is_empty(), "全 0 的跳过块不应留下样本");
        round.push(PythonTiming {
            forward_us: 1.5,
            backward_us: 2.5,
            optimizer_us: 0.4,
        });
        assert_eq!(round.forward_us, vec![2]);
        assert_eq!(round.backward_us, vec![3]);
        assert_eq!(round.optimizer_us, vec![0]);
    }

    /// 多局并进同一批时，前几局的轨迹不能丢：整轮批次的决策数等于各局之和。
    #[test]
    fn batch_merging_keeps_earlier_episodes() {
        let mut target = empty_batch();
        let mut traces: Vec<SeatTrace> = (0..PLAYER_COUNT).map(|_| SeatTrace::new()).collect();
        let cfg = PpoConfig::default();
        for length in [2usize, 3] {
            for trace in traces.iter_mut() {
                *trace = SeatTrace::new();
            }
            traces[0].batch.obs = vec![Observation::default(); length];
            finish_full_game_episode(&mut traces, &cfg, &mut target);
        }
        assert_eq!(target.len(), 5, "两局 2 + 3 条决策都要保留");
    }

    /// 单座位构筑的 Python 样本本来就是微秒：表格再除 1000 会把 3.9 秒的更新显示成 3.9 毫秒。
    /// 用真实 profile 的量级锁住单位，避免再次静默回归。
    #[test]
    fn timing_table_keeps_python_microseconds_without_rescaling() {
        let report = TimingReport {
            rust: Segments::from_samples(&[3_942_904]),
            python_forward_us: vec![3_942_904],
            python_backward_us: vec![26_328_733],
            python_optimizer_us: vec![26_930],
        };
        let table = report.table();
        let line = |prefix: &str| {
            table
                .lines()
                .find(|line| line.starts_with(prefix))
                .unwrap_or_else(|| panic!("缺少 {prefix} 行：\n{table}"))
                .to_string()
        };
        assert!(
            line("python_forward").contains("3942904.0"),
            "forward 应按微秒原样显示：{}",
            line("python_forward")
        );
        assert!(
            line("python_backward").contains("26328733.0"),
            "backward 应按微秒原样显示：{}",
            line("python_backward")
        );
        assert!(
            line("python_optimizer").contains("26930.0"),
            "optimizer 应按微秒原样显示：{}",
            line("python_optimizer")
        );
        assert!(
            line("batch").contains("3942.9"),
            "Rust 纳秒应折算成微秒：{}",
            line("batch")
        );
    }

    /// 提交的两个部分必须分行：transport 是 Rust 传输，wait 含 Python 时间。
    #[test]
    fn timing_table_separates_submit_transport_and_wait() {
        let mut rust = Segments::default();
        rust.push(Segment::SubmitTransport, 2_500_000);
        rust.push(Segment::SubmitWait, 30_000_000);
        let report = TimingReport {
            rust,
            ..TimingReport::default()
        };
        let table = report.table();
        let line = |prefix: &str| {
            table
                .lines()
                .find(|line| line.starts_with(prefix))
                .unwrap_or_else(|| panic!("缺少 {prefix} 行：\n{table}"))
                .to_string()
        };
        assert!(
            line("submit_transport").contains("2500.0"),
            "{}",
            line("submit_transport")
        );
        assert!(
            line("submit_wait").contains("30000.0"),
            "{}",
            line("submit_wait")
        );
        assert!(
            table.contains("submit_wait 含 Python"),
            "表注必须说明 wait 与 python_* 重叠：\n{table}"
        );
    }

    fn round_outcome(
        kind: EnvMix,
        placement: Option<u8>,
        placements: Vec<Option<u8>>,
        learner: Option<Seat>,
        rearranges: usize,
        no_op_rearranges: usize,
    ) -> EpisodeOutcome {
        // 旧夹具只有主学习者一个受控座位。
        let controlled = placements
            .iter()
            .enumerate()
            .map(|(index, _)| Some(index as Seat) == learner)
            .collect();
        round_outcome_with_controlled(
            kind,
            placement,
            placements,
            controlled,
            rearranges,
            no_op_rearranges,
        )
    }

    /// 指定受控座位的对局结果；用于验证多 `current` 座位的统计口径。
    fn round_outcome_with_controlled(
        kind: EnvMix,
        placement: Option<u8>,
        placements: Vec<Option<u8>>,
        controlled: Vec<bool>,
        rearranges: usize,
        no_op_rearranges: usize,
    ) -> EpisodeOutcome {
        EpisodeOutcome {
            kind,
            batch: empty_batch(),
            episode_return: 0.0,
            completed: placement.is_some(),
            placement,
            outcomes: Vec::new(),
            stats: SampleStats {
                decisions: rearranges,
                rearranges,
                no_op_rearranges,
                heuristic_decisions: 0,
                heuristic_mean_placement: 0.0,
            },
            placements,
            controlled,
            heuristic_seats: Vec::new(),
            details: None,
        }
    }

    fn close(actual: Option<f64>, expected: f64) -> bool {
        actual.is_some_and(|value| (value - expected).abs() < 1e-6)
    }

    /// 本轮只有单座位构筑局时，四项八人完整对局统计都必须是 `None`，不能编造 0。
    #[test]
    fn round_stats_are_null_for_recruit_only_round() {
        let mut accumulator = RoundStatsAccumulator::default();
        accumulator.observe(&round_outcome(
            EnvMix::Recruit,
            Some(1),
            Vec::new(),
            None,
            2,
            1,
        ));
        let stats = accumulator.stats();
        assert_eq!(stats.truncation_rate, None);
        assert_eq!(stats.no_op_rearrange_rate, None);
        assert_eq!(stats.opponent_rank_spread, None);
        assert_eq!(stats.rank_advantage, None);
        assert_eq!(accumulator.full_game_episodes, 0);
    }

    /// 截断只统计八人完整对局局；单座位构筑局没有名次也不算截断。
    #[test]
    fn round_stats_count_truncation_only_for_full_game() {
        let mut accumulator = RoundStatsAccumulator::default();
        accumulator.observe(&round_outcome(
            EnvMix::Recruit,
            None,
            Vec::new(),
            None,
            0,
            0,
        ));
        accumulator.observe(&round_outcome(
            EnvMix::FullGame,
            None,
            vec![None; PLAYER_COUNT],
            Some(0),
            0,
            0,
        ));
        let stats = accumulator.stats();
        assert!(
            close(stats.truncation_rate, 1.0),
            "{:?}",
            stats.truncation_rate
        );
        assert_eq!(stats.opponent_rank_spread, None);
        assert_eq!(stats.rank_advantage, None);
    }

    /// 没有站位动作时比率为 `None`，不能把 0/0 写成 0。
    #[test]
    fn round_stats_have_null_no_op_rate_without_rearranges() {
        let mut accumulator = RoundStatsAccumulator::default();
        accumulator.observe(&round_outcome(
            EnvMix::FullGame,
            Some(2),
            vec![Some(1), Some(2), Some(3), Some(4)],
            Some(1),
            0,
            0,
        ));
        let stats = accumulator.stats();
        assert_eq!(stats.no_op_rearrange_rate, None);
        assert!(close(stats.truncation_rate, 0.0));
        assert!(close(stats.opponent_rank_spread, 1.247_219), "{stats:?}");
        assert!(close(stats.rank_advantage, 0.666_666_7), "{stats:?}");
    }

    /// 手算一组固定名次与站位：总体标准差、名次优势、空转率都要逐项对上。
    #[test]
    fn round_stats_match_hand_computed_values() {
        let mut accumulator = RoundStatsAccumulator::default();
        accumulator.observe(&round_outcome(
            EnvMix::FullGame,
            Some(3),
            vec![Some(1), Some(3), Some(5), Some(7)],
            Some(1),
            4,
            1,
        ));
        let stats = accumulator.stats();
        assert!(close(stats.truncation_rate, 0.0), "{stats:?}");
        assert!(close(stats.no_op_rearrange_rate, 0.25), "{stats:?}");
        // 对手名次 [1, 5, 7]：均值 13/3，总体方差 56/9，标准差 2.494438。
        assert!(close(stats.opponent_rank_spread, 2.494_438), "{stats:?}");
        // 对手均值 13/3 − 学习者 3 = 4/3。
        assert!(close(stats.rank_advantage, 1.333_333_3), "{stats:?}");
    }

    /// 多个 `current` 座位：全部受控座位算学习方，其余座位算对手。
    #[test]
    fn round_stats_count_every_controlled_seat_as_learner() {
        let mut accumulator = RoundStatsAccumulator::default();
        accumulator.observe(&round_outcome_with_controlled(
            EnvMix::FullGame,
            Some(3),
            vec![Some(1), Some(3), Some(5), Some(7)],
            vec![true, true, false, false],
            0,
            0,
        ));
        let stats = accumulator.stats();
        // 学习方 [1, 3] 均值 2；对手 [5, 7] 均值 6；优势 6 − 2 = 4。
        assert!(close(stats.rank_advantage, 4.0), "{stats:?}");
        // 对手 [5, 7]：均值 6，总体方差 1，标准差 1。
        assert!(close(stats.opponent_rank_spread, 1.0), "{stats:?}");
    }
}

#[cfg(test)]
mod ablate_tests {
    use super::*;
    use crate::shaping::{LearnedShaping, RuleShaping};

    fn catalog() -> Catalog {
        Catalog::from_json(
            include_str!("../../../data/current/cards.json"),
            include_str!("../../../data/current/heroes.json"),
            include_str!("../../../data/current/skills.json"),
            include_str!("../../../data/current/config.json"),
            include_str!("../../../data/current/taxonomy.json"),
        )
        .expect("卡表")
    }

    fn small_model() -> ModelConfig {
        ModelConfig {
            obs_dim: ai_core::OBS_DIM,
            card_emb: 4,
            hidden: 16,
            layers: 1,
        }
    }

    fn initial_weights(cfg: &FullGameConfig, catalog: &Catalog) -> Weights {
        let index = CardIndex::build(catalog);
        seeded_weights(
            &cfg.model,
            index.card_count(),
            index.hero_count(),
            index.skill_count(),
            cfg.seed,
        )
    }

    fn assert_candidates_ablated(candidates: &[ActionFeatures]) {
        for features in candidates {
            assert_eq!(
                features.values[ai_core::features::FEATURE_EFFECT_BOARD_VALUE],
                0.0,
                "候选棋盘价值效果位应清零"
            );
            assert_eq!(
                features.values[ai_core::features::FEATURE_EFFECT_HAND_VALUE],
                0.0,
                "候选手牌价值效果位应清零"
            );
        }
    }

    /// 塑形输入按类型分流：规则型读未消融观测，学习型与网络同口径读消融观测。
    #[test]
    fn shaping_observation_follows_ablation_per_kind() {
        let catalog = catalog();
        let seed = 5u64;
        let candidates = allocate_candidates(seed, &playstyles::draw(seed), &catalog);
        let mut env = FullEnv::new(&catalog, League::new(0, 0));
        env.set_ablation(true);
        env.reset(seed, &candidates).expect("完整环境重置");
        while !env.started() {
            let seat = env.current_seat().expect("选英雄阶段应有待决策座位");
            let hero = candidates[&seat].first().expect("候选英雄").clone();
            env.step(Action::PickHero { hero }).expect("选英雄");
        }
        // 空棋盘上规则势天然为 0；推进到 0 号座位有一张带规则价值的随从。
        let mut steps = 0;
        while steps < 500 {
            if env
                .observe_unablated(0)
                .board
                .iter()
                .any(|slot| slot.value != 0.0)
            {
                break;
            }
            let Some(seat) = env.current_seat() else {
                break;
            };
            let options = env.action_candidates(seat);
            if options.is_empty() {
                break;
            }
            let choice = options
                .iter()
                .position(|(action, _)| matches!(action, Action::PlayCard { .. }))
                .or_else(|| {
                    options
                        .iter()
                        .position(|(action, _)| matches!(action, Action::Buy { .. }))
                })
                .or_else(|| {
                    options
                        .iter()
                        .position(|(action, _)| matches!(action, Action::End))
                })
                .expect("至少能结束回合");
            env.step(options[choice].0.clone()).expect("推进对局");
            steps += 1;
        }
        let ablated = env.observe(0);
        let unablated = env.observe_unablated(0);
        assert!(crate::ablation::is_ablated(&ablated), "网络观测应已消融");
        assert!(
            !crate::ablation::is_ablated(&unablated),
            "夹具应带扩展特征，否则等价断言是空对空"
        );

        // 规则型读 `Slot::value`，该字段在消融面内；开臂必须读未消融观测。
        let rule = RuleShaping;
        let rule_obs = shaping_observation(&env, 0, &rule);
        assert_eq!(
            rule_obs.to_vec(),
            unablated.to_vec(),
            "规则型开臂必须读未消融观测"
        );
        let before = rule.potential(&rule_obs).expect("规则势");
        assert_eq!(
            before,
            rule.potential(&unablated).expect("未消融规则势"),
            "规则型 before/after 必须与未消融观测一致"
        );
        assert!(
            rule_obs.board.iter().any(|slot| slot.value != 0.0),
            "夹具棋盘应带规则价值"
        );
        assert!(before != 0.0, "规则型势不应退化为恒 0");

        // 学习型价值头在消融数据上训练，开臂仍读消融观测。
        let model = small_model();
        let index = CardIndex::build(&catalog);
        let weights = seeded_weights(
            &model,
            index.card_count(),
            index.hero_count(),
            index.skill_count(),
            1,
        );
        let learned = LearnedShaping {
            weights: &weights,
            cfg: &model,
        };
        assert_eq!(
            shaping_observation(&env, 0, &learned).to_vec(),
            ablated.to_vec(),
            "学习型开臂仍用消融观测"
        );

        // 关闭消融时两种塑形都与改动前的未消融观测逐位一致。
        env.set_ablation(false);
        let plain = env.observe_unablated(0);
        assert_eq!(shaping_observation(&env, 0, &rule).to_vec(), plain.to_vec());
        assert_eq!(
            shaping_observation(&env, 0, &learned).to_vec(),
            plain.to_vec()
        );
    }

    /// 配置里的消融开关必须到达单座位构筑/八人完整对局两个采样环境，采样批次也应带清零特征。
    #[test]
    fn ablate_config_reaches_sample_worker() {
        let catalog = catalog();
        let cfg = FullGameConfig {
            model: small_model(),
            seed: 7,
            sample_threads: 1,
            ablate_features: true,
            ..FullGameConfig::default()
        };
        let weights = initial_weights(&cfg, &catalog);
        let heroes: Vec<String> = catalog.heroes.keys().cloned().collect();
        let distribution = vec![BoardSample {
            hero: heroes[0].clone(),
            playstyles: 0,
            turn: 0,
            era: 1,
            board: Vec::new(),
        }];
        let shapings = ShapingSet::disabled();
        let mut worker = SampleWorker::new(
            &catalog,
            &distribution,
            &heroes,
            None,
            &cfg,
            &shapings,
            &weights,
            None,
        )
        .expect("构造采样 worker");
        assert!(worker.recruit_env.ablation(), "单座位构筑环境应开启消融");
        assert!(
            worker.full_game_env.ablation(),
            "八人完整对局环境应开启消融"
        );

        // 单座位构筑混合局走 worker 内的 recruit_env。
        let recruit = worker
            .run(&EpisodeTask {
                kind: EnvMix::Recruit,
                episode_index: 0,
                seed: 0,
                plan: None,
            })
            .expect("单座位构筑采样");
        assert!(!recruit.batch.obs.is_empty(), "应采样到决策");
        for obs in &recruit.batch.obs {
            assert!(crate::ablation::is_ablated(obs), "单座位构筑观测应已消融");
        }
        for candidates in &recruit.batch.candidates {
            assert_candidates_ablated(candidates);
        }

        // 八人完整对局完整局走 worker 内的 full_game_env。
        let mut env = FullEnv::new(&catalog, League::new(0, 0));
        let plan = plan_full_game_episode(&mut env, 0, 0, 0, 1, &SeatStrategyConfig::default(), 1)
            .expect("座位计划");
        let full_game = worker
            .run(&EpisodeTask {
                kind: EnvMix::FullGame,
                episode_index: 0,
                seed: 0,
                plan: Some(plan),
            })
            .expect("八人完整对局采样");
        assert!(!full_game.batch.obs.is_empty(), "八人完整对局应采样到决策");
        for obs in &full_game.batch.obs {
            assert!(crate::ablation::is_ablated(obs), "八人完整对局观测应已消融");
        }
        for candidates in &full_game.batch.candidates {
            assert_candidates_ablated(candidates);
        }
    }

    /// 固定启发式座位：取非学习者座位里编号最大的 `count` 个，升序。
    #[test]
    fn heuristic_seats_are_deterministic_and_exclude_learner() {
        assert_eq!(heuristic_seats_for(0, 2), vec![6, 7]);
        assert_eq!(heuristic_seats_for(6, 2), vec![5, 7]);
        assert_eq!(heuristic_seats_for(7, 2), vec![5, 6]);
        assert!(heuristic_seats_for(3, 0).is_empty());
    }

    /// 默认至少一个启发式锚点座位；显式设 0 / 2 仍可覆盖。
    #[test]
    fn default_config_keeps_one_heuristic_anchor_seat() {
        assert_eq!(
            FullGameConfig::default().heuristic_seats,
            1,
            "默认应固定一个启发式对手座位，防止自博弈整体漂移"
        );
        let disabled = FullGameConfig {
            heuristic_seats: 0,
            ..FullGameConfig::default()
        };
        assert_eq!(disabled.heuristic_seats, 0);
        let catalog = catalog();
        let mut env = FullEnv::new(&catalog, League::new(0, 8));
        let plan = plan_full_game_episode(
            &mut env,
            0,
            0,
            disabled.heuristic_seats,
            disabled.shaping.len(),
            &SeatStrategyConfig::default(),
            disabled.shaping.len(),
        )
        .expect("座位计划");
        assert!(
            plan.heuristic_seats.is_empty(),
            "显式关闭后不应有启发式座位"
        );
    }

    /// 座位策略覆盖：单策略固定、多策略按局抽样，且配置座位不占用默认启发式名额。
    #[test]
    fn seat_strategy_overrides_resolve_single_and_pool() {
        let catalog = catalog();
        let mut env = FullEnv::new(&catalog, League::new(9, 8));
        let mut config = SeatStrategyConfig::default();
        config.apply_assignment("1=heuristic").expect("座位 1");
        config.apply_assignment("2=weak_greedy").expect("座位 2");
        config.apply_assignment("3=random").expect("座位 3");
        config.apply_assignment("4=current").expect("座位 4");
        config
            .apply_assignment("5=heuristic,weak_greedy")
            .expect("座位 5 多策略");
        config
            .apply_assignment("7=random")
            .expect("覆盖默认启发式座位");

        // 第 0 局默认 current 座位是 0；默认启发式名额 1 应落到未被配置的座位 6。
        let plan = plan_full_game_episode(&mut env, 0, 42, 1, 1, &config, 1).expect("座位计划");
        assert_eq!(plan.learner, 0);
        assert!(
            plan.controlled[0] && plan.controlled[4],
            "学习者与 current 座位受控"
        );
        assert_eq!(plan.seat_strategies[1], SeatStrategy::Heuristic);
        assert_eq!(plan.seat_strategies[2], SeatStrategy::WeakGreedy);
        assert_eq!(plan.seat_strategies[3], SeatStrategy::Random);
        assert_eq!(plan.seat_strategies[4], SeatStrategy::Current);
        assert_eq!(plan.seat_strategies[6], SeatStrategy::Heuristic);
        assert_eq!(plan.seat_strategies[7], SeatStrategy::Random);
        assert!(
            matches!(plan.opponents[1], Some(Opponent::Heuristic)),
            "启发式座位应解析到启发式对手"
        );
        assert!(
            matches!(plan.opponents[2], Some(Opponent::WeakGreedy)),
            "弱贪心座位应解析到弱贪心对手"
        );
        assert!(matches!(plan.opponents[3], Some(Opponent::Random)));
        assert!(
            plan.opponents[4].is_none(),
            "current 座位由当前策略控制，不应占用对手槽"
        );
        let expected_pool = crate::seat_strategy::SeatStrategyPool::new(vec![
            SeatStrategy::Heuristic,
            SeatStrategy::WeakGreedy,
        ])
        .expect("策略池");
        let mut rng = pool_rng(42, 0, 5);
        let expected = expected_pool.pick(&mut rng);
        assert_eq!(plan.seat_strategies[5], expected);
        assert!(plan.heuristic_seats.contains(&1) && plan.heuristic_seats.contains(&6));
        assert_eq!(
            plan.heuristic_seats.contains(&5),
            expected == SeatStrategy::Heuristic,
            "多策略抽到启发式时也应计入启发式座位"
        );

        // 换局种子后多策略池能抽到另一个候选。
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..32u64 {
            let mut env = FullEnv::new(&catalog, League::new(9, 8));
            let plan =
                plan_full_game_episode(&mut env, 0, seed, 1, 1, &config, 1).expect("座位计划");
            seen.insert(plan.seat_strategies[5]);
        }
        assert_eq!(seen.len(), 2, "多策略候选应都能被抽到：{seen:?}");
    }

    /// 配置覆盖轮换学习者座位：可把学习者座位配成其他策略，也可配多个 current 座位同局学习。
    #[test]
    fn seat_strategy_config_covers_learner_seat() {
        let catalog = catalog();
        let mut env = FullEnv::new(&catalog, League::new(9, 8));
        let mut config = SeatStrategyConfig::default();
        for seat in [0, 1, 3, 4, 6, 7] {
            config
                .apply_assignment(&format!("{seat}=heuristic"))
                .expect("固定启发式");
        }
        config.apply_assignment("2=current").expect("座位 2");
        config.apply_assignment("5=current").expect("座位 5");
        // 第 0 局默认 current 座位是 0，被配置覆盖为启发式；主学习者落到编号最小的受控座位 2。
        let plan = plan_full_game_episode(&mut env, 0, 42, 0, 1, &config, 1).expect("座位计划");
        assert_eq!(plan.seat_strategies[0], SeatStrategy::Heuristic);
        assert!(!plan.controlled[0], "被配置为启发式的轮换学习者座位不学习");
        assert_eq!(plan.learner, 2, "主学习者取编号最小的受控座位");
        assert!(
            plan.controlled[2] && plan.controlled[5],
            "两个 current 座位同局受控"
        );
        assert!(
            (0..PLAYER_COUNT).any(|seat| plan.controlled[seat]),
            "至少有一局受控座位"
        );

        // 全部座位固定为非学习策略时拒绝，避免整局没有训练样本。
        let mut no_learner = SeatStrategyConfig::default();
        for seat in 0..PLAYER_COUNT {
            no_learner
                .apply_assignment(&format!("{seat}=heuristic"))
                .expect("固定启发式");
        }
        let error = plan_full_game_episode(&mut env, 0, 42, 0, 1, &no_learner, 1)
            .expect_err("全部非学习策略应报错");
        assert!(
            error.to_string().contains("没有任何座位受当前策略控制"),
            "{error}"
        );

        // 不配置时行为不变：默认 current 座位仍受当前策略控制。
        let default_plan =
            plan_full_game_episode(&mut env, 0, 42, 0, 1, &SeatStrategyConfig::default(), 1)
                .expect("默认座位计划");
        assert_eq!(default_plan.learner, 0);
        assert_eq!(default_plan.seat_strategies[0], SeatStrategy::Current);
    }

    /// 默认安排：每局 N 个 `current` 座位按局轮换、各用一个势函数，其余 1 个启发式 + 联盟。
    #[test]
    fn default_plan_opens_one_current_seat_per_shaping_kind() {
        let catalog = catalog();
        let mut env = FullEnv::new(&catalog, League::new(9, 8));
        let shapings = ShapingKind::DEFAULT_SEAT_SHAPINGS;
        let mut per_seat = vec![std::collections::BTreeSet::new(); PLAYER_COUNT];
        for episode in 0..PLAYER_COUNT {
            let plan = plan_full_game_episode(
                &mut env,
                episode,
                episode as u64,
                1,
                shapings.len(),
                &SeatStrategyConfig::default(),
                shapings.len(),
            )
            .expect("座位计划");
            let expected: Vec<Seat> = (0..shapings.len())
                .map(|offset| ((episode + offset) % PLAYER_COUNT) as Seat)
                .collect();
            let mut current: Vec<Seat> = (0..PLAYER_COUNT as Seat)
                .filter(|seat| plan.seat_strategies[usize::from(*seat)] == SeatStrategy::Current)
                .collect();
            current.sort_unstable();
            let mut expected_sorted = expected.clone();
            expected_sorted.sort_unstable();
            assert_eq!(
                current, expected_sorted,
                "第 {episode} 局的 current 座位应按局轮换"
            );
            assert_eq!(plan.learner, episode as Seat);
            // 默认启发式座位：非 current 座位里编号最大的一个。
            let heuristic = (0..PLAYER_COUNT as Seat)
                .rev()
                .find(|seat| !expected.contains(seat))
                .expect("应有非 current 座位");
            assert_eq!(plan.heuristic_seats, vec![heuristic]);
            let league = (0..PLAYER_COUNT)
                .filter(|seat| plan.seat_strategies[*seat] == SeatStrategy::League)
                .count();
            assert_eq!(league, PLAYER_COUNT - shapings.len() - 1);
            for (offset, seat) in expected.iter().enumerate() {
                assert_eq!(
                    plan.seat_shapings[usize::from(*seat)],
                    Some(offset),
                    "第 {episode} 局座位 {seat} 应用第 {offset} 个势函数"
                );
                per_seat[usize::from(*seat)].insert(offset);
            }
            for seat in 0..PLAYER_COUNT {
                if !plan.controlled[seat] {
                    assert_eq!(plan.seat_shapings[seat], None, "非受控座位没有势函数");
                }
            }
        }
        for (seat, seen) in per_seat.iter().enumerate() {
            assert_eq!(
                seen.len(),
                shapings.len(),
                "座位 {seat} 应把每个势函数都用过一遍：{seen:?}"
            );
        }
    }

    /// 训练入口的配置校验：空势函数列表与超过 8 个势函数都拒绝；默认配置通过。
    #[test]
    fn config_validate_rejects_bad_shaping_list() {
        assert!(FullGameConfig::default().validate().is_ok());
        let empty = FullGameConfig {
            shaping: Vec::new(),
            ..FullGameConfig::default()
        };
        let error = empty.validate().expect_err("空势函数列表应报错");
        assert!(error.to_string().contains("势函数列表为空"), "{error}");
        let too_many = FullGameConfig {
            shaping: vec![ShapingKind::Rule; PLAYER_COUNT + 1],
            ..FullGameConfig::default()
        };
        let error = too_many.validate().expect_err("势函数超过 8 个应报错");
        assert!(error.to_string().contains("势函数个数"), "{error}");
    }

    /// 有按座位配置时未配置座位保持既有语义：`current_count` 不生效，只有 1 个轮换 `current` 座位。
    #[test]
    fn explicit_seat_strategies_keep_single_rotating_current_seat() {
        let catalog = catalog();
        let mut env = FullEnv::new(&catalog, League::new(9, 8));
        let mut config = SeatStrategyConfig::default();
        config.apply_assignment("7=heuristic").expect("座位 7");
        // 轮换 current 座位不能是被配置的座位 7：那一局没有默认 current 座位，沿用既有行为。
        for episode in 0..7usize {
            let plan = plan_full_game_episode(&mut env, episode, episode as u64, 1, 3, &config, 3)
                .expect("座位计划");
            let current: Vec<Seat> = (0..PLAYER_COUNT as Seat)
                .filter(|seat| plan.seat_strategies[usize::from(*seat)] == SeatStrategy::Current)
                .collect();
            assert_eq!(
                current,
                vec![episode as Seat],
                "第 {episode} 局只有轮换 current 座位"
            );
            assert_eq!(plan.learner, episode as Seat);
            assert_eq!(
                plan.seat_shapings[episode],
                Some(0),
                "默认 current 座位取第一个势函数"
            );
            // 默认启发式名额 1 落到未配置的非 current 座位里编号最大的那个；座位 7 是显式启发式。
            let default_heuristic = (0..PLAYER_COUNT as Seat)
                .rev()
                .find(|seat| *seat != episode as Seat && *seat != 7)
                .expect("应有未配置的非 current 座位");
            assert_eq!(plan.heuristic_seats, vec![default_heuristic, 7]);
        }
    }

    /// 势函数列表为空或 `current` 座位数超过 8 时拒绝。
    #[test]
    fn empty_shaping_list_and_too_many_current_seats_are_rejected() {
        let catalog = catalog();
        let mut env = FullEnv::new(&catalog, League::new(5, 8));
        let empty = plan_full_game_episode(&mut env, 0, 0, 1, 3, &SeatStrategyConfig::default(), 0)
            .expect_err("空势函数列表应报错");
        assert!(empty.to_string().contains("势函数列表为空"), "{empty}");
        let too_many = plan_full_game_episode(
            &mut env,
            0,
            0,
            1,
            PLAYER_COUNT + 1,
            &SeatStrategyConfig::default(),
            3,
        )
        .expect_err("current 座位数超过 8 应报错");
        assert!(
            too_many.to_string().contains("current 座位数"),
            "{too_many}"
        );
    }

    /// 显式配置的 `current` 座位按座位号升序先取势函数，默认 `current` 座位排在后面循环取。
    #[test]
    fn explicit_current_seats_take_shapings_in_seat_order() {
        let catalog = catalog();
        let mut env = FullEnv::new(&catalog, League::new(9, 8));
        let mut config = SeatStrategyConfig::default();
        config.apply_assignment("5=current").expect("座位 5");
        config.apply_assignment("2=current").expect("座位 2");
        // 第 0 局默认 current 座位是 0；显式 current 是 2 与 5。
        let plan = plan_full_game_episode(&mut env, 0, 42, 0, 1, &config, 2).expect("座位计划");
        assert_eq!(plan.seat_shapings[2], Some(0));
        assert_eq!(plan.seat_shapings[5], Some(1));
        assert_eq!(
            plan.seat_shapings[0],
            Some(0),
            "第三个受控座位循环回第一个势函数"
        );
        // 空联盟下其余座位全部抽到当前策略，同样进 batch：排在默认 current 之后按座位号循环取。
        let mut ordered = vec![2, 5, 0];
        ordered.extend([1, 3, 4, 6, 7]);
        for (position, seat) in ordered.into_iter().enumerate() {
            assert_eq!(
                plan.seat_shapings[seat],
                Some(position % 2),
                "座位 {seat} 应按顺序取第 {} 个势函数",
                position % 2
            );
        }
    }

    /// 覆盖统计：默认安排下 8 局里三种策略与三种势函数都出现。
    #[test]
    fn coverage_counts_every_strategy_and_shaping() {
        let catalog = catalog();
        let mut env = FullEnv::new(&catalog, League::new(9, 8));
        let shapings = ShapingKind::DEFAULT_SEAT_SHAPINGS;
        let mut coverage = Coverage::default();
        for episode in 0..PLAYER_COUNT {
            let plan = plan_full_game_episode(
                &mut env,
                episode,
                episode as u64,
                1,
                shapings.len(),
                &SeatStrategyConfig::default(),
                shapings.len(),
            )
            .expect("座位计划");
            coverage.record(&plan, &shapings);
        }
        assert_eq!(coverage.episodes, PLAYER_COUNT);
        // 空联盟下 league 座位全部抽到当前策略，但策略仍按计划记为 league。
        assert_eq!(
            coverage.strategies.get("current"),
            Some(&(shapings.len() * PLAYER_COUNT))
        );
        assert_eq!(coverage.strategies.get("heuristic"), Some(&PLAYER_COUNT));
        assert_eq!(
            coverage.strategies.get("league"),
            Some(&((PLAYER_COUNT - shapings.len() - 1) * PLAYER_COUNT))
        );
        // 每个默认 current 座位每局贡献一次，8 局里每个势函数至少 8 次。
        for kind in &shapings {
            assert!(
                coverage.shapings.get(kind.as_str()).copied().unwrap_or(0) >= PLAYER_COUNT,
                "势函数 {} 至少每个座位一次：{:?}",
                kind.as_str(),
                coverage.shapings
            );
        }
        assert_eq!(
            coverage.controlled_seats,
            coverage.shapings.values().sum::<usize>()
        );
        // 每局 7 个受控座位（8 个座位减去 1 个固定启发式）。
        assert_eq!(coverage.controlled_seats, (PLAYER_COUNT - 1) * PLAYER_COUNT);
    }

    /// 受控座位各用自己的势函数：只换第二个座位的势函数，第一个座位的奖励流逐位不变。
    #[test]
    fn controlled_seats_use_their_own_shaping() {
        let catalog = catalog();
        let cfg = FullGameConfig {
            seeds: 0..1,
            model: small_model(),
            recruit_mix: 0.0,
            shaping: vec![ShapingKind::Rule, ShapingKind::Rule],
            ..FullGameConfig::default()
        };
        let weights = initial_weights(&cfg, &catalog);
        let rewards = |kinds: [ShapingKind; 2]| {
            let mut env = FullEnv::new(&catalog, League::new(cfg.seed, cfg.league_size));
            // 6 个启发式座位：受控的只有默认的两个 current 座位（0 与 1）。
            let plan =
                plan_full_game_episode(&mut env, 0, 0, 6, 2, &SeatStrategyConfig::default(), 2)
                    .expect("座位计划");
            assert!(plan.controlled[0] && plan.controlled[1]);
            let mut rng = RandomPolicy::new(cfg.seed);
            let mut traces: Vec<SeatTrace> = (0..PLAYER_COUNT).map(|_| SeatTrace::new()).collect();
            run_full_game_episode_planned(
                &catalog,
                &mut env,
                &weights,
                &cfg.model,
                &crate::candidates::KeepAll,
                &ShapingSet::new(&kinds, None, &cfg.model, &catalog.config, None),
                cfg.ppo.gamma,
                0,
                0,
                &mut rng,
                &mut traces,
                cfg.max_steps_per_episode,
                cfg.max_rearrange,
                cfg.rearrange_dedupe,
                1.0,
                &plan,
                false,
                None,
            )
            .expect("对局应能跑完");
            traces
                .iter()
                .map(|trace| trace.batch.rewards.clone())
                .collect::<Vec<_>>()
        };
        let plain = rewards([ShapingKind::Rule, ShapingKind::Rule]);
        let mixed = rewards([ShapingKind::Rule, ShapingKind::Enhanced]);
        assert!(
            !plain[0].is_empty() && !plain[1].is_empty(),
            "两个座位都应有决策"
        );
        assert_eq!(
            plain[0], mixed[0],
            "座位 0 的势函数没变，奖励流必须逐位相同"
        );
        assert!(plain[1] != mixed[1], "座位 1 换成增强规则型后奖励流应变化");
    }

    /// `heuristic_seats` 超过 7 时应该拒绝（8 人里最多 7 个对手）。
    #[test]
    fn heuristic_seats_over_seven_is_rejected() {
        let catalog = catalog();
        let mut env = FullEnv::new(&catalog, League::new(5, 8));
        let result =
            plan_full_game_episode(&mut env, 0, 0, 8, 1, &SeatStrategyConfig::default(), 1);
        let error = result.expect_err("heuristic_seats=8 应该报错");
        assert!(
            error.to_string().contains("heuristic_seats"),
            "错误消息应提到 heuristic_seats"
        );
    }

    /// 启发式座位不消耗联盟随机流：两臂其余座位的对手序列一致。
    #[test]
    fn heuristic_seats_do_not_consume_league_rng() {
        let catalog = catalog();
        let mut plain = FullEnv::new(&catalog, League::new(5, 8));
        let mut with = FullEnv::new(&catalog, League::new(5, 8));
        for index in 0..PLAYER_COUNT {
            let a = plan_full_game_episode(
                &mut plain,
                index,
                index as u64,
                0,
                1,
                &SeatStrategyConfig::default(),
                1,
            )
            .expect("座位计划");
            let b = plan_full_game_episode(
                &mut with,
                index,
                index as u64,
                2,
                1,
                &SeatStrategyConfig::default(),
                1,
            )
            .expect("座位计划");
            assert_eq!(a.learner, b.learner);
            assert_eq!(b.heuristic_seats.len(), 2);
            for seat in &b.heuristic_seats {
                assert!(
                    matches!(b.opponents[usize::from(*seat)], Some(Opponent::Heuristic)),
                    "座位 {seat} 应固定为启发式对手"
                );
            }
            for seat in 0..PLAYER_COUNT as Seat {
                if seat == a.learner || b.heuristic_seats.contains(&seat) {
                    continue;
                }
                assert_eq!(
                    a.seat_policies[usize::from(seat)],
                    b.seat_policies[usize::from(seat)],
                    "第 {index} 局座位 {seat} 的对手序列不应受启发式座位影响"
                );
            }
        }
    }

    /// 启发式对手遇到被过滤的候选时 blocked 重试：返回合法下标，不重选被挡的动作。
    #[test]
    fn heuristic_opponent_skips_filtered_candidates() {
        use std::collections::BTreeMap;

        let catalog = catalog();
        let cfg = FullGameConfig::default();
        let weights = initial_weights(&cfg, &catalog);
        // seed 2 下能同时出现「候选被过滤」和「重试到非 End 动作」。
        const SEED: u64 = 2;
        let candidates = allocate_candidates(SEED, &playstyles::draw(SEED), &catalog);
        let mut env = FullEnv::new(&catalog, League::new(0, 0));
        env.reset(SEED, &candidates).expect("重置");
        let heroes: BTreeMap<Seat, String> = candidates
            .iter()
            .map(|(seat, list)| (*seat, list[0].clone()))
            .collect();
        env.start_with_heroes(&heroes).expect("开局");

        let mut rng = RandomPolicy::new(SEED);
        let mut filtered = 0usize;
        let mut retried_to_action = 0usize;
        let mut steps = 0usize;
        while let Some(seat) = env.current_seat() {
            let mut options = env.action_candidates(seat);
            let first = bot_ai::plan(env.state(), seat, env.engine(), &[]);
            let blocked = first.as_ref().and_then(Action::from_intent);
            // 只模拟「真实的动作被过滤」：`End` 留着，重试不到唯一答案时才允许结束。
            if let Some(blocked) = &blocked
                && !matches!(blocked, Action::End)
            {
                options.retain(|(candidate, _)| candidate != blocked);
                filtered += 1;
            }
            if options.is_empty() {
                break;
            }
            let obs = env.observe(seat);
            let choice = opponent_choice(
                &Opponent::Heuristic,
                &env,
                seat,
                &obs,
                &options,
                &weights,
                &cfg.model,
                None,
                &mut rng,
            )
            .expect("启发式对手不应报错");
            assert!(choice < options.len(), "返回下标越界：{choice}");
            if let Some(blocked) = &blocked
                && !matches!(blocked, Action::End)
            {
                assert_ne!(
                    &options[choice].0, blocked,
                    "被 blocked 的意图不应再次被选中"
                );
                if !matches!(options[choice].0, Action::End) {
                    retried_to_action += 1;
                }
            }
            let next = first
                .and_then(|intent| Action::from_intent(&intent))
                .unwrap_or(Action::End);
            steps += 1;
            if env.step(next).is_err() || steps > 20_000 {
                break;
            }
        }
        assert!(filtered > 0, "该局应至少出现一次被过滤候选的重试");
        assert!(
            retried_to_action > 0,
            "被过滤后应至少有一次重试到可执行动作，而不是直接结束回合"
        );
        assert!(steps > 0, "对局应推进过决策");
    }
}
