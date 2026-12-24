//! `ai-train` 命令行入口。
//!
//! 子命令与训练阶段一一对应；`board-pairs` 只依赖规则引擎与 `sim`，
//! 其余子命令在 `train` feature 下编译。

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use ai_train::DATA_SCHEMA_VERSION;
use ai_train::board_pairs::{BoardPair, BoardSample};
use rule_engine::data::Catalog;
use serde::Serialize;

mod bench;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("board-pairs") => board_pairs(&args[1..]),
        Some("control-pairs") => control_pairs_command(&args[1..]),
        Some("relations") => relations_command(&args[1..]),
        Some("train-board-value") => board_value(&args[1..]),
        Some("train-recruit") => train_recruit(&args[1..]),
        Some("self-play-boards") => self_play_boards(&args[1..]),
        Some("train-full-game") => train_full_game(&args[1..]),
        Some("train-behavior-cloning") => train_behavior_cloning(&args[1..]),
        Some("profile") => profile(&args[1..]),
        Some("eval") => eval(&args[1..]),
        Some("value-diagnostic") => value_diagnostic(&args[1..]),
        Some("baseline-export") => baseline_export(&args[1..]),
        Some("golden-export") => golden_export(&args[1..]),
        Some("teacher-demos") => teacher_demos(&args[1..]),
        Some("search-teacher") => search_teacher(&args[1..]),
        Some("bench") => bench_command(&args[1..]),
        Some(other) => Err(format!("未知子命令：{other}")),
        None => Err("缺少子命令".to_string()),
    };
    if let Err(message) = result {
        eprintln!("{message}");
        eprintln!(
            "用法：ai-train board-pairs --out <路径> [--obs-out <路径>] [--games 2000] [--seed 0] [--resume] [--ablate-features on|off]\n      ai-train relations --out <路径> [--games 5000] [--seed 0] [--min-samples 20] [--min-partner-samples 5]\n      ai-train train-board-value [--pairs 路径] [--out-dir 目录] [--steps 20000] [--seed 0] [--resume] [--run-id <id>] [--parent-version <id>]\n      ai-train train-recruit [--config 配置] [--pairs 路径] [--board-value 权重路径] [--out-dir 目录] [--episodes 1000] [--batch-episodes 8] [--eval-seeds 200] [--sample-threads 0] [--distribution 2000] [--holdout-ratio F] [--no-split] [--snapshot-every N] [--eval-every N] [--snapshot-eval-seeds N] [--combat-samples K] [--reward-shape binary|margin] [--hero-mode uniform|random] [--self-play-boards 路径] [--seed 0] [--resume] [--reward-mode value|combat] [--ablate-features on|off] [--lr F] [--entropy F] [--entropy-floor-ratio F] [--grad-clip F] [--gamma F] [--lambda F] [--clip F] [--epochs N] [--value-clip F] [--min-update-decisions N] [--hidden N] [--layers N] [--card-emb N] [--reference-weights 路径] [--kl-coef F] [--run-id <id>] [--parent-version <id>]
      ai-train self-play-boards [--weights 路径] [--out 路径] [--episodes 100] [--seed 0]\n      ai-train train-full-game [--config 配置] [--pairs 路径] [--board-value 权重路径] [--recruit 权重路径] [--out-dir 目录] [--episodes 1000] [--batch-episodes 8] [--sample-threads 0] [--recruit-mix 0.3] [--distribution 200] [--seed 0] [--resume] [--run-id <id>] [--parent-version <id>] [--objective ppo|grpo] [--candidate-prune on|off] [--rearrange-dedupe on|off] [--heuristic-seats N] [--seat-strategy SEAT=STRATEGY[,STRATEGY...]]... [--ablate-features on|off] [--shaping learned|rule|enhanced|guide[,learned|rule|enhanced|guide]...] [--build-guide 路径] [--hidden N] [--layers N] [--card-emb N] [--reference-weights 路径] [--kl-coef F] [--lr F] [--clip F] [--entropy F] [--entropy-floor-ratio F] [--grad-clip F] [--min-update-decisions N] [--sample-temperature F] [--snapshot-every N] [--checkpoint-every N]\n      ai-train profile [--updates 20] [--out-dir 目录] [--log 路径] [--pairs 路径] [--board-value 权重路径] [--recruit 权重路径] [--batch-episodes 8] [--sample-threads 0] [--distribution 200] [--seed 0]\n      ai-train eval [--dir 目录] [--seeds 2000] [--learner-seats 8] [--learners 3] [--anchor heuristic|weak|weights:<路径>]... [--seat-strategy SEAT=STRATEGY[,STRATEGY...]]... [--checkpoint <路径>]... [--resume] [--copy-best-to <路径>] [--decode greedy|sample|rerank|puct] [--sample-temperature F] [--compare-decode greedy|sample|rerank|puct] [--ablate-features on|off] [--run-id <id>] [--parent-version <id>]\n      ai-train value-diagnostic [--dir 目录] [--seeds 200] [--learner-seats 8] [--anchor heuristic|weak|weights:<路径>]... [--threads 0] [--ablate-features on|off] [--out 路径]\n      ai-train baseline-export --out 目录\n      ai-train golden-export --out 目录\n      ai-train teacher-demos --out <路径> [--episodes 20] [--episode-offset 0] [--seed 0] [--ablate-features on|off]（写二进制 demos.bin）
      ai-train search-teacher --out <路径> --board-value <目录|文件> [--episodes 20] [--seed 0] [--beam 4] [--lookahead 2] [--samples 8] [--opponents 4] [--threads 0] [--shard-episodes 0] [--ablate-features on|off]（搜索教师，写二进制 demos.bin；--shard-episodes N 每 N 局落一片 demos-<n>.bin）\n      ai-train bench [--iters 10000]"
        );
        std::process::exit(2);
    }
}

/// 仓库根目录：`server/crates/ai-train` 往上三级。
///
/// 只在训练子命令里用到；`board-pairs` 的产物路径由调用方显式给出。
///
/// `make` 目标在 `server/` 下执行，产物目录统一按仓库根解析，避免把
/// `output/` 写到 `server/` 里。
fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("仓库根应存在")
        .to_path_buf()
}

/// 产物版本：显式 `--run-id` 优先，否则按种子生成 `seed-<seed>`；
/// `--parent-version` 缺省表示没有父产物。
fn strategy_version(
    run_id: Option<String>,
    parent: Option<String>,
    seed: u64,
) -> ai_train::strategy_version::StrategyVersion {
    let run_id = run_id.unwrap_or_else(|| format!("seed-{seed}"));
    ai_train::strategy_version::StrategyVersion::current(&run_id, parent.as_deref())
}

/// 解析 `--ablate-features on|off`，返回是否开启消融。
///
/// 只接受 `on` / `off`；其他取值直接报错，避免拼写错误被当成关闭。
fn parse_ablate_flag(flag: &str, value: &str) -> Result<bool, String> {
    ai_train::ablation::Ablation::parse(value)
        .map(|ablation| ablation.extended)
        .ok_or_else(|| format!("{flag} 只支持 on 或 off：{value}"))
}

/// `--timing` 只属于 `profile`；`train-*` 传了直接报错，避免误以为正式训练
/// 也开了分段计时（正式训练不承担时钟与锁的开销）。
#[cfg(feature = "train")]
fn reject_timing(args: &[String]) -> Result<(), String> {
    if args.iter().any(|value| value == "--timing") {
        return Err(
            "--timing 只用于 profile 子命令；train-board-value/recruit/full-game 固定不开分段计时"
                .to_string(),
        );
    }
    Ok(())
}

/// R24 配置文件：只接受 `[model]`、`[ppo]`、`[run]` 三节与任务书列出的键。
///
/// 这是刻意的严格子集：未知节、未知键、重复节、重复键、类型不符都报错，
/// 防止配置里的拼写错误被静默忽略后又靠 CLI 默认值“看起来能跑”。文件里缺
/// 某个键时用内置默认值；CLI 显式传入的值优先于配置文件。
#[cfg(feature = "train")]
#[derive(Debug, Default, Clone, PartialEq)]
struct FileConfig {
    model: ModelSection,
    ppo: PpoSection,
    run: RunSection,
}

#[cfg(feature = "train")]
#[derive(Debug, Default, Clone, PartialEq)]
struct ModelSection {
    hidden: Option<usize>,
    layers: Option<usize>,
    card_emb: Option<usize>,
}

#[cfg(feature = "train")]
#[derive(Debug, Default, Clone, PartialEq)]
struct PpoSection {
    lr: Option<f32>,
    clip: Option<f32>,
    entropy: Option<f32>,
    entropy_floor_ratio: Option<f32>,
    grad_clip: Option<f32>,
    min_update_decisions: Option<usize>,
}

#[cfg(feature = "train")]
#[derive(Debug, Default, Clone, PartialEq)]
struct RunSection {
    episodes: Option<usize>,
    seed: Option<u64>,
    /// 是否置零 R1–R6 扩展特征；缺省关闭。
    ablate_features: Option<bool>,
}

/// CLI 显式参数；`None` 表示没有覆盖，最终值按「默认 < 文件 < CLI」取值。
#[cfg(feature = "train")]
#[derive(Debug, Default, Clone, PartialEq)]
struct FullGameOverrides {
    hidden: Option<usize>,
    layers: Option<usize>,
    card_emb: Option<usize>,
    lr: Option<f32>,
    clip: Option<f32>,
    entropy: Option<f32>,
    entropy_floor_ratio: Option<f32>,
    grad_clip: Option<f32>,
    min_update_decisions: Option<usize>,
    episodes: Option<usize>,
    seed: Option<u64>,
    /// 是否消融扩展特征；`None` 表示 CLI 未覆盖。
    ablate_features: Option<bool>,
}

/// 解析后的最终配置；配置优先级已在这里结算，训练路径不再各自回退。
#[cfg(feature = "train")]
#[derive(Debug, Clone, Copy, PartialEq)]
struct FullGameSettings {
    hidden: usize,
    layers: usize,
    card_emb: usize,
    lr: f32,
    clip: f32,
    entropy: f32,
    entropy_floor_ratio: f32,
    grad_clip: f32,
    min_update_decisions: usize,
    episodes: usize,
    seed: u64,
    /// 是否置零 R1–R6 扩展特征（消融实验）；默认关闭。
    ablate_features: bool,
}

#[cfg(feature = "train")]
impl FullGameSettings {
    /// 优先级：内置默认值 < 配置文件 < CLI 显式参数。
    fn resolve(config: &FileConfig, cli: &FullGameOverrides) -> Self {
        let model = ai_train::train_full_game::FullGameConfig::default().model;
        let ppo = ai_train::ppo::PpoConfig::default();
        let pick = |cli: Option<usize>, file: Option<usize>, default: usize| {
            cli.or(file).unwrap_or(default)
        };
        let pick_f32 =
            |cli: Option<f32>, file: Option<f32>, default: f32| cli.or(file).unwrap_or(default);
        Self {
            hidden: pick(cli.hidden, config.model.hidden, model.hidden),
            layers: pick(cli.layers, config.model.layers, model.layers),
            card_emb: pick(cli.card_emb, config.model.card_emb, model.card_emb),
            lr: pick_f32(cli.lr, config.ppo.lr, ppo.lr),
            clip: pick_f32(cli.clip, config.ppo.clip, ppo.clip),
            entropy: pick_f32(cli.entropy, config.ppo.entropy, ppo.entropy),
            entropy_floor_ratio: pick_f32(
                cli.entropy_floor_ratio,
                config.ppo.entropy_floor_ratio,
                ppo.entropy_floor_ratio,
            ),
            grad_clip: pick_f32(cli.grad_clip, config.ppo.grad_clip, ppo.grad_clip),
            min_update_decisions: pick(
                cli.min_update_decisions,
                config.ppo.min_update_decisions,
                ppo.min_update_decisions,
            ),
            episodes: pick(cli.episodes, config.run.episodes, 1000),
            seed: cli.seed.or(config.run.seed).unwrap_or(0),
            ablate_features: cli
                .ablate_features
                .or(config.run.ablate_features)
                .unwrap_or(false),
        }
    }

    /// 配置文件的语法校验拦不住 0 与越界比例；这里对结算后的最终值做一次范围校验，
    /// 覆盖「默认 < 文件 < CLI」的任一来源，避免把明显无效的值送进训练。
    fn validate(&self) -> Result<(), String> {
        for (name, value) in [
            ("hidden", self.hidden),
            ("layers", self.layers),
            ("card_emb", self.card_emb),
            ("min_update_decisions", self.min_update_decisions),
            ("episodes", self.episodes),
        ] {
            if value == 0 {
                return Err(format!("{name} 必须大于 0"));
            }
        }
        if !(self.lr.is_finite() && self.lr > 0.0) {
            return Err(format!("lr 必须是大于 0 的有限小数，当前为 {}", self.lr));
        }
        for (name, value) in [
            ("clip", self.clip),
            ("entropy_floor_ratio", self.entropy_floor_ratio),
        ] {
            if !(0.0..=1.0).contains(&value) {
                return Err(format!("{name} 必须在 [0, 1] 内，当前为 {value}"));
            }
        }
        if !(self.grad_clip.is_finite() && self.grad_clip >= 0.0) {
            return Err(format!(
                "grad_clip 必须是非负有限小数，当前为 {}",
                self.grad_clip
            ));
        }
        Ok(())
    }
}

#[cfg(feature = "train")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfigSection {
    Model,
    Ppo,
    Run,
}

#[cfg(feature = "train")]
impl ConfigSection {
    fn parse(name: &str, line: usize) -> Result<Self, String> {
        match name {
            "model" => Ok(Self::Model),
            "ppo" => Ok(Self::Ppo),
            "run" => Ok(Self::Run),
            other => Err(format!(
                "第 {line} 行：未知配置节 [{other}]，只支持 [model]、[ppo]、[run]"
            )),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Ppo => "ppo",
            Self::Run => "run",
        }
    }
}

/// 读取并严格解析 R24 配置文件。
#[cfg(feature = "train")]
fn parse_config(text: &str) -> Result<FileConfig, String> {
    let mut config = FileConfig::default();
    let mut section: Option<ConfigSection> = None;
    let mut sections = std::collections::BTreeSet::new();
    let mut keys = std::collections::BTreeSet::new();
    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        // 配置只含数字，`#` 之后整体是注释，无需处理字符串内的井号。
        let line = raw.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            let name = line
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
                .ok_or_else(|| format!("第 {line_no} 行：配置节头缺少右括号：{line}"))?
                .trim();
            let parsed = ConfigSection::parse(name, line_no)?;
            if !sections.insert(parsed.name()) {
                return Err(format!("第 {line_no} 行：配置节 [{name}] 重复"));
            }
            section = Some(parsed);
            continue;
        }
        let parsed = section.ok_or_else(|| {
            format!("第 {line_no} 行：键值必须写在 [model]、[ppo]、[run] 某节内：{line}")
        })?;
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("第 {line_no} 行：配置项必须是 key = value 形式：{line}"))?;
        let key = key.trim();
        let value = value.trim();
        if key.is_empty() || value.is_empty() {
            return Err(format!("第 {line_no} 行：配置项的键和值都不能为空"));
        }
        if !keys.insert((parsed.name(), key.to_string())) {
            return Err(format!(
                "第 {line_no} 行：配置项 [{}({key})] 重复",
                parsed.name()
            ));
        }
        let unsigned = |kind: &str| -> Result<u64, String> {
            value.parse::<u64>().map_err(|_| {
                format!(
                    "第 {line_no} 行：[{}.{key}] 需要{kind}，当前为 {value}",
                    parsed.name()
                )
            })
        };
        let decimal = |kind: &str| -> Result<f32, String> {
            value
                .parse::<f32>()
                .ok()
                .filter(|number| number.is_finite())
                .ok_or_else(|| {
                    format!(
                        "第 {line_no} 行：[{}.{key}] 需要{kind}，当前为 {value}",
                        parsed.name()
                    )
                })
        };
        let boolean = |kind: &str| -> Result<bool, String> {
            match value {
                "true" => Ok(true),
                "false" => Ok(false),
                _ => Err(format!(
                    "第 {line_no} 行：[{}.{key}] 需要{kind}，当前为 {value}",
                    parsed.name()
                )),
            }
        };
        match (parsed, key) {
            (ConfigSection::Model, "hidden") => {
                config.model.hidden = Some(unsigned("非负整数")? as usize);
            }
            (ConfigSection::Model, "layers") => {
                config.model.layers = Some(unsigned("非负整数")? as usize);
            }
            (ConfigSection::Model, "card_emb") => {
                config.model.card_emb = Some(unsigned("非负整数")? as usize);
            }
            (ConfigSection::Ppo, "lr") => config.ppo.lr = Some(decimal("有限小数")?),
            (ConfigSection::Ppo, "clip") => config.ppo.clip = Some(decimal("有限小数")?),
            (ConfigSection::Ppo, "entropy") => config.ppo.entropy = Some(decimal("有限小数")?),
            (ConfigSection::Ppo, "entropy_floor_ratio") => {
                config.ppo.entropy_floor_ratio = Some(decimal("有限小数")?);
            }
            (ConfigSection::Ppo, "grad_clip") => {
                config.ppo.grad_clip = Some(decimal("有限小数")?);
            }
            (ConfigSection::Ppo, "min_update_decisions") => {
                config.ppo.min_update_decisions = Some(unsigned("非负整数")? as usize);
            }
            (ConfigSection::Run, "episodes") => {
                config.run.episodes = Some(unsigned("非负整数")? as usize);
            }
            (ConfigSection::Run, "seed") => config.run.seed = Some(unsigned("非负整数")?),
            (ConfigSection::Run, "ablate_features") => {
                config.run.ablate_features = Some(boolean("true 或 false")?);
            }
            _ => {
                return Err(format!(
                    "第 {line_no} 行：[{}] 不支持配置项 {key}",
                    parsed.name()
                ));
            }
        }
    }
    for required in [ConfigSection::Model, ConfigSection::Ppo, ConfigSection::Run] {
        if !sections.contains(required.name()) {
            return Err(format!("配置缺少 [{}] 节", required.name()));
        }
    }
    Ok(config)
}

