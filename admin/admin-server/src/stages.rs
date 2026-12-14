//! 阶段表与命令拼装。
//!
//! 服务端直接 spawn `ai-train`，不经过 make 或仓库内 shell 脚本；
//! 阶段顺序、跳过与停止全部由编排器控制。

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::model::{RunMeta, RunParams};
use crate::run_dir::HubPaths;

/// 一个阶段的执行方式。
#[derive(Debug, Clone, PartialEq)]
pub enum StageAction {
    /// 直接运行 `ai-train` 的一次调用。
    Run(Vec<String>),
    /// 教师演示：按分片循环多次调用。
    RunMany(Vec<Vec<String>>),
    /// 行为克隆门槛：读汇总文件判定，不启动子进程。
    BehaviorGate,
    /// 报告：服务端生成 `report.md`。
    Report,
}

/// 行为克隆门槛判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateChoice {
    /// 使用行为克隆权重。
    BehaviorCloning,
    /// 退回棋盘估值权重。
    BoardValue,
}

impl GateChoice {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BehaviorCloning => "behavior-cloning",
            Self::BoardValue => "board-value",
        }
    }

    pub fn init_path(self, run_dir: &Path) -> PathBuf {
        match self {
            Self::BehaviorCloning => run_dir.join("behavior-cloning/deploy.safetensors"),
            Self::BoardValue => run_dir.join("board-value/deploy.safetensors"),
        }
    }
}

#[derive(Debug, Clone)]
struct Layout {
    run: PathBuf,
    pairs: PathBuf,
    board_value: PathBuf,
    demos: Vec<PathBuf>,
    behavior_cloning: PathBuf,
    recruit: PathBuf,
    full_game: PathBuf,
    snapshots: PathBuf,
    best: PathBuf,
}

impl Layout {
    fn new(paths: &HubPaths, meta: &RunMeta) -> Self {
        let run = paths.run_dir(&meta.branch, &meta.run_id);
        let board_value = run.join("board-value");
        let full_game = run.join("full-game");
        Self {
            pairs: board_value.join("pairs.jsonl"),
            board_value,
            demos: demo_shards(&run, &meta.params),
            behavior_cloning: run.join("behavior-cloning"),
            recruit: run.join("recruit"),
            snapshots: full_game.join("snapshots"),
            best: full_game.join("best/deploy.safetensors"),
            full_game,
            run,
        }
    }
}

/// 验收评测的检查点：best 优先，缺失时回落到训练终点。
fn eval_checkpoints(layout: &Layout) -> Vec<PathBuf> {
    if layout.best.is_file() {
        return vec![layout.best.clone()];
    }
    let final_weights = layout.full_game.join("deploy.safetensors");
    if final_weights.is_file() {
        vec![final_weights]
    } else {
        Vec::new()
    }
}

/// 快照评选候选：各快照目录下的权重，外加训练终点。
fn snapshot_checkpoints(layout: &Layout) -> Vec<PathBuf> {
    let mut checkpoints = Vec::new();
    let Ok(entries) = fs::read_dir(&layout.snapshots) else {
        return checkpoints;
    };
    let mut dirs: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    dirs.sort();
    for dir in dirs {
        let candidate = dir.join("deploy.safetensors");
        if candidate.is_file() {
            checkpoints.push(candidate);
        }
    }
    let final_weights = layout.full_game.join("deploy.safetensors");
    if final_weights.is_file() {
        checkpoints.push(final_weights);
    }
    checkpoints
}

/// 教师演示分片路径：`demos-0.bin ...`。
pub fn demo_shards(run: &Path, params: &RunParams) -> Vec<PathBuf> {
    if params.demo_episodes == 0 || params.demo_shard_episodes == 0 {
        return Vec::new();
    }
    let count = params.demo_episodes.div_ceil(params.demo_shard_episodes);
    (0..count)
        .map(|index| run.join(format!("demos-{index}.bin")))
        .collect()
}

/// 读取行为克隆门槛选择；`stages/bc-gate.json` 的 `note` 记录选择。
pub fn read_gate(paths: &HubPaths, meta: &RunMeta) -> Option<GateChoice> {
    let path = paths
        .run_dir(&meta.branch, &meta.run_id)
        .join("stages/bc-gate.json");
    let data = fs::read(path).ok()?;
    let value: Value = serde_json::from_slice(&data).ok()?;
    match value.get("note")?.as_str()? {
        "behavior-cloning" => Some(GateChoice::BehaviorCloning),
        "board-value" => Some(GateChoice::BoardValue),
        _ => None,
    }
}

