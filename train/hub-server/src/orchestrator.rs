//! 训练编排：启动、停止与断点续跑。
//!
//! 服务端只直接执行 `ai-train` 与 `uv`，不调用 make、bash 或仓库内入口脚本。
//! 训练子进程放入独立会话，服务端退出后继续运行；服务端重启后按 `run-meta.json`
//! 的 PID 恢复监控。

use std::path::Path;
use std::sync::Arc;

use crate::Hub;
use crate::error::HubError;
use crate::model::{
    RunMeta, RunParams, RunStatus, RunSummary, STAGE_KEYS, StageState, StageStatus,
};
use crate::run_dir::{
    check_artifacts, current_branch, list_run_ids, load_meta, load_stage, load_stages, new_meta,
    now_string, save_meta, save_stage, summarize, validate_run_id,
};
use crate::stages::{self, GateChoice, StageAction};

/// 启动新 run；返回启动后的摘要。
pub async fn start(
    hub: Arc<Hub>,
    run_id: Option<String>,
    params: RunParams,
) -> Result<RunSummary, HubError> {
    let run_id = run_id.unwrap_or_else(default_run_id);
    validate_run_id(&run_id).map_err(HubError::InvalidParams)?;
    if hub
        .active
        .lock()
        .map(|active| active.contains(&run_id))
        .unwrap_or(false)
    {
        return Err(HubError::AlreadyRunning(format!(
            "RUN_ID {run_id} 已在启动中"
        )));
    }
    let branch = current_branch(&hub.paths.repo_root)
        .map_err(|error| HubError::InvalidParams(format!("无法读取仓库当前分支：{error}")))?;

    let run_dir = hub.paths.run_dir(&branch, &run_id);
    if let Some(meta) = load_meta(&hub.paths, &branch, &run_id) {
        if crate::process::is_alive(meta.pid) {
            return Err(HubError::AlreadyRunning(format!(
                "RUN_ID {run_id} 正在运行（PID {}）",
                meta.pid
            )));
        }
        return Err(HubError::InvalidParams(format!(
            "RUN_ID {run_id} 已存在且未完成，请使用续跑"
        )));
    }
    if run_dir.exists() {
        return Err(HubError::InvalidParams(format!(
            "RUN_ID {run_id} 的目录已存在（旧 run 只读，请换一个 RUN_ID）"
        )));
    }
    reject_active_branch(&hub, &branch)?;
    preflight(&hub.paths).await?;

    let mut meta = new_meta(&hub.paths, &branch, &run_id, params);
    save_meta(&hub.paths, &meta);
    for key in STAGE_KEYS {
        save_stage(&hub.paths, &branch, &run_id, &StageState::pending(key))
            .map_err(HubError::Internal)?;
    }
    meta.pid = 0;
    meta.pgid = 0;
    save_meta(&hub.paths, &meta);
    mark_active(&hub, &run_id, true);
    spawn_runner(hub.clone(), branch.clone(), run_id.clone(), 0);
    Ok(summarize(&hub.paths, &branch, &run_id, false))
}