fn board_pairs(args: &[String]) -> Result<(), String> {
    use ai_train::pairs_batches::{
        PAIRS_BATCH_GAMES, PairsProgress, clear, load_batches, read_progress, write_batch,
        write_progress,
    };
    let mut out = None;
    let mut obs_out = None;
    let mut games = 7500usize;
    let mut seed = 0u64;
    let mut ablate = false;
    let mut resume = false;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        if flag == "--resume" {
            resume = true;
            continue;
        }
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--out" => out = Some(value),
            "--obs-out" => obs_out = Some(value),
            "--games" => {
                games = value
                    .parse()
                    .map_err(|_| format!("--games 不是整数：{value}"))?;
            }
            "--seed" => {
                seed = value
                    .parse()
                    .map_err(|_| format!("--seed 不是整数：{value}"))?;
            }
            "--ablate-features" => ablate = parse_ablate_flag(flag, &value)?,
            other => return Err(format!("未知参数：{other}")),
        }
    }
    let out = PathBuf::from(out.ok_or("缺少 --out")?);
    let obs_out = match obs_out {
        Some(value) => PathBuf::from(value),
        None => default_obs_path(&out),
    };
    let dir = out
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    fs::create_dir_all(&dir).map_err(|error| format!("创建目录失败：{error}"))?;
    let total_batches = games.div_ceil(PAIRS_BATCH_GAMES);
    let catalog = catalog();

    let mut samples: Vec<BoardSample> = Vec::new();
    let mut done_batches = 0usize;
    if resume {
        let progress = read_progress(&dir)?.ok_or_else(|| {
            format!(
                "没有可续训的进度记录（{}）；请先清理或去掉 --resume 重跑",
                dir.join(ai_train::pairs_batches::PROGRESS_FILE).display()
            )
        })?;
        if progress.games != games || progress.seed != seed {
            return Err(format!(
                "进度记录参数（games={}、seed={}）与本次（games={games}、seed={seed}）不一致",
                progress.games, progress.seed
            ));
        }
        if progress.batches_done > total_batches {
            return Err(format!(
                "进度记录已完成 {} 批，超过总批数 {total_batches}",
                progress.batches_done
            ));
        }
        samples = load_batches(&dir, &catalog, &progress)?;
        done_batches = progress.batches_done;
    } else {
        if read_progress(&dir)?.is_some() {
            return Err(format!(
                "产物目录已有采样进度（{}）；要续跑请加 --resume，或先清理该目录",
                dir.join(ai_train::pairs_batches::PROGRESS_FILE).display()
            ));
        }
        clear(&dir);
    }

    let threads = ai_train::board_pairs::default_threads();
    for batch in done_batches..total_batches {
        let start = batch * PAIRS_BATCH_GAMES;
        let end = (start + PAIRS_BATCH_GAMES).min(games);
        let batch_samples =
            ai_train::board_pairs::sample_games(&catalog, seed, start, end, threads);
        write_batch(&dir, batch, &batch_samples)?;
        samples.extend(batch_samples);
        write_progress(
            &dir,
            &PairsProgress {
                schema: 1,
                games,
                seed,
                batches_done: batch + 1,
            },
        )?;
        ai_train::progress::print_progress("棋盘对", end, games, "局", Some("采样中"));
    }
    if done_batches == total_batches && total_batches > 0 {
        ai_train::progress::print_progress("棋盘对", games, games, "局", Some("采样完成"));
    }
    let pairs = ai_train::board_pairs::pair_pool(&catalog, seed, samples);
    ai_train::progress::print_progress(
        "棋盘对",
        games,
        games,
        "局",
        Some(&format!("配对 {} 对，写入观测", pairs.len())),
    );
    write_dataset(&out, &obs_out, &catalog, games, seed, &pairs, ablate)?;
    clear(&dir);
    Ok(())
}

/// 配合对照数据：同一棋盘只改一处，标签是引擎结算出的胜率差。
///
/// 产物格式与 `board-pairs` 相同（`a` 是变体，`b` 是基准），读取端不用改。
fn control_pairs_command(args: &[String]) -> Result<(), String> {
    let mut out = None;
    let mut obs_out = None;
    let mut games = 200usize;
    let mut seed = 0u64;
    let mut ablate = false;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--out" => out = Some(value),
            "--obs-out" => obs_out = Some(value),
            "--games" => {
                games = value
                    .parse()
                    .map_err(|_| format!("--games 不是整数：{value}"))?;
            }
            "--seed" => {
                seed = value
                    .parse()
                    .map_err(|_| format!("--seed 不是整数：{value}"))?;
            }
            "--ablate-features" => ablate = parse_ablate_flag(flag, &value)?,
            other => return Err(format!("未知参数：{other}")),
        }
    }
    let out = PathBuf::from(out.ok_or("缺少 --out")?);
    let obs_out = match obs_out {
        Some(value) => PathBuf::from(value),
        None => default_obs_path(&out),
    };
    let catalog = catalog();
    let controls = ai_train::control_pairs::generate_control_pairs(&catalog, games, seed);
    let count = |kind: ai_train::control_pairs::ControlKind| {
        controls
            .iter()
            .filter(|control| control.kind == kind)
            .count()
    };
    {
        use ai_train::control_pairs::ControlKind;
        println!(
            "对照 {} 条（换牌 {}，换站位 {}，效果牌 {}，出牌顺序 {}，换英雄 {}，招募期英雄 {}）",
            controls.len(),
            count(ControlKind::Replace),
            count(ControlKind::Reposition),
            count(ControlKind::Effect),
            count(ControlKind::Order),
            count(ControlKind::Hero),
            count(ControlKind::HeroRecruit)
        );
    }
    let metadata = ai_train::control_pairs::metadata_lines(&controls);
    let pairs: Vec<BoardPair> = controls.into_iter().map(|control| control.pair).collect();
    write_dataset(&out, &obs_out, &catalog, games, seed, &pairs, ablate)?;
    let controls_path = out.with_file_name("controls.jsonl");
    let mut text = metadata.join("\n");
    text.push('\n');
    fs::write(&controls_path, text).map_err(|error| format!("写入失败：{error}"))
}

/// 生成商店协同关系表：启发式自博弈统计卡牌-卡牌、卡牌-英雄共现。
fn relations_command(args: &[String]) -> Result<(), String> {
    let mut out = None;
    let mut config = ai_train::relations::RelationsConfig::default();
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--out" => out = Some(value),
            "--games" => {
                config.games = value
                    .parse()
                    .map_err(|_| format!("--games 不是整数：{value}"))?;
            }
            "--seed" => {
                config.seed = value
                    .parse()
                    .map_err(|_| format!("--seed 不是整数：{value}"))?;
            }
            "--min-samples" => {
                config.min_samples = value
                    .parse()
                    .map_err(|_| format!("--min-samples 不是整数：{value}"))?;
            }
            "--min-partner-samples" => {
                config.min_partner_samples = value
                    .parse()
                    .map_err(|_| format!("--min-partner-samples 不是整数：{value}"))?;
            }
            other => return Err(format!("未知参数：{other}")),
        }
    }
    if config.games == 0 {
        return Err("--games 必须为正".to_string());
    }
    let out = PathBuf::from(out.ok_or("缺少 --out")?);
    let catalog = catalog();
    let data = ai_train::relations::generate(&catalog, config)?;
    ai_train::relations::write(&data, &out)
}

/// `--obs-out` 缺省值：与 `pairs.jsonl` 同目录的 `obs.bin`。
fn default_obs_path(pairs_path: &Path) -> PathBuf {
    pairs_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join("obs.bin")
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

#[derive(Serialize)]
struct Header<'a> {
    kind: &'a str,
    schema: u32,
    catalog_hash: String,
    games: usize,
    seed: u64,
    pairs: usize,
    /// 观测向量维度，读取端必须等于 `ai_core::OBS_DIM`。
    obs_dim: usize,
    /// 观测行数，等于 `pairs * 2`。
    samples: usize,
    /// 数据产物版本；Python 棋盘估值训练写进权重元数据。
    strategy_version: String,
    /// 观测/动作编码版本；与 `ai_core::SCHEMA_VERSION` 同源。
    schema_version: u32,
    /// 权重格式版本；与 `ai_model::WEIGHTS_VERSION` 同源。
    weights_version: u32,
    card_count: usize,
    hero_count: usize,
    skill_count: usize,
    /// 观测编码时是否置零 R1–R6 扩展特征；只写入 header，读取端不做消融。
    ablate_features: bool,
}

#[derive(Serialize)]
struct SampleJson {
    hero: String,
    playstyles: u16,
    turn: u8,
    board: Vec<MinionJson>,
}

#[derive(Serialize)]
struct MinionJson {
    card: String,
    golden: bool,
    attack: i32,
    health: i32,
}

#[derive(Serialize)]
struct PairJson {
    a: SampleJson,
    b: SampleJson,
    a_wins: bool,
    /// `a` 在 `obs.bin` 中的行号。
    obs_a: usize,
    /// `b` 在 `obs.bin` 中的行号。
    obs_b: usize,
}

impl SampleJson {
    fn from_sample(sample: &BoardSample) -> Self {
        Self {
            hero: sample.hero.clone(),
            playstyles: sample.playstyles,
            turn: sample.turn,
            board: sample
                .board
                .iter()
                .map(|minion| MinionJson {
                    card: minion.card_id.clone(),
                    golden: minion.golden,
                    attack: minion.attack(),
                    health: minion.health(),
                })
                .collect(),
        }
    }
}

fn write_dataset(
    pairs_path: &Path,
    obs_path: &Path,
    catalog: &Catalog,
    games: usize,
    seed: u64,
    pairs: &[BoardPair],
    ablate: bool,
) -> Result<(), String> {
    let index = ai_core::CardIndex::build(catalog);
    let facts = ai_core::CardFacts::build(catalog);

    // 观测先行落盘：`pairs.jsonl` 出现即代表观测完整，读取端不必处理半成品。
    if let Some(parent) = obs_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|error| format!("创建目录失败：{error}"))?;
    }
    let obs_file = File::create(obs_path).map_err(|error| format!("创建文件失败：{error}"))?;
    ai_train::progress::print_progress("棋盘对", 0, pairs.len(), "对", None);
    let total_pairs = pairs.len().max(1);
    let stride = (total_pairs / 10).max(1);
    let mut obs_writer = BufWriter::new(obs_file);
    for (row, pair) in pairs.iter().enumerate() {
        for sample in [&pair.a, &pair.b] {
            let mut observation =
                ai_train::board_pairs::board_observation(sample, &index, &facts, catalog);
            if ablate {
                ai_train::ablation::zero_extended(&mut observation);
            }
            let vector = observation.to_vec();
            for value in vector {
                obs_writer
                    .write_all(&value.to_le_bytes())
                    .map_err(|error| format!("写入失败：{error}"))?;
            }
        }
        if (row + 1) % stride == 0 || row + 1 == pairs.len() {
            ai_train::progress::print_progress("棋盘对", row + 1, pairs.len(), "对", None);
        }
    }
    obs_writer
        .flush()
        .map_err(|error| format!("刷新失败：{error}"))?;

    if let Some(parent) = pairs_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|error| format!("创建目录失败：{error}"))?;
    }
    let file = File::create(pairs_path).map_err(|error| format!("创建文件失败：{error}"))?;
    let mut writer = BufWriter::new(file);
    let header = Header {
        kind: "header",
        schema: DATA_SCHEMA_VERSION,
        catalog_hash: ai_core::catalog_hash(catalog),
        games,
        seed,
        pairs: pairs.len(),
        obs_dim: ai_core::OBS_DIM,
        samples: pairs.len() * 2,
        strategy_version: strategy_version(None, None, seed).to_string(),
        schema_version: ai_core::SCHEMA_VERSION,
        weights_version: ai_model::WEIGHTS_VERSION,
        card_count: index.card_count(),
        hero_count: index.hero_count(),
        skill_count: index.skill_count(),
        ablate_features: ablate,
    };
    writeln!(
        writer,
        "{}",
        serde_json::to_string(&header).map_err(|error| format!("序列化失败：{error}"))?
    )
    .map_err(|error| format!("写入失败：{error}"))?;
    for (row, pair) in pairs.iter().enumerate() {
        let line = PairJson {
            a: SampleJson::from_sample(&pair.a),
            b: SampleJson::from_sample(&pair.b),
            a_wins: pair.a_wins,
            obs_a: row * 2,
            obs_b: row * 2 + 1,
        };
        writeln!(
            writer,
            "{}",
            serde_json::to_string(&line).map_err(|error| format!("序列化失败：{error}"))?
        )
        .map_err(|error| format!("写入失败：{error}"))?;
    }
    writer
        .flush()
        .map_err(|error| format!("刷新失败：{error}"))?;
    println!(
        "写入 {} 对棋盘到 {}（观测 {}）",
        pairs.len(),
        pairs_path.display(),
        obs_path.display()
    );
    Ok(())
}

/// Python 棋盘估值训练命令参数。
///
/// Rust 的 `BoardValueConfig` 是唯一配置来源：步数、批大小、学习率与留出比例都要显式
/// 传给 Python，否则 manifest 记录的配置可能和实际训练用的口径漂移。
#[cfg(feature = "train")]
fn board_value_python_args(
    data_dir: &Path,
    out_dir: &Path,
    cfg: &ai_train::board_value::BoardValueConfig,
    resume: bool,
) -> Vec<String> {
    let mut args = vec![
        "-m".to_string(),
        "train.board_value".to_string(),
        "--data".to_string(),
        data_dir.display().to_string(),
        "--out".to_string(),
        out_dir.display().to_string(),
        "--steps".to_string(),
        cfg.steps.to_string(),
        "--seed".to_string(),
        cfg.seed.to_string(),
        "--batch-size".to_string(),
        cfg.batch.to_string(),
        "--lr".to_string(),
        cfg.lr.to_string(),
        "--weight-decay".to_string(),
        cfg.weight_decay.to_string(),
        "--held-out".to_string(),
        cfg.held_out.to_string(),
    ];
    if resume {
        args.push("--resume".to_string());
    }
    args
}