/// 判定行为克隆门槛；读不到汇总文件时报错，避免静默选错初始化。
pub fn evaluate_gate(paths: &HubPaths, meta: &RunMeta) -> Result<GateChoice, String> {
    let summary = paths
        .run_dir(&meta.branch, &meta.run_id)
        .join("behavior-cloning/behavior-cloning.json");
    let data = fs::read(&summary)
        .map_err(|error| format!("读取行为克隆汇总失败 {}：{error}", summary.display()))?;
    let value: Value = serde_json::from_slice(&data)
        .map_err(|error| format!("解析行为克隆汇总失败 {}：{error}", summary.display()))?;
    let kind = value
        .get("validation_kind_accuracy")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let top1 = value
        .get("validation_top1_accuracy")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let baseline = value
        .get("validation_random_baseline")
        .and_then(Value::as_f64)
        .unwrap_or(0.043);
    if kind >= 0.70 || top1 >= 3.0 * baseline {
        Ok(GateChoice::BehaviorCloning)
    } else {
        Ok(GateChoice::BoardValue)
    }
}

/// 支持阶段内续训的阶段。
pub fn supports_resume(key: &str) -> bool {
    matches!(key, "recruit" | "full-game")
}

/// 阶段续训需要的检查点与进度文件；不支持续训的阶段返回 `None`。
pub fn resume_files(run_dir: &Path, key: &str) -> Option<(PathBuf, PathBuf)> {
    let stage = match key {
        "recruit" => run_dir.join("recruit").join("run"),
        "full-game" => run_dir.join("full-game").join("run"),
        _ => return None,
    };
    Some((
        stage.join("checkpoint.safetensors"),
        stage.join("progress.json"),
    ))
}

/// 拼装某阶段的执行动作；`init` 是单座位构筑的初始化权重，`resume` 为真时
/// 给支持续训的阶段加 `--resume`（由编排器保证只在阶段内续训的起始阶段使用）。
pub fn stage_action(
    paths: &HubPaths,
    meta: &RunMeta,
    key: &str,
    init: Option<&Path>,
    resume: bool,
) -> Result<StageAction, String> {
    let layout = Layout::new(paths, meta);
    let params = &meta.params;
    let mut common = Vec::new();
    if params.ablate_features {
        common.push("--ablate-features".to_string());
        common.push("on".to_string());
    }
    if resume {
        debug_assert!(
            supports_resume(key),
            "只有单座位构筑与八人完整对局支持续训：{key}"
        );
        common.push("--resume".to_string());
    }
    let string = |path: &Path| path.display().to_string();

    match key {
        "board-pairs" => Ok(StageAction::Run(with_args(
            "board-pairs",
            vec![
                "--out".into(),
                string(&layout.pairs),
                "--games".into(),
                params.games.to_string(),
                "--seed".into(),
                params.seed.to_string(),
            ],
            &common,
        ))),
        "board-value" => Ok(StageAction::Run(with_args(
            "train-board-value",
            vec![
                "--pairs".into(),
                string(&layout.pairs),
                "--out-dir".into(),
                string(&layout.board_value),
                "--seed".into(),
                params.seed.to_string(),
            ],
            &[],
        ))),
        "teacher-demos" => {
            let shards = demo_shards(&layout.run, params);
            if shards.is_empty() {
                return Err("教师演示参数无效：局数与分片局数必须为正".to_string());
            }
            let mut commands = Vec::with_capacity(shards.len());
            let mut offset = 0u32;
            for shard in &shards {
                let count = params
                    .demo_shard_episodes
                    .min(params.demo_episodes - offset);
                commands.push(with_args(
                    "teacher-demos",
                    vec![
                        "--out".into(),
                        string(shard),
                        "--episodes".into(),
                        count.to_string(),
                        "--episode-offset".into(),
                        offset.to_string(),
                        "--seed".into(),
                        params.seed.to_string(),
                    ],
                    &common,
                ));
                offset += count;
            }
            Ok(StageAction::RunMany(commands))
        }
        "behavior-cloning" => {
            let demos: Vec<String> = layout.demos.iter().map(|path| string(path)).collect();
            if demos.is_empty() {
                return Err("行为克隆缺少教师演示分片参数".to_string());
            }
            let mut args: Vec<String> = vec!["train-behavior-cloning".into(), "--demos".into()];
            args.extend(demos);
            args.extend([
                "--init".into(),
                string(&layout.board_value.join("deploy.safetensors")),
                "--out".into(),
                string(&layout.behavior_cloning),
                "--epochs".into(),
                params.behavior_cloning_epochs.to_string(),
                "--seed".into(),
                params.seed.to_string(),
            ]);
            Ok(StageAction::Run(args))
        }
        "bc-gate" => Ok(StageAction::BehaviorGate),
        "recruit" => {
            let init = init.ok_or_else(|| "单座位构筑缺少初始化权重".to_string())?;
            Ok(StageAction::Run(with_args(
                "train-recruit",
                vec![
                    "--out-dir".into(),
                    string(&layout.recruit),
                    "--seed".into(),
                    params.seed.to_string(),
                    "--episodes".into(),
                    params.episodes.to_string(),
                    "--batch-episodes".into(),
                    params.batch_episodes.to_string(),
                    "--eval-seeds".into(),
                    params.recruit_eval_seeds.to_string(),
                    "--pairs".into(),
                    string(&layout.pairs),
                    "--board-value".into(),
                    string(init),
                ],
                &common,
            )))
        }
        "full-game" => Ok(StageAction::Run(with_args(
            "train-full-game",
            vec![
                "--out-dir".into(),
                string(&layout.full_game),
                "--seed".into(),
                params.seed.to_string(),
                "--episodes".into(),
                params.full_game_episodes.to_string(),
                "--batch-episodes".into(),
                params.batch_episodes.to_string(),
                "--pairs".into(),
                string(&layout.pairs),
                "--board-value".into(),
                string(&layout.board_value),
                "--recruit".into(),
                string(&layout.recruit),
                "--detail-out".into(),
                string(&layout.full_game.join("train-games.jsonl")),
            ],
            &common,
        ))),
        "eval" => {
            let mut extra = vec![
                "--dir".into(),
                string(&layout.full_game),
                "--seeds".into(),
                params.seeds.to_string(),
                "--detail-out".into(),
                string(&layout.full_game.join("eval-games.jsonl")),
            ];
            // 验收评测只跑 best 检查点：best 由快照评选选出，早于本阶段。
            for path in eval_checkpoints(&layout) {
                extra.push("--checkpoint".into());
                extra.push(string(&path));
            }
            for anchor in &params.anchors {
                extra.push("--anchor".into());
                extra.push(anchor.clone());
            }
            Ok(StageAction::Run(with_args("eval", extra, &common)))
        }
        "snapshot-eval" => {
            let mut extra = vec![
                "--dir".into(),
                string(&layout.snapshots),
                "--seeds".into(),
                params.snapshot_eval_seeds.to_string(),
                "--anchor".into(),
                "heuristic".into(),
                "--copy-best-to".into(),
                string(&layout.best),
                "--detail-out".into(),
                string(&layout.snapshots.join("eval-games.jsonl")),
            ];
            // 显式列出快照与训练终点，避免目录扫描漏掉终点权重。
            for path in snapshot_checkpoints(&layout) {
                extra.push("--checkpoint".into());
                extra.push(string(&path));
            }
            Ok(StageAction::Run(with_args("eval", extra, &common)))
        }
        "report" => Ok(StageAction::Report),
        other => Err(format!("未知阶段：{other}")),
    }
}