/// 断点续跑；第二个返回值为是否真的启动了进程。
pub async fn resume(hub: Arc<Hub>, run_id: &str) -> Result<(RunSummary, bool), HubError> {
    validate_run_id(run_id).map_err(HubError::InvalidParams)?;
    let (branch, mut meta) = match load_meta_any_branch(&hub, run_id) {
        Some(found) => found,
        None => {
            return Err(HubError::NotFound(format!(
                "run {run_id} 没有 run-meta.json，旧 run 只读且不支持续跑"
            )));
        }
    };
    if crate::process::is_alive(meta.pid) {
        return Err(HubError::AlreadyRunning(format!(
            "run {run_id} 正在运行（PID {}）",
            meta.pid
        )));
    }
    if hub
        .active
        .lock()
        .map(|active| active.contains(run_id))
        .unwrap_or(false)
    {
        return Err(HubError::AlreadyRunning(format!("run {run_id} 已在启动中")));
    }
    reject_active_branch(&hub, &branch)?;

    let stages = load_stages(&hub.paths, &branch, run_id);
    let start = stages.iter().position(|state| {
        if state.status == StageStatus::Skipped {
            // 跳过阶段没有产物，不因缺文件重跑。
            return false;
        }
        let artifacts = check_artifacts(&hub.paths, &branch, run_id, &state.stage);
        !state.status.is_done() || !artifacts.ok
    });
    let Some(start) = start else {
        return Ok((summarize(&hub.paths, &branch, run_id, false), false));
    };

    preflight(&hub.paths).await?;
    let run_dir = hub.paths.run_dir(&branch, run_id);
    for key in &STAGE_KEYS[start..] {
        stages::clean_stage(&run_dir, key).map_err(HubError::Internal)?;
        let mut state = load_stage(&hub.paths, &branch, run_id, key);
        state.status = StageStatus::Pending;
        state.started_at = None;
        state.ended_at = None;
        state.exit_code = None;
        state.note = None;
        state.artifacts = crate::model::ArtifactCheck {
            ok: true,
            missing: Vec::new(),
        };
        save_stage(&hub.paths, &branch, run_id, &state).map_err(HubError::Internal)?;
    }
    meta.restart_count = meta.restart_count.saturating_add(1);
    meta.last_restart_at = Some(now_string());
    meta.pid = 0;
    meta.pgid = 0;
    save_meta(&hub.paths, &meta);
    mark_active(&hub, run_id, true);
    spawn_runner(hub.clone(), branch.clone(), run_id.to_string(), start);
    Ok((summarize(&hub.paths, &branch, run_id, false), true))
}

/// 停止 run：先标记当前阶段取消，再向进程组发信号。
pub async fn stop(hub: &Hub, run_id: &str) -> Result<RunSummary, HubError> {
    validate_run_id(run_id).map_err(HubError::InvalidParams)?;
    let Some((branch, meta)) = load_meta_any_branch(hub, run_id) else {
        return Err(HubError::NotFound(format!("run {run_id} 不存在")));
    };
    if !crate::process::is_alive(meta.pid) {
        return Err(HubError::NotRunning(format!(
            "run {run_id} 没有运行中的进程"
        )));
    }
    let stages = load_stages(&hub.paths, &branch, run_id);
    for mut stage in stages {
        if stage.status == StageStatus::Running {
            stage.status = StageStatus::Cancelled;
            stage.ended_at = Some(now_string());
            let _ = save_stage(&hub.paths, &branch, run_id, &stage);
        }
    }
    crate::process::stop_training(meta.pid, meta.pgid).await;
    mark_active(hub, run_id, false);
    Ok(summarize(&hub.paths, &branch, run_id, false))
}

fn default_run_id() -> String {
    format!("run-{}", chrono::Local::now().format("%Y%m%d-%H%M%S"))
}

fn mark_active(hub: &Hub, run_id: &str, active: bool) {
    if let Ok(mut set) = hub.active.lock() {
        if active {
            set.insert(run_id.to_string());
        } else {
            set.remove(run_id);
        }
    }
}

/// 同一分支只允许一个活动 run。
fn reject_active_branch(hub: &Hub, branch: &str) -> Result<(), HubError> {
    for run_id in list_run_ids(&hub.paths, branch) {
        if let Some(meta) = load_meta(&hub.paths, branch, &run_id)
            && crate::process::is_alive(meta.pid)
        {
            return Err(HubError::AlreadyRunning(format!(
                "分支 {branch} 已有运行中的训练：{run_id}"
            )));
        }
        if hub
            .active
            .lock()
            .map(|active| active.contains(&run_id))
            .unwrap_or(false)
        {
            return Err(HubError::AlreadyRunning(format!(
                "分支 {branch} 已有启动中的训练：{run_id}"
            )));
        }
    }
    Ok(())
}

