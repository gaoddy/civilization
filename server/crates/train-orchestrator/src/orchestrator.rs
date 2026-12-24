//! 训练编排：启动、停止、断点续跑与删除。
//!
//! 服务端只直接执行 `ai-train` 与 `uv`，不调用 make、bash 或仓库内入口脚本。
//! 训练子进程放入独立会话，服务端退出后继续运行；服务端重启后按 `run-meta.json`
//! 的 PID 恢复监控。

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::Hub;
use crate::error::HubError;
use crate::model::{
    BASE_STAGE_KEYS, BaseMeta, BaseSource, ResumeMode, ReuseParams, RunMeta, RunParams, RunStatus,
    RunSummary, STAGE_KEYS, StageState, StageStatus, stage_name,
};
use crate::run_dir::{
    check_artifacts, current_branch, load_meta, load_stage, load_stages, meta_log_path, new_meta,
    now_string, save_base_meta, save_meta, save_stage, stage_fingerprint, summarize,
    validate_base_stage, validate_run_id,
};
use crate::stages::{self, StageAction};

/// 启动新 run；返回启动后的摘要。
pub async fn start(
    hub: Arc<Hub>,
    run_id: Option<String>,
    params: RunParams,
) -> Result<RunSummary, HubError> {
    let run_id = run_id.unwrap_or_else(default_run_id);
    validate_run_id(&run_id).map_err(HubError::InvalidParams)?;
    stages::validate_selection(&params).map_err(HubError::InvalidParams)?;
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
    let catalog_hash = crate::catalog::current_catalog_hash();

    let run_dir = hub.paths.run_dir(&catalog_hash, &run_id);
    if let Some(meta) = load_meta(&hub.paths, &catalog_hash, &run_id) {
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
            "RUN_ID {run_id} 的目录已存在（请换一个 RUN_ID）"
        )));
    }
    reject_active_run(&hub)?;
    let reuse = stages::resolve_reuse(&hub.paths, &params)
        .map_err(|message| HubError::InvalidParams(format!("复用来源无效：{message}")))?;
    preflight(&hub.paths).await?;

    let mut meta = new_meta(&hub.paths, &run_id, params);
    save_meta(&hub.paths, &meta);
    for key in STAGE_KEYS {
        let state = stages::initial_stage_state(
            key,
            meta.params.stage_selected(key),
            stages::reuse_note(&reuse, key),
        );
        save_stage(&hub.paths, &catalog_hash, &run_id, &state).map_err(HubError::Internal)?;
    }
    meta.pid = 0;
    meta.pgid = 0;
    save_meta(&hub.paths, &meta);
    mark_active(&hub, &run_id, true);
    spawn_runner(hub.clone(), catalog_hash.clone(), run_id.clone(), 0, None);
    Ok(summarize(&hub.paths, &catalog_hash, &run_id, false))
}

/// 续跑决策：从哪个阶段开始、是否在该阶段保留目录续训、从哪个阶段起清理。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeDecision {
    pub start: usize,
    /// 需要加 `--resume` 并保留目录的阶段；`None` 表示重跑该阶段。
    pub resume_key: Option<String>,
    /// 从该下标起清理阶段目录；续训时等于 `start + 1`。
    pub clean_from: usize,
    pub mode: ResumeMode,
}

/// 断点续跑；第三个返回值为是否真的启动了进程。
pub async fn resume(
    hub: Arc<Hub>,
    run_id: &str,
    mode: Option<ResumeMode>,
) -> Result<(RunSummary, bool, ResumeMode), HubError> {
    validate_run_id(run_id).map_err(HubError::InvalidParams)?;
    let mut meta = match load_meta_any(&hub, run_id) {
        Some(found) => found,
        None => {
            return Err(HubError::NotFound(format!(
                "run {run_id} 没有 run-meta.json，旧 run 只读且不支持续跑"
            )));
        }
    };
    let catalog_hash = crate::catalog::current_catalog_hash();
    if meta.catalog_hash != catalog_hash {
        return Err(HubError::InvalidParams(format!(
            "run {run_id} 的卡表指纹 {} 与当前卡表 {catalog_hash} 不一致，不能续跑",
            meta.catalog_hash
        )));
    }
    stages::validate_selection(&meta.params).map_err(HubError::InvalidParams)?;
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
    reject_active_run(&hub)?;

    let decision = decide_resume(&hub.paths, &catalog_hash, run_id, &meta, mode)?;
    let Some(decision) = decision else {
        return Ok((
            summarize(&hub.paths, &catalog_hash, run_id, false),
            false,
            mode.unwrap_or(meta.params.resume_mode),
        ));
    };

    let reuse = stages::resolve_reuse(&hub.paths, &meta.params)
        .map_err(|message| HubError::InvalidParams(format!("复用来源无效：{message}")))?;
    preflight(&hub.paths).await?;
    let run_dir = hub.paths.run_dir(&catalog_hash, run_id);
    for key in &STAGE_KEYS[decision.clean_from..] {
        stages::clean_stage(&run_dir, key).map_err(HubError::Internal)?;
    }
    for key in &STAGE_KEYS[decision.start..] {
        let mut state = load_stage(&hub.paths, &catalog_hash, run_id, key);
        state.started_at = None;
        state.ended_at = None;
        state.exit_code = None;
        state.artifacts = crate::model::ArtifactCheck {
            ok: true,
            missing: Vec::new(),
        };
        // 复用与未勾选阶段重算状态时保持跳过，不因续跑改回待执行。
        let initial = stages::initial_stage_state(
            key,
            meta.params.stage_selected(key),
            stages::reuse_note(&reuse, key),
        );
        state.status = initial.status;
        state.note = initial.note;
        state.gate = None;
        save_stage(&hub.paths, &catalog_hash, run_id, &state).map_err(HubError::Internal)?;
    }
    meta.restart_count = meta.restart_count.saturating_add(1);
    meta.last_restart_at = Some(now_string());
    meta.pid = 0;
    meta.pgid = 0;
    save_meta(&hub.paths, &meta);
    mark_active(&hub, run_id, true);
    spawn_runner(
        hub.clone(),
        catalog_hash.clone(),
        run_id.to_string(),
        decision.start,
        decision.resume_key.clone(),
    );
    Ok((
        summarize(&hub.paths, &catalog_hash, run_id, false),
        true,
        decision.mode,
    ))
}