/// 目录内容哈希：FNV-1a 覆盖卡牌、英雄与技能 id。
#[cfg(feature = "train")]
fn board_value(args: &[String]) -> Result<(), String> {
    use ai_train::board_value::{BoardValueConfig, calibrate_report, read_pairs, split_pairs};

    reject_timing(args)?;
    let root = repo_root();
    let mut pairs_path = root.join("output/models/board-value/pairs.jsonl");
    let mut out_dir = root.join("output/models/board-value");
    let mut steps = BoardValueConfig::default().steps;
    let mut seed = 0u64;
    let mut run_id: Option<String> = None;
    let mut parent: Option<String> = None;
    let mut resume = false;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        if flag == "--resume" {
            resume = true;
            continue;
        }
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--pairs" => pairs_path = value.into(),
            "--out-dir" => out_dir = value.into(),
            "--steps" => {
                steps = value
                    .parse()
                    .map_err(|_| format!("--steps 不是整数：{value}"))?;
            }
            "--seed" => {
                seed = value
                    .parse()
                    .map_err(|_| format!("--seed 不是整数：{value}"))?;
            }
            "--run-id" => run_id = Some(value),
            "--parent-version" => parent = Some(value),
            other => return Err(format!("未知参数：{other}")),
        }
    }
    if pairs_path.file_name().and_then(|name| name.to_str()) != Some("pairs.jsonl") {
        return Err(format!(
            "--pairs 必须指向 <目录>/pairs.jsonl：Python 棋盘估值按目录读取同一份 obs.bin（当前 {}）",
            pairs_path.display()
        ));
    }
    let data_dir = pairs_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();

    let catalog = catalog();
    let index = ai_core::CardIndex::build(&catalog);
    let pairs = read_pairs(&pairs_path, &catalog).map_err(|error| error.to_string())?;
    // Python 训练读的是 `obs.bin`；校准必须与数据同一消融口径。
    let ablate = ai_train::pairs_dataset::read_ablate_features(&data_dir)
        .map_err(|error| error.to_string())?;
    let cfg = BoardValueConfig {
        steps,
        seed,
        ..BoardValueConfig::default()
    };

    let checkpoint_path = out_dir.join("checkpoint.safetensors");
    let progress_path = out_dir.join("progress.json");
    if resume {
        if !progress_path.is_file() || !checkpoint_path.is_file() {
            return Err(format!(
                "没有可续训的检查点或进度记录（{}、{}）；请先重跑本阶段",
                checkpoint_path.display(),
                progress_path.display()
            ));
        }
    } else if checkpoint_path.exists() || progress_path.exists() {
        return Err(format!(
            "产物目录已有检查点（{}）；要续训请加 --resume，或先清理该目录",
            checkpoint_path.display()
        ));
    }

    // 监督训练由 Python/MLX 承担；Rust 只读回产物做留出集校准与 manifest。
    let python = ai_train::bridge::python_interpreter();
    let python_args = board_value_python_args(&data_dir, &out_dir, &cfg, resume);
    let status = std::process::Command::new(&python)
        .args(&python_args)
        .env("PYTHONPATH", &root)
        .status()
        .map_err(|error| {
            format!(
                "启动 Python 棋盘估值训练失败（{}）：{error}；先运行 make ai-python-setup",
                python.display()
            )
        })?;
    if !status.success() {
        return Err(format!("Python 棋盘估值训练失败（状态 {status}）"));
    }

    let weights = ai_model::Weights::load(&out_dir).map_err(|error| error.to_string())?;
    weights
        .validate(&index)
        .map_err(|error| error.to_string())?;
    let (train_pairs, held) = split_pairs(&pairs, cfg.held_out);
    let calibration = calibrate_report(&weights, &cfg, &index, &catalog, &held, ablate);
    let version = strategy_version(run_id, parent, cfg.seed);
    let manifest = serde_json::json!({
        "schema": DATA_SCHEMA_VERSION,
        "strategy_version": version.to_string(),
        "weights_version": ai_model::WEIGHTS_VERSION,
        "catalog_hash": ai_core::catalog_hash(&catalog),
        "enabled_catalog_hash": ai_core::enabled_catalog_hash(&catalog),
        "obs_dim": ai_core::OBS_DIM,
        "hidden": cfg.hidden,
        "layers": cfg.layers,
        "steps": cfg.steps,
        "batch": cfg.batch,
        "lr": cfg.lr,
        "weight_decay": cfg.weight_decay,
        "held_out_ratio": cfg.held_out,
        "seed": cfg.seed,
        "ablate_features": ablate,
        "pairs": pairs.len(),
        "train": train_pairs.len(),
        "held_out": held.len(),
        // 顶层保持旧口径：全部留出集、T=1，便于与历史记录对照。
        "brier": calibration.raw_full.brier,
        "ece": calibration.raw_full.ece,
        "calibration": {
            "method": "temperature",
            "temperature": calibration.fit.temperature,
            "clamped": calibration.fit.clamped,
            "status": calibration.fit.status,
            "skipped_pairs": calibration.skipped,
            "fit": {
                "pairs": calibration.fit_pairs,
                "nll_at_1": calibration.fit.nll_at_one,
                "nll_at_t": calibration.fit.nll_at_temperature,
            },
            "measure": {
                "pairs": calibration.measure_pairs,
                "raw": {
                    "brier": calibration.measure_raw.brier,
                    "ece": calibration.measure_raw.ece,
                },
                "calibrated": {
                    "brier": calibration.measure_calibrated.brier,
                    "ece": calibration.measure_calibrated.ece,
                },
            },
            "gate": 0.03,
            "gate_metric": "calibration.measure.calibrated.ece",
            "note": "温度只用于概率报告；推理排序与单座位构筑 value_reward 未改",
        },
    });
    fs::create_dir_all(&out_dir).map_err(|error| format!("创建目录失败：{error}"))?;
    fs::write(
        out_dir.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("写入失败：{error}"))?;
    println!(
        "棋盘估值训练完成：{} 对，Brier {:.4}，ECE {:.4}；T={:.3}，测量集校准后 ECE {:.4}",
        pairs.len(),
        calibration.raw_full.brier,
        calibration.raw_full.ece,
        calibration.fit.temperature,
        calibration.measure_calibrated.ece
    );
    Ok(())
}

#[cfg(not(feature = "train"))]
fn board_value(_args: &[String]) -> Result<(), String> {
    Err("train-board-value 需要 --features train".to_string())
}

#[cfg(feature = "train")]
fn train_recruit(args: &[String]) -> Result<(), String> {
    use ai_train::env_recruit::{RewardMode, RewardShape};
    use ai_train::eval::eval_recruit_with_ablation;
    use ai_train::train_recruit::{RecruitConfig, RecruitFileConfig, train_recruit as train};

    reject_timing(args)?;
    let root = repo_root();
    let mut pairs_path = root.join("output/models/board-value/pairs.jsonl");
    let mut board_value_path = root.join("output/models/board-value");
    let mut out_dir = root.join("output/models/recruit");
    let mut config_path: Option<std::path::PathBuf> = None;
    let mut self_play_path: Option<std::path::PathBuf> = None;
    let mut episodes: Option<usize> = None;
    let mut distribution: Option<usize> = None;
    let mut seed: Option<u64> = None;
    let mut eval_seed_count: Option<usize> = None;
    let mut run_id: Option<String> = None;
    let mut parent: Option<String> = None;
    let mut batch_episodes: Option<usize> = None;
    let mut sample_threads: Option<usize> = None;
    let mut resume = false;
    let mut ablate: Option<bool> = None;
    let mut reward_mode: Option<RewardMode> = None;
    let mut no_split = false;
    let mut holdout_ratio: Option<f32> = None;
    let mut snapshot_every: Option<usize> = None;
    let mut eval_every: Option<usize> = None;
    let mut snapshot_eval_seeds: Option<usize> = None;
    let mut combat_samples: Option<u8> = None;
    let mut reward_shape: Option<RewardShape> = None;
    let mut hero_mode: Option<ai_train::train_recruit::HeroMode> = None;
    let mut lr: Option<f32> = None;
    let mut entropy: Option<f32> = None;
    let mut entropy_floor_ratio: Option<f32> = None;
    let mut grad_clip: Option<f32> = None;
    let mut gamma: Option<f32> = None;
    let mut lambda: Option<f32> = None;
    let mut clip: Option<f32> = None;
    let mut ppo_epochs: Option<usize> = None;
    let mut value_clip: Option<f32> = None;
    let mut min_update_decisions: Option<usize> = None;
    let mut hidden: Option<usize> = None;
    let mut layers: Option<usize> = None;
    let mut card_emb: Option<usize> = None;
    let mut reference_weights: Option<PathBuf> = None;
    let mut kl_coef: Option<f32> = None;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        if flag == "--resume" {
            resume = true;
            continue;
        }
        if flag == "--no-split" {
            no_split = true;
            continue;
        }
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--pairs" => pairs_path = value.into(),
            "--board-value" => board_value_path = value.into(),
            "--out-dir" => out_dir = value.into(),
            "--config" => config_path = Some(value.into()),
            "--self-play-boards" => self_play_path = Some(value.into()),
            "--episodes" => {
                episodes = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--episodes 不是整数：{value}"))?,
                );
            }
            "--distribution" => {
                distribution = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--distribution 不是整数：{value}"))?,
                );
            }
            "--seed" => {
                seed = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--seed 不是整数：{value}"))?,
                );
            }
            "--run-id" => run_id = Some(value),
            "--parent-version" => parent = Some(value),
            "--batch-episodes" => {
                batch_episodes = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--batch-episodes 不是整数：{value}"))?,
                );
            }
            "--eval-seeds" => {
                eval_seed_count = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--eval-seeds 不是整数：{value}"))?,
                );
            }
            "--sample-threads" => {
                sample_threads = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--sample-threads 不是整数：{value}"))?,
                );
            }
            "--reward-mode" => {
                reward_mode = Some(match value.as_str() {
                    "value" => RewardMode::Value,
                    "combat" => RewardMode::Combat,
                    other => {
                        return Err(format!("--reward-mode 只支持 value 或 combat：{other}"));
                    }
                });
            }
            "--holdout-ratio" => {
                holdout_ratio = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--holdout-ratio 不是小数：{value}"))?,
                );
            }
            "--snapshot-every" => {
                snapshot_every = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--snapshot-every 不是整数：{value}"))?,
                );
            }
            "--eval-every" => {
                eval_every = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--eval-every 不是整数：{value}"))?,
                );
            }
            "--snapshot-eval-seeds" => {
                snapshot_eval_seeds = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--snapshot-eval-seeds 不是整数：{value}"))?,
                );
            }
            "--combat-samples" => {
                combat_samples = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--combat-samples 不是整数：{value}"))?,
                );
            }
            "--reward-shape" => {
                reward_shape = Some(match value.as_str() {
                    "binary" => RewardShape::Binary,
                    "margin" => RewardShape::Margin,
                    other => {
                        return Err(format!("--reward-shape 只支持 binary 或 margin：{other}"));
                    }
                });
            }
            "--hero-mode" => {
                hero_mode = Some(match value.as_str() {
                    "uniform" => ai_train::train_recruit::HeroMode::Uniform,
                    "random" => ai_train::train_recruit::HeroMode::Random,
                    other => {
                        return Err(format!("--hero-mode 只支持 uniform 或 random：{other}"));
                    }
                });
            }
            "--lr" => {
                lr = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--lr 不是小数：{value}"))?,
                )
            }
            "--entropy" => {
                entropy = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--entropy 不是小数：{value}"))?,
                );
            }
            "--entropy-floor-ratio" => {
                entropy_floor_ratio = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--entropy-floor-ratio 不是小数：{value}"))?,
                );
            }
            "--grad-clip" => {
                grad_clip = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--grad-clip 不是小数：{value}"))?,
                );
            }
            "--gamma" => {
                gamma = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--gamma 不是小数：{value}"))?,
                );
            }
            "--lambda" => {
                lambda = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--lambda 不是小数：{value}"))?,
                );
            }
            "--clip" => {
                clip = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--clip 不是小数：{value}"))?,
                );
            }
            "--epochs" => {
                ppo_epochs = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--epochs 不是整数：{value}"))?,
                );
            }
            "--value-clip" => {
                value_clip = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--value-clip 不是小数：{value}"))?,
                );
            }
            "--min-update-decisions" => {
                min_update_decisions = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--min-update-decisions 不是整数：{value}"))?,
                );
            }
            "--hidden" => {
                hidden = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--hidden 不是整数：{value}"))?,
                );
            }
            "--layers" => {
                layers = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--layers 不是整数：{value}"))?,
                );
            }
            "--card-emb" => {
                card_emb = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--card-emb 不是整数：{value}"))?,
                );
            }
            "--reference-weights" => reference_weights = Some(value.into()),
            "--kl-coef" => {
                kl_coef = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--kl-coef 不是小数：{value}"))?,
                );
            }
            "--ablate-features" => ablate = Some(parse_ablate_flag(flag, &value)?),
            other => return Err(format!("未知参数：{other}")),
        }
    }

    let catalog = catalog();
    let pairs = ai_train::board_value::read_pairs(&pairs_path, &catalog)
        .map_err(|error| error.to_string())?;
    let board_value =
        ai_model::Weights::load(&board_value_path).map_err(|error| error.to_string())?;
    let mut cfg = RecruitConfig::default();
    let mut file_cfg = RecruitFileConfig::default();
    if let Some(path) = &config_path {
        let text = fs::read_to_string(path)
            .map_err(|error| format!("读取配置 {} 失败：{error}", path.display()))?;
        file_cfg = serde_json::from_str(&text)
            .map_err(|error| format!("解析配置 {} 失败：{error}", path.display()))?;
        cfg.apply_file(&file_cfg);
    }
    // 命令行显式给出的值覆盖配置文件；未给出的保持文件或默认值。
    if let Some(value) = episodes {
        cfg.episodes = value;
    }
    if let Some(value) = seed {
        cfg.seed = value;
    }
    if let Some(value) = batch_episodes {
        cfg.batch_episodes = value;
    }
    if let Some(value) = sample_threads {
        cfg.sample_threads = value;
    }
    if let Some(value) = ablate {
        cfg.ablate_features = value;
    }
    cfg.resume = resume;
    if let Some(value) = holdout_ratio {
        cfg.holdout_ratio = value;
    }
    if no_split {
        cfg.holdout_ratio = 0.0;
    }
    if let Some(value) = snapshot_every {
        cfg.snapshot_every = Some(value);
    }
    if let Some(value) = eval_every {
        cfg.eval_every = Some(value);
    }
    if let Some(value) = snapshot_eval_seeds {
        cfg.snapshot_eval_seeds = value;
    }
    if let Some(value) = combat_samples {
        cfg.combat_samples = value.max(1);
    }
    if let Some(value) = reward_shape {
        cfg.reward_shape = value;
    }
    if let Some(value) = hero_mode {
        cfg.hero_mode = value;
    }
    if let Some(value) = lr {
        cfg.ppo.lr = value;
    }
    if let Some(value) = entropy {
        cfg.ppo.entropy = value;
    }
    if let Some(value) = entropy_floor_ratio {
        cfg.ppo.entropy_floor_ratio = value;
    }
    if let Some(value) = grad_clip {
        cfg.ppo.grad_clip = value;
    }
    if let Some(value) = gamma {
        cfg.ppo.gamma = value;
    }
    if let Some(value) = lambda {
        cfg.ppo.lambda = value;
    }
    if let Some(value) = clip {
        cfg.ppo.clip = value;
    }
    if let Some(value) = ppo_epochs {
        cfg.ppo.epochs = value;
    }
    if let Some(value) = value_clip {
        cfg.ppo.value_clip = value;
    }
    if let Some(value) = min_update_decisions {
        cfg.ppo.min_update_decisions = value;
    }
    if let Some(value) = hidden {
        cfg.model.hidden = value;
    }
    if let Some(value) = layers {
        cfg.model.layers = value;
    }
    if let Some(value) = card_emb {
        cfg.model.card_emb = value;
    }
    if let Some(mode) = reward_mode {
        // 缺省用配置值（配置缺省为真实战斗胜负）；`value` 只作对照。
        cfg.value_reward = matches!(mode, RewardMode::Value);
    }
    cfg.reference_weights = reference_weights;
    if let Some(value) = kl_coef {
        cfg.kl_coef = value;
    }
    let distribution = distribution.or(file_cfg.distribution).unwrap_or(2000);
    let eval_seed_count = eval_seed_count.or(file_cfg.eval_seeds).unwrap_or(200);
    let mut pool = distribution_boards(&pairs, distribution, cfg.seed);
    let mut self_play_count = 0usize;
    if let Some(path) = &self_play_path {
        let extra = ai_train::self_play::read_boards(path, &catalog)?;
        if extra.is_empty() {
            return Err(format!("自对弈棋盘为空：{}", path.display()));
        }
        self_play_count = extra.len();
        pool.extend(extra);
    }
    let (train_pool, holdout_pool) = split_boards(&pool, cfg.holdout_ratio, cfg.seed)?;
    let eval_pool = if holdout_pool.is_empty() {
        &train_pool
    } else {
        &holdout_pool
    };
    let output = train(
        &catalog,
        &train_pool,
        &holdout_pool,
        Some(&board_value),
        &cfg,
        &ai_train::bridge::python_interpreter(),
        &out_dir.join("run"),
    )
    .map_err(|error| error.to_string())?;
    output
        .weights
        .save(&out_dir.join(ai_model::WEIGHTS_FILE))
        .map_err(|error| error.to_string())?;

    let seeds = ai_train::eval::eval_seeds(eval_seed_count);
    ai_train::train_recruit::validate_eval_seeds(cfg.seed, cfg.episodes, &seeds)?;
    let holdout_report = eval_recruit_with_ablation(
        &catalog,
        &output.weights,
        eval_pool,
        &seeds,
        cfg.ablate_features,
    );
    let train_report = eval_recruit_with_ablation(
        &catalog,
        &output.weights,
        &train_pool,
        &seeds,
        cfg.ablate_features,
    );
    let holdout_by_hero =
        serde_json::to_value(&holdout_report.by_hero).map_err(|error| error.to_string())?;
    let train_by_hero =
        serde_json::to_value(&train_report.by_hero).map_err(|error| error.to_string())?;
    let version = strategy_version(run_id, parent, cfg.seed);
    // 生效配置单独构造：字段多，内联进 manifest 的 `json!` 会超过宏递归上限。
    let config_json = serde_json::json!({
        "episodes": cfg.episodes,
        "batch_episodes": cfg.batch_episodes,
        "seed": cfg.seed,
        "eval_seeds": eval_seed_count,
        "distribution": distribution,
        "sample_threads": cfg.sample_threads,
        "value_reward": cfg.value_reward,
        "ablate_features": cfg.ablate_features,
        "holdout_ratio": cfg.holdout_ratio,
        "snapshot_every": cfg.snapshot_every,
        "eval_every": cfg.eval_every,
        "snapshot_eval_seeds": cfg.snapshot_eval_seeds,
        "combat_samples": cfg.combat_samples,
        "hero_mode": match cfg.hero_mode {
            ai_train::train_recruit::HeroMode::Uniform => "uniform",
            ai_train::train_recruit::HeroMode::Random => "random",
        },
        "reward_shape": match cfg.reward_shape {
            RewardShape::Binary => "binary",
            RewardShape::Margin => "margin",
        },
        "lr": cfg.ppo.lr,
        "entropy": cfg.ppo.entropy,
        "entropy_floor_ratio": cfg.ppo.entropy_floor_ratio,
        "grad_clip": cfg.ppo.grad_clip,
        "gamma": cfg.ppo.gamma,
        "lambda": cfg.ppo.lambda,
        "clip": cfg.ppo.clip,
        "epochs": cfg.ppo.epochs,
        "value_clip": cfg.ppo.value_clip,
        "min_update_decisions": cfg.ppo.min_update_decisions,
        "hidden": cfg.model.hidden,
        "layers": cfg.model.layers,
        "card_emb": cfg.model.card_emb,
        "kl_coef": cfg.kl_coef,
    });
    let manifest = serde_json::json!({
        "schema": DATA_SCHEMA_VERSION,
        "strategy_version": version.to_string(),
        "weights_version": ai_model::WEIGHTS_VERSION,
        "catalog_hash": ai_core::catalog_hash(&catalog),
        "enabled_catalog_hash": ai_core::enabled_catalog_hash(&catalog),
        "obs_dim": cfg.model.obs_dim,
        "hidden": cfg.model.hidden,
        "layers": cfg.model.layers,
        "card_emb": cfg.model.card_emb,
        "episodes": output.episodes,
        "batch_episodes": cfg.batch_episodes,
        "min_update_decisions": cfg.ppo.min_update_decisions,
        "rounds": output.rounds,
        "updates": output.updates,
        "skipped_updates": output.skipped_updates,
        "board_value_copied_tensors": output.board_value_copied,
        "seed": cfg.seed,
        "ablate_features": cfg.ablate_features,
        "reward_mode": if cfg.value_reward { "value" } else { "combat" },
        "distribution": pool.len(),
        "self_play_boards": self_play_count,
        "train_boards": train_pool.len(),
        "holdout_boards": holdout_pool.len(),
        "holdout_ratio": cfg.holdout_ratio,
        "eval_holdout": {
            "win_rate": holdout_report.win_rate,
            "mean_margin": holdout_report.mean_margin,
            "games": holdout_report.games,
            "by_hero": holdout_by_hero.clone(),
        },
        "eval_train": {
            "win_rate": train_report.win_rate,
            "mean_margin": train_report.mean_margin,
            "games": train_report.games,
            "by_hero": train_by_hero,
        },
        "gap": train_report.win_rate - holdout_report.win_rate,
        "eval_curve": output
            .curve
            .iter()
            .map(|point| {
                serde_json::json!({
                    "episodes": point.episodes,
                    "win_rate": point.win_rate,
                    "mean_margin": point.mean_margin,
                })
            })
            .collect::<Vec<_>>(),
        "best_episodes": output.best_episodes,
        "final_holdout_win_rate": output.final_win_rate,
        "hero_mode": match cfg.hero_mode {
            ai_train::train_recruit::HeroMode::Uniform => "uniform",
            ai_train::train_recruit::HeroMode::Random => "random",
        },
        "hero_counts": output.hero_counts,
        "hero_episodes_per_hero": cfg.episodes / output.hero_counts.len().max(1),
        "config": config_json,
        "mean_return": output.mean_return,
        "last_metrics": {
            "policy_loss": output.last_metrics.policy_loss,
            "value_loss": output.last_metrics.value_loss,
            "entropy": output.last_metrics.entropy,
            "clip_fraction": output.last_metrics.clip_fraction,
        },
    });
    let eval = serde_json::json!({
        "schema": DATA_SCHEMA_VERSION,
        "win_rate": holdout_report.win_rate,
        "mean_margin": holdout_report.mean_margin,
        "games": holdout_report.games,
        "by_hero": holdout_by_hero,
        "seeds": seeds.len(),
        "seed_base": ai_train::eval::EVAL_SEED_BASE,
        "train_seed_start": cfg.seed,
        "train_seed_end_exclusive": cfg.seed.wrapping_add(cfg.episodes as u64),
        "train_eval_overlap": false,
    });
    fs::create_dir_all(&out_dir).map_err(|error| format!("创建目录失败：{error}"))?;
    fs::write(
        out_dir.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("写入失败：{error}"))?;
    fs::write(
        out_dir.join("eval.json"),
        serde_json::to_vec_pretty(&eval).map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("写入失败：{error}"))?;
    println!(
        "单座位构筑训练完成：{} 局，{} 次更新（跳过 {}），平均回报 {:.3}，胜率 {:.3}，均差 {:.3}",
        output.episodes,
        output.updates,
        output.skipped_updates,
        output.mean_return,
        holdout_report.win_rate,
        holdout_report.mean_margin
    );
    Ok(())
}