fn with_args(subcommand: &str, mut args: Vec<String>, common: &[String]) -> Vec<String> {
    let mut all = vec![subcommand.to_string()];
    all.append(&mut args);
    all.extend(common.iter().cloned());
    all
}

/// 阶段重跑前清理该阶段的运行目录与明细文件；保留更早阶段的产物。
pub fn clean_stage(run_dir: &Path, key: &str) -> Result<(), String> {
    let remove = |path: PathBuf| -> Result<(), String> {
        match fs::remove_dir_all(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("清理 {} 失败：{error}", path.display())),
        }
    };
    let remove_file = |path: PathBuf| -> Result<(), String> {
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("清理 {} 失败：{error}", path.display())),
        }
    };
    match key {
        "board-pairs" => {
            remove(run_dir.join("board-value"))?;
        }
        "board-value" => {
            // 保留上一阶段的 `pairs.jsonl` 与 `obs.bin`，只清本阶段产物。
            for name in [
                "board-value.json",
                "deploy.safetensors",
                "manifest.json",
                "metrics.jsonl",
            ] {
                remove_file(run_dir.join("board-value").join(name))?;
            }
        }
        "teacher-demos" => {
            for entry in fs::read_dir(run_dir)
                .map_err(|error| error.to_string())?
                .flatten()
            {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("demos-") && name.ends_with(".bin") {
                    remove_file(entry.path())?;
                }
            }
        }
        "behavior-cloning" => remove(run_dir.join("behavior-cloning"))?,
        "bc-gate" => remove_file(run_dir.join("stages/bc-gate.json"))?,
        "recruit" => remove(run_dir.join("recruit"))?,
        "full-game" => {
            remove(run_dir.join("full-game"))?;
        }
        "eval" => {
            remove_file(run_dir.join("full-game/eval.json"))?;
            remove_file(run_dir.join("full-game/eval-games.jsonl"))?;
        }
        "snapshot-eval" => {
            remove_file(run_dir.join("full-game/snapshots/eval.json"))?;
            remove_file(run_dir.join("full-game/snapshots/eval-games.jsonl"))?;
            remove(run_dir.join("full-game/best"))?;
        }
        "report" => remove_file(run_dir.join("report.md"))?,
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run_dir::new_meta;

    fn meta() -> RunMeta {
        new_meta(
            &HubPaths::new("/repo"),
            "develop",
            "run-1",
            RunParams::default(),
        )
    }

    #[test]
    fn stage_action_passes_resume_only_when_requested() {
        let paths = HubPaths::new("/repo");
        let meta = meta();
        let StageAction::Run(args) = stage_action(&paths, &meta, "full-game", None, true).unwrap()
        else {
            panic!("full-game 应为进程阶段");
        };
        assert!(args.iter().any(|arg| arg == "--resume"));
        let StageAction::Run(args) = stage_action(&paths, &meta, "full-game", None, false).unwrap()
        else {
            panic!("full-game 应为进程阶段");
        };
        assert!(!args.iter().any(|arg| arg == "--resume"));
        let init = Path::new("/repo/board-value/deploy.safetensors");
        let StageAction::Run(args) =
            stage_action(&paths, &meta, "recruit", Some(init), true).unwrap()
        else {
            panic!("recruit 应为进程阶段");
        };
        assert!(args.iter().any(|arg| arg == "--resume"));
        assert!(supports_resume("recruit"));
        assert!(supports_resume("full-game"));
        assert!(!supports_resume("behavior-cloning"));
    }

    #[test]
    fn eval_passes_anchors_and_detail() {
        let paths = HubPaths::new("/repo");
        let meta = meta();
        let StageAction::Run(args) = stage_action(&paths, &meta, "eval", None, false).unwrap()
        else {
            panic!("eval 应为进程阶段");
        };
        assert!(args.iter().any(|arg| arg == "--detail-out"));
        assert_eq!(
            args.iter().filter(|arg| *arg == "--anchor").count(),
            meta.params.anchors.len()
        );
    }

    #[test]
    fn eval_prefers_best_checkpoint() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let meta = new_meta(&paths, "develop", "run-1", RunParams::default());
        let run = paths.run_dir("develop", "run-1");
        fs::create_dir_all(run.join("full-game/best")).unwrap();
        fs::write(run.join("full-game/best/deploy.safetensors"), b"x").unwrap();
        fs::write(run.join("full-game/deploy.safetensors"), b"y").unwrap();

        let StageAction::Run(args) = stage_action(&paths, &meta, "eval", None, false).unwrap()
        else {
            panic!("eval 应为进程阶段");
        };
        let checkpoints: Vec<&String> = args
            .windows(2)
            .filter(|pair| pair[0] == "--checkpoint")
            .map(|pair| &pair[1])
            .collect();
        assert_eq!(checkpoints.len(), 1);
        assert!(checkpoints[0].ends_with("full-game/best/deploy.safetensors"));
    }

    #[test]
    fn snapshot_eval_includes_snapshots_and_final() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let meta = new_meta(&paths, "develop", "run-1", RunParams::default());
        let run = paths.run_dir("develop", "run-1");
        fs::create_dir_all(run.join("full-game/snapshots/00020")).unwrap();
        fs::write(
            run.join("full-game/snapshots/00020/deploy.safetensors"),
            b"x",
        )
        .unwrap();
        fs::write(run.join("full-game/deploy.safetensors"), b"y").unwrap();

        let StageAction::Run(args) =
            stage_action(&paths, &meta, "snapshot-eval", None, false).unwrap()
        else {
            panic!("snapshot-eval 应为进程阶段");
        };
        let checkpoints: Vec<&String> = args
            .windows(2)
            .filter(|pair| pair[0] == "--checkpoint")
            .map(|pair| &pair[1])
            .collect();
        assert_eq!(checkpoints.len(), 2);
        assert!(
            checkpoints
                .iter()
                .any(|path| path.ends_with("snapshots/00020/deploy.safetensors"))
        );
        assert!(
            checkpoints
                .iter()
                .any(|path| path.ends_with("full-game/deploy.safetensors"))
        );
    }

    #[test]
    fn clean_board_value_keeps_pairs() {
        let dir = tempfile::tempdir().unwrap();
        let board = dir.path().join("board-value");
        fs::create_dir_all(&board).unwrap();
        fs::write(board.join("pairs.jsonl"), b"x").unwrap();
        fs::write(board.join("board-value.json"), b"x").unwrap();
        clean_stage(dir.path(), "board-value").unwrap();
        assert!(board.join("pairs.jsonl").is_file());
        assert!(!board.join("board-value.json").exists());
    }

    #[test]
    fn gate_reads_note() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let meta = meta();
        let stages = paths.run_dir("develop", "run-1").join("stages");
        fs::create_dir_all(&stages).unwrap();
        fs::write(
            stages.join("bc-gate.json"),
            br#"{"schema":1,"stage":"bc-gate","status":"done","note":"board-value"}"#,
        )
        .unwrap();
        assert_eq!(read_gate(&paths, &meta), Some(GateChoice::BoardValue));
    }
}