/// 计算续跑起点与清理范围；支持续训的阶段缺少检查点或进度记录时直接报错，
/// 不做静默降级。
pub fn decide_resume(
    paths: &crate::run_dir::HubPaths,
    catalog_hash: &str,
    run_id: &str,
    meta: &RunMeta,
    mode: Option<ResumeMode>,
) -> Result<Option<ResumeDecision>, HubError> {
    let stages = load_stages(paths, catalog_hash, run_id);
    let start = stages.iter().position(|state| {
        if state.status == StageStatus::Skipped {
            // 跳过阶段没有产物，不因缺文件重跑。
            return false;
        }
        let artifacts = check_artifacts(paths, catalog_hash, run_id, &state.stage);
        !state.status.is_done() || !artifacts.ok
    });
    let Some(start) = start else {
        return Ok(None);
    };
    let mode = mode.unwrap_or(meta.params.resume_mode);
    let key = STAGE_KEYS[start];
    if mode == ResumeMode::RestartStage {
        return Ok(Some(ResumeDecision {
            start,
            resume_key: None,
            clean_from: start,
            mode,
        }));
    }
    let run_dir = paths.run_dir(catalog_hash, run_id);
    stages::resume_ready(&run_dir, key).map_err(HubError::InvalidParams)?;
    Ok(Some(ResumeDecision {
        start,
        resume_key: Some(key.to_string()),
        clean_from: start + 1,
        mode,
    }))
}

/// 停止 run：先标记当前阶段取消，再向进程组发信号。
pub async fn stop(hub: &Hub, run_id: &str) -> Result<RunSummary, HubError> {
    validate_run_id(run_id).map_err(HubError::InvalidParams)?;
    let Some(meta) = load_meta_any(hub, run_id) else {
        return Err(HubError::NotFound(format!("run {run_id} 不存在")));
    };
    let catalog_hash = meta.catalog_hash.clone();
    if !crate::process::is_alive(meta.pid) {
        return Err(HubError::NotRunning(format!(
            "run {run_id} 没有运行中的进程"
        )));
    }
    let stages = load_stages(&hub.paths, &catalog_hash, run_id);
    for mut stage in stages {
        if stage.status == StageStatus::Running {
            stage.status = StageStatus::Cancelled;
            stage.ended_at = Some(now_string());
            let _ = save_stage(&hub.paths, &catalog_hash, run_id, &stage);
        }
    }
    crate::process::stop_training(meta.pid, meta.pgid).await;
    mark_active(hub, run_id, false);
    Ok(summarize(&hub.paths, &catalog_hash, run_id, false))
}

/// 删除 run：移除 run 目录与日志。
///
/// 运行中、启动中，或产物仍被其他 run 当复用来源时拒绝（409）。
pub fn delete(hub: &Hub, run_id: &str) -> Result<(), HubError> {
    validate_run_id(run_id).map_err(HubError::InvalidParams)?;
    let Some(catalog_hash) = crate::run_dir::locate_run(&hub.paths, run_id) else {
        return Err(HubError::NotFound(format!("run {run_id} 不存在")));
    };
    let starting = hub
        .active
        .lock()
        .map(|active| active.contains(run_id))
        .unwrap_or(false);
    let alive = load_meta(&hub.paths, &catalog_hash, run_id)
        .is_some_and(|meta| crate::process::is_alive(meta.pid));
    if starting || alive {
        return Err(HubError::AlreadyRunning(format!(
            "run {run_id} 正在运行，先停止再删除"
        )));
    }
    let run_dir = hub.paths.run_dir(&catalog_hash, run_id);
    let meta = load_meta(&hub.paths, &catalog_hash, run_id);
    let dependents = stages::reuse_dependents(&hub.paths, &run_dir);
    if !dependents.is_empty() {
        return Err(HubError::Conflict(format!(
            "run {run_id} 的产物被以下 run 复用，先删除它们：{}",
            dependents.join("、")
        )));
    }
    std::fs::remove_dir_all(&run_dir)
        .map_err(|error| HubError::Internal(format!("删除 {} 失败：{error}", run_dir.display())))?;
    // 日志按分支目录与 run_id 命名；其他卡表指纹下还有同名 run 时保留。
    let shared = crate::run_dir::list_all_runs(&hub.paths)
        .iter()
        .any(|(_, id)| id == run_id);
    if !shared {
        let logs = match &meta {
            Some(meta) => {
                let log = meta_log_path(&hub.paths, meta);
                vec![log.clone(), crate::run_dir::legacy_log_for(&log, run_id)]
            }
            None => {
                let branch =
                    current_branch(&hub.paths.repo_root).unwrap_or_else(|_| "local".to_string());
                vec![
                    hub.paths.log_path(&branch, run_id),
                    hub.paths.legacy_log_path(&branch, run_id),
                ]
            }
        };
        for log in logs {
            match std::fs::remove_file(&log) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(HubError::Internal(format!(
                        "删除日志 {} 失败：{error}",
                        log.display()
                    )));
                }
            }
        }
    }
    Ok(())
}

/// 执行管理者启动时恢复未完成的 run；返回动作说明（写执行管理者日志）。
///
/// - 阶段仍在运行且进程存活：接续监控该进程，退出后收尾并继续后续阶段；
/// - 进程已退出或阶段尚未开始：自动阶段内续跑，无可用续训进度时回落重跑本阶段；
/// - 已失败、已取消、已完成或跨卡表指纹的 run 不动。
pub async fn recover(hub: Arc<Hub>) -> Vec<String> {
    let mut notes = Vec::new();
    let catalog_hash = crate::catalog::current_catalog_hash();
    for (hash, run_id) in crate::run_dir::list_all_runs(&hub.paths) {
        if hash != catalog_hash {
            continue;
        }
        match recover_run(&hub, &hash, &run_id).await {
            Ok(Some(note)) => notes.push(note),
            Ok(None) => {}
            Err(error) => notes.push(format!("run {run_id} 自动恢复失败：{}", error.message())),
        }
    }
    notes
}

