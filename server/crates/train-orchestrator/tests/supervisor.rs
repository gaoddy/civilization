//! 执行管理者测试：启动恢复、单实例锁与客户端自动拉起。

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use train_orchestrator::model::{
    RunParams, RunStatus, STAGE_KEYS, StageState, StageStatus, all_stages,
};
use train_orchestrator::run_dir::{
    HubPaths, current_branch, load_meta, load_stages, new_meta, now_string, save_meta, save_stage,
    summarize,
};
use train_orchestrator::supervisor::{self, DEFAULT_BIND};
use train_orchestrator::{Hub, client, orchestrator};

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

fn copy_executable(source: &str, target: &Path) {
    fs::create_dir_all(target.parent().expect("父目录")).expect("创建目录");
    fs::copy(source, target).expect("复制二进制");
    let mut permissions = fs::metadata(target).expect("读取权限").permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(target, permissions).expect("设置可执行权限");
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().expect("创建临时目录");
    let root = dir.path().to_path_buf();
    fs::create_dir_all(root.join("server/target/release")).expect("创建 server 目录");
    fs::create_dir_all(root.join("output/ai-venv/bin")).expect("创建 venv 目录");
    fs::write(root.join("output/ai-venv/bin/python"), b"").expect("写 python 占位");
    copy_executable(
        env!("CARGO_BIN_EXE_fake-ai-train"),
        &root.join("server/target/release/ai-train"),
    );
    copy_executable(
        env!("CARGO_BIN_EXE_train-orchestrator"),
        &root.join("server/target/release/train-orchestrator"),
    );
    let status = std::process::Command::new("git")
        .args(["init", "-b", "develop"])
        .current_dir(&root)
        .output()
        .expect("git init");
    assert!(status.status.success(), "git init 失败");
    Fixture { _dir: dir, root }
}

fn params() -> RunParams {
    params_with_stages(all_stages())
}

fn params_with_stages(stages: Vec<String>) -> RunParams {
    let mut value = serde_json::json!({
        "seed": 1,
        "games": 1,
        "demo_episodes": 2,
        "demo_shard_episodes": 1,
        "behavior_cloning_epochs": 1,
        "episodes": 1,
        "full_game_episodes": 1,
        "batch_episodes": 1,
        "recruit_eval_seeds": 1,
        "recruit_distribution": 1,
        "recruit_holdout_percent": 0,
        "recruit_snapshot_eval_seeds": 1,
        "recruit_combat_samples": 1,
        "seeds": 1,
        "anchors": ["heuristic"],
        "snapshot_eval_seeds": 1,
        "stages": stages,
    });
    serde_json::from_value(value.take()).expect("参数")
}

fn hub_for(root: &Path) -> Arc<Hub> {
    Arc::new(Hub::new(HubPaths::new(root), "test-token".to_string()))
}

fn hash() -> String {
    train_orchestrator::catalog::current_catalog_hash()
}

/// 构造一个「阶段运行中但进程已退出」的 run。
fn seed_interrupted_run(root: &Path, run_id: &str, with_progress: bool) -> String {
    let paths = HubPaths::new(root);
    let branch = current_branch(root).expect("读取分支");
    let catalog_hash = hash();
    let mut meta = new_meta(&paths, &branch, run_id, params());
    meta.pid = dead_pid();
    meta.pgid = meta.pid;
    save_meta(&paths, &meta);
    for key in STAGE_KEYS {
        let mut state = StageState::pending(key);
        if key == "board-pairs" {
            state.status = StageStatus::Running;
            state.attempt = 1;
            state.started_at = Some(now_string());
        }
        save_stage(&paths, &catalog_hash, &branch, run_id, &state).expect("写阶段");
    }
    if with_progress {
        let dir = paths
            .run_dir(&catalog_hash, &branch, run_id)
            .join("board-value");
        fs::create_dir_all(&dir).expect("创建进度目录");
        fs::write(dir.join("pairs-progress.json"), b"{}").expect("写进度");
    }
    branch
}

fn dead_pid() -> u32 {
    // 取一个确定已退出进程的 PID。
    let mut child = std::process::Command::new("true")
        .spawn()
        .expect("启动 true");
    let pid = child.id();
    let _ = child.wait();
    pid
}

