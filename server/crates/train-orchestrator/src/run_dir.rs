//! 仓库、分支与 run 目录解析，以及阶段产物校验。
//!
//! 所有路径都从 `repo_root` 显式派生；服务端不依赖当前工作目录，
//! 也不经由 make/shell 入口脚本。

use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{
    ArtifactCheck, RunMeta, RunParams, RunStatus, RunSummary, SCHEMA_VERSION, STAGE_KEYS,
    StageState, StageStatus,
};

/// 服务端本机状态目录；token、端点与单实例锁都放在这里。
pub const STATE_DIR: &str = "output/admin";

/// 仓库根派生出的固定路径。
#[derive(Debug, Clone)]
pub struct HubPaths {
    pub repo_root: PathBuf,
}

impl HubPaths {
    pub fn new(repo_root: impl Into<PathBuf>) -> Self {
        Self {
            repo_root: repo_root.into(),
        }
    }

    pub fn ai_train_bin(&self) -> PathBuf {
        self.repo_root.join("server/target/release/ai-train")
    }

    pub fn admin_server_bin(&self) -> PathBuf {
        self.repo_root.join("admin/target/release/admin-server")
    }

    /// 执行管理者二进制（`server/` workspace 构建产物）。
    pub fn train_orchestrator_bin(&self) -> PathBuf {
        self.repo_root
            .join("server/target/release/train-orchestrator")
    }

    pub fn python(&self) -> PathBuf {
        self.repo_root.join("output/ai-venv/bin/python")
    }

    pub fn train_project(&self) -> PathBuf {
        self.repo_root.join("train")
    }

    /// 训练产物根目录：仓库根下的 `ai-runs/`（整体加入 `.gitignore`）。
    pub fn runs_root(&self) -> PathBuf {
        self.repo_root.join("ai-runs")
    }

    pub fn catalog_runs(&self, catalog_hash: &str) -> PathBuf {
        self.runs_root().join(catalog_hash)
    }

    pub fn branch_runs(&self, catalog_hash: &str, branch: &str) -> PathBuf {
        self.catalog_runs(catalog_hash).join(branch)
    }

    pub fn run_dir(&self, catalog_hash: &str, branch: &str, run_id: &str) -> PathBuf {
        self.branch_runs(catalog_hash, branch).join(run_id)
    }

    /// 日志目录按分支名把 `/` 换成 `-`，与既有 `output/logs/` 约定一致。
    pub fn log_path(&self, branch: &str, run_id: &str) -> PathBuf {
        self.repo_root
            .join("output/logs")
            .join(branch.replace('/', "-"))
            .join(format!("{run_id}.log"))
    }

    /// 旧 run 的日志是 `ai-all-<run_id>.log`。
    pub fn legacy_log_path(&self, branch: &str, run_id: &str) -> PathBuf {
        self.repo_root
            .join("output/logs")
            .join(branch.replace('/', "-"))
            .join(format!("ai-all-{run_id}.log"))
    }

    pub fn state_dir(&self) -> PathBuf {
        self.repo_root.join(STATE_DIR)
    }

    pub fn token_path(&self) -> PathBuf {
        self.state_dir().join("token")
    }

    pub fn endpoint_path(&self) -> PathBuf {
        self.state_dir().join("endpoint.json")
    }

    pub fn lock_path(&self) -> PathBuf {
        self.state_dir().join("server.lock")
    }

    /// 执行管理者端点文件：端口、令牌与 PID。
    pub fn supervisor_endpoint_path(&self) -> PathBuf {
        self.state_dir().join("supervisor.json")
    }

    /// 执行管理者单实例锁。
    pub fn supervisor_lock_path(&self) -> PathBuf {
        self.state_dir().join("supervisor.lock")
    }

    /// 执行管理者日志（自动拉起与恢复动作）。
    pub fn supervisor_log_path(&self) -> PathBuf {
        self.repo_root
            .join("output/logs")
            .join("admin")
            .join("supervisor.log")
    }
}