async fn recover_run(
    hub: &Arc<Hub>,
    catalog_hash: &str,
    run_id: &str,
) -> Result<Option<String>, HubError> {
    let Some(meta) = load_meta(&hub.paths, catalog_hash, run_id) else {
        return Ok(None);
    };
    let stages = load_stages(&hub.paths, catalog_hash, run_id);
    if stages
        .iter()
        .any(|stage| matches!(stage.status, StageStatus::Failed | StageStatus::Cancelled))
    {
        return Ok(None);
    }
    let Some(start) = stages.iter().position(|stage| !stage.status.is_done()) else {
        return Ok(None);
    };
    if hub
        .active
        .lock()
        .map(|active| active.contains(run_id))
        .unwrap_or(false)
    {
        return Ok(None);
    }
    let key = STAGE_KEYS[start];
    let log_path = meta_log_path(&hub.paths, &meta);
    if stages[start].status == StageStatus::Running && crate::process::is_alive(meta.pid) {
        mark_active(hub, run_id, true);
        append_log(
            &log_path,
            &format!(
                "=== 自动恢复：接续运行中的阶段 {}（{key}，PID {}） {} ===",
                stage_name(key),
                meta.pid,
                now_string()
            ),
        );
        let watch_hub = hub.clone();
        let watch_hash = catalog_hash.to_string();
        let watch_run = run_id.to_string();
        let pid = meta.pid;
        tokio::spawn(async move {
            attach_process(watch_hub, watch_hash, watch_run, start, pid).await;
        });
        return Ok(Some(format!(
            "接续监控 run {run_id}（阶段 {key}，PID {}）",
            meta.pid
        )));
    }
    let (started, note) = auto_resume_stage(hub, run_id).await?;
    let note = if started {
        note
    } else {
        "已完成全部阶段".to_string()
    };
    append_log(
        &log_path,
        &format!(
            "=== 自动恢复：run {run_id} 阶段 {}（{key}）{note} {} ===",
            stage_name(key),
            now_string()
        ),
    );
    Ok(Some(format!("自动恢复 run {run_id}：{note}")))
}

/// 先按阶段内续跑恢复；没有可续进度时回落重跑本阶段，保证链条走到终点。
async fn auto_resume_stage(hub: &Arc<Hub>, run_id: &str) -> Result<(bool, String), HubError> {
    match resume(hub.clone(), run_id, Some(ResumeMode::ContinueStage)).await {
        Ok((_, started, mode)) => Ok((
            started,
            if started {
                format!("阶段内续跑（{}）", mode.as_str())
            } else {
                String::new()
            },
        )),
        Err(HubError::InvalidParams(message)) if message.contains("可续训") => {
            let (_, started, mode) =
                resume(hub.clone(), run_id, Some(ResumeMode::RestartStage)).await?;
            Ok((
                started,
                format!("无可用续训进度，改为重跑本阶段（{}）", mode.as_str()),
            ))
        }
        Err(error) => Err(error),
    }
}