async fn wait_status(root: &Path, branch: &str, run_id: &str, want: RunStatus) {
    for _ in 0..400 {
        let summary = summarize(&HubPaths::new(root), &hash(), branch, run_id, false);
        if summary.status == want {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let stages = load_stages(&HubPaths::new(root), &hash(), branch, run_id);
    panic!(
        "状态未到达 {want:?}：{:?}",
        stages
            .iter()
            .map(|stage| (stage.stage.clone(), stage.status, stage.note.clone()))
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn recover_continues_interrupted_stage_in_place() {
    let fixture = fixture();
    let branch = seed_interrupted_run(&fixture.root, "run-continue", true);
    let hub = hub_for(&fixture.root);
    let notes = orchestrator::recover(hub.clone()).await;
    assert!(
        notes.iter().any(|note| note.contains("run-continue")),
        "{notes:?}"
    );
    wait_status(&fixture.root, &branch, "run-continue", RunStatus::Completed).await;
    let stages = load_stages(
        &HubPaths::new(&fixture.root),
        &hash(),
        &branch,
        "run-continue",
    );
    assert!(stages.iter().all(|stage| stage.status.is_done()));
    let log = fs::read_to_string(HubPaths::new(&fixture.root).log_path(&branch, "run-continue"))
        .expect("读日志");
    assert!(log.contains("自动恢复"), "{log}");
    assert!(log.contains("阶段内续跑"), "{log}");
}

#[tokio::test]
async fn recover_falls_back_to_restart_without_progress() {
    let fixture = fixture();
    let branch = seed_interrupted_run(&fixture.root, "run-restart", false);
    let hub = hub_for(&fixture.root);
    let notes = orchestrator::recover(hub.clone()).await;
    assert!(
        notes.iter().any(|note| note.contains("重跑本阶段")),
        "{notes:?}"
    );
    wait_status(&fixture.root, &branch, "run-restart", RunStatus::Completed).await;
}

#[tokio::test]
async fn recover_skips_failed_and_cancelled_runs() {
    let fixture = fixture();
    let paths = HubPaths::new(&fixture.root);
    let branch = seed_interrupted_run(&fixture.root, "run-failed", false);
    let mut state = StageState::pending("board-pairs");
    state.status = StageStatus::Failed;
    state.note = Some("boom".to_string());
    save_stage(&paths, &hash(), &branch, "run-failed", &state).expect("写阶段");
    let notes = orchestrator::recover(hub_for(&fixture.root)).await;
    assert!(notes.is_empty(), "{notes:?}");
    let stages = load_stages(&paths, &hash(), &branch, "run-failed");
    assert_eq!(stages[0].status, StageStatus::Failed);
    let _ = load_meta(&paths, &hash(), &branch, "run-failed");
}

#[tokio::test]
async fn recover_skips_other_catalog_fingerprint() {
    let fixture = fixture();
    let paths = HubPaths::new(&fixture.root);
    let branch = seed_interrupted_run(&fixture.root, "run-old-hash", false);
    let mut meta = load_meta(&paths, &hash(), &branch, "run-old-hash").expect("meta");
    meta.catalog_hash = "stale-hash".to_string();
    let stale_dir = paths.run_dir("stale-hash", &branch, "run-old-hash");
    fs::create_dir_all(&stale_dir).expect("创建旧卡表目录");
    fs::write(
        stale_dir.join("run-meta.json"),
        serde_json::to_vec(&meta).expect("序列化"),
    )
    .expect("写旧卡表 meta");
    fs::remove_dir_all(paths.run_dir(&hash(), &branch, "run-old-hash")).expect("移除当前目录");
    let notes = orchestrator::recover(hub_for(&fixture.root)).await;
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn supervisor_lock_rejects_second_instance() {
    let fixture = fixture();
    let paths = HubPaths::new(&fixture.root);
    let first = supervisor::acquire_lock(&paths).expect("首次加锁");
    let second = supervisor::acquire_lock(&paths);
    assert!(second.is_err(), "第二次加锁应被拒绝");
    drop(first);
    // 同进程其它测试并发 fork/exec 子进程时会短暂继承已关闭的锁 fd（CLOEXEC 在 exec 才生效），
    // 给内核留出释放窗口后再断言可重新加锁。
    let mut last_error = None;
    for _ in 0..50 {
        match supervisor::acquire_lock(&paths) {
            Ok(file) => {
                last_error = None;
                drop(file);
                break;
            }
            Err(error) => {
                last_error = Some(error);
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
    assert!(last_error.is_none(), "释放后可再次加锁: {last_error:?}");
}

#[tokio::test]
async fn client_launches_supervisor_and_submits_run() {
    // SAFETY: 测试进程内只有本测试读写该环境变量。
    unsafe {
        std::env::set_var("SUPERVISOR_BIND", "127.0.0.1:0");
    }
    let fixture = fixture();
    let endpoint = client::ensure_running(&fixture.root)
        .await
        .expect("自动拉起执行管理者");
    assert_ne!(endpoint.bind, DEFAULT_BIND);
    assert_ne!(endpoint.port, 0);

    let again = client::ensure_running(&fixture.root)
        .await
        .expect("复用已有执行管理者");
    assert_eq!(again.pid, endpoint.pid);

    let body = serde_json::json!({
        "run_id": "client-run",
        "games": 1,
        "stages": ["board-pairs"],
    })
    .to_string();
    let response = client::request(
        &endpoint,
        "POST",
        "/api/runs",
        Some(body.as_bytes()),
        Some("application/json"),
    )
    .await
    .expect("提交 run");
    let response = response.check().expect("提交成功");
    assert_eq!(response.status, 201);

    for _ in 0..400 {
        let response = client::request(&endpoint, "GET", "/api/runs?branch=develop", None, None)
            .await
            .expect("查询 runs");
        let runs: Vec<serde_json::Value> = response.json().expect("解析 runs");
        if runs
            .iter()
            .any(|run| run["run_id"] == "client-run" && run["status"] == "completed")
        {
            // SAFETY: 停止测试拉起的执行管理者进程。
            unsafe {
                libc::kill(endpoint.pid as libc::pid_t, libc::SIGTERM);
            }
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    // SAFETY: 清理测试拉起的执行管理者进程。
    unsafe {
        libc::kill(endpoint.pid as libc::pid_t, libc::SIGTERM);
    }
    panic!("run 未在预期时间内完成");
}

#[tokio::test]
async fn supervisor_rejects_second_serve_on_same_repo() {
    let fixture = fixture();
    let _lock = supervisor::acquire_lock(&HubPaths::new(&fixture.root)).expect("持有锁");
    let error = supervisor::serve(
        fixture.root.clone(),
        "127.0.0.1:0".to_string(),
        Some("token".to_string()),
    )
    .await
    .expect_err("第二个执行管理者应被拒绝");
    assert!(error.contains("已有训练任务执行管理者"), "{error}");
}