fn load_meta_any_branch(hub: &Hub, run_id: &str) -> Option<(String, RunMeta)> {
    let branch = current_branch(&hub.paths.repo_root).ok()?;
    if let Some(meta) = load_meta(&hub.paths, &branch, run_id) {
        return Some((meta.branch.clone(), meta));
    }
    // 兼容从其他分支目录发起的请求（客户端按 run id 操作）。
    for candidate in branches(&hub.paths) {
        if let Some(meta) = load_meta(&hub.paths, &candidate, run_id) {
            return Some((meta.branch.clone(), meta));
        }
    }
    None
}

fn branches(paths: &crate::run_dir::HubPaths) -> Vec<String> {
    match std::fs::read_dir(paths.runs_root()) {
        Ok(entries) => entries
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// 启动前检查：仓库结构、`ai-train` 二进制与 Python 环境。
async fn preflight(paths: &crate::run_dir::HubPaths) -> Result<(), HubError> {
    if !paths.repo_root.join("server").is_dir() {
        return Err(HubError::InvalidParams(format!(
            "仓库根 {} 下没有 server/ 目录",
            paths.repo_root.display()
        )));
    }
    let binary = paths.ai_train_bin();
    if !binary.is_file() {
        return Err(HubError::SpawnFailed(format!(
            "缺少 ai-train 二进制 {}，请先执行 cargo build --release -p ai-train --features train",
            binary.display()
        )));
    }
    ensure_python(paths).await
}

async fn ensure_python(paths: &crate::run_dir::HubPaths) -> Result<(), HubError> {
    let python = paths.python();
    if python.is_file() {
        return Ok(());
    }
    let venv = paths.repo_root.join("output/ai-venv");
    let status = tokio::process::Command::new("uv")
        .args([
            "sync",
            "--project",
            &paths.train_project().display().to_string(),
            "--frozen",
        ])
        .env("UV_PROJECT_ENVIRONMENT", &venv)
        .current_dir(&paths.repo_root)
        .status()
        .await
        .map_err(|error| {
            HubError::SpawnFailed(format!(
                "未找到 uv（{error}）：请安装 uv 或先执行 make ai-python-setup"
            ))
        })?;
    if !status.success() {
        return Err(HubError::SpawnFailed(format!(
            "uv sync 失败，退出码 {:?}",
            status.code()
        )));
    }
    if !python.is_file() {
        return Err(HubError::SpawnFailed(format!(
            "uv sync 后仍缺少 Python 解释器 {}",
            python.display()
        )));
    }
    Ok(())
}

fn spawn_runner(hub: Arc<Hub>, branch: String, run_id: String, start: usize) {
    tokio::spawn(async move {
        run_chain(hub.clone(), branch.clone(), run_id.clone(), start).await;
        mark_active(&hub, &run_id, false);
    });
}

/// 顺序执行剩余阶段；失败即停。
async fn run_chain(hub: Arc<Hub>, branch: String, run_id: String, start: usize) {
    for key in &STAGE_KEYS[start..] {
        let Some(meta) = load_meta(&hub.paths, &branch, &run_id) else {
            return;
        };
        let state = load_stage(&hub.paths, &branch, &run_id, key);
        if state.status.is_done() {
            continue;
        }
        if state.status == StageStatus::Cancelled {
            return;
        }
        run_stage(&hub, &branch, &run_id, &meta, key).await;
        let state = load_stage(&hub.paths, &branch, &run_id, key);
        if state.status != StageStatus::Done && state.status != StageStatus::Skipped {
            return;
        }
    }
}

async fn run_stage(hub: &Hub, branch: &str, run_id: &str, meta: &RunMeta, key: &str) {
    if key == "bc-gate" {
        run_gate(hub, branch, run_id, key);
        return;
    }
    if key == "report" {
        run_report(hub, branch, run_id, key);
        return;
    }
    if key == "snapshot-eval" && !has_snapshot_checkpoint(&hub.paths, branch, run_id) {
        skip_stage(hub, branch, run_id, key, "没有中途快照，跳过最佳快照评选");
        return;
    }
    let init = if key == "recruit" {
        Some(
            stages::read_gate(&hub.paths, meta)
                .unwrap_or(GateChoice::BoardValue)
                .init_path(&hub.paths.run_dir(branch, run_id)),
        )
    } else {
        None
    };
    let action = match stages::stage_action(&hub.paths, meta, key, init.as_deref()) {
        Ok(action) => action,
        Err(message) => {
            fail_stage(hub, branch, run_id, key, None, message);
            return;
        }
    };
    match action {
        StageAction::Run(args) => {
            run_process(hub, branch, run_id, meta, key, &args, true).await;
        }
        StageAction::RunMany(commands) => {
            let last = commands.len().saturating_sub(1);
            for (index, args) in commands.iter().enumerate() {
                if !run_process(hub, branch, run_id, meta, key, args, index == last).await {
                    return;
                }
            }
        }
        StageAction::BehaviorGate => run_gate(hub, branch, run_id, key),
        StageAction::Report => run_report(hub, branch, run_id, key),
    }
}

fn run_gate(hub: &Hub, branch: &str, run_id: &str, key: &str) {
    let Some(meta) = load_meta(&hub.paths, branch, run_id) else {
        return;
    };
    let mut state = load_stage(&hub.paths, branch, run_id, key);
    state.status = StageStatus::Running;
    state.attempt = state.attempt.saturating_add(1);
    state.started_at = Some(now_string());
    let _ = save_stage(&hub.paths, branch, run_id, &state);
    match stages::evaluate_gate(&hub.paths, &meta) {
        Ok(choice) => {
            state.status = StageStatus::Done;
            state.ended_at = Some(now_string());
            state.exit_code = Some(0);
            state.note = Some(choice.as_str().to_string());
            state.artifacts = check_artifacts(&hub.paths, branch, run_id, key);
            let _ = save_stage(&hub.paths, branch, run_id, &state);
        }
        Err(message) => {
            state.status = StageStatus::Failed;
            state.ended_at = Some(now_string());
            state.note = Some(message);
            let _ = save_stage(&hub.paths, branch, run_id, &state);
        }
    }
}

fn run_report(hub: &Hub, branch: &str, run_id: &str, key: &str) {
    let mut state = load_stage(&hub.paths, branch, run_id, key);
    state.status = StageStatus::Running;
    state.attempt = state.attempt.saturating_add(1);
    state.started_at = Some(now_string());
    let _ = save_stage(&hub.paths, branch, run_id, &state);
    match crate::report::write_markdown(&hub.paths, branch, run_id) {
        Ok(()) => {
            state.status = StageStatus::Done;
            state.ended_at = Some(now_string());
            state.exit_code = Some(0);
        }
        Err(error) => {
            state.status = StageStatus::Failed;
            state.ended_at = Some(now_string());
            state.note = Some(error.message().to_string());
        }
    }
    state.artifacts = check_artifacts(&hub.paths, branch, run_id, key);
    let _ = save_stage(&hub.paths, branch, run_id, &state);
}

/// 运行一次 `ai-train`；`finalize` 为 true 时在退出后校验产物并写终态。
///
/// 教师演示按分片多次调用，只有最后一个分片结束后才做产物校验。
#[allow(
    clippy::too_many_arguments,
    reason = "进程阶段需要 run 定位、元信息、日志与是否收尾"
)]
async fn run_process(
    hub: &Hub,
    branch: &str,
    run_id: &str,
    meta: &RunMeta,
    key: &str,
    args: &[String],
    finalize: bool,
) -> bool {
    let mut state = load_stage(&hub.paths, branch, run_id, key);
    if state.status == StageStatus::Running {
        // RunMany 的后续分片沿用同一个运行中状态。
    } else {
        state.status = StageStatus::Running;
        state.attempt = state.attempt.saturating_add(1);
        state.started_at = Some(now_string());
        state.ended_at = None;
        state.exit_code = None;
        let _ = save_stage(&hub.paths, branch, run_id, &state);
    }
    let log_path = hub.paths.log_path(branch, run_id);
    let mut child = match crate::process::spawn_training(&hub.paths.ai_train_bin(), args, &log_path)
    {
        Ok(child) => child,
        Err(message) => {
            fail_stage(hub, branch, run_id, key, None, message);
            return false;
        }
    };
    let pid = child.id().unwrap_or(0);
    let mut current_meta = load_meta(&hub.paths, branch, run_id).unwrap_or_else(|| meta.clone());
    current_meta.pid = pid;
    current_meta.pgid = pid;
    save_meta(&hub.paths, &current_meta);
    let status = child.wait().await;
    let cancelled = load_stage(&hub.paths, branch, run_id, key).status == StageStatus::Cancelled;
    if cancelled {
        return false;
    }
    let exit_code = status.as_ref().ok().and_then(|status| status.code());
    let success = status.map(|status| status.success()).unwrap_or(false);
    if !finalize {
        if !success {
            fail_stage(
                hub,
                branch,
                run_id,
                key,
                exit_code,
                format!("进程退出码 {:?}", exit_code),
            );
        }
        return success;
    }
    let artifacts = check_artifacts(&hub.paths, branch, run_id, key);
    state = load_stage(&hub.paths, branch, run_id, key);
    state.exit_code = exit_code;
    state.ended_at = Some(now_string());
    state.artifacts = artifacts.clone();
    if success && artifacts.ok {
        state.status = StageStatus::Done;
    } else {
        state.status = StageStatus::Failed;
        state.note = Some(if artifacts.ok {
            format!("进程退出码 {:?}", exit_code)
        } else {
            format!("缺少产物：{}", artifacts.missing.join("、"))
        });
    }
    let _ = save_stage(&hub.paths, branch, run_id, &state);
    success && artifacts.ok
}

