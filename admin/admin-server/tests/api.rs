//! 训练管理服务端集成测试：真实 `axum::Router`、真实子进程与可控 `ai-train` 替身。

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use admin_server::model::{ResumeMode, RunParams, RunStatus, StageStatus};
use admin_server::run_dir::{HubPaths, current_branch, load_stages, summarize};
use admin_server::{Hub, orchestrator};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().expect("创建临时目录");
    let root = dir.path().to_path_buf();
    fs::create_dir_all(root.join("server/target/release")).expect("创建 server 目录");
    fs::create_dir_all(root.join("output/ai-venv/bin")).expect("创建 venv 目录");
    fs::write(root.join("output/ai-venv/bin/python"), b"").expect("写 python 占位");
    let source = env!("CARGO_BIN_EXE_admin-fake-train");
    let target = root.join("server/target/release/ai-train");
    fs::copy(source, &target).expect("复制替身二进制");
    let mut permissions = fs::metadata(&target).expect("读取权限").permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&target, permissions).expect("设置可执行权限");
    let status = std::process::Command::new("git")
        .args(["init", "-b", "develop"])
        .current_dir(&root)
        .output()
        .expect("git init");
    assert!(status.status.success(), "git init 失败");
    Fixture { _dir: dir, root }
}

fn params() -> RunParams {
    RunParams {
        seed: 1,
        games: 1,
        demo_episodes: 2,
        demo_shard_episodes: 1,
        behavior_cloning_epochs: 1,
        episodes: 1,
        full_game_episodes: 1,
        batch_episodes: 1,
        recruit_eval_seeds: 1,
        seeds: 1,
        anchors: vec!["heuristic".to_string()],
        snapshot_eval_seeds: 1,
        ablate_features: false,
        resume_mode: ResumeMode::default(),
    }
}

fn hub_for(fixture: &Fixture) -> Arc<Hub> {
    Arc::new(Hub::new(
        HubPaths::new(&fixture.root),
        "test-token".to_string(),
    ))
}

async fn wait_until(hub: &Hub, branch: &str, run_id: &str, predicate: impl Fn() -> bool) {
    for _ in 0..400 {
        if predicate() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let summary = summarize(&hub.paths, branch, run_id, false);
    panic!("等待超时：{:?}", summary.status);
}

async fn wait_status(hub: &Hub, branch: &str, run_id: &str, want: RunStatus) {
    for _ in 0..400 {
        if summarize(&hub.paths, branch, run_id, false).status == want {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let stages = load_stages(&hub.paths, branch, run_id);
    panic!(
        "状态未到达 {want:?}：{:?}",
        stages
            .iter()
            .map(|stage| (stage.stage.clone(), stage.status, stage.note.clone()))
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn chain_runs_to_completion() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let branch = current_branch(&fixture.root).expect("读取分支");
    orchestrator::start(hub.clone(), Some("run-1".to_string()), params())
        .await
        .expect("启动");
    wait_status(&hub, &branch, "run-1", RunStatus::Completed).await;
    let stages = load_stages(&hub.paths, &branch, "run-1");
    assert!(stages.iter().all(|stage| stage.status.is_done()));
    assert!(
        fixture
            .root
            .join("output/ai-runs/develop/run-1/report.md")
            .is_file(),
        "报告应生成"
    );
    assert!(
        fixture
            .root
            .join("output/ai-runs/develop/run-1/full-game/train-games.jsonl")
            .is_file()
    );
    assert!(
        fixture
            .root
            .join("output/ai-runs/develop/run-1/full-game/eval-games.jsonl")
            .is_file()
    );
}

#[tokio::test]
async fn stop_cancels_running_stage() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let branch = current_branch(&fixture.root).expect("读取分支");
    orchestrator::start(hub.clone(), Some("slow-run".to_string()), params())
        .await
        .expect("启动");
    wait_until(&hub, &branch, "slow-run", || {
        load_stages(&hub.paths, &branch, "slow-run")
            .first()
            .map(|stage| stage.status == StageStatus::Running)
            .unwrap_or(false)
    })
    .await;
    let summary = orchestrator::stop(&hub, "slow-run").await.expect("停止");
    assert_eq!(summary.status, RunStatus::Cancelled);
    let meta: admin_server::model::RunMeta = admin_server::run_dir::read_json(
        &hub.paths.run_dir(&branch, "slow-run").join("run-meta.json"),
    )
    .expect("读取 run-meta");
    assert!(!admin_server::process::is_alive(meta.pid));
}

#[tokio::test]
async fn resume_skips_completed_stages() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let branch = current_branch(&fixture.root).expect("读取分支");
    orchestrator::start(hub.clone(), Some("run-2".to_string()), params())
        .await
        .expect("启动");
    wait_status(&hub, &branch, "run-2", RunStatus::Completed).await;

    let pairs_before = fs::metadata(
        fixture
            .root
            .join("output/ai-runs/develop/run-2/board-value/pairs.jsonl"),
    )
    .and_then(|meta| meta.modified())
    .expect("读取时间戳");
    fs::remove_file(
        fixture
            .root
            .join("output/ai-runs/develop/run-2/board-value/deploy.safetensors"),
    )
    .expect("删除中间产物");

    let (_, started, _) = orchestrator::resume(hub.clone(), "run-2", None)
        .await
        .expect("续跑");
    assert!(started);
    wait_status(&hub, &branch, "run-2", RunStatus::Completed).await;
    let stages = load_stages(&hub.paths, &branch, "run-2");
    assert!(
        stages
            .iter()
            .find(|stage| stage.stage == "board-pairs")
            .expect("棋盘对阶段")
            .status
            .is_done()
    );
    // 已完成阶段的产物不重写：棋盘对阶段的 pairs.jsonl 时间戳保持不变。
    assert_eq!(
        pairs_before,
        fs::metadata(
            fixture
                .root
                .join("output/ai-runs/develop/run-2/board-value/pairs.jsonl"),
        )
        .and_then(|meta| meta.modified())
        .expect("重新读取时间戳")
    );

    let (_, started, _) = orchestrator::resume(hub.clone(), "run-2", None)
        .await
        .expect("再次续跑");
    assert!(!started, "全完成时不应启动进程");
}

#[tokio::test]
async fn api_requires_token_and_json_content_type() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let router = admin_server::api::router(hub.clone());

    let request = Request::builder()
        .uri("/api/health")
        .body(Body::empty())
        .expect("请求");
    let response = router.clone().oneshot(request).await.expect("响应");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let request = Request::builder()
        .uri("/api/health")
        .header("authorization", "Bearer test-token")
        .body(Body::empty())
        .expect("请求");
    let response = router.clone().oneshot(request).await.expect("响应");
    assert_eq!(response.status(), StatusCode::OK);
    let body = response
        .into_body()
        .collect()
        .await
        .expect("读取体")
        .to_bytes();
    assert!(String::from_utf8_lossy(&body).contains("\"ok\":true"));

    let request = Request::builder()
        .uri("/api/runs/run-none/stop")
        .method("POST")
        .header("authorization", "Bearer test-token")
        .body(Body::empty())
        .expect("请求");
    let response = router.clone().oneshot(request).await.expect("响应");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let request = Request::builder()
        .uri("/api/runs/run-none")
        .header("authorization", "Bearer test-token")
        .body(Body::empty())
        .expect("请求");
    let response = router.oneshot(request).await.expect("响应");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