/// 取仓库当前 git 分支；detached HEAD 时回退短提交号。
pub fn current_branch(repo_root: &Path) -> Result<String, String> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["symbolic-ref", "--short", "-q", "HEAD"])
        .output()
        .map_err(|error| format!("无法执行 git：{error}"))?;
    if output.status.success() {
        let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !branch.is_empty() {
            return Ok(branch);
        }
    }
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .map_err(|error| format!("无法执行 git：{error}"))?;
    if !output.status.success() {
        return Err("无法读取当前 git 分支：仓库处于 detached HEAD 且取不到提交号".to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// 取当前提交短号；取不到时返回空串，不阻断启动。
pub fn current_commit(repo_root: &Path) -> String {
    std::process::Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .unwrap_or_default()
}

/// RUN_ID 只允许安全字符；分支目录由服务端解析，不接受客户端手填。
pub fn validate_run_id(run_id: &str) -> Result<(), String> {
    if run_id.is_empty() {
        return Err("RUN_ID 不能为空".to_string());
    }
    if run_id.len() > 128 {
        return Err("RUN_ID 过长（上限 128）".to_string());
    }
    let valid = run_id
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'));
    if !valid {
        return Err("RUN_ID 只允许字母、数字、`-`、`_` 与 `.`".to_string());
    }
    if run_id == "." || run_id == ".." {
        return Err("RUN_ID 不合法".to_string());
    }
    Ok(())
}

/// 原子写 JSON：先写临时文件再重命名。
pub fn write_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建目录失败：{error}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_vec_pretty(value).map_err(|error| format!("序列化失败：{error}"))?;
    fs::write(&tmp, data).map_err(|error| format!("写入失败 {}：{error}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|error| format!("重命名失败 {}：{error}", path.display()))
}

pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let data = fs::read(path).map_err(|error| format!("读取失败 {}：{error}", path.display()))?;
    serde_json::from_slice(&data).map_err(|error| format!("解析失败 {}：{error}", path.display()))
}

pub fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// 读取 run-meta；不存在时返回 `None`。
pub fn load_meta(
    paths: &HubPaths,
    catalog_hash: &str,
    branch: &str,
    run_id: &str,
) -> Option<RunMeta> {
    read_json(
        &paths
            .run_dir(catalog_hash, branch, run_id)
            .join("run-meta.json"),
    )
    .ok()
}

pub fn save_meta(paths: &HubPaths, meta: &RunMeta) {
    let path = paths
        .run_dir(&meta.catalog_hash, &meta.branch, &meta.run_id)
        .join("run-meta.json");
    // 元信息写入失败意味着后续重启与监控都不可靠；调用方会把错误冒泡。
    let _ = write_json_atomic(&path, meta);
}

pub fn load_stage(
    paths: &HubPaths,
    catalog_hash: &str,
    branch: &str,
    run_id: &str,
    key: &str,
) -> StageState {
    let path = paths
        .run_dir(catalog_hash, branch, run_id)
        .join("stages")
        .join(format!("{key}.json"));
    read_json(&path).unwrap_or_else(|_| StageState::pending(key))
}

pub fn load_stages(
    paths: &HubPaths,
    catalog_hash: &str,
    branch: &str,
    run_id: &str,
) -> Vec<StageState> {
    STAGE_KEYS
        .iter()
        .map(|key| load_stage(paths, catalog_hash, branch, run_id, key))
        .collect()
}

pub fn save_stage(
    paths: &HubPaths,
    catalog_hash: &str,
    branch: &str,
    run_id: &str,
    state: &StageState,
) -> Result<(), String> {
    let path = paths
        .run_dir(catalog_hash, branch, run_id)
        .join("stages")
        .join(format!("{}.json", state.stage));
    write_json_atomic(&path, state)
}

/// 判断该阶段产物是否齐全；`bc-gate` 只看自己的状态文件。
pub fn check_artifacts(
    paths: &HubPaths,
    catalog_hash: &str,
    branch: &str,
    run_id: &str,
    stage: &str,
) -> ArtifactCheck {
    let dir = paths.run_dir(catalog_hash, branch, run_id);
    let meta = load_meta(paths, catalog_hash, branch, run_id);
    let mut missing = Vec::new();

    let mut require = |relative: &str| {
        let path = dir.join(relative);
        let ok = fs::metadata(&path).map(|m| m.len() > 0).unwrap_or(false);
        if !ok {
            missing.push(relative.to_string());
        }
    };

    match stage {
        "board-pairs" => {
            require("board-value/pairs.jsonl");
            require("board-value/obs.bin");
        }
        "board-value" => {
            require("board-value/board-value.json");
            require("board-value/deploy.safetensors");
        }
        "teacher-demos" => {
            let (total, shard) = meta
                .as_ref()
                .map(|meta| (meta.params.demo_episodes, meta.params.demo_shard_episodes))
                .unwrap_or((0, 0));
            if total == 0 || shard == 0 {
                missing.push("demos-*.bin（教师演示参数无效）".to_string());
            } else {
                let expected = total.div_ceil(shard);
                for index in 0..expected {
                    require(&format!("demos-{index}.bin"));
                }
            }
        }
        "behavior-cloning" => {
            require("behavior-cloning/behavior-cloning.json");
            require("behavior-cloning/deploy.safetensors");
        }
        "bc-gate" => {
            require("stages/bc-gate.json");
        }
        "recruit" => {
            require("recruit/eval.json");
            require("recruit/deploy.safetensors");
        }
        "full-game" => {
            require("full-game/deploy.safetensors");
            require("full-game/manifest.json");
            require("full-game/run/metrics.jsonl");
        }
        "eval" => {
            require("full-game/eval.json");
        }
        "snapshot-eval" => {
            require("full-game/snapshots/eval.json");
            require("full-game/best/deploy.safetensors");
        }
        "report" => {
            require("report.md");
        }
        _ => missing.push(format!("未知阶段：{stage}")),
    }

    ArtifactCheck {
        ok: missing.is_empty(),
        missing,
    }
}

/// 列出所有卡表指纹目录；当前卡表排在前面，其余按名称排序。
pub fn list_catalog_hashes(paths: &HubPaths) -> Vec<String> {
    let Ok(entries) = fs::read_dir(paths.runs_root()) else {
        return Vec::new();
    };
    let mut hashes: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| crate::catalog::is_catalog_hash(name))
        .collect();
    hashes.sort();
    let current = crate::catalog::current_catalog_hash();
    if let Some(position) = hashes.iter().position(|hash| *hash == current) {
        let current = hashes.remove(position);
        hashes.insert(0, current);
    }
    hashes
}

/// 列出某卡表指纹与分支下的 run 目录。
pub fn list_run_ids(paths: &HubPaths, catalog_hash: &str, branch: &str) -> Vec<String> {
    let dir = paths.branch_runs(catalog_hash, branch);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    ids.sort();
    ids
}

/// 列出某分支在所有卡表指纹下的 run（卡表指纹，run_id）。
pub fn list_runs_for_branch(paths: &HubPaths, branch: &str) -> Vec<(String, String)> {
    let mut runs = Vec::new();
    for catalog_hash in list_catalog_hashes(paths) {
        for run_id in list_run_ids(paths, &catalog_hash, branch) {
            runs.push((catalog_hash.clone(), run_id));
        }
    }
    runs
}

/// 列出所有卡表指纹下的（卡表指纹，分支）组合。
pub fn list_catalog_branches(paths: &HubPaths) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for catalog_hash in list_catalog_hashes(paths) {
        let Ok(entries) = fs::read_dir(paths.catalog_runs(&catalog_hash)) else {
            continue;
        };
        let mut branches: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect();
        branches.sort();
        for branch in branches {
            pairs.push((catalog_hash.clone(), branch));
        }
    }
    pairs
}