#[cfg(not(feature = "train"))]
fn train_recruit(_args: &[String]) -> Result<(), String> {
    Err("train-recruit 需要 --features train".to_string())
}

/// 用指定权重跑完整对局，采样棋盘写 JSONL，供 `train-recruit --self-play-boards` 使用。
#[cfg(feature = "train")]
fn self_play_boards(args: &[String]) -> Result<(), String> {
    let root = repo_root();
    let mut weights_path = root.join("output/models/full-game");
    let mut out = root.join("output/self-play-boards.jsonl");
    let mut episodes = 100usize;
    let mut seed = 0u64;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--weights" => weights_path = value.into(),
            "--out" => out = value.into(),
            "--episodes" => {
                episodes = value
                    .parse()
                    .map_err(|_| format!("--episodes 不是整数：{value}"))?;
            }
            "--seed" => {
                seed = value
                    .parse()
                    .map_err(|_| format!("--seed 不是整数：{value}"))?;
            }
            other => return Err(format!("未知参数：{other}")),
        }
    }
    let catalog = catalog();
    let weights = ai_model::Weights::load(&weights_path).map_err(|error| error.to_string())?;
    let boards =
        ai_train::self_play::generate_self_play_boards(&catalog, &weights, episodes, seed)?;
    ai_train::self_play::write_boards(&out, &boards)?;
    println!("自对弈棋盘：{} 个样本 -> {}", boards.len(), out.display());
    Ok(())
}

#[cfg(not(feature = "train"))]
fn self_play_boards(_args: &[String]) -> Result<(), String> {
    Err("self-play-boards 需要 --features train".to_string())
}

/// 从棋盘对里取冻结的对手分布：按顺序交替取两侧棋盘，跳过重复棋盘。
///
/// 重复按「玩法 + 随从集合（卡、金币色、当前攻血）」判定：只在英雄或实例编号上
/// 不同的棋盘算同一份对手，取先出现的那一份。
#[cfg(feature = "train")]
fn distribution_boards(pairs: &[BoardPair], wanted: usize, seed: u64) -> Vec<BoardSample> {
    let mut buckets: std::collections::BTreeMap<u8, Vec<BoardSample>> =
        std::collections::BTreeMap::new();
    let mut seen = std::collections::BTreeSet::new();
    for pair in pairs {
        for sample in [&pair.a, &pair.b] {
            if sample.board.is_empty() || !seen.insert(board_key(sample)) {
                continue;
            }
            buckets.entry(sample.turn).or_default().push(sample.clone());
        }
    }
    let mut rng = ai_train::random_policy::RandomPolicy::new(seed ^ 0x5EED_B0A2D);
    let mut iterators: Vec<std::vec::IntoIter<BoardSample>> = buckets
        .into_values()
        .map(|mut bucket| {
            for i in (1..bucket.len()).rev() {
                let j = rng.below((i + 1) as u64) as usize;
                bucket.swap(i, j);
            }
            bucket.into_iter()
        })
        .collect();
    // 按回合分桶轮转抽取：各采样回合比例接近均匀，不被文件顺序或头部偏斜主导。
    let mut boards = Vec::with_capacity(wanted);
    while boards.len() < wanted && !iterators.is_empty() {
        iterators.retain_mut(|iter| match iter.next() {
            Some(board) => {
                boards.push(board);
                true
            }
            None => false,
        });
    }
    boards
}

/// 把对手池切成训练池与 holdout 池；切分用确定性洗牌，保证可复现。
///
/// `holdout_ratio = 0` 表示不切分，全部棋盘进训练池，评测也用它。
#[cfg(feature = "train")]
fn split_boards(
    boards: &[BoardSample],
    holdout_ratio: f32,
    seed: u64,
) -> Result<(Vec<BoardSample>, Vec<BoardSample>), String> {
    if !(0.0..1.0).contains(&holdout_ratio) {
        return Err(format!("holdout_ratio 必须在 [0, 1) 内：{holdout_ratio}"));
    }
    if holdout_ratio == 0.0 {
        return Ok((boards.to_vec(), Vec::new()));
    }
    let holdout_len = ((boards.len() as f32) * holdout_ratio).round() as usize;
    if holdout_len < 200 {
        return Err(format!(
            "holdout 棋盘只有 {holdout_len} 个，至少需要 200；请扩大 --distribution 或调大 --holdout-ratio"
        ));
    }
    if boards.len() <= holdout_len {
        return Err("holdout 切分后训练池为空".to_string());
    }
    let mut shuffled = boards.to_vec();
    let mut rng = ai_train::random_policy::RandomPolicy::new(seed ^ 0x40D5_E7A1);
    for i in (1..shuffled.len()).rev() {
        let j = rng.below((i + 1) as u64) as usize;
        shuffled.swap(i, j);
    }
    let holdout = shuffled[..holdout_len].to_vec();
    let train = shuffled[holdout_len..].to_vec();
    Ok((train, holdout))
}

/// 棋盘去重键：回合、玩法掩码与排序后的随从属性。
#[cfg(feature = "train")]
type BoardKey = (u8, u16, Vec<(String, bool, i32, i32)>);

/// 去重键：玩法掩码与排序后的随从 `(卡, 金币色, 攻击, 生命)`；实例编号不参与。
#[cfg(feature = "train")]
fn board_key(sample: &BoardSample) -> BoardKey {
    let mut minions: Vec<(String, bool, i32, i32)> = sample
        .board
        .iter()
        .map(|minion| {
            (
                minion.card_id.clone(),
                minion.golden,
                minion.attack(),
                minion.health(),
            )
        })
        .collect();
    minions.sort();
    (sample.turn, sample.playstyles, minions)
}

/// 覆盖统计的展示串：`名字=座位局数`，按名字升序。
#[cfg(feature = "train")]
fn coverage_line(counts: &std::collections::BTreeMap<String, usize>) -> String {
    counts
        .iter()
        .map(|(name, count)| format!("{name}={count}"))
        .collect::<Vec<_>>()
        .join("，")
}

#[cfg(feature = "train")]
fn train_full_game(args: &[String]) -> Result<(), String> {
    use ai_train::seat_strategy::SeatStrategyConfig;
    use ai_train::shaping::ShapingKind;
    use ai_train::train_full_game::{FullGameConfig, train_full_game as train};

    reject_timing(args)?;
    let root = repo_root();
    let mut config_path: Option<PathBuf> = None;
    let mut overrides = FullGameOverrides::default();
    let mut pairs_path = root.join("output/models/board-value/pairs.jsonl");
    let mut board_value_path = root.join("output/models/board-value");
    let mut recruit_path = root.join("output/models/recruit");
    let mut out_dir = root.join("output/models/full-game");
    let mut recruit_mix = 0.3f32;
    let mut distribution = 200usize;
    let mut run_id: Option<String> = None;
    let mut parent: Option<String> = None;
    // 快照与检查点按局数记账；0 表示自动按总局数四等分。
    let mut snapshot_every = 0usize;
    let mut checkpoint_every = 0usize;
    // 训练采样温度；1.0 为默认（不缩放）。小于 1 会放大「每回合结束」的退化
    // 模式，只作实验开关。
    let mut sample_temperature = 1.0f32;
    let mut max_rearrange = ai_core::MAX_REARRANGE_PER_TURN;
    let mut lr_floor = 0.1f32;
    let mut entropy_final = 0.0f32;
    let mut objective = ai_train::ppo::Objective::Ppo;
    let mut candidate_prune = false;
    let mut rearrange_dedupe = true;
    // `--shaping` 接受逗号分隔的势函数列表：列表长度即默认 current 座位数。
    let mut shaping: Option<Vec<ShapingKind>> = None;
    let mut batch_episodes: Option<usize> = None;
    let mut heuristic_seats = 1usize;
    let mut seat_strategies = SeatStrategyConfig::default();
    let mut sample_threads: Option<usize> = None;
    let mut resume = false;
    let mut detail_out: Option<PathBuf> = None;
    let mut reference_weights: Option<PathBuf> = None;
    let mut kl_coef: Option<f32> = None;
    let mut build_guide: Option<PathBuf> = None;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        if flag == "--resume" {
            resume = true;
            continue;
        }
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--config" => config_path = Some(value.into()),
            "--detail-out" => detail_out = Some(value.into()),
            "--pairs" => pairs_path = value.into(),
            "--board-value" => board_value_path = value.into(),
            "--recruit" => recruit_path = value.into(),
            "--out-dir" => out_dir = value.into(),
            "--episodes" => {
                overrides.episodes = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--episodes 不是整数：{value}"))?,
                );
            }
            "--recruit-mix" => {
                recruit_mix = value
                    .parse()
                    .map_err(|_| format!("--recruit-mix 不是小数：{value}"))?;
            }
            "--distribution" => {
                distribution = value
                    .parse()
                    .map_err(|_| format!("--distribution 不是整数：{value}"))?;
            }
            "--seed" => {
                overrides.seed = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--seed 不是整数：{value}"))?,
                );
            }
            "--hidden" => {
                overrides.hidden = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--hidden 不是整数：{value}"))?,
                );
            }
            "--layers" => {
                overrides.layers = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--layers 不是整数：{value}"))?,
                );
            }
            "--card-emb" => {
                overrides.card_emb = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--card-emb 不是整数：{value}"))?,
                );
            }
            "--lr" => {
                overrides.lr = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--lr 不是小数：{value}"))?,
                );
            }
            "--clip" => {
                overrides.clip = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--clip 不是小数：{value}"))?,
                );
            }
            "--entropy" => {
                overrides.entropy = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--entropy 不是小数：{value}"))?,
                );
            }
            "--entropy-floor-ratio" => {
                overrides.entropy_floor_ratio = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--entropy-floor-ratio 不是小数：{value}"))?,
                );
            }
            "--grad-clip" => {
                overrides.grad_clip = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--grad-clip 不是小数：{value}"))?,
                );
            }
            "--min-update-decisions" => {
                overrides.min_update_decisions = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--min-update-decisions 不是整数：{value}"))?,
                );
            }
            "--run-id" => run_id = Some(value),
            "--parent-version" => parent = Some(value),
            "--max-rearrange" => {
                max_rearrange = value
                    .parse()
                    .map_err(|_| format!("--max-rearrange 不是整数：{value}"))?;
            }
            "--checkpoint-every" => {
                checkpoint_every = value
                    .parse()
                    .map_err(|_| format!("--checkpoint-every 不是整数：{value}"))?;
            }
            "--snapshot-every" => {
                snapshot_every = value
                    .parse()
                    .map_err(|_| format!("--snapshot-every 不是整数：{value}"))?;
            }
            "--sample-temperature" => {
                sample_temperature = value
                    .parse()
                    .map_err(|_| format!("--sample-temperature 不是小数：{value}"))?;
                if !sample_temperature.is_finite() || sample_temperature <= 0.0 {
                    return Err(format!("--sample-temperature 必须为正数：{value}"));
                }
            }
            "--lr-floor" => {
                lr_floor = value
                    .parse()
                    .map_err(|_| format!("--lr-floor 不是小数：{value}"))?;
            }
            "--entropy-final" => {
                entropy_final = value
                    .parse()
                    .map_err(|_| format!("--entropy-final 不是小数：{value}"))?;
            }
            "--objective" => {
                objective = ai_train::ppo::Objective::parse(&value)
                    .ok_or_else(|| format!("--objective 只支持 ppo 或 grpo：{value}"))?;
            }
            "--candidate-prune" => {
                candidate_prune = match value.as_str() {
                    "on" => true,
                    "off" => false,
                    other => {
                        return Err(format!("--candidate-prune 只支持 on 或 off：{other}"));
                    }
                };
            }
            "--rearrange-dedupe" => {
                rearrange_dedupe = match value.as_str() {
                    "on" => true,
                    "off" => false,
                    other => {
                        return Err(format!("--rearrange-dedupe 只支持 on 或 off：{other}"));
                    }
                };
            }
            "--ablate-features" => {
                overrides.ablate_features = Some(parse_ablate_flag(flag, &value)?);
            }
            "--shaping" => {
                shaping = Some(
                    ShapingKind::parse_list(&value)
                        .map_err(|error| format!("--shaping 无效：{error}"))?,
                );
            }
            "--reference-weights" => reference_weights = Some(value.into()),
            "--build-guide" => build_guide = Some(value.into()),
            "--kl-coef" => {
                kl_coef = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--kl-coef 不是小数：{value}"))?,
                );
            }
            "--heuristic-seats" => {
                heuristic_seats = value
                    .parse()
                    .map_err(|_| format!("--heuristic-seats 不是整数：{value}"))?;
            }
            "--seat-strategy" => {
                seat_strategies
                    .apply_assignment(&value)
                    .map_err(|error| format!("--seat-strategy 无效：{error}"))?;
            }
            "--batch-episodes" => {
                batch_episodes = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--batch-episodes 不是整数：{value}"))?,
                );
            }
            "--sample-threads" => {
                sample_threads = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--sample-threads 不是整数：{value}"))?,
                );
            }
            other => return Err(format!("未知参数：{other}")),
        }
    }

    let file_config = match &config_path {
        Some(path) => {
            // 任务习惯从仓库根写 `train/configs/...`；make 在 server/ 下执行，
            // 相对路径先按当前目录找，找不到再按仓库根解析。
            let path = if path.is_relative() && !path.exists() {
                root.join(path)
            } else {
                path.clone()
            };
            let text = fs::read_to_string(&path)
                .map_err(|error| format!("读取配置失败（{}）：{error}", path.display()))?;
            parse_config(&text)?
        }
        None => FileConfig::default(),
    };
    let settings = FullGameSettings::resolve(&file_config, &overrides);
    settings.validate()?;
    let episodes = settings.episodes;
    let seed = settings.seed;

    let catalog = catalog();
    let pairs = ai_train::board_value::read_pairs(&pairs_path, &catalog)
        .map_err(|error| error.to_string())?;
    let board_value =
        ai_model::Weights::load(&board_value_path).map_err(|error| error.to_string())?;
    // 单座位构筑权重缺失时允许从随机初始化开始，便于只跑八人完整对局的冒烟。
    let recruit = ai_model::Weights::load(&recruit_path).ok();
    if recruit.is_none() {
        eprintln!(
            "没有读到单座位构筑权重（{}），演员从随机初始化开始",
            recruit_path.display()
        );
    }
    let pool = distribution_boards(&pairs, distribution, seed);
    let cfg = FullGameConfig {
        episodes,
        recruit_mix,
        seed,
        // 按局数进度落盘，短链也有中途检查点可评；崩溃后最近的检查点还能拿去评测。
        checkpoint_dir: Some(out_dir.join("snapshots")),
        checkpoint_every,
        snapshot_every,
        sample_temperature,
        max_rearrange,
        candidate_prune,
        rearrange_dedupe,
        ablate_features: settings.ablate_features,
        batch_episodes: batch_episodes.unwrap_or(FullGameConfig::default().batch_episodes),
        heuristic_seats,
        shaping: shaping.unwrap_or_else(|| FullGameConfig::default().shaping),
        seat_strategies,
        reference_weights,
        kl_coef: kl_coef.unwrap_or(0.0),
        build_guide,
        sample_threads: sample_threads.unwrap_or(0),
        lr_floor,
        entropy_final,
        resume,
        model: ai_model::ModelConfig {
            obs_dim: ai_core::OBS_DIM,
            card_emb: settings.card_emb,
            hidden: settings.hidden,
            layers: settings.layers,
        },
        ppo: ai_train::ppo::PpoConfig {
            objective,
            lr: settings.lr,
            clip: settings.clip,
            entropy: settings.entropy,
            entropy_floor_ratio: settings.entropy_floor_ratio,
            grad_clip: settings.grad_clip,
            min_update_decisions: settings.min_update_decisions,
            ..ai_train::ppo::PpoConfig::default()
        },
        detail_out,
        detail_run_id: run_id.clone().unwrap_or_else(|| {
            out_dir
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "unknown".to_string())
        }),
        ..FullGameConfig::default()
    };
    let output = train(
        &catalog,
        &pool,
        Some(&board_value),
        recruit.as_ref(),
        &cfg,
        &ai_train::bridge::python_interpreter(),
        &out_dir.join("run"),
    )
    .map_err(|error| error.to_string())?;
    output
        .weights
        .save(&out_dir.join(ai_model::WEIGHTS_FILE))
        .map_err(|error| error.to_string())?;

    let version = strategy_version(run_id, parent, cfg.seed);
    let manifest = serde_json::json!({
        "schema": DATA_SCHEMA_VERSION,
        "strategy_version": version.to_string(),
        "weights_version": ai_model::WEIGHTS_VERSION,
        "catalog_hash": ai_core::catalog_hash(&catalog),
        "enabled_catalog_hash": ai_core::enabled_catalog_hash(&catalog),
        "obs_dim": cfg.model.obs_dim,
        "hidden": cfg.model.hidden,
        "layers": cfg.model.layers,
        "card_emb": cfg.model.card_emb,
        "episodes": output.episodes,
        "transitions": output.transitions,
        "recruit_mix": cfg.recruit_mix,
        "league_size": cfg.league_size,
        "snapshot_every_episodes": cfg.snapshot_stride(),
        "checkpoint_every_episodes": cfg.checkpoint_stride(),
        "sample_temperature": cfg.sample_temperature,
        "max_rearrange": cfg.max_rearrange,
        "candidate_prune": cfg.candidate_prune,
        "rearrange_dedupe": cfg.rearrange_dedupe,
        "ablate_features": cfg.ablate_features,
        "shaping": ai_train::train_full_game::shaping_list(&cfg.shaping),
        "coverage": {
            "episodes": output.coverage.episodes,
            "controlled_seats": output.coverage.controlled_seats,
            "strategies": output.coverage.strategies,
            "shapings": output.coverage.shapings,
        },
        "lr": cfg.ppo.lr,
        "lr_floor": cfg.lr_floor,
        "entropy": cfg.ppo.entropy,
        "entropy_final": cfg.entropy_final,
        "entropy_floor_ratio": cfg.ppo.entropy_floor_ratio,
        "grad_clip": cfg.ppo.grad_clip,
        "min_update_decisions": cfg.ppo.min_update_decisions,
        "value_clip": cfg.ppo.value_clip,
        "objective": cfg.ppo.objective.as_str(),
        "snapshots": output.snapshots,
        "seed": cfg.seed,
        "distribution": pool.len(),
        "mean_placement": output.mean_placement,
        "mean_return": output.mean_return,
        "last_metrics": {
            "policy_loss": output.last_metrics.policy_loss,
            "value_loss": output.last_metrics.value_loss,
            "entropy": output.last_metrics.entropy,
            "clip_fraction": output.last_metrics.clip_fraction,
        },
    });
    fs::create_dir_all(&out_dir).map_err(|error| format!("创建目录失败：{error}"))?;
    fs::write(
        out_dir.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("写入失败：{error}"))?;
    println!(
        "八人完整对局训练完成：{} 局（{} 条决策进梯度），平均名次 {:.2}，平均回报 {:.3}，快照 {}",
        output.episodes,
        output.transitions,
        output.mean_placement,
        output.mean_return,
        output.snapshots
    );
    println!(
        "覆盖统计（{} 局）：策略 {}；势函数 {}；受控座位 {}",
        output.coverage.episodes,
        coverage_line(&output.coverage.strategies),
        coverage_line(&output.coverage.shapings),
        output.coverage.controlled_seats,
    );
    Ok(())
}