/// 挂接重启前已在运行的阶段进程：等它退出后收尾并继续后续阶段。
#[allow(clippy::too_many_arguments, reason = "挂接监控需要 run 定位与起始阶段")]
async fn attach_process(
    hub: Arc<Hub>,
    catalog_hash: String,
    run_id: String,
    start: usize,
    pid: u32,
) {
    while crate::process::is_alive(pid) {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let key = STAGE_KEYS[start];
    let mut state = load_stage(&hub.paths, &catalog_hash, &run_id, key);
    let Some(meta) = load_meta(&hub.paths, &catalog_hash, &run_id) else {
        mark_active(&hub, &run_id, false);
        return;
    };
    let log_path = meta_log_path(&hub.paths, &meta);
    if state.status == StageStatus::Cancelled {
        append_log(
            &log_path,
            &format!(
                "=== 自动恢复：阶段 {}（{key}）已取消 {} ===",
                stage_name(key),
                now_string()
            ),
        );
        mark_active(&hub, &run_id, false);
        return;
    }
    let artifacts = check_artifacts(&hub.paths, &catalog_hash, &run_id, key);
    if state.status == StageStatus::Running && artifacts.ok {
        state.status = StageStatus::Done;
        state.ended_at = Some(now_string());
        state.artifacts = artifacts;
        state.note = Some("重启后接续监控，进程已退出且产物齐全".to_string());
        let _ = save_stage(&hub.paths, &catalog_hash, &run_id, &state);
        append_log(
            &log_path,
            &format!(
                "=== 阶段 {}（{key}）结束（重启后接续监控，产物齐全） {} ===",
                stage_name(key),
                now_string()
            ),
        );
        run_chain(hub.clone(), catalog_hash, run_id.clone(), start + 1, None).await;
        mark_active(&hub, &run_id, false);
        return;
    }
    mark_active(&hub, &run_id, false);
    append_log(
        &log_path,
        &format!(
            "=== 自动恢复：阶段 {}（{key}）进程已退出且产物不全，继续补跑 {} ===",
            stage_name(key),
            now_string()
        ),
    );
    if let Err(error) = auto_resume_stage(&hub, &run_id).await {
        append_log(
            &log_path,
            &format!("=== 自动恢复失败：{} {} ===", error.message(), now_string()),
        );
    }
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

/// 同一时间只允许一个活动 run（跨所有卡表指纹）。
fn reject_active_run(hub: &Hub) -> Result<(), HubError> {
    for (catalog_hash, run_id) in crate::run_dir::list_all_runs(&hub.paths) {
        if let Some(meta) = load_meta(&hub.paths, &catalog_hash, &run_id)
            && crate::process::is_alive(meta.pid)
        {
            return Err(HubError::AlreadyRunning(format!(
                "已有运行中的训练：{run_id}"
            )));
        }
        if hub
            .active
            .lock()
            .map(|active| active.contains(&run_id))
            .unwrap_or(false)
        {
            return Err(HubError::AlreadyRunning(format!(
                "已有启动中的训练：{run_id}"
            )));
        }
    }
    Ok(())
}

fn load_meta_any(hub: &Hub, run_id: &str) -> Option<RunMeta> {
    let catalog_hash = crate::run_dir::locate_run(&hub.paths, run_id)?;
    load_meta(&hub.paths, &catalog_hash, run_id)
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

/// 基座阶段在 `run_dir` 里的目录名固定为保留名 `base`。
const BASE_RUN_ID: &str = "base";

/// `base-build` 选项。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BaseBuildOptions {
    /// 从已完成的 run 提升基座（`--from-run <run_id>`）。
    pub from_run: Option<String>,
    /// 重建时跳过把旧 `base/` 归档为 `base.old-*`。
    pub no_archive: bool,
    /// 来源 run 的参数与默认预设不同时显式确认。
    pub confirm: bool,
}

/// 正在构建基座（由执行管理者或本地命令占位）。
pub fn base_building(hub: &Hub) -> bool {
    hub.active
        .lock()
        .map(|active| active.contains(BASE_RUN_ID))
        .unwrap_or(false)
}

/// 同步校验并占用构建标记，随后在后台执行；调用方立即返回。
pub fn start_base_build(hub: &Arc<Hub>, options: BaseBuildOptions) -> Result<(), HubError> {
    validate_base_build(hub, &options)?;
    claim_base_build(hub)?;
    let hub = hub.clone();
    tokio::spawn(async move {
        if let Err(error) = execute_base_build(&hub, options).await {
            let log = hub.paths.supervisor_log_path();
            append_log(
                &log,
                &format!("=== 基座构建失败：{} {} ===", error.message(), now_string()),
            );
        }
        mark_active(&hub, BASE_RUN_ID, false);
    });
    Ok(())
}

/// 同步构建基座（本地 CLI 用）。
pub async fn base_build(hub: Arc<Hub>, options: BaseBuildOptions) -> Result<BaseMeta, HubError> {
    validate_base_build(&hub, &options)?;
    claim_base_build(&hub)?;
    let result = execute_base_build(&hub, options).await;
    mark_active(&hub, BASE_RUN_ID, false);
    result
}

fn claim_base_build(hub: &Hub) -> Result<(), HubError> {
    let mut active = hub
        .active
        .lock()
        .map_err(|_| HubError::Internal("构建标记锁失败".to_string()))?;
    if active.contains(BASE_RUN_ID) {
        return Err(HubError::AlreadyRunning("正在构建基座".to_string()));
    }
    active.insert(BASE_RUN_ID.to_string());
    Ok(())
}

/// 校验基座构建前置条件（不含实际执行）。
fn validate_base_build(hub: &Hub, options: &BaseBuildOptions) -> Result<(), HubError> {
    if base_building(hub) {
        return Err(HubError::AlreadyRunning("正在构建基座".to_string()));
    }
    let catalog_hash = crate::catalog::current_catalog_hash();
    if hub.paths.base_meta_path(&catalog_hash).is_file() {
        ensure_no_unfinished_runs(&hub.paths)?;
    }
    reject_active_run(hub)?;
    let Some(run_id) = &options.from_run else {
        return Ok(());
    };
    let run_id = run_id.trim();
    validate_run_id(run_id).map_err(HubError::InvalidParams)?;
    let Some(source_hash) = crate::run_dir::locate_run(&hub.paths, run_id) else {
        return Err(HubError::InvalidParams(format!(
            "来源 run 不存在：{run_id}"
        )));
    };
    if source_hash != catalog_hash {
        return Err(HubError::InvalidParams(format!(
            "来源 run {run_id} 的卡表指纹 {source_hash} 与当前卡表 {catalog_hash} 不一致"
        )));
    }
    let Some(meta) = load_meta(&hub.paths, &source_hash, run_id) else {
        return Err(HubError::InvalidParams(format!(
            "来源 run {run_id} 缺少 run-meta.json，不能提升基座"
        )));
    };
    let alive = crate::process::is_alive(meta.pid);
    let stages = load_stages(&hub.paths, &source_hash, run_id);
    let status = crate::run_dir::derive_status(Some(&meta), &stages, alive);
    if status != RunStatus::Completed {
        return Err(HubError::InvalidParams(format!(
            "只能从已完成的 run 提升基座：{run_id} 状态为 {status:?}"
        )));
    }
    if meta.params != RunParams::default() && !options.confirm {
        return Err(HubError::InvalidParams(format!(
            "来源 run {run_id} 的参数与默认预设不同，需显式确认（--confirm）后才能提升基座"
        )));
    }
    let source_dir = hub.paths.run_dir(&source_hash, run_id);
    let source = source_dir.display().to_string();
    let mut check = RunParams::default();
    check.reuse = ReuseParams {
        board_pairs: Some(source.clone()),
        board_value: Some(source.clone()),
        teacher_demos: Some(source.clone()),
        behavior_cloning: Some(source.clone()),
        recruit: Some(source.clone()),
        full_game: None,
    };
    stages::resolve_reuse(&hub.paths, &check).map_err(|message| {
        HubError::InvalidParams(format!("来源 run 的基座产物无效：{message}"))
    })?;
    Ok(())
}

/// 重建基座前要求所有 run 都已结束，避免改写仍在续跑的 run 的输入。
fn ensure_no_unfinished_runs(paths: &crate::run_dir::HubPaths) -> Result<(), HubError> {
    for (catalog_hash, run_id) in crate::run_dir::list_all_runs(paths) {
        let Some(meta) = load_meta(paths, &catalog_hash, &run_id) else {
            continue;
        };
        let alive = crate::process::is_alive(meta.pid);
        let stages = load_stages(paths, &catalog_hash, &run_id);
        let status = crate::run_dir::derive_status(Some(&meta), &stages, alive);
        if !matches!(status, RunStatus::Completed) {
            return Err(HubError::InvalidParams(format!(
                "重建基座被拒绝：存在未完成 run {run_id}，请先完成或删除后再重建"
            )));
        }
    }
    Ok(())
}

async fn execute_base_build(hub: &Hub, options: BaseBuildOptions) -> Result<BaseMeta, HubError> {
    let catalog_hash = crate::catalog::current_catalog_hash();
    let base = hub.paths.base_dir(&catalog_hash);
    let (source, params, from_run) = match &options.from_run {
        Some(run_id) => {
            let run_id = run_id.trim().to_string();
            let meta = load_meta(&hub.paths, &catalog_hash, &run_id)
                .ok_or_else(|| HubError::InvalidParams(format!("来源 run 不存在：{run_id}")))?;
            (
                BaseSource::FromRun {
                    run_id: run_id.clone(),
                },
                meta.params.clone(),
                Some(run_id),
            )
        }
        None => {
            preflight(&hub.paths).await?;
            (BaseSource::Build, RunParams::default(), None)
        }
    };

    if base.exists() {
        if options.no_archive {
            std::fs::remove_dir_all(&base).map_err(|error| {
                HubError::Internal(format!("清理旧基座失败 {}：{error}", base.display()))
            })?;
        } else {
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
            let catalog_dir = hub.paths.catalog_runs(&catalog_hash);
            let mut target = catalog_dir.join(format!("base.old-{stamp}"));
            let mut index = 2;
            while target.exists() {
                target = catalog_dir.join(format!("base.old-{stamp}-{index}"));
                index += 1;
            }
            std::fs::rename(&base, &target).map_err(|error| {
                HubError::Internal(format!("归档旧基座失败 {}：{error}", target.display()))
            })?;
        }
    }
    std::fs::create_dir_all(base.join("stages"))
        .map_err(|error| HubError::Internal(format!("创建基座目录失败：{error}")))?;
    // 阶段执行与产物校验按 run 布局定位（run_id 为保留名 `base`），
    // 临时写一份 run-meta 供教师演示分片校验读取参数，结束后删除。
    save_meta(
        &hub.paths,
        &new_meta(&hub.paths, BASE_RUN_ID, params.clone()),
    );
    let outcome = async {
        match from_run {
            Some(run_id) => promote_from_run(hub, &catalog_hash, &run_id)?,
            None => build_base_stages(hub, &catalog_hash, &params).await?,
        }
        let mut artifacts = std::collections::BTreeMap::new();
        for key in BASE_STAGE_KEYS {
            let fingerprint = stage_fingerprint(&base, key).map_err(HubError::Internal)?;
            artifacts.insert(key.to_string(), fingerprint);
        }
        let meta = BaseMeta::new(
            catalog_hash.clone(),
            now_string(),
            source,
            params,
            artifacts,
        );
        save_base_meta(&hub.paths, &catalog_hash, &meta).map_err(HubError::Internal)?;
        for key in BASE_STAGE_KEYS {
            validate_base_stage(&hub.paths, &catalog_hash, key).map_err(HubError::Internal)?;
        }
        Ok(meta)
    }
    .await;
    let _ = std::fs::remove_file(base.join("run-meta.json"));
    outcome
}

/// 依次执行基座阶段，产物写到 `base/`；任一步失败即停。
async fn build_base_stages(
    hub: &Hub,
    catalog_hash: &str,
    params: &RunParams,
) -> Result<(), HubError> {
    let meta = new_meta(&hub.paths, BASE_RUN_ID, params.clone());
    for key in BASE_STAGE_KEYS {
        let init = if key == "recruit" {
            let choice = stages::gate_choice(&hub.paths, &meta).map_err(HubError::Internal)?;
            Some(stages::gate_init_path(&hub.paths, &meta, choice).map_err(HubError::Internal)?)
        } else {
            None
        };
        let action = stages::stage_action(&hub.paths, &meta, key, init.as_deref(), false)
            .map_err(HubError::Internal)?;
        let commands: Vec<Vec<String>> = match action {
            StageAction::Run(args) => vec![args],
            StageAction::RunMany(list) => list,
        };
        let mut state = StageState::pending(key);
        state.status = StageStatus::Running;
        state.attempt = 1;
        state.started_at = Some(now_string());
        save_stage(&hub.paths, catalog_hash, BASE_RUN_ID, &state).map_err(HubError::Internal)?;
        let mut exit_code = None;
        let mut failure = None;
        for args in &commands {
            match run_base_command(&hub.paths, &meta, args).await {
                Ok(code) if code == Some(0) => exit_code = code,
                Ok(code) => {
                    exit_code = code;
                    failure = Some(format!("进程退出码 {code:?}"));
                    break;
                }
                Err(message) => {
                    failure = Some(message);
                    break;
                }
            }
        }
        let artifacts = check_artifacts(&hub.paths, catalog_hash, BASE_RUN_ID, key);
        state.exit_code = exit_code;
        state.ended_at = Some(now_string());
        state.artifacts = artifacts.clone();
        if failure.is_none() && artifacts.ok {
            state.status = StageStatus::Done;
            save_stage(&hub.paths, catalog_hash, BASE_RUN_ID, &state)
                .map_err(HubError::Internal)?;
            if key == "behavior-cloning" {
                let choice =
                    stages::evaluate_gate(&hub.paths, &meta).map_err(HubError::Internal)?;
                state.gate = Some(choice.as_str().to_string());
                save_stage(&hub.paths, catalog_hash, BASE_RUN_ID, &state)
                    .map_err(HubError::Internal)?;
            }
        } else {
            let note =
                failure.unwrap_or_else(|| format!("缺少产物：{}", artifacts.missing.join("、")));
            state.status = StageStatus::Failed;
            state.note = Some(note.clone());
            save_stage(&hub.paths, catalog_hash, BASE_RUN_ID, &state)
                .map_err(HubError::Internal)?;
            return Err(HubError::Internal(format!(
                "基座阶段「{}」失败：{note}",
                stage_name(key)
            )));
        }
    }
    Ok(())
}

async fn run_base_command(
    paths: &crate::run_dir::HubPaths,
    meta: &RunMeta,
    args: &[String],
) -> Result<Option<i32>, String> {
    let log_path = meta_log_path(paths, meta);
    append_log(
        &log_path,
        &format!("=== 基座阶段开始 {}（{}） ===", meta.run_id, now_string()),
    );
    let mut child =
        crate::process::spawn_training(&paths.ai_train_bin(), args, &log_path, &meta.catalog_hash)?;
    let status = child
        .wait()
        .await
        .map_err(|error| format!("等待基座阶段进程失败：{error}"))?;
    append_log(
        &log_path,
        &format!(
            "=== 基座阶段结束，退出码 {:?} {} ===",
            status.code(),
            now_string()
        ),
    );
    Ok(status.code())
}

/// 从已完成 run 硬链接（失败回退复制）基座阶段产物，并写入各基座阶段状态。
fn promote_from_run(hub: &Hub, catalog_hash: &str, run_id: &str) -> Result<(), HubError> {
    let source_dir = hub.paths.run_dir(catalog_hash, run_id);
    let base = hub.paths.base_dir(catalog_hash);
    for key in BASE_STAGE_KEYS {
        let files = crate::run_dir::stage_product_files(&source_dir, key)
            .map_err(HubError::InvalidParams)?;
        for (name, len) in files {
            if len.is_none() {
                return Err(HubError::InvalidParams(format!(
                    "来源 run {run_id} 缺少阶段「{}」产物：{name}",
                    stage_name(key)
                )));
            }
            let from = source_dir.join(&name);
            let to = base.join(&name);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| HubError::Internal(format!("创建基座目录失败：{error}")))?;
            }
            if std::fs::hard_link(&from, &to).is_err() {
                std::fs::copy(&from, &to).map_err(|error| {
                    HubError::Internal(format!("复制基座产物失败 {}：{error}", to.display()))
                })?;
            }
        }
    }
    let gate_meta = new_meta(&hub.paths, BASE_RUN_ID, RunParams::default());
    for key in BASE_STAGE_KEYS {
        let mut state = StageState::pending(key);
        state.status = StageStatus::Done;
        state.attempt = 1;
        state.started_at = Some(now_string());
        state.ended_at = Some(now_string());
        state.exit_code = Some(0);
        state.artifacts = check_artifacts(&hub.paths, catalog_hash, BASE_RUN_ID, key);
        state.note = Some(format!("从 run {run_id} 提升"));
        if key == "behavior-cloning" {
            let choice =
                stages::evaluate_gate(&hub.paths, &gate_meta).map_err(HubError::Internal)?;
            state.gate = Some(choice.as_str().to_string());
        }
        save_stage(&hub.paths, catalog_hash, BASE_RUN_ID, &state).map_err(HubError::Internal)?;
    }
    Ok(())
}