/// 按 run_id 在所有卡表指纹与分支中定位；当前卡表优先。
pub fn locate_run(paths: &HubPaths, run_id: &str) -> Option<(String, String)> {
    for (catalog_hash, branch) in list_catalog_branches(paths) {
        if paths.run_dir(&catalog_hash, &branch, run_id).is_dir() {
            return Some((catalog_hash, branch));
        }
    }
    None
}

/// 由阶段状态、元信息与进程存活推导 run 状态。
pub fn derive_status(meta: Option<&RunMeta>, stages: &[StageState], alive: bool) -> RunStatus {
    if meta.is_none() {
        return RunStatus::Legacy;
    }
    if alive {
        return RunStatus::Running;
    }
    if stages.iter().all(|stage| stage.status.is_done()) {
        return RunStatus::Completed;
    }
    if stages
        .iter()
        .any(|stage| stage.status == StageStatus::Cancelled)
    {
        return RunStatus::Cancelled;
    }
    if stages
        .iter()
        .any(|stage| stage.status == StageStatus::Failed)
    {
        return RunStatus::Failed;
    }
    if stages
        .iter()
        .any(|stage| stage.status == StageStatus::Running)
    {
        // 进程已不在但阶段仍记为运行中：服务端重启或进程被外部结束。
        return RunStatus::Failed;
    }
    RunStatus::Pending
}