#[cfg(not(feature = "train"))]
fn train_full_game(_args: &[String]) -> Result<(), String> {
    Err("train-full-game 需要 --features train".to_string())
}

#[cfg(feature = "train")]
fn train_behavior_cloning(args: &[String]) -> Result<(), String> {
    ai_train::behavior_cloning::run(args)
}

#[cfg(not(feature = "train"))]
fn train_behavior_cloning(_args: &[String]) -> Result<(), String> {
    Err("train-behavior-cloning 需要 --features train".to_string())
}

/// R28 `profile`：固定 N 次更新、开分段计时、打印分段表、不写模型。
///
/// 与 `train-full-game` 的区别只在编排：计时日志固定打开，检查点关闭，更新次数用
/// `max_updates` 截断；`deploy.safetensors` 必须不存在，否则说明编排有误。
#[cfg(feature = "train")]
fn profile(args: &[String]) -> Result<(), String> {
    use ai_train::train_full_game::{FullGameConfig, train_full_game as train};

    let root = repo_root();
    let mut updates = 20usize;
    let mut out_dir = root.join("output/ai-profile");
    let mut timing_log: Option<PathBuf> = None;
    let mut pairs_path = root.join("output/models/board-value/pairs.jsonl");
    let mut board_value_path = root.join("output/models/board-value");
    let mut recruit_path = root.join("output/models/recruit");
    let mut distribution = 200usize;
    let mut batch_episodes = FullGameConfig::default().batch_episodes;
    let mut sample_threads = 0usize;
    let mut seed = 0u64;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--updates" => {
                updates = value
                    .parse()
                    .map_err(|_| format!("--updates 不是整数：{value}"))?;
            }
            "--out-dir" => out_dir = value.into(),
            "--log" => timing_log = Some(value.into()),
            "--pairs" => pairs_path = value.into(),
            "--board-value" => board_value_path = value.into(),
            "--recruit" => recruit_path = value.into(),
            "--distribution" => {
                distribution = value
                    .parse()
                    .map_err(|_| format!("--distribution 不是整数：{value}"))?;
            }
            "--batch-episodes" => {
                batch_episodes = value
                    .parse()
                    .map_err(|_| format!("--batch-episodes 不是整数：{value}"))?;
            }
            "--sample-threads" => {
                sample_threads = value
                    .parse()
                    .map_err(|_| format!("--sample-threads 不是整数：{value}"))?;
            }
            "--seed" => {
                seed = value
                    .parse()
                    .map_err(|_| format!("--seed 不是整数：{value}"))?;
            }
            other => return Err(format!("未知参数：{other}")),
        }
    }
    if updates == 0 {
        return Err("--updates 必须大于 0".to_string());
    }
    if batch_episodes == 0 {
        return Err("--batch-episodes 必须大于 0".to_string());
    }
    let timing_log = timing_log.unwrap_or_else(|| out_dir.join("timing.jsonl"));

    let catalog = catalog();
    let pairs = ai_train::board_value::read_pairs(&pairs_path, &catalog)
        .map_err(|error| error.to_string())?;
    let board_value =
        ai_model::Weights::load(&board_value_path).map_err(|error| error.to_string())?;
    let recruit = ai_model::Weights::load(&recruit_path).ok();
    if recruit.is_none() {
        eprintln!(
            "没有读到单座位构筑权重（{}），演员从随机初始化开始",
            recruit_path.display()
        );
    }
    let pool = distribution_boards(&pairs, distribution, seed);
    let cfg = FullGameConfig {
        // 跳过更新时循环会再采一批，因此局数上限留一倍余量；`max_updates`
        // 保证成功更新恰好 N 次后停止。
        episodes: updates
            .saturating_mul(batch_episodes)
            .saturating_mul(2)
            .max(batch_episodes),
        batch_episodes,
        sample_threads,
        seed,
        checkpoint_dir: None,
        checkpoint_every: 0,
        // 只计时：不在联赛里塞快照，保持每轮对手组成稳定。
        snapshot_every: usize::MAX,
        // profile 只产出计时数据：worker 的续训检查点也关掉，运行目录里不该出现
        // `checkpoint.safetensors`（频率取 `usize::MAX`，实际不会命中取模）。
        worker_checkpoint_every: Some(usize::MAX),
        timing_log: Some(timing_log.clone()),
        max_updates: Some(updates),
        ..FullGameConfig::default()
    };
    let output = train(
        &catalog,
        &pool,
        Some(&board_value),
        recruit.as_ref(),
        &cfg,
        &ai_train::bridge::python_interpreter(),
        &out_dir.join("run"),
    )
    .map_err(|error| error.to_string())?;
    let deploy = out_dir.join(ai_model::WEIGHTS_FILE);
    if deploy.exists() {
        return Err(format!(
            "profile 不应写模型，但 {} 存在；请先清理输出目录",
            deploy.display()
        ));
    }
    let run_dir = out_dir.join("run");
    // 推理布局权重是 worker 每轮的正常产物，profile 不需要留档，跑完即删。
    let run_weights = run_dir.join(ai_train::bridge::WEIGHTS_FILE);
    if let Err(error) = std::fs::remove_file(&run_weights)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        return Err(format!("删除 {} 失败：{error}", run_weights.display()));
    }
    // 白名单替代逐个否定断言：运行目录只允许批次、初始权重与指标文件；
    // 检查点或残留权重都会在这里以文件名报出来。
    const ALLOWED: [&str; 3] = [
        ai_train::bridge::BATCH_FILE,
        ai_train::trainer::INIT_FILE,
        "metrics.jsonl",
    ];
    let entries = std::fs::read_dir(&run_dir)
        .map_err(|error| format!("读取 {} 失败：{error}", run_dir.display()))?;
    let mut present = std::collections::BTreeSet::new();
    let mut unexpected = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("读取运行目录项失败：{error}"))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if ALLOWED.contains(&name.as_str()) {
            present.insert(name);
        } else {
            unexpected.push(name);
        }
    }
    if !unexpected.is_empty() {
        return Err(format!(
            "profile 运行目录出现非预期产物：{}；只允许 {ALLOWED:?}",
            unexpected.join("、")
        ));
    }
    for name in ALLOWED {
        if !present.contains(name) {
            return Err(format!("profile 运行目录缺少 {name}"));
        }
    }
    if output.updates != updates {
        return Err(format!(
            "profile 目标 {updates} 次更新，实际完成 {} 次",
            output.updates
        ));
    }
    let report = output
        .timing
        .as_ref()
        .ok_or("profile 未产生计时报告（内部错误：计时日志已配置）")?;
    println!(
        "profile 完成：{} 局、{} 次更新（目标 {updates}），计时明细 {}",
        output.episodes,
        output.updates,
        timing_log.display()
    );
    print!("{}", report.table());
    // 计数口径：submit_transport 是 Rust 侧写块与刷盘，submit_wait 是含 Python
    // 更新的墙钟等待，两者分开且后者不能与 python_* 相加。
    println!(
        "说明：Rust 逐决策段按决策采样；submit_transport 为本轮各块 write_chunk+flush 之和，submit_wait 为各块 worker.submit（含 Python 更新与队列等待）之和；submit_wait 与 python_* 重叠，不可相加。Python forward 为单次前向探针，backward/optimizer 为各 epoch 累加。"
    );
    println!(
        "说明：timing.jsonl 的 round 是采样批次序号（从 0 递增），不是更新序号；被跳过的批次同样消耗序号。"
    );
    Ok(())
}

#[cfg(not(feature = "train"))]
fn profile(_args: &[String]) -> Result<(), String> {
    Err("profile 需要 --features train".to_string())
}

/// 导出 Rust/Python 前向对照用的确定性夹具。
#[cfg(feature = "train")]
fn golden_export(args: &[String]) -> Result<(), String> {
    let mut out: Option<String> = None;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--out" => out = Some(value),
            other => return Err(format!("未知参数：{other}")),
        }
    }
    let out = out.ok_or("缺少 --out")?;
    ai_train::golden::export(Path::new(&out))
}

#[cfg(not(feature = "train"))]
fn golden_export(_args: &[String]) -> Result<(), String> {
    Err("golden-export 需要 --features train".to_string())
}

/// 导出启发式教师演示（R9）：默认写仓库根 `output/models/demos.bin`。
#[cfg(feature = "train")]
fn teacher_demos(args: &[String]) -> Result<(), String> {
    let root = repo_root();
    let mut out = root.join("output/models/demos.bin");
    let mut episodes = 20usize;
    let mut seed = 0u64;
    let mut episode_offset = 0usize;
    let mut ablate = false;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--out" => out = value.into(),
            "--episodes" => {
                episodes = value
                    .parse()
                    .map_err(|_| format!("--episodes 不是整数：{value}"))?;
            }
            "--episode-offset" => {
                episode_offset = value
                    .parse()
                    .map_err(|_| format!("--episode-offset 不是整数：{value}"))?;
            }
            "--seed" => {
                seed = value
                    .parse()
                    .map_err(|_| format!("--seed 不是整数：{value}"))?;
            }
            "--ablate-features" => ablate = parse_ablate_flag(flag, &value)?,
            other => return Err(format!("未知参数：{other}")),
        }
    }
    let catalog = catalog();
    let version = strategy_version(None, None, seed).to_string();
    let stats = ai_train::teacher::export(
        &catalog,
        &out,
        episodes,
        seed,
        episode_offset,
        &version,
        ablate,
    )?;
    println!(
        "教师演示完成：{} 局（第 {} 局起）、{} 条决策，写入 {}（{}）",
        stats.episodes,
        episode_offset,
        stats.decisions,
        out.display(),
        version
    );
    Ok(())
}

#[cfg(not(feature = "train"))]
fn teacher_demos(_args: &[String]) -> Result<(), String> {
    Err("teacher-demos 需要 --features train".to_string())
}

/// 搜索教师演示（阶段 3）：回合内束搜索 + 跨回合前瞻，写同格式 `demos.bin`。
#[cfg(feature = "train")]
fn search_teacher(args: &[String]) -> Result<(), String> {
    let root = repo_root();
    let mut out = root.join("output/models/search-demos.bin");
    let mut board_value_path = root.join("output/models/board-value");
    let mut episodes = 20usize;
    let mut seed = 0u64;
    let mut config = ai_train::search_teacher::SearchTeacherConfig::default();
    let mut ablate = false;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--out" => out = value.into(),
            "--board-value" => board_value_path = value.into(),
            "--episodes" => {
                episodes = value
                    .parse()
                    .map_err(|_| format!("--episodes 不是整数：{value}"))?;
            }
            "--seed" => {
                seed = value
                    .parse()
                    .map_err(|_| format!("--seed 不是整数：{value}"))?;
            }
            "--beam" => {
                config.beam_width = value
                    .parse()
                    .map_err(|_| format!("--beam 不是整数：{value}"))?;
            }
            "--lookahead" => {
                config.lookahead_turns = value
                    .parse()
                    .map_err(|_| format!("--lookahead 不是整数：{value}"))?;
            }
            "--samples" => {
                config.shop_samples = value
                    .parse()
                    .map_err(|_| format!("--samples 不是整数：{value}"))?;
            }
            "--opponents" => {
                config.opponents = value
                    .parse()
                    .map_err(|_| format!("--opponents 不是整数：{value}"))?;
            }
            "--threads" => {
                config.threads = value
                    .parse()
                    .map_err(|_| format!("--threads 不是整数：{value}"))?;
            }
            "--shard-episodes" => {
                config.shard_episodes = value
                    .parse()
                    .map_err(|_| format!("--shard-episodes 不是整数：{value}"))?;
            }
            "--ablate-features" => ablate = parse_ablate_flag(flag, &value)?,
            other => return Err(format!("未知参数：{other}")),
        }
    }

    let catalog = catalog();
    let index = ai_core::CardIndex::build(&catalog);
    let weights = ai_model::Weights::load(&board_value_path)
        .map_err(|error| format!("加载棋盘估值权重失败：{error}"))?;
    weights
        .validate(&index)
        .map_err(|error| error.to_string())?;
    let model = ai_train::board_value::BoardValueConfig::default().model_config();
    let version = strategy_version(None, None, seed).to_string();
    let started = std::time::Instant::now();
    let stats = ai_train::search_teacher::export(
        &catalog, &weights, &model, &out, episodes, seed, &version, ablate, config,
    )?;
    println!(
        "搜索教师完成：{} 局、{} 条决策，耗时 {:.1}s，写入 {}（{}）",
        stats.episodes,
        stats.decisions,
        started.elapsed().as_secs_f64(),
        out.display(),
        version
    );
    Ok(())
}