fn has_snapshot_checkpoint(paths: &crate::run_dir::HubPaths, branch: &str, run_id: &str) -> bool {
    let dir = paths.run_dir(branch, run_id).join("full-game/snapshots");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries
        .flatten()
        .any(|entry| entry.path().join("deploy.safetensors").is_file())
}

fn skip_stage(hub: &Hub, branch: &str, run_id: &str, key: &str, note: &str) {
    let mut state = load_stage(&hub.paths, branch, run_id, key);
    state.status = StageStatus::Skipped;
    state.ended_at = Some(now_string());
    state.exit_code = Some(0);
    state.note = Some(note.to_string());
    state.artifacts = crate::model::ArtifactCheck {
        ok: true,
        missing: Vec::new(),
    };
    let _ = save_stage(&hub.paths, branch, run_id, &state);
}

fn fail_stage(
    hub: &Hub,
    branch: &str,
    run_id: &str,
    key: &str,
    exit_code: Option<i32>,
    message: String,
) {
    let mut state = load_stage(&hub.paths, branch, run_id, key);
    state.status = StageStatus::Failed;
    state.exit_code = exit_code;
    state.ended_at = Some(now_string());
    state.note = Some(message);
    let _ = save_stage(&hub.paths, branch, run_id, &state);
}

/// 供测试与状态查询：run 状态是否为终态。
pub fn is_terminal(status: RunStatus) -> bool {
    matches!(
        status,
        RunStatus::Completed | RunStatus::Cancelled | RunStatus::Failed | RunStatus::Legacy
    )
}

/// 运行目录是否存在（供 API 校验）。
pub fn exists(paths: &crate::run_dir::HubPaths, branch: &str, run_id: &str) -> bool {
    paths.run_dir(branch, run_id).is_dir()
}

/// 日志路径（供 API）。
pub fn log_path(
    paths: &crate::run_dir::HubPaths,
    branch: &str,
    run_id: &str,
) -> std::path::PathBuf {
    crate::log_tail::resolve_log(paths, branch, run_id)
}

/// 路径存在性检查（测试辅助）。
pub fn is_file(path: &Path) -> bool {
    path.is_file()
}