fn spawn_runner(
    hub: Arc<Hub>,
    catalog_hash: String,
    run_id: String,
    start: usize,
    resume_key: Option<String>,
) {
    tokio::spawn(async move {
        run_chain(
            hub.clone(),
            catalog_hash.clone(),
            run_id.clone(),
            start,
            resume_key,
        )
        .await;
        mark_active(&hub, &run_id, false);
    });
}

/// 顺序执行剩余阶段；失败即停。
async fn run_chain(
    hub: Arc<Hub>,
    catalog_hash: String,
    run_id: String,
    start: usize,
    resume_key: Option<String>,
) {
    for key in &STAGE_KEYS[start..] {
        let Some(meta) = load_meta(&hub.paths, &catalog_hash, &run_id) else {
            return;
        };
        let state = load_stage(&hub.paths, &catalog_hash, &run_id, key);
        if state.status.is_done() {
            continue;
        }
        if state.status == StageStatus::Cancelled {
            return;
        }
        let resume = resume_key.as_deref() == Some(*key);
        run_stage(&hub, &catalog_hash, &run_id, &meta, key, resume).await;
        let state = load_stage(&hub.paths, &catalog_hash, &run_id, key);
        if state.status != StageStatus::Done && state.status != StageStatus::Skipped {
            return;
        }
        // 门槛判定在行为克隆收尾完成，报告在最终评测收尾生成。
        if *key == "behavior-cloning"
            && state.status == StageStatus::Done
            && !record_gate(&hub, &catalog_hash, &run_id, &meta)
        {
            return;
        }
        if *key == "eval"
            && state.status == StageStatus::Done
            && !write_report(&hub, &catalog_hash, &run_id)
        {
            return;
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "阶段执行需要 run 定位、元信息与是否续训"
)]
async fn run_stage(
    hub: &Hub,
    catalog_hash: &str,
    run_id: &str,
    meta: &RunMeta,
    key: &str,
    resume: bool,
) {
    if key == "eval" {
        run_eval_stage(hub, catalog_hash, run_id, meta, resume).await;
        return;
    }
    let init = if key == "recruit" {
        match stages::gate_choice(&hub.paths, meta) {
            Ok(choice) => match stages::gate_init_path(&hub.paths, meta, choice) {
                Ok(path) => Some(path),
                Err(message) => {
                    fail_stage(hub, catalog_hash, run_id, key, None, message);
                    return;
                }
            },
            Err(message) => {
                fail_stage(hub, catalog_hash, run_id, key, None, message);
                return;
            }
        }
    } else {
        None
    };
    let action = match stages::stage_action(&hub.paths, meta, key, init.as_deref(), resume) {
        Ok(action) => action,
        Err(message) => {
            fail_stage(hub, catalog_hash, run_id, key, None, message);
            return;
        }
    };
    match action {
        StageAction::Run(args) => {
            run_process(hub, catalog_hash, run_id, meta, key, &args, true).await;
        }
        StageAction::RunMany(commands) => {
            // 续训时跳过已经完整落盘的分片；只把剩余分片视作待执行。
            let pending: Vec<&Vec<String>> = commands
                .iter()
                .filter(|args| !(resume && stage_command_output_exists(args)))
                .collect();
            if pending.is_empty() {
                let artifacts = check_artifacts(&hub.paths, catalog_hash, run_id, key);
                let mut state = load_stage(&hub.paths, catalog_hash, run_id, key);
                state.exit_code = Some(0);
                state.ended_at = Some(now_string());
                state.artifacts = artifacts.clone();
                state.status = if artifacts.ok {
                    StageStatus::Done
                } else {
                    state.note = Some(format!("缺少产物：{}", artifacts.missing.join("、")));
                    StageStatus::Failed
                };
                let _ = save_stage(&hub.paths, catalog_hash, run_id, &state);
                return;
            }
            let last = pending.len().saturating_sub(1);
            for (index, args) in pending.iter().enumerate() {
                if !run_process(hub, catalog_hash, run_id, meta, key, args, index == last).await {
                    return;
                }
            }
        }
    }
}

/// 命令是否已有完整产物（读取 `--out <路径>`）；用于教师演示续训跳过已完成分片。
fn stage_command_output_exists(args: &[String]) -> bool {
    args.windows(2).any(|pair| {
        pair[0] == "--out"
            && std::fs::metadata(&pair[1]).is_ok_and(|meta| meta.len() > 0 && meta.is_file())
    })
}

fn record_gate(hub: &Hub, catalog_hash: &str, run_id: &str, meta: &RunMeta) -> bool {
    let mut state = load_stage(&hub.paths, catalog_hash, run_id, "behavior-cloning");
    match stages::evaluate_gate(&hub.paths, meta) {
        Ok(choice) => {
            state.gate = Some(choice.as_str().to_string());
            let _ = save_stage(&hub.paths, catalog_hash, run_id, &state);
            true
        }
        Err(message) => {
            state.status = StageStatus::Failed;
            state.ended_at = Some(now_string());
            state.note = Some(message);
            let _ = save_stage(&hub.paths, catalog_hash, run_id, &state);
            false
        }
    }
}

fn write_report(hub: &Hub, catalog_hash: &str, run_id: &str) -> bool {
    match crate::report::write_markdown(&hub.paths, catalog_hash, run_id) {
        Ok(()) => true,
        Err(error) => {
            let mut state = load_stage(&hub.paths, catalog_hash, run_id, "eval");
            state.status = StageStatus::Failed;
            state.note = Some(error.message().to_string());
            let _ = save_stage(&hub.paths, catalog_hash, run_id, &state);
            false
        }
    }
}

/// 分级评测：全快照粗筛 → 前 k 复筛 → best 最终验收，结果并入 `eval.json`。
async fn run_eval_stage(hub: &Hub, catalog_hash: &str, run_id: &str, meta: &RunMeta, resume: bool) {
    let key = "eval";
    let plan = match stages::eval_tier_plan(&hub.paths, meta) {
        Ok(plan) => plan,
        Err(message) => {
            fail_stage(hub, catalog_hash, run_id, key, None, message);
            return;
        }
    };
    for dir in [&plan.snapshots_dir, &plan.screen_dir, &plan.full_game_dir] {
        if let Err(error) = std::fs::create_dir_all(dir) {
            fail_stage(
                hub,
                catalog_hash,
                run_id,
                key,
                None,
                format!("创建目录失败 {}：{error}", dir.display()),
            );
            return;
        }
    }
    // 粗筛：全部快照与训练终点，启发式。
    let coarse_resume = resume && plan.snapshots_dir.join("eval-progress.json").is_file();
    let coarse_args = stages::coarse_eval_command(&plan, coarse_resume);
    if !run_process(hub, catalog_hash, run_id, meta, key, &coarse_args, false).await {
        return;
    }
    let coarse_json = plan.snapshots_dir.join("eval.json");
    let selected = match stages::top_eval_checkpoints(&coarse_json, plan.top_k) {
        Ok(paths) => paths,
        Err(message) => {
            fail_stage(hub, catalog_hash, run_id, key, None, message);
            return;
        }
    };
    // 复筛：粗筛前 k 个检查点，选出 best 并复制到标准路径。
    let screen_resume = resume && plan.screen_dir.join("eval-progress.json").is_file();
    let screen_args = stages::screen_eval_command(&plan, &selected, screen_resume);
    if !run_process(hub, catalog_hash, run_id, meta, key, &screen_args, false).await {
        return;
    }
    let screen_json = plan.screen_dir.join("eval.json");
    let best = match stages::best_eval_checkpoint(&screen_json) {
        Ok(path) => path,
        Err(message) => {
            fail_stage(hub, catalog_hash, run_id, key, None, message);
            return;
        }
    };
    if !best.is_file() {
        fail_stage(
            hub,
            catalog_hash,
            run_id,
            key,
            None,
            format!("复筛最佳检查点不存在：{}", best.display()),
        );
        return;
    }
    // 最终验收：best 检查点跑全部锚点与验收种子数，写逐局明细。
    let final_resume = resume && plan.full_game_dir.join("eval-progress.json").is_file();
    let final_args = stages::final_eval_command(&plan, &best, final_resume);
    if !run_process(hub, catalog_hash, run_id, meta, key, &final_args, true).await {
        return;
    }
    let final_json = plan.full_game_dir.join("eval.json");
    if let Err(message) = stages::attach_eval_tiers(
        &final_json,
        &coarse_json,
        &screen_json,
        plan.top_k,
        &selected,
    ) {
        fail_stage(hub, catalog_hash, run_id, key, None, message);
    }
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
    catalog_hash: &str,
    run_id: &str,
    meta: &RunMeta,
    key: &str,
    args: &[String],
    finalize: bool,
) -> bool {
    let mut state = load_stage(&hub.paths, catalog_hash, run_id, key);
    let fresh = state.status != StageStatus::Running;
    if !fresh {
        // RunMany 的后续分片沿用同一个运行中状态。
    } else {
        state.status = StageStatus::Running;
        state.attempt = state.attempt.saturating_add(1);
        state.started_at = Some(now_string());
        state.ended_at = None;
        state.exit_code = None;
        let _ = save_stage(&hub.paths, catalog_hash, run_id, &state);
    }
    let log_path = meta_log_path(&hub.paths, meta);
    if fresh {
        append_log(
            &log_path,
            &format!(
                "=== 阶段 {}（{key}）开始 {} ===",
                stage_name(key),
                now_string()
            ),
        );
    }
    let mut child = match crate::process::spawn_training(
        &hub.paths.ai_train_bin(),
        args,
        &log_path,
        catalog_hash,
    ) {
        Ok(child) => child,
        Err(message) => {
            append_log(
                &log_path,
                &format!(
                    "=== 阶段 {}（{key}）启动失败：{message} ===",
                    stage_name(key)
                ),
            );
            fail_stage(hub, catalog_hash, run_id, key, None, message);
            return false;
        }
    };
    let pid = child.id().unwrap_or(0);
    let mut current_meta =
        load_meta(&hub.paths, catalog_hash, run_id).unwrap_or_else(|| meta.clone());
    current_meta.pid = pid;
    current_meta.pgid = pid;
    save_meta(&hub.paths, &current_meta);
    let status = child.wait().await;
    let cancelled =
        load_stage(&hub.paths, catalog_hash, run_id, key).status == StageStatus::Cancelled;
    let exit_code = status.as_ref().ok().and_then(|status| status.code());
    let end_text = if cancelled {
        "已取消".to_string()
    } else {
        format!("结束，退出码 {:?}", exit_code)
    };
    append_log(
        &log_path,
        &format!(
            "=== 阶段 {}（{key}）{end_text} {} ===",
            stage_name(key),
            now_string()
        ),
    );
    if cancelled {
        return false;
    }
    let success = status.map(|status| status.success()).unwrap_or(false);
    if !finalize {
        if !success {
            fail_stage(
                hub,
                catalog_hash,
                run_id,
                key,
                exit_code,
                format!("进程退出码 {:?}", exit_code),
            );
        }
        return success;
    }
    let artifacts = check_artifacts(&hub.paths, catalog_hash, run_id, key);
    state = load_stage(&hub.paths, catalog_hash, run_id, key);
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
    let _ = save_stage(&hub.paths, catalog_hash, run_id, &state);
    success && artifacts.ok
}

/// 向 run 日志追加一行阶段边界标记；失败不影响训练。
fn append_log(path: &Path, line: &str) {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{line}");
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "阶段失败需要 run 定位、退出码与错误信息"
)]
fn fail_stage(
    hub: &Hub,
    catalog_hash: &str,
    run_id: &str,
    key: &str,
    exit_code: Option<i32>,
    message: String,
) {
    let mut state = load_stage(&hub.paths, catalog_hash, run_id, key);
    state.status = StageStatus::Failed;
    state.exit_code = exit_code;
    state.ended_at = Some(now_string());
    state.note = Some(message);
    let _ = save_stage(&hub.paths, catalog_hash, run_id, &state);
}