#[cfg(not(feature = "train"))]
fn search_teacher(_args: &[String]) -> Result<(), String> {
    Err("search-teacher 需要 --features train".to_string())
}

/// 固定夹具上的微基准：stdout 只输出一行 JSON，诊断走 stderr。
fn bench_command(args: &[String]) -> Result<(), String> {
    let mut iters = 10000usize;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--iters" => {
                iters = value
                    .parse()
                    .map_err(|_| format!("--iters 不是整数：{value}"))?;
            }
            other => return Err(format!("未知参数：{other}")),
        }
    }
    let output = bench::run(iters)?;
    println!(
        "{}",
        serde_json::to_string(&output).map_err(|error| format!("序列化失败：{error}"))?
    );
    Ok(())
}

/// 评测进度打印间隔：每 10% 与每 200 局取更密的一个，两者任一到达都打一行。
///
/// 小规模评测（如 200 局）按 10% 打点；大规模评测不超过 200 局一行。
fn progress_stride(total: usize) -> usize {
    (total / 10).clamp(1, 200)
}

/// 终局时代分布按时代演进顺序拼成一行；未知键附在末尾，避免新加时代被静默丢弃。
fn era_distribution_line(counts: &std::collections::BTreeMap<String, usize>) -> String {
    const ORDER: [&str; 7] = [
        "prehistoric",
        "primitive",
        "classical",
        "feudal",
        "industrial",
        "modern",
        "future",
    ];
    let mut parts: Vec<String> = ORDER
        .iter()
        .filter_map(|era| counts.get(*era).map(|count| format!("{era} {count}")))
        .collect();
    for (era, count) in counts {
        if !ORDER.contains(&era.as_str()) {
            parts.push(format!("{era} {count}"));
        }
    }
    parts.join("，")
}

/// 未显式传 `--learners` 时的默认每局学习者座位数：与训练默认势函数个数一致，
/// 但不超过轮换范围 `learner_seats`。
fn default_learners(learner_seats: usize) -> usize {
    ai_train::eval_full::DEFAULT_LEARNERS.min(learner_seats)
}

/// `value-diagnostic`：记录学习者每步 `V(s)` 与最终名次，输出价值头诊断 JSON。
fn value_diagnostic(args: &[String]) -> Result<(), String> {
    use ai_train::eval_full::{Anchor, EVAL_SEED_BASE, EvalConfig, value_diagnostic as diagnose};
    use ai_train::league::{League, PolicyId};

    let root = repo_root();
    let mut dir = root.join("output/models/full-game");
    let mut seeds = 200usize;
    let mut learner_seats = 8usize;
    let mut threads = 0usize;
    let mut ablate = false;
    let mut anchor_specs: Vec<String> = Vec::new();
    let mut out = root.join("output/value-diagnostic.json");
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--dir" => dir = value.into(),
            "--seeds" => {
                seeds = value
                    .parse()
                    .map_err(|_| format!("--seeds 不是整数：{value}"))?;
            }
            "--learner-seats" => {
                learner_seats = value
                    .parse()
                    .map_err(|_| format!("--learner-seats 不是整数：{value}"))?;
            }
            "--threads" => {
                threads = value
                    .parse()
                    .map_err(|_| format!("--threads 不是整数：{value}"))?;
            }
            "--anchor" => anchor_specs.push(value),
            "--ablate-features" => ablate = parse_ablate_flag(flag, &value)?,
            "--out" => out = value.into(),
            other => return Err(format!("未知参数：{other}")),
        }
    }

    let weights_path = if dir.is_file() {
        dir.clone()
    } else {
        dir.join(ai_model::WEIGHTS_FILE)
    };
    let weights =
        ai_model::Weights::load(&weights_path).map_err(|error| format!("加载权重失败：{error}"))?;

    let mut league = League::new(0, 0);
    let mut anchors = Vec::new();
    for spec in anchor_specs {
        match spec.as_str() {
            "heuristic" => anchors.push(Anchor::Heuristic),
            "weak" | "weak_greedy" => anchors.push(Anchor::WeakGreedy),
            other => {
                let path = other.strip_prefix("weights:").unwrap_or(other);
                let anchor_weights = ai_model::Weights::load(std::path::Path::new(path))
                    .map_err(|error| format!("加载锚点权重 {path} 失败：{error}"))?;
                let index = league.anchors().len();
                league.add_anchor(anchor_weights);
                anchors.push(Anchor::Weights(PolicyId::Anchor(index)));
            }
        }
    }
    if anchors.is_empty() {
        anchors.push(Anchor::Heuristic);
    }

    let cfg = EvalConfig {
        seeds: (EVAL_SEED_BASE..EVAL_SEED_BASE + seeds as u64).collect(),
        learner_seats,
        anchors,
        ablate_features: ablate,
        ..EvalConfig::default()
    };
    let catalog = catalog();
    let report =
        diagnose(&catalog, &weights, &league, &cfg, threads).map_err(|error| error.to_string())?;

    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建输出目录失败：{error}"))?;
    }
    let json = serde_json::to_string_pretty(&report)
        .map_err(|error| format!("序列化诊断报告失败：{error}"))?;
    fs::write(&out, json).map_err(|error| format!("写诊断报告失败：{error}"))?;

    println!(
        "价值诊断：{} 局（截断 {}），{} 个决策，Pearson {:.3}，Spearman {:.3}，标定 target ≈ {:.3}·V + {:.3}，ECE(标定) {:.3}",
        report.games,
        report.truncated,
        report.decisions,
        report.pearson,
        report.spearman,
        report.slope,
        report.intercept,
        report.ece_calibrated
    );
    println!("结论：{}", report.verdict);
    println!("报告：{}", out.display());
    Ok(())
}

/// 从检查点路径取出相对 run 目录的标识：`full-game/...`。
fn checkpoint_label(path: &Path) -> String {
    use std::path::Component;

    let mut parts: Vec<String> = Vec::new();
    for component in path.components() {
        if let Component::Normal(part) = component {
            let text = part.to_string_lossy().to_string();
            if text == "full-game" {
                parts.clear();
            }
            parts.push(text);
        }
    }
    if parts.is_empty() {
        path.file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default()
    } else {
        parts.join("/")
    }
}

/// 从评测目录推断 run 标识：取 `full-game` 的前一级目录名。
fn run_id_from_dir(dir: &Path) -> String {
    use std::path::Component;

    let parts: Vec<String> = dir
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().to_string()),
            _ => None,
        })
        .collect();
    parts
        .iter()
        .rposition(|part| part == "full-game")
        .and_then(|index| index.checked_sub(1))
        .map(|index| parts[index].clone())
        .or_else(|| parts.last().cloned())
        .unwrap_or_else(|| "unknown".to_string())
}

/// 从明细文件收集该检查点已写出的 JSON 行，供缓存条目保存。
fn collect_checkpoint_details(
    detail_out: Option<&Path>,
    checkpoint: &str,
) -> Result<Vec<String>, String> {
    let Some(path) = detail_out else {
        return Ok(Vec::new());
    };
    let Ok(text) = fs::read_to_string(path) else {
        return Ok(Vec::new());
    };
    let mut lines = Vec::new();
    for line in text.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if value.get("checkpoint").and_then(|item| item.as_str()) == Some(checkpoint) {
            lines.push(line.to_string());
        }
    }
    Ok(lines)
}

/// 命中缓存时把明细写回当前明细文件，run_id 与 checkpoint 改为当前值。
fn replay_cached_details(
    details: &[String],
    detail_out: &Path,
    run_id: &str,
    checkpoint: &str,
) -> Result<(), String> {
    if details.is_empty() {
        return Ok(());
    }
    if let Some(parent) = detail_out.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建明细目录失败：{error}"))?;
    }
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(detail_out)
        .map_err(|error| format!("打开明细文件失败 {}：{error}", detail_out.display()))?;
    for line in details {
        let mut value: serde_json::Value =
            serde_json::from_str(line).map_err(|error| format!("解析缓存明细失败：{error}"))?;
        if let Some(object) = value.as_object_mut() {
            object.insert("run_id".to_string(), serde_json::json!(run_id));
            object.insert("checkpoint".to_string(), serde_json::json!(checkpoint));
        }
        let text = serde_json::to_string(&value)
            .map_err(|error| format!("序列化缓存明细失败：{error}"))?;
        writeln!(file, "{text}").map_err(|error| format!("写入明细失败：{error}"))?;
    }
    file.flush()
        .map_err(|error| format!("刷新明细失败：{error}"))
}