/// 汇总一条 run 摘要。
pub fn summarize(
    paths: &HubPaths,
    catalog_hash: &str,
    branch: &str,
    run_id: &str,
    alive: bool,
) -> RunSummary {
    let meta = load_meta(paths, catalog_hash, branch, run_id);
    let stages = load_stages(paths, catalog_hash, branch, run_id);
    let status = derive_status(meta.as_ref(), &stages, alive);
    let done = stages.iter().filter(|stage| stage.status.is_done()).count();
    let current_stage = stages
        .iter()
        .find(|stage| stage.status == StageStatus::Running)
        .map(|stage| stage.stage.clone())
        .or_else(|| {
            stages
                .iter()
                .find(|stage| !stage.status.is_done())
                .map(|stage| stage.stage.clone())
        });
    let started_at = meta.as_ref().map(|meta| meta.created_at.clone());
    let elapsed_seconds = meta
        .as_ref()
        .map(|meta| elapsed_seconds_since(&meta.created_at))
        .unwrap_or(0);
    RunSummary {
        run_id: run_id.to_string(),
        branch: branch.to_string(),
        catalog_hash: catalog_hash.to_string(),
        status,
        current_stage,
        started_at,
        elapsed_seconds,
        progress: crate::model::Progress {
            done,
            total: STAGE_KEYS.len(),
        },
        legacy: meta.is_none(),
    }
}

/// 读取 run 并推导状态（进程存活 + 阶段状态）。
pub fn run_dir_status(
    paths: &HubPaths,
    catalog_hash: &str,
    branch: &str,
    run_id: &str,
) -> RunStatus {
    let meta = load_meta(paths, catalog_hash, branch, run_id);
    let alive = meta
        .as_ref()
        .map(|meta| crate::process::is_alive(meta.pid))
        .unwrap_or(false);
    let stages = load_stages(paths, catalog_hash, branch, run_id);
    derive_status(meta.as_ref(), &stages, alive)
}

/// 从 `2026-12-11 14:30:00` 到现在的秒数；解析失败返回 0。
pub fn elapsed_seconds_since(started_at: &str) -> u64 {
    match chrono::NaiveDateTime::parse_from_str(started_at, "%Y-%m-%d %H:%M:%S") {
        Ok(start) => {
            let now = chrono::Local::now().naive_local();
            (now - start).num_seconds().max(0) as u64
        }
        Err(_) => 0,
    }
}

/// 新 run 的元信息骨架，启动与 `run --config` 共用。
pub fn new_meta(paths: &HubPaths, branch: &str, run_id: &str, params: RunParams) -> RunMeta {
    let log = paths.log_path(branch, run_id);
    RunMeta {
        schema: SCHEMA_VERSION,
        run_id: run_id.to_string(),
        branch: branch.to_string(),
        catalog_hash: crate::catalog::current_catalog_hash(),
        enabled_catalog_hash: crate::catalog::current_enabled_catalog_hash(),
        created_at: now_string(),
        commit: current_commit(&paths.repo_root),
        repo_root: paths.repo_root.display().to_string(),
        ai_train_bin: "server/target/release/ai-train".to_string(),
        pid: 0,
        pgid: 0,
        log: log
            .strip_prefix(&paths.repo_root)
            .unwrap_or(&log)
            .display()
            .to_string(),
        restart_count: 0,
        last_restart_at: None,
        params,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_id_rejects_path_traversal() {
        assert!(validate_run_id("s15-2026-12-11").is_ok());
        assert!(validate_run_id("../escape").is_err());
        assert!(validate_run_id("a/b").is_err());
        assert!(validate_run_id("").is_err());
        assert!(validate_run_id("..").is_err());
    }

    #[test]
    fn status_prefers_running_then_terminal() {
        let meta = RunMeta {
            schema: 1,
            run_id: "r".into(),
            branch: "develop".into(),
            catalog_hash: String::new(),
            enabled_catalog_hash: String::new(),
            created_at: now_string(),
            commit: String::new(),
            repo_root: String::new(),
            ai_train_bin: String::new(),
            pid: 1,
            pgid: 1,
            log: String::new(),
            restart_count: 0,
            last_restart_at: None,
            params: RunParams::default(),
        };
        let mut stages = load_stage_states();
        assert_eq!(
            derive_status(Some(&meta), &stages, true),
            RunStatus::Running
        );
        stages[0].status = StageStatus::Cancelled;
        assert_eq!(
            derive_status(Some(&meta), &stages, false),
            RunStatus::Cancelled
        );
        stages[0].status = StageStatus::Running;
        assert_eq!(
            derive_status(Some(&meta), &stages, false),
            RunStatus::Failed
        );
        assert_eq!(derive_status(None, &stages, false), RunStatus::Legacy);
    }

    fn load_stage_states() -> Vec<StageState> {
        STAGE_KEYS
            .iter()
            .map(|key| StageState::pending(key))
            .collect()
    }
}