/// 供测试与状态查询：run 状态是否为终态。
pub fn is_terminal(status: RunStatus) -> bool {
    matches!(
        status,
        RunStatus::Completed | RunStatus::Cancelled | RunStatus::Failed | RunStatus::Legacy
    )
}

/// 运行目录是否存在（供 API 校验）。
pub fn exists(paths: &crate::run_dir::HubPaths, catalog_hash: &str, run_id: &str) -> bool {
    paths.run_dir(catalog_hash, run_id).is_dir()
}

/// 日志路径（供 API）。
pub fn log_path(paths: &crate::run_dir::HubPaths, meta: &RunMeta) -> std::path::PathBuf {
    crate::log_tail::resolve_log(paths, meta)
}

/// 路径存在性检查（测试辅助）。
pub fn is_file(path: &Path) -> bool {
    path.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ResumeMode, StageState};
    use crate::run_dir::{HubPaths, load_meta, new_meta, save_meta, save_stage};

    fn unique_root(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("系统时钟")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "admin-orchestrator-{tag}-{}-{nanos}",
            std::process::id()
        ))
    }

    /// 造一个 run：前 5 个阶段标记跳过，停在 `full-game`（failed）。
    fn fixture(tag: &str, mode: ResumeMode) -> (HubPaths, RunMeta) {
        let paths = HubPaths::new(unique_root(tag));
        let run_id = "run-1".to_string();
        let params = RunParams {
            resume_mode: mode,
            ..RunParams::default()
        };
        let meta = new_meta(&paths, &run_id, params);
        save_meta(&paths, &meta);
        for (index, key) in STAGE_KEYS.iter().enumerate() {
            let mut state = StageState::pending(key);
            state.status = if index < 5 {
                StageStatus::Skipped
            } else if index == 5 {
                StageStatus::Failed
            } else {
                StageStatus::Pending
            };
            save_stage(&paths, &meta.catalog_hash, &run_id, &state).expect("写入阶段");
        }
        (paths, meta)
    }

    fn touch_checkpoint(paths: &HubPaths, catalog_hash: &str, run_id: &str) {
        let stage = paths.run_dir(catalog_hash, run_id).join("full-game/run");
        std::fs::create_dir_all(&stage).expect("创建目录");
        std::fs::write(stage.join("checkpoint.safetensors"), b"checkpoint").expect("写检查点");
        std::fs::write(
            stage.join("progress.json"),
            b"{\"episodes_done\":24,\"updates\":3}",
        )
        .expect("写进度");
    }

    #[test]
    fn resume_mode_parses_and_defaults() {
        let params: RunParams =
            serde_json::from_value(serde_json::json!({ "resume_mode": "continue-stage" }))
                .expect("解析续跑模式");
        assert_eq!(params.resume_mode, ResumeMode::ContinueStage);
        let defaulted: RunParams =
            serde_json::from_value(serde_json::json!({})).expect("旧参数缺省");
        assert_eq!(defaulted.resume_mode, ResumeMode::RestartStage);
        assert_eq!(ResumeMode::ContinueStage.as_str(), "continue-stage");
    }

    #[test]
    fn restart_mode_runs_stage_from_scratch() {
        let (paths, meta) = fixture("restart", ResumeMode::RestartStage);
        let decision = decide_resume(
            &paths,
            &meta.catalog_hash,
            "run-1",
            &meta,
            Some(ResumeMode::RestartStage),
        )
        .expect("续跑决策")
        .expect("有未完成阶段");
        assert_eq!(
            decision.start,
            STAGE_KEYS.iter().position(|k| *k == "full-game").unwrap()
        );
        assert_eq!(decision.resume_key, None);
        assert_eq!(decision.clean_from, decision.start);
        assert_eq!(decision.mode, ResumeMode::RestartStage);
    }

    #[test]
    fn continue_mode_keeps_stage_dir() {
        let (paths, meta) = fixture("continue", ResumeMode::RestartStage);
        touch_checkpoint(&paths, &meta.catalog_hash, "run-1");
        let decision = decide_resume(
            &paths,
            &meta.catalog_hash,
            "run-1",
            &meta,
            Some(ResumeMode::ContinueStage),
        )
        .expect("续跑决策")
        .expect("有未完成阶段");
        assert_eq!(decision.resume_key.as_deref(), Some("full-game"));
        assert_eq!(
            decision.clean_from,
            decision.start + 1,
            "不清理续训阶段本身"
        );
        // 手动续跑只影响本次，不写回 run-meta 的默认模式。
        assert_eq!(
            load_meta(&paths, &meta.catalog_hash, "run-1")
                .expect("读取元信息")
                .params
                .resume_mode,
            ResumeMode::RestartStage
        );
        assert_eq!(decision.mode, ResumeMode::ContinueStage);
    }

    #[test]
    fn continue_mode_uses_run_default_when_unspecified() {
        let (paths, meta) = fixture("default", ResumeMode::ContinueStage);
        touch_checkpoint(&paths, &meta.catalog_hash, "run-1");
        let decision = decide_resume(&paths, &meta.catalog_hash, "run-1", &meta, None)
            .expect("续跑决策")
            .expect("有未完成阶段");
        assert_eq!(decision.mode, ResumeMode::ContinueStage);
        assert_eq!(decision.resume_key.as_deref(), Some("full-game"));
    }

    #[test]
    fn continue_rejects_unsupported_stage() {
        let paths = HubPaths::new(unique_root("unsupported"));
        let run_id = "run-1".to_string();
        let meta = new_meta(&paths, &run_id, RunParams::default());
        save_meta(&paths, &meta);
        // 停在第一个阶段（棋盘对），不支持续训。
        let error = decide_resume(
            &paths,
            &meta.catalog_hash,
            &run_id,
            &meta,
            Some(ResumeMode::ContinueStage),
        )
        .expect_err("不支持续训的阶段必须报错");
        assert_eq!(error.code(), "invalid_params");
        assert!(error.message().contains("重跑本阶段"), "{error}");
    }

    #[test]
    fn eval_stage_writes_report_after_completion() {
        let paths = HubPaths::new(unique_root("report"));
        let run_id = "run-1".to_string();
        let meta = new_meta(&paths, &run_id, RunParams::default());
        save_meta(&paths, &meta);
        // 全部阶段已完成（进程已退出，PID 为 0）；报告在最终评测收尾生成。
        for key in STAGE_KEYS {
            let mut state = StageState::pending(key);
            state.status = StageStatus::Done;
            state.ended_at = Some("2026-12-14 10:00:00".to_string());
            state.exit_code = Some(0);
            save_stage(&paths, &meta.catalog_hash, &run_id, &state).expect("写入阶段");
        }
        let hub = Hub::new(paths.clone(), "token".to_string());

        assert!(write_report(&hub, &meta.catalog_hash, &run_id));

        let markdown =
            std::fs::read_to_string(paths.run_dir(&meta.catalog_hash, &run_id).join("report.md"))
                .expect("生成报告");
        assert!(
            markdown.contains("- 状态：Completed，进度 7/7"),
            "报告头部应反映终态：{markdown}"
        );
        assert!(
            markdown.contains("| 最终评测 | Done |"),
            "评测阶段应为已完成：{markdown}"
        );
    }

    #[test]
    fn continue_requires_checkpoint() {
        let (paths, meta) = fixture("no-checkpoint", ResumeMode::RestartStage);
        let error = decide_resume(
            &paths,
            &meta.catalog_hash,
            "run-1",
            &meta,
            Some(ResumeMode::ContinueStage),
        )
        .expect_err("缺少检查点必须报错");
        assert_eq!(error.code(), "invalid_params");
        assert!(error.message().contains("检查点"), "{error}");
    }
}