fn eval(args: &[String]) -> Result<(), String> {
    use ai_train::eval_full::{
        Anchor, EVAL_SEED_BASE, EvalConfig, EvalProgress, eval_full_with_progress,
    };
    use ai_train::league::{League, PolicyId};
    use ai_train::seat_strategy::SeatStrategyConfig;
    use bot_ai::search::{SearchConfig, SearchMode};

    let root = repo_root();
    let mut dir = root.join("output/models/full-game");
    let mut seeds = 2000usize;
    let mut learner_seats = 8usize;
    // 每局学习者座位数；缺省取训练默认势函数个数与 `--learner-seats` 的较小值，
    // `--learners 1` 复现旧口径。
    let mut learners: Option<usize> = None;
    let mut anchor_specs: Vec<String> = Vec::new();
    let mut seat_strategies = SeatStrategyConfig::default();
    let mut decode_name = "greedy".to_string();
    // 对照解码：同一检查点再跑一套解码，写进 eval.json 的 `alternate`。
    // 用于上线前比较 greedy 与 rerank；默认不跑，避免评测耗时翻倍。
    let mut compare_decode_name: Option<String> = None;
    // 采样解码的温度：只在 `--decode sample` / `--compare-decode sample` 时生效。
    let mut sample_temperature = 1.0f32;
    // 与线上 BOT_SEARCH_TOP_K 默认值一致：评测必须按线上真实解码方式跑。
    let mut top_k = 2usize;
    let mut simulations = 64usize;
    let mut end_turn_penalty = 0.0f32;
    let mut run_id: Option<String> = None;
    let mut parent: Option<String> = None;
    let mut ablate = false;
    let mut resume = false;
    // 评测最优检查点的复制目标；供全链把快照里最优的一份固定到标准路径。
    let mut copy_best: Option<std::path::PathBuf> = None;
    // 逐局明细输出；供训练管理服务端统计英雄名次与冠军阵容。
    let mut detail_out: Option<std::path::PathBuf> = None;
    // 显式检查点；给出时只评测这些文件，不再扫描 `--dir` 下的目录。
    let mut explicit_checkpoints: Vec<std::path::PathBuf> = Vec::new();
    // 跨 run 评测缓存目录；缺省为本卡表指纹的 `train-data/<hash>/eval-cache`。
    let mut eval_cache_dir: Option<std::path::PathBuf> = None;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        if flag == "--resume" {
            resume = true;
            continue;
        }
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--dir" | "--run" => dir = value.into(),
            "--seeds" => {
                seeds = value
                    .parse()
                    .map_err(|_| format!("--seeds 不是整数：{value}"))?;
            }
            "--learner-seats" => {
                learner_seats = value
                    .parse()
                    .map_err(|_| format!("--learner-seats 不是整数：{value}"))?;
            }
            "--learners" => {
                learners = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--learners 不是整数：{value}"))?,
                );
            }
            "--anchor" => anchor_specs.push(value),
            "--seat-strategy" => seat_strategies
                .apply_assignment(&value)
                .map_err(|error| format!("--seat-strategy 无效：{error}"))?,
            "--decode" => decode_name = value,
            "--compare-decode" => compare_decode_name = Some(value),
            "--top-k" => {
                top_k = value
                    .parse()
                    .map_err(|_| format!("--top-k 不是整数：{value}"))?;
            }
            "--sims" => {
                simulations = value
                    .parse()
                    .map_err(|_| format!("--sims 不是整数：{value}"))?;
            }
            "--end-turn-penalty" => {
                end_turn_penalty = value
                    .parse()
                    .map_err(|_| format!("--end-turn-penalty 不是浮点数：{value}"))?;
            }
            "--sample-temperature" => {
                sample_temperature = value
                    .parse()
                    .map_err(|_| format!("--sample-temperature 不是浮点数：{value}"))?;
                if !sample_temperature.is_finite() || sample_temperature <= 0.0 {
                    return Err(format!("--sample-temperature 必须是正有限数：{value}"));
                }
            }
            "--run-id" => run_id = Some(value),
            "--parent-version" => parent = Some(value),
            "--copy-best-to" => copy_best = Some(value.into()),
            "--checkpoint" => explicit_checkpoints.push(value.into()),
            "--detail-out" => detail_out = Some(value.into()),
            "--eval-cache" => eval_cache_dir = Some(value.into()),
            "--ablate-features" => ablate = parse_ablate_flag(flag, &value)?,
            other => return Err(format!("未知参数：{other}")),
        }
    }

    let decode_for = |name: &str| -> Result<SearchConfig, String> {
        Ok(match name {
            "greedy" | "off" | "sample" => SearchConfig {
                mode: SearchMode::Off,
                end_turn_penalty,
            },
            "rerank" => SearchConfig {
                mode: SearchMode::Rerank { top_k },
                end_turn_penalty,
            },
            "puct" => SearchConfig {
                mode: SearchMode::Puct { simulations },
                end_turn_penalty,
            },
            other => {
                return Err(format!(
                    "未知解码模式：{other}（greedy/sample/rerank/puct）"
                ));
            }
        })
    };
    let sample_temperature_for =
        |name: &str| -> Option<f32> { (name == "sample").then_some(sample_temperature) };
    let decode = decode_for(&decode_name)?;
    let decode_sample_temperature = sample_temperature_for(&decode_name);
    let compare_decode = match compare_decode_name.as_deref() {
        Some(name) => Some(decode_for(name)?),
        None => None,
    };
    let compare_sample_temperature = compare_decode_name
        .as_deref()
        .and_then(sample_temperature_for);
    match decode_sample_temperature {
        Some(_) => println!("解码：{decode_name}（温度={sample_temperature}）"),
        None => {
            println!(
                "解码：{decode_name}（top_k={top_k}，sims={simulations}，罚项 {end_turn_penalty}）"
            )
        }
    }
    if let Some(name) = &compare_decode_name {
        println!("对照解码：{name}（同一检查点再跑一遍，结果写入 eval.json 的 alternate）");
    }

    let catalog = catalog();
    let anchor_specs_key = anchor_specs.clone();
    let mut league = League::new(0, 0);
    let mut anchors = Vec::new();
    for spec in anchor_specs {
        match spec.as_str() {
            "heuristic" => anchors.push(Anchor::Heuristic),
            "weak" | "weak_greedy" => anchors.push(Anchor::WeakGreedy),
            other => {
                // 兼容旧用法 `--anchor <权重路径>`；新写法为 `weights:<路径>`。
                let path = other.strip_prefix("weights:").unwrap_or(other);
                let weights = ai_model::Weights::load(std::path::Path::new(path))
                    .map_err(|error| format!("加载锚点权重 {path} 失败：{error}"))?;
                let index = league.anchors().len();
                league.add_anchor(weights);
                anchors.push(Anchor::Weights(PolicyId::Anchor(index)));
            }
        }
    }
    if anchors.is_empty() {
        anchors.push(Anchor::Heuristic);
    }

    // 跨 run 评测缓存：key 含权重内容哈希、种子数、锚点、解码参数、
    // 座位策略与评测格式版本；纯缓存可随时清空。
    let catalog_hash = ai_core::catalog_hash(&catalog);
    let eval_cache_dir = eval_cache_dir.unwrap_or_else(|| {
        root.join("train-data")
            .join(&catalog_hash)
            .join("eval-cache")
    });
    let cache_context = serde_json::json!({
        "catalog_hash": catalog_hash,
        "seeds": seeds,
        "learner_seats": learner_seats,
        "learners": learners,
        "anchors": anchor_specs_key,
        "seat_strategies": seat_strategy_specs,
        "decode": decode_name,
        "sample_temperature": sample_temperature,
        "top_k": top_k,
        "simulations": simulations,
        "end_turn_penalty": end_turn_penalty,
        "compare_decode": compare_decode_name,
        "ablate_features": ablate,
    });

    let mut checkpoints = Vec::new();
    if explicit_checkpoints.is_empty() {
        let root_weights = dir.join(ai_model::WEIGHTS_FILE);
        if root_weights.is_file() {
            checkpoints.push(root_weights);
        }
        for entry in fs::read_dir(&dir).map_err(|error| format!("读取目录失败：{error}"))? {
            let path = entry.map_err(|error| error.to_string())?.path();
            let candidate = path.join(ai_model::WEIGHTS_FILE);
            if candidate.is_file() {
                checkpoints.push(candidate);
            }
        }
    } else {
        for path in explicit_checkpoints {
            if !path.is_file() {
                return Err(format!("检查点不存在：{}", path.display()));
            }
            checkpoints.push(path);
        }
    }
    checkpoints.sort();
    checkpoints.dedup();
    if checkpoints.is_empty() {
        return Err(format!("{} 下没有检查点", dir.display()));
    }

    let learners = learners.unwrap_or_else(|| default_learners(learner_seats));
    let seat_strategy_specs = seat_strategies.to_specs();
    let signature = serde_json::json!({
        "seeds": seeds,
        "learner_seats": learner_seats,
        "learners": learners,
        "anchors": anchor_specs_key,
        "seat_strategies": seat_strategy_specs,
        "decode": decode_name,
        "sample_temperature": sample_temperature,
        "top_k": top_k,
        "simulations": simulations,
        "end_turn_penalty": end_turn_penalty,
        "compare_decode": compare_decode_name,
        "ablate_features": ablate,
        "checkpoints": checkpoints.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
    });
    let progress_path = dir.join("eval-progress.json");
    let mut completed: std::collections::BTreeMap<String, serde_json::Value> =
        std::collections::BTreeMap::new();
    if resume {
        let text = fs::read_to_string(&progress_path).map_err(|error| {
            format!(
                "没有可续训的评测进度 {}：{error}；请先清理或去掉 --resume 重跑",
                progress_path.display()
            )
        })?;
        let saved: EvalStageProgress =
            serde_json::from_str(&text).map_err(|error| format!("评测进度损坏：{error}"))?;
        if saved.signature != signature {
            return Err(format!(
                "评测进度 {} 的参数与本次不一致；请选择重跑本阶段",
                progress_path.display()
            ));
        }
        for row in saved.rows {
            if let Some(path) = row.get("path").and_then(|value| value.as_str()) {
                completed.insert(path.to_string(), row);
            }
        }
        if let Some(detail_path) = detail_out.as_ref() {
            let keep: std::collections::BTreeSet<String> = completed
                .keys()
                .map(|key| checkpoint_label(Path::new(key)))
                .collect();
            trim_eval_details(detail_path, &keep)?;
        }
    } else if progress_path.exists() {
        return Err(format!(
            "评测目录已有进度 {}；要续跑请加 --resume，或先清理该目录",
            progress_path.display()
        ));
    }

    let mut rows: Vec<serde_json::Value> = Vec::new();
    // 每完成 10% 或每 200 局打一行；打印留在 CLI 层，评测函数本身不写 stderr。
    let progress_interval = progress_stride(seeds);
    let progress = |event: EvalProgress<'_>| {
        let interval = progress_interval.min(event.total.max(1));
        if event.completed.is_multiple_of(interval) || event.completed == event.total {
            ai_train::progress::print_progress(
                "评测",
                event.completed,
                event.total,
                "局",
                Some(&format!("锚点 {}", event.anchor)),
            );
        }
    };
    // 每个检查点开始时打一行 0 进度，避免复用上一阶段同标签的旧进度行。
    ai_train::progress::print_progress("评测", 0, seeds, "局", None);
    for path in &checkpoints {
        let path = path.clone();
        let path_key = path.display().to_string();
        if let Some(row) = completed.get(&path_key) {
            println!("{}：已完成，跳过评测（续跑）", path_key);
            rows.push(row.clone());
            continue;
        }
        let weights_hash = ai_train::eval::weights_content_hash(&path)
            .map_err(|error| format!("计算权重哈希失败：{error}"))?;
        let cache_key = ai_train::eval::eval_cache_key(&weights_hash, &cache_context);
        let checkpoint_label_current = checkpoint_label(&path);
        let row = if let Some(entry) = ai_train::eval::load_eval_cache(&eval_cache_dir, &cache_key)
        {
            println!("{}：命中评测缓存", path_key);
            if let Some(detail_path) = detail_out.as_ref() {
                let detail_run_id = run_id.clone().unwrap_or_else(|| run_id_from_dir(&dir));
                replay_cached_details(
                    &entry.details,
                    detail_path,
                    &detail_run_id,
                    &checkpoint_label_current,
                )?;
            }
            let mut row = entry.row;
            row["path"] = serde_json::json!(path.display().to_string());
            row
        } else {
            let weights = ai_model::Weights::load(&path).map_err(|error| error.to_string())?;
            let cfg = EvalConfig {
                // 与训练种子池（0..100_000）不相交，避免在训练过的种子上评测。
                seeds: (EVAL_SEED_BASE..EVAL_SEED_BASE + seeds as u64).collect(),
                learner_seats,
                learners,
                anchors: anchors.clone(),
                decode,
                sample_temperature: decode_sample_temperature,
                seat_strategies: seat_strategies.clone(),
                ablate_features: ablate,
                detail_out: detail_out.clone(),
                detail_run_id: run_id.clone().unwrap_or_else(|| run_id_from_dir(&dir)),
                detail_checkpoint: detail_out.as_ref().map(|_| checkpoint_label(&path)),
                ..EvalConfig::default()
            };
            let report = eval_full_with_progress(&catalog, &weights, &league, &cfg, &progress)
                .map_err(|error| error.to_string())?;
            if report.primary_anchor != "heuristic" {
                eprintln!(
                    "警告：顶层统计回退到锚点 {}（未提供强启发式锚点或其轮次全部截断），验收门槛口径不适用",
                    report.primary_anchor
                );
            }
            println!(
                "{}：{} 局，平均名次 {:.2} ±{:.2}，锚点 {:.2}，优势 {:+.2} ±{:.2}，吃鸡 {:.2}，前四 {:.2}，站位 {}/{}",
                path.display(),
                report.games,
                report.mean_placement,
                report.ci95,
                report.anchor_mean,
                report.advantage,
                report.advantage_ci95,
                report.win_rate,
                report.top4_rate,
                report.rearrange_decisions,
                report.decisions
            );
            println!(
                "  完成 {} 局，截断 {} 局（合计 {}），主锚点 {} 计 {} 局，最高时代 {} 局",
                report.games,
                report.truncated,
                report.games + report.truncated,
                report.primary_anchor,
                report.primary_games,
                report.max_era_games
            );
            if !report.era_arrivals.is_empty() {
                println!(
                    "  终局时代：{}",
                    era_distribution_line(&report.era_arrivals)
                );
            }
            for anchor in &report.anchors {
                println!(
                    "  锚点 {}：名次 {:.2}，优势 {:+.2} ±{:.2}，胜/负 {}/{}（{} 局，截断 {}）",
                    anchor.anchor,
                    anchor.mean,
                    anchor.advantage,
                    anchor.advantage_ci95,
                    anchor.wins,
                    anchor.losses,
                    anchor.games,
                    anchor.truncated
                );
            }
            let alternate = match compare_decode {
                Some(alternate_decode) => {
                    let alt_cfg = EvalConfig {
                        decode: alternate_decode,
                        sample_temperature: compare_sample_temperature,
                        // 对照结果不写逐局明细，避免与主口径混在同一份 JSONL。
                        detail_out: None,
                        detail_checkpoint: None,
                        ..cfg.clone()
                    };
                    let alt =
                        eval_full_with_progress(&catalog, &weights, &league, &alt_cfg, &progress)
                            .map_err(|error| error.to_string())?;
                    println!(
                        "  对照解码 {}：平均名次 {:.2}，锚点 {:.2}，优势 {:+.2} ±{:.2}，吃鸡 {:.2}，前四 {:.2}",
                        compare_decode_name.as_deref().unwrap_or(""),
                        alt.mean_placement,
                        alt.anchor_mean,
                        alt.advantage,
                        alt.advantage_ci95,
                        alt.win_rate,
                        alt.top4_rate
                    );
                    Some(alt)
                }
                None => None,
            };
            let mut row = serde_json::json!({
                "path": path.display().to_string(),
                "report": report,
            });
            if let Some(alt) = alternate {
                row["alternate"] = serde_json::json!({
                    "decode": compare_decode_name.clone().unwrap_or_default(),
                    "report": alt,
                });
            }
            let details = if detail_out.is_some() {
                collect_checkpoint_details(detail_out.as_deref(), &checkpoint_label_current)?
            } else {
                Vec::new()
            };
            let entry = ai_train::eval::EvalCacheEntry {
                schema: ai_train::eval::EVAL_CACHE_FORMAT_VERSION,
                key: cache_key,
                weights_hash,
                context: cache_context.clone(),
                row: row.clone(),
                details,
            };
            if let Err(error) = ai_train::eval::save_eval_cache(&eval_cache_dir, &entry) {
                eprintln!("警告：写入评测缓存失败：{error}");
            }
            row
        };
        completed.insert(path_key, row.clone());
        let saved_rows: Vec<serde_json::Value> = checkpoints
            .iter()
            .filter_map(|item| completed.get(&item.display().to_string()).cloned())
            .collect();
        write_eval_progress(
            &progress_path,
            &EvalStageProgress {
                schema: 1,
                signature: signature.clone(),
                rows: saved_rows,
            },
        )?;
        rows.push(row);
    }

    let best_path = rows
        .iter()
        .min_by(|left, right| {
            let left = left["report"]["mean_placement"]
                .as_f64()
                .unwrap_or(f64::MAX);
            let right = right["report"]["mean_placement"]
                .as_f64()
                .unwrap_or(f64::MAX);
            left.partial_cmp(&right)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .and_then(|row| row["path"].as_str())
        .map(std::path::PathBuf::from)
        .ok_or_else(|| "评测结果为空，无法选出最佳检查点".to_string())?;
    let version = strategy_version(run_id, parent, EVAL_SEED_BASE);
    let summary = serde_json::json!({
        "schema": DATA_SCHEMA_VERSION,
        "strategy_version": version.to_string(),
        "seeds": seeds,
        "seed_base": EVAL_SEED_BASE,
        "learner_seats": learner_seats,
        "learners": learners,
        "seat_strategies": seat_strategy_specs,
        "ablate_features": ablate,
        "decode": {
            "mode": decode_name,
            "sample_temperature": decode_sample_temperature,
            "top_k": top_k,
            "simulations": simulations,
            "end_turn_penalty": end_turn_penalty,
        },
        "anchors": anchors.len(),
        "checkpoints": rows,
        "best": best_path.display().to_string(),
    });
    fs::write(
        dir.join("eval.json"),
        serde_json::to_vec_pretty(&summary).map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("写入失败：{error}"))?;
    println!("最佳检查点：{}", best_path.display());
    if let Some(dest) = copy_best.as_ref() {
        // 目标与源相同时不复制，避免把文件截断成空。
        if *dest != best_path {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|error| format!("创建目录失败：{error}"))?;
            }
            fs::copy(&best_path, dest).map_err(|error| format!("复制最佳检查点失败：{error}"))?;
            println!("最佳检查点已复制到 {}", dest.display());
        }
    }
    let _ = fs::remove_file(&progress_path);
    Ok(())
}

/// 评测阶段进度：已完成检查点的结果行与参数签名，供 `eval --resume` 跳过已评检查点。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct EvalStageProgress {
    schema: u32,
    signature: serde_json::Value,
    rows: Vec<serde_json::Value>,
}

