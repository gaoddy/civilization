//! 训练 run 目录解析，以及阶段产物校验。
//!
//! 训练产物布局为 `train-data/<卡表指纹>/<run_id>/`，不含 git 分支层；
//! 所有路径都从 `repo_root` 显式派生；服务端不依赖当前工作目录，
//! 也不经由 make/shell 入口脚本。

use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{
    ArtifactCheck, BaseMeta, RESERVED_DIRS, RunMeta, RunParams, RunStatus, RunSummary,
    SCHEMA_VERSION, STAGE_KEYS, StageState, StageStatus,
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

    /// 训练产物根目录：仓库根下的 `train-data/`（整体加入 `.gitignore`）。
    pub fn runs_root(&self) -> PathBuf {
        self.repo_root.join("train-data")
    }

    pub fn catalog_runs(&self, catalog_hash: &str) -> PathBuf {
        self.runs_root().join(catalog_hash)
    }

    pub fn run_dir(&self, catalog_hash: &str, run_id: &str) -> PathBuf {
        self.catalog_runs(catalog_hash).join(run_id)
    }

    /// 本卡表指纹的共享基座目录。
    pub fn base_dir(&self, catalog_hash: &str) -> PathBuf {
        self.catalog_runs(catalog_hash).join("base")
    }

    pub fn base_meta_path(&self, catalog_hash: &str) -> PathBuf {
        self.base_dir(catalog_hash).join("base-meta.json")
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

/// 取仓库当前 git 分支；detached HEAD 时回退短提交号。只用于日志目录等仓库约定。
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

/// RUN_ID 只允许安全字符，同时是 run 目录名。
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
    if RESERVED_DIRS.contains(&run_id) {
        return Err(format!("RUN_ID 不能使用保留名：{run_id}"));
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
pub fn load_meta(paths: &HubPaths, catalog_hash: &str, run_id: &str) -> Option<RunMeta> {
    read_json(&paths.run_dir(catalog_hash, run_id).join("run-meta.json")).ok()
}

pub fn save_meta(paths: &HubPaths, meta: &RunMeta) {
    let path = paths
        .run_dir(&meta.catalog_hash, &meta.run_id)
        .join("run-meta.json");
    // 元信息写入失败意味着后续重启与监控都不可靠；调用方会把错误冒泡。
    let _ = write_json_atomic(&path, meta);
}

/// run 日志文件：`run-meta.json` 的 `log` 字段是相对仓库根的路径。
pub fn meta_log_path(paths: &HubPaths, meta: &RunMeta) -> PathBuf {
    paths.repo_root.join(&meta.log)
}

/// 旧 run 的日志与当前日志同目录，文件名为 `ai-all-<run_id>.log`。
pub fn legacy_log_for(log: &Path, run_id: &str) -> PathBuf {
    log.with_file_name(format!("ai-all-{run_id}.log"))
}

pub fn load_stage(paths: &HubPaths, catalog_hash: &str, run_id: &str, key: &str) -> StageState {
    let path = paths
        .run_dir(catalog_hash, run_id)
        .join("stages")
        .join(format!("{key}.json"));
    read_json(&path).unwrap_or_else(|_| StageState::pending(key))
}

pub fn load_stages(paths: &HubPaths, catalog_hash: &str, run_id: &str) -> Vec<StageState> {
    STAGE_KEYS
        .iter()
        .map(|key| load_stage(paths, catalog_hash, run_id, key))
        .collect()
}

pub fn save_stage(
    paths: &HubPaths,
    catalog_hash: &str,
    run_id: &str,
    state: &StageState,
) -> Result<(), String> {
    let path = paths
        .run_dir(catalog_hash, run_id)
        .join("stages")
        .join(format!("{}.json", state.stage));
    write_json_atomic(&path, state)
}

/// 判断该阶段产物是否齐全。
pub fn check_artifacts(
    paths: &HubPaths,
    catalog_hash: &str,
    run_id: &str,
    stage: &str,
) -> ArtifactCheck {
    let dir = paths.run_dir(catalog_hash, run_id);
    let meta = load_meta(paths, catalog_hash, run_id);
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

/// 列出某卡表指纹下的 run 目录。
pub fn list_run_ids(paths: &HubPaths, catalog_hash: &str) -> Vec<String> {
    let dir = paths.catalog_runs(catalog_hash);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !RESERVED_DIRS.contains(&name.as_str()))
        .collect();
    ids.sort();
    ids
}

/// 列出所有卡表指纹下的 run（卡表指纹，run_id）。
pub fn list_all_runs(paths: &HubPaths) -> Vec<(String, String)> {
    let mut runs = Vec::new();
    for catalog_hash in list_catalog_hashes(paths) {
        for run_id in list_run_ids(paths, &catalog_hash) {
            runs.push((catalog_hash.clone(), run_id));
        }
    }
    runs
}

/// 按 run_id 在所有卡表指纹中定位；当前卡表优先，保留名不算 run。
pub fn locate_run(paths: &HubPaths, run_id: &str) -> Option<String> {
    if RESERVED_DIRS.contains(&run_id) {
        return None;
    }
    list_catalog_hashes(paths)
        .into_iter()
        .find(|catalog_hash| paths.run_dir(catalog_hash, run_id).is_dir())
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
pub fn summarize(paths: &HubPaths, catalog_hash: &str, run_id: &str, alive: bool) -> RunSummary {
    let meta = load_meta(paths, catalog_hash, run_id);
    let stages = load_stages(paths, catalog_hash, run_id);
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
pub fn run_dir_status(paths: &HubPaths, catalog_hash: &str, run_id: &str) -> RunStatus {
    let meta = load_meta(paths, catalog_hash, run_id);
    let alive = meta
        .as_ref()
        .map(|meta| crate::process::is_alive(meta.pid))
        .unwrap_or(false);
    let stages = load_stages(paths, catalog_hash, run_id);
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
///
/// 日志目录沿用仓库约定 `output/logs/<当前分支>/`；取不到分支时回退 `local`。
pub fn new_meta(paths: &HubPaths, run_id: &str, params: RunParams) -> RunMeta {
    let branch = current_branch(&paths.repo_root).unwrap_or_else(|_| "local".to_string());
    let log = paths.log_path(&branch, run_id);
    RunMeta {
        schema: SCHEMA_VERSION,
        run_id: run_id.to_string(),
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

/// 某阶段产物在 `root` 下的文件清单（相对路径与大小）。
pub(crate) fn stage_product_files(
    root: &Path,
    stage: &str,
) -> Result<Vec<(String, Option<u64>)>, String> {
    let fixed: &[&str] = match stage {
        "board-pairs" => &["board-value/pairs.jsonl", "board-value/obs.bin"],
        "board-value" => &[
            "board-value/board-value.json",
            "board-value/deploy.safetensors",
            "board-value/manifest.json",
        ],
        "teacher-demos" => &[],
        "behavior-cloning" => &[
            "behavior-cloning/behavior-cloning.json",
            "behavior-cloning/deploy.safetensors",
        ],
        "recruit" => &[
            "recruit/eval.json",
            "recruit/deploy.safetensors",
            "recruit/manifest.json",
        ],
        other => return Err(format!("未知基座阶段：{other}")),
    };
    let mut names: Vec<String> = fixed.iter().map(|name| (*name).to_string()).collect();
    if stage == "teacher-demos"
        && let Ok(entries) = fs::read_dir(root)
    {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("demos-") && name.ends_with(".bin") {
                names.push(name);
            }
        }
    }
    names.sort();
    let files = names
        .into_iter()
        .map(|name| {
            let len = fs::metadata(root.join(&name))
                .ok()
                .filter(|meta| meta.is_file())
                .map(|meta| meta.len());
            (name, len)
        })
        .collect();
    Ok(files)
}

fn fnv_feed(hash: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(0x100_0000_01b3);
    }
}

/// 阶段产物指纹：排序后的相对路径与文件大小做 FNV-1a 64 位哈希。
///
/// 只读元数据，不读大文件内容；缺失的文件以 `missing` 标记参与哈希。
pub fn stage_fingerprint(root: &Path, stage: &str) -> Result<String, String> {
    let files = stage_product_files(root, stage)?;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for (name, len) in files {
        fnv_feed(&mut hash, name.as_bytes());
        fnv_feed(&mut hash, b"\0");
        match len {
            Some(len) => fnv_feed(&mut hash, len.to_string().as_bytes()),
            None => fnv_feed(&mut hash, b"missing"),
        }
        fnv_feed(&mut hash, b"\n");
    }
    Ok(format!("{hash:016x}"))
}

fn base_missing_message(catalog_hash: &str) -> String {
    format!(
        "卡表指纹 {catalog_hash} 还没有基座（缺少 base/base-meta.json）：请先运行 base-build 或 make base-build 构建基座"
    )
}

/// 读取基座元信息；缺失时给出先建基座的提示。
pub fn load_base_meta(paths: &HubPaths, catalog_hash: &str) -> Result<BaseMeta, String> {
    let path = paths.base_meta_path(catalog_hash);
    if !path.is_file() {
        return Err(base_missing_message(catalog_hash));
    }
    read_json(&path).map_err(|error| format!("读取基座元信息失败：{error}"))
}

pub fn save_base_meta(paths: &HubPaths, catalog_hash: &str, meta: &BaseMeta) -> Result<(), String> {
    write_json_atomic(&paths.base_meta_path(catalog_hash), meta)
}

/// 校验基座存在且卡表指纹一致。
pub fn validate_base(paths: &HubPaths, catalog_hash: &str) -> Result<BaseMeta, String> {
    let meta = load_base_meta(paths, catalog_hash)?;
    if meta.catalog_hash != catalog_hash {
        return Err(format!(
            "基座的卡表指纹 {} 与当前卡表 {catalog_hash} 不一致，请重新构建基座",
            meta.catalog_hash
        ));
    }
    Ok(meta)
}

/// 历史基座归档目录名（`base.old-<YYYYMMDD-HHMMSS>`），按名称排序。
pub fn base_archives(paths: &HubPaths, catalog_hash: &str) -> Vec<String> {
    let dir = paths.catalog_runs(catalog_hash);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with("base.old-"))
        .collect();
    names.sort();
    names
}

/// 校验某基座阶段产物与 `base-meta.json` 记录的指纹一致。
pub fn validate_base_stage(
    paths: &HubPaths,
    catalog_hash: &str,
    stage: &str,
) -> Result<(), String> {
    let meta = validate_base(paths, catalog_hash)?;
    let expected = meta.artifacts.get(stage).ok_or_else(|| {
        format!(
            "基座元信息缺少阶段「{}」的产物指纹",
            crate::model::stage_name(stage)
        )
    })?;
    let actual = stage_fingerprint(&paths.base_dir(catalog_hash), stage)?;
    if &actual != expected {
        return Err(format!(
            "基座阶段「{}」产物指纹不一致（记录 {expected}，实际 {actual}）：请重建基座",
            crate::model::stage_name(stage)
        ));
    }
    Ok(())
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
    fn reserved_names_are_not_runs() {
        for name in RESERVED_DIRS {
            let error = validate_run_id(name).expect_err("保留名不可用作 run_id");
            assert!(error.contains("保留名"), "{name}: {error}");
        }
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let hash = "0000000000000000";
        for name in RESERVED_DIRS {
            fs::create_dir_all(paths.catalog_runs(hash).join(name)).unwrap();
        }
        fs::create_dir_all(paths.run_dir(hash, "run-1")).unwrap();
        assert_eq!(list_run_ids(&paths, hash), vec!["run-1".to_string()]);
    }

    #[test]
    fn stage_fingerprint_tracks_file_sizes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("board-value")).unwrap();
        fs::write(root.join("board-value/pairs.jsonl"), b"abc").unwrap();
        fs::write(root.join("board-value/obs.bin"), b"x").unwrap();
        let before = stage_fingerprint(root, "board-pairs").unwrap();
        fs::write(root.join("board-value/obs.bin"), b"xy").unwrap();
        let after = stage_fingerprint(root, "board-pairs").unwrap();
        assert_ne!(before, after);
        assert!(stage_fingerprint(root, "unknown").is_err());
    }

    #[test]
    fn base_meta_roundtrip_and_validation() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let hash = "0000000000000000";
        let error = validate_base(&paths, hash).expect_err("缺基座应报错");
        assert!(error.contains("base-build"), "{error}");

        let base = paths.base_dir(hash);
        fs::create_dir_all(base.join("board-value")).unwrap();
        fs::write(base.join("board-value/pairs.jsonl"), b"abc").unwrap();
        fs::write(base.join("board-value/obs.bin"), b"x").unwrap();
        let mut artifacts = std::collections::BTreeMap::new();
        artifacts.insert(
            "board-pairs".to_string(),
            stage_fingerprint(&base, "board-pairs").unwrap(),
        );
        let meta = BaseMeta::new(
            hash,
            now_string(),
            crate::model::BaseSource::Build,
            RunParams::default(),
            artifacts,
        );
        save_base_meta(&paths, hash, &meta).unwrap();
        let loaded = validate_base(&paths, hash).unwrap();
        assert_eq!(loaded, meta);
        validate_base_stage(&paths, hash, "board-pairs").expect("指纹一致");
        fs::write(base.join("board-value/obs.bin"), b"changed").unwrap();
        let error = validate_base_stage(&paths, hash, "board-pairs").expect_err("指纹变化应报错");
        assert!(error.contains("指纹不一致"), "{error}");
    }

    #[test]
    fn status_prefers_running_then_terminal() {
        let meta = RunMeta {
            schema: 1,
            run_id: "r".into(),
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