fn write_eval_progress(path: &Path, progress: &EvalStageProgress) -> Result<(), String> {
    let text =
        serde_json::to_string(progress).map_err(|error| format!("序列化评测进度失败：{error}"))?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text).map_err(|error| format!("写入 {} 失败：{error}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|error| format!("替换 {} 失败：{error}", path.display()))
}

/// 续训时删掉未完成检查点写进明细的文件行，避免重评后出现重复局。
fn trim_eval_details(
    path: &Path,
    keep_checkpoints: &std::collections::BTreeSet<String>,
) -> Result<(), String> {
    let Ok(text) = fs::read_to_string(path) else {
        return Ok(());
    };
    let mut kept = String::new();
    for line in text.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let checkpoint = value
            .get("checkpoint")
            .and_then(|item| item.as_str())
            .unwrap_or_default();
        if keep_checkpoints.contains(checkpoint) {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, kept).map_err(|error| format!("写入 {} 失败：{error}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|error| format!("替换 {} 失败：{error}", path.display()))
}

/// `baseline-export` 导出小权重用的固定种子（测试用它造一份可加载的权重）。
#[cfg(feature = "train")]
const BASELINE_SEED: u64 = 0;

/// `baseline-export` 的小模型结构：hidden 32 / 2 层 / 嵌入 8，产物在百 KB 级。
#[cfg(feature = "train")]
fn baseline_model_config() -> ai_model::ModelConfig {
    ai_model::ModelConfig {
        obs_dim: ai_core::OBS_DIM,
        card_emb: 8,
        hidden: 32,
        layers: 2,
    }
}

/// 导出固定种子的小权重到 `--out <目录>/deploy.safetensors`。
///
/// 只生成权重，不跑评测；供 `eval-resume` 等集成测试造一份可加载的权重。
#[cfg(feature = "train")]
fn baseline_export(args: &[String]) -> Result<(), String> {
    use ai_core::CardIndex;
    use ai_train::weights_init::seeded_weights;

    let mut out: Option<PathBuf> = None;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("{flag} 缺少取值"))?
            .clone();
        match flag.as_str() {
            "--out" => out = Some(value.into()),
            other => return Err(format!("未知参数：{other}")),
        }
    }
    let out = out.ok_or_else(|| "baseline-export 需要 --out <目录>".to_string())?;

    let catalog = catalog();
    let index = CardIndex::build(&catalog);
    let weights = seeded_weights(
        &baseline_model_config(),
        index.card_count(),
        index.hero_count(),
        index.skill_count(),
        BASELINE_SEED,
    );
    weights
        .save(&out)
        .map_err(|error| format!("写入 {} 失败：{error}", out.display()))?;
    println!(
        "基线夹具权重：{}（{} 张量，{} 卡 / {} 英雄 / {} 技能）",
        out.join(ai_model::WEIGHTS_FILE).display(),
        weights.tensors.len(),
        weights.card_count,
        weights.hero_count,
        weights.skill_count,
    );
    Ok(())
}

#[cfg(not(feature = "train"))]
fn baseline_export(_args: &[String]) -> Result<(), String> {
    Err("baseline-export 需要 --features train".to_string())
}

#[cfg(all(test, feature = "train"))]
mod tests {
    use super::*;
    use rule_engine::data::Catalog;
    use rule_engine::state::MinionInstance;

    /// 缺省每局学习者座位数不超过轮换范围：`--learner-seats 1` 时回到 1 个学习者。
    #[test]
    fn default_learners_clamps_to_learner_seats() {
        assert_eq!(default_learners(8), ai_train::eval_full::DEFAULT_LEARNERS);
        assert_eq!(default_learners(4), ai_train::eval_full::DEFAULT_LEARNERS);
        assert_eq!(default_learners(3), 3);
        assert_eq!(default_learners(1), 1);
    }

    /// 进度行按「每 10% 或每 200 局」中更密的一个打，小规模评测也要有中间进度。
    #[test]
    fn progress_stride_uses_ten_percent_or_two_hundred() {
        assert_eq!(progress_stride(2000), 200);
        assert_eq!(progress_stride(5000), 200, "每 200 局比每 10% 更密");
        assert_eq!(progress_stride(200), 20, "200 局按 10% 打点");
        assert_eq!(progress_stride(1), 1);
        assert_eq!(progress_stride(0), 1, "除以零前先兜底");
    }

    /// 终局时代按时代演进顺序输出，而不是 `BTreeMap` 的字典序。
    #[test]
    fn era_distribution_follows_era_order() {
        let counts = std::collections::BTreeMap::from([
            ("future".to_string(), 1usize),
            ("classical".to_string(), 2),
            ("prehistoric".to_string(), 3),
        ]);
        assert_eq!(
            era_distribution_line(&counts),
            "prehistoric 3，classical 2，future 1"
        );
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

    /// 造一份棋盘：实例编号从 `first_instance` 起，英雄与实例编号都不参与去重。
    fn board(catalog: &Catalog, hero: &str, cards: &[&str], first_instance: u64) -> BoardSample {
        BoardSample {
            hero: hero.to_string(),
            playstyles: 0,
            turn: 0,
            era: 1,
            board: cards
                .iter()
                .enumerate()
                .map(|(index, card)| {
                    MinionInstance::new(catalog, first_instance + index as u64, card, false)
                })
                .collect(),
        }
    }

    fn pair(a: BoardSample, b: BoardSample) -> BoardPair {
        BoardPair { a, b, a_wins: true }
    }

    /// 只在英雄与实例编号上不同的棋盘算重复；顺序保持「先到先得」，取满即止。
    #[test]
    fn distribution_boards_dedupes_and_shuffles() {
        let catalog = catalog();
        let x = board(&catalog, "hero-a", &["adam-smith", "agi"], 1);
        let dup = board(&catalog, "hero-b", &["adam-smith", "agi"], 101);
        let z = board(&catalog, "hero-c", &["airplane"], 200);
        let q = board(&catalog, "hero-d", &["alan-turing"], 300);
        let pairs = vec![
            pair(x.clone(), z.clone()),
            pair(board(&catalog, "hero-e", &["albatross"], 400), q.clone()),
            pair(dup, board(&catalog, "hero-g", &["ammonite-token"], 500)),
            pair(
                board(&catalog, "hero-h", &["amoeba"], 600),
                board(&catalog, "hero-f", &["ammonite"], 700),
            ),
        ];

        let boards = distribution_boards(&pairs, 10, 0);
        let heroes: std::collections::BTreeSet<&str> =
            boards.iter().map(|board| board.hero.as_str()).collect();
        let expected: std::collections::BTreeSet<&str> = [
            "hero-a", "hero-c", "hero-d", "hero-e", "hero-f", "hero-g", "hero-h",
        ]
        .into_iter()
        .collect();
        assert_eq!(heroes, expected, "两侧棋盘都进池，重复棋盘跳过");
        assert_eq!(distribution_boards(&pairs, 2, 0).len(), 2, "按 wanted 截断");
        assert_eq!(
            distribution_boards(&pairs, 10, 0),
            boards,
            "同一 seed 的池顺序确定"
        );
    }

    fn numbered_pool(catalog: &Catalog, count: usize) -> Vec<BoardSample> {
        (0..count)
            .map(|index| BoardSample {
                hero: format!("hero-{index}"),
                playstyles: index as u16,
                turn: 0,
                era: 1,
                board: vec![MinionInstance::new(
                    catalog,
                    index as u64 + 1,
                    "adam-smith",
                    false,
                )],
            })
            .collect()
    }

    #[test]
    fn split_boards_is_disjoint_and_complete() {
        let catalog = catalog();
        let pool = numbered_pool(&catalog, 1000);
        let (train, holdout) = split_boards(&pool, 0.2, 7).expect("切分");
        assert_eq!(holdout.len(), 200);
        assert_eq!(train.len(), 800);
        let train_keys: std::collections::BTreeSet<_> = train.iter().map(board_key).collect();
        let holdout_keys: std::collections::BTreeSet<_> = holdout.iter().map(board_key).collect();
        assert!(train_keys.is_disjoint(&holdout_keys), "两池不得相交");
        assert_eq!(train_keys.len() + holdout_keys.len(), 1000, "并集为全集");
    }

    #[test]
    fn split_boards_rejects_small_holdout() {
        let catalog = catalog();
        let pool = numbered_pool(&catalog, 500);
        let error = split_boards(&pool, 0.2, 0).expect_err("holdout 不足 200 必须报错");
        assert!(error.contains("至少需要 200"), "{error}");
    }

    #[test]
    fn split_boards_zero_ratio_keeps_all_in_train() {
        let catalog = catalog();
        let pool = numbered_pool(&catalog, 10);
        let (train, holdout) = split_boards(&pool, 0.0, 0).expect("不切分");
        assert_eq!(train.len(), 10);
        assert!(holdout.is_empty());
    }

    #[test]
    fn distribution_boards_balance_turns() {
        let catalog = catalog();
        let mut pairs = Vec::new();
        for turn in [5u8, 10, 15, 20] {
            for index in 0..10u16 {
                let board = BoardSample {
                    hero: format!("hero-{turn}-{index}"),
                    playstyles: index,
                    turn,
                    era: 1,
                    board: vec![MinionInstance::new(
                        &catalog,
                        u64::from(index) + 1,
                        "adam-smith",
                        false,
                    )],
                };
                pairs.push(pair(board.clone(), board));
            }
        }
        let boards = distribution_boards(&pairs, 20, 0);
        assert_eq!(boards.len(), 20);
        let mut counted = std::collections::BTreeMap::new();
        for board in &boards {
            *counted.entry(board.turn).or_insert(0usize) += 1;
        }
        assert_eq!(counted.len(), 4, "四个快照回合都应出现");
        for count in counted.values() {
            assert_eq!(*count, 5, "四个回合应各取 5 个，实际 {counted:?}");
        }
    }

    /// manifest 里写的棋盘估值配置必须全部显式传给 Python，不能靠两边默认值对齐。
    #[test]
    fn board_value_python_args_pass_rust_config_explicitly() {
        let cfg = ai_train::board_value::BoardValueConfig {
            steps: 7,
            batch: 11,
            lr: 0.02,
            weight_decay: 0.02,
            held_out: 0.25,
            seed: 3,
            ..ai_train::board_value::BoardValueConfig::default()
        };
        let args = board_value_python_args(Path::new("data"), Path::new("out"), &cfg, false);
        let joined = args.join(" ");
        for expected in [
            "--data data",
            "--out out",
            "--steps 7",
            "--seed 3",
            "--batch-size 11",
            "--lr 0.02",
            "--weight-decay 0.02",
            "--held-out 0.25",
        ] {
            assert!(joined.contains(expected), "缺少 {expected}：{joined}");
        }
    }

    /// 任务书里的基线配置必须能原样解析，并与文件值逐项一致。
    #[test]
    fn bundled_baseline_config_parses_exact_values() {
        let config = parse_config(include_str!(
            "../../../../train/configs/full-game-baseline.toml"
        ))
        .expect("基线配置应可解析");
        assert_eq!(config.model.hidden, Some(512));
        assert_eq!(config.model.layers, Some(4));
        assert_eq!(config.model.card_emb, Some(32));
        assert_eq!(config.ppo.lr, Some(0.0003));
        assert_eq!(config.ppo.clip, Some(0.2));
        assert_eq!(config.ppo.entropy, Some(0.01));
        assert_eq!(config.ppo.entropy_floor_ratio, Some(0.1));
        assert_eq!(config.ppo.grad_clip, Some(0.5));
        assert_eq!(config.ppo.min_update_decisions, Some(512));
        assert_eq!(config.run.episodes, Some(1000));
        assert_eq!(config.run.seed, Some(0));
    }

    /// `train-full-game` 未显式传模型参数时，结算结果必须同时等于 `FullGameConfig::default`
    /// 与基线配置：改默认结构时三处要一起动。
    #[test]
    fn cli_model_defaults_match_full_game_config_and_baseline() {
        let model = ai_train::train_full_game::FullGameConfig::default().model;
        let defaults =
            FullGameSettings::resolve(&FileConfig::default(), &FullGameOverrides::default());
        assert_eq!(defaults.hidden, model.hidden);
        assert_eq!(defaults.layers, model.layers);
        assert_eq!(defaults.card_emb, model.card_emb);

        let baseline = parse_config(include_str!(
            "../../../../train/configs/full-game-baseline.toml"
        ))
        .expect("基线配置应可解析");
        let from_baseline = FullGameSettings::resolve(&baseline, &FullGameOverrides::default());
        assert_eq!(from_baseline.hidden, model.hidden);
        assert_eq!(from_baseline.layers, model.layers);
        assert_eq!(from_baseline.card_emb, model.card_emb);
    }

    /// `board-pairs` 的消融必须写进表头，并让 `obs.bin` 的字节确实变化。
    #[test]
    fn board_pairs_ablation_marks_header_and_changes_obs_bytes() {
        let catalog = catalog();
        let facts = ai_core::CardFacts::build(&catalog);
        let card = catalog
            .cards
            .values()
            .find(|card| {
                card.card_type == rule_engine::data::CardType::Minion
                    && card.in_shop_pool
                    && card.enabled
                    && facts
                        .get(&card.id)
                        .is_some_and(|fact| fact.value.abs() > 0.0)
            })
            .expect("需要一张带非零价值的商店随从")
            .id
            .clone();
        let hero = catalog.heroes.keys().next().expect("至少一个英雄").clone();
        let sample = BoardSample {
            hero,
            playstyles: 0,
            turn: 0,
            era: 1,
            board: vec![
                MinionInstance::new(&catalog, 1, &card, false),
                MinionInstance::new(&catalog, 2, &card, false),
            ],
        };
        let pairs = vec![BoardPair {
            a: sample.clone(),
            b: sample,
            a_wins: true,
        }];

        let dir = std::env::temp_dir().join(format!(
            "ai-train-board-pairs-ablate-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("创建临时目录");
        let off_pairs = dir.join("off").join("pairs.jsonl");
        let off_obs = dir.join("off").join("obs.bin");
        let on_pairs = dir.join("on").join("pairs.jsonl");
        let on_obs = dir.join("on").join("obs.bin");
        write_dataset(&off_pairs, &off_obs, &catalog, 1, 0, &pairs, false).expect("关闭消融");
        write_dataset(&on_pairs, &on_obs, &catalog, 1, 0, &pairs, true).expect("开启消融");

        let header = |path: &std::path::Path| -> serde_json::Value {
            let text = std::fs::read_to_string(path).expect("读表头");
            serde_json::from_str(text.lines().next().expect("表头行")).expect("解析表头")
        };
        assert_eq!(header(&off_pairs)["ablate_features"], false);
        assert_eq!(header(&on_pairs)["ablate_features"], true);

        let off_bytes = std::fs::read(&off_obs).expect("读 off obs");
        let on_bytes = std::fs::read(&on_obs).expect("读 on obs");
        assert_eq!(off_bytes.len(), on_bytes.len(), "消融不能改变观测字节数");
        assert_ne!(off_bytes, on_bytes, "开启消融后 obs.bin 必须变化");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 消融配置除 `[run] ablate_features` 外必须与基线逐字段一致。
    #[test]
    fn bundled_ablation_configs_parse_exactly() {
        let baseline = parse_config(include_str!(
            "../../../../train/configs/full-game-baseline.toml"
        ))
        .expect("基线配置应可解析");
        let on = parse_config(include_str!(
            "../../../../train/configs/full-game-ablate-on.toml"
        ))
        .expect("开启消融的配置应可解析");
        let off = parse_config(include_str!(
            "../../../../train/configs/full-game-ablate-off.toml"
        ))
        .expect("关闭消融的配置应可解析");

        assert_eq!(on.run.ablate_features, Some(true));
        assert_eq!(off.run.ablate_features, Some(false));

        let mut expected_on = baseline.clone();
        expected_on.run.ablate_features = Some(true);
        assert_eq!(on, expected_on, "开启消融的配置只能多出该键");
        let mut expected_off = baseline;
        expected_off.run.ablate_features = Some(false);
        assert_eq!(off, expected_off, "关闭消融的配置只能多出该键");
    }

    /// CLI 只接受 on/off；显式 off 与不传等价，且 CLI 覆盖 TOML。
    #[test]
    fn cli_ablation_flag_rejects_unknown_and_off_equals_absent() {
        assert!(parse_ablate_flag("--ablate-features", "on").expect("on"));
        assert!(!parse_ablate_flag("--ablate-features", "off").expect("off"));
        let error = parse_ablate_flag("--ablate-features", "yes").expect_err("非法值应报错");
        assert!(error.contains("on") && error.contains("off"), "{error}");

        let absent =
            FullGameSettings::resolve(&FileConfig::default(), &FullGameOverrides::default());
        let explicit_off = FullGameSettings::resolve(
            &FileConfig::default(),
            &FullGameOverrides {
                ablate_features: Some(false),
                ..FullGameOverrides::default()
            },
        );
        assert_eq!(absent.ablate_features, explicit_off.ablate_features);
        assert!(!absent.ablate_features, "缺省必须关闭");

        let on_file = parse_config(include_str!(
            "../../../../train/configs/full-game-ablate-on.toml"
        ))
        .expect("开启消融的配置应可解析");
        assert!(
            FullGameSettings::resolve(&on_file, &FullGameOverrides::default()).ablate_features,
            "TOML 的 ablate_features=true 应生效"
        );
        assert!(
            !FullGameSettings::resolve(
                &on_file,
                &FullGameOverrides {
                    ablate_features: Some(false),
                    ..FullGameOverrides::default()
                }
            )
            .ablate_features,
            "CLI 显式值应覆盖 TOML"
        );
    }

    /// 优先级写死为「默认 < 配置文件 < CLI 显式参数」。
    #[test]
    fn config_priority_is_default_then_file_then_cli() {
        let file = parse_config(
            "[model]\nhidden = 256\nlayers = 2\ncard_emb = 16\n\
             [ppo]\nlr = 0.001\nclip = 0.1\nentropy = 0.02\n\
             entropy_floor_ratio = 0.2\ngrad_clip = 0.3\nmin_update_decisions = 128\n\
             [run]\nepisodes = 10\nseed = 7\n",
        )
        .expect("文件配置应可解析");
        let defaults =
            FullGameSettings::resolve(&FileConfig::default(), &FullGameOverrides::default());
        let from_file = FullGameSettings::resolve(&file, &FullGameOverrides::default());
        assert_eq!(defaults.hidden, 512, "没有配置时用内置默认值");
        assert_eq!(from_file.hidden, 256, "配置文件覆盖默认值");
        assert_eq!(from_file.episodes, 10);
        assert_eq!(from_file.seed, 7);
        let cli = FullGameOverrides {
            hidden: Some(64),
            lr: Some(0.5),
            episodes: Some(3),
            ..FullGameOverrides::default()
        };
        let merged = FullGameSettings::resolve(&file, &cli);
        assert_eq!(merged.hidden, 64, "CLI 覆盖配置文件");
        assert_eq!(merged.lr, 0.5, "CLI 覆盖配置文件");
        assert_eq!(merged.episodes, 3, "CLI 覆盖配置文件");
        assert_eq!(merged.layers, 2, "CLI 未传的项保留配置文件值");
        assert_eq!(merged.seed, 7, "CLI 未传的项保留配置文件值");
    }

    #[test]
    fn config_rejects_unknown_duplicate_and_missing_sections() {
        let full = "[model]\nhidden = 1\n[ppo]\nlr = 0.1\n[run]\nseed = 1\n";
        let error = parse_config(&full.replace("hidden = 1", "hidden = 1\nwidth = 2"))
            .expect_err("未知键应报错");
        assert!(error.contains("width"), "{error}");

        let error = parse_config(&full.replace("hidden = 1", "hidden = 1\nhidden = 2"))
            .expect_err("重复键应报错");
        assert!(error.contains("重复"), "{error}");

        let error =
            parse_config(&format!("{full}[model]\nhidden = 2\n")).expect_err("重复节应报错");
        assert!(error.contains("重复"), "{error}");

        let error = parse_config(&format!("{full}[extra]\nfoo = 1\n")).expect_err("未知节应报错");
        assert!(error.contains("extra"), "{error}");

        let error =
            parse_config("[model]\nhidden = 1\n[ppo]\nlr = 0.1\n").expect_err("缺 [run] 应报错");
        assert!(error.contains("[run]"), "{error}");
    }

    #[test]
    fn config_rejects_type_mismatch() {
        let text = "[model]\nhidden = 1.5\n[ppo]\nlr = 0.1\n[run]\nseed = 0\n";
        let error = parse_config(text).expect_err("整数键写小数应报错");
        assert!(error.contains("hidden"), "{error}");
        let text = "[model]\nhidden = 1\n[ppo]\nlr = abc\n[run]\nseed = 0\n";
        let error = parse_config(text).expect_err("小数键写文本应报错");
        assert!(error.contains("lr"), "{error}");
    }

    /// 语法正确但范围无效的配置必须在训练前被拒绝；CLI 覆盖后的值同样校验。
    #[test]
    fn settings_validate_rejects_out_of_range_values() {
        let valid =
            FullGameSettings::resolve(&FileConfig::default(), &FullGameOverrides::default());
        valid.validate().expect("默认配置应有效");

        let broken = [
            (FullGameSettings { hidden: 0, ..valid }, "hidden"),
            (FullGameSettings { layers: 0, ..valid }, "layers"),
            (
                FullGameSettings {
                    card_emb: 0,
                    ..valid
                },
                "card_emb",
            ),
            (FullGameSettings { lr: 0.0, ..valid }, "lr"),
            (FullGameSettings { lr: -0.1, ..valid }, "lr"),
            (FullGameSettings { clip: 1.5, ..valid }, "clip"),
            (
                FullGameSettings {
                    entropy_floor_ratio: -0.1,
                    ..valid
                },
                "entropy_floor_ratio",
            ),
            (
                FullGameSettings {
                    grad_clip: -1.0,
                    ..valid
                },
                "grad_clip",
            ),
            (
                FullGameSettings {
                    min_update_decisions: 0,
                    ..valid
                },
                "min_update_decisions",
            ),
            (
                FullGameSettings {
                    episodes: 0,
                    ..valid
                },
                "episodes",
            ),
        ];
        for (settings, needle) in broken {
            let error = settings.validate().expect_err("越界值应被拒绝");
            assert!(error.contains(needle), "{error}");
        }

        let text = "[model]\nhidden = 0\nlayers = 1\ncard_emb = 1\n\
                    [ppo]\nlr = 0.1\nclip = 0.1\nentropy_floor_ratio = 0.1\n\
                    grad_clip = 0.1\nmin_update_decisions = 1\n\
                    [run]\nepisodes = 1\nseed = 0\n";
        let file = parse_config(text).expect("语法应通过");
        let from_file = FullGameSettings::resolve(&file, &FullGameOverrides::default());
        let error = from_file.validate().expect_err("文件里的 0 也要拒绝");
        assert!(error.contains("hidden"), "{error}");
    }

    /// `--timing` 只属于 profile；三个训练子命令都必须在读文件之前拒绝。
    #[test]
    fn train_subcommands_reject_timing_flag() {
        let args = vec!["--timing".to_string(), "1".to_string()];
        for error in [
            board_value(&args).expect_err("train-board-value 应拒绝 --timing"),
            train_recruit(&args).expect_err("train-recruit 应拒绝 --timing"),
            train_full_game(&args).expect_err("train-full-game 应拒绝 --timing"),
        ] {
            assert!(error.contains("--timing"), "{error}");
        }
    }

    /// 棋盘估值 `--resume` 透传给 Python 训练包；默认不传。
    #[test]
    fn board_value_resume_flag_passes_through_to_python() {
        let cfg = ai_train::board_value::BoardValueConfig::default();
        let fresh = board_value_python_args(Path::new("/data"), Path::new("/out"), &cfg, false);
        assert!(!fresh.iter().any(|arg| arg == "--resume"));
        let resumed = board_value_python_args(Path::new("/data"), Path::new("/out"), &cfg, true);
        assert!(resumed.iter().any(|arg| arg == "--resume"));
    }
}
