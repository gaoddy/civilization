//! 训练管理服务端集成测试：真实 `axum::Router`、真实子进程与可控 `ai-train` 替身。

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;
use train_orchestrator::model::{ResumeMode, RunParams, RunStatus, StageStatus};
use train_orchestrator::run_dir::{HubPaths, current_branch, load_stages, summarize};
use train_orchestrator::{Hub, orchestrator};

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
    let source = env!("CARGO_BIN_EXE_fake-ai-train");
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
        recruit_distribution: 1,
        recruit_holdout_percent: 0,
        recruit_snapshot_every: 0,
        recruit_eval_every: 0,
        recruit_snapshot_eval_seeds: 1,
        recruit_combat_samples: 1,
        recruit_reward_shape: train_orchestrator::model::RecruitRewardShape::Binary,
        recruit_hero_mode: train_orchestrator::model::RecruitHeroMode::Uniform,
        seeds: 1,
        anchors: vec!["heuristic".to_string()],
        seat_strategies: vec![],
        snapshot_eval_seeds: 1,
        ablate_features: false,
        resume_mode: ResumeMode::default(),
        reuse: Default::default(),
        shaping: vec![train_orchestrator::model::Shaping::default()],
        stages: Some(train_orchestrator::model::all_stages()),
        kl_coef: 0.0,
        build_guide: None,
    }
}

fn hash() -> String {
    train_orchestrator::catalog::current_catalog_hash()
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
    let summary = summarize(&hub.paths, &hash(), branch, run_id, false);
    panic!("等待超时：{:?}", summary.status);
}

async fn wait_status(hub: &Hub, branch: &str, run_id: &str, want: RunStatus) {
    for _ in 0..400 {
        if summarize(&hub.paths, &hash(), branch, run_id, false).status == want {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let stages = load_stages(&hub.paths, &hash(), branch, run_id);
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
    let stages = load_stages(&hub.paths, &hash(), &branch, "run-1");
    assert!(stages.iter().all(|stage| stage.status.is_done()));
    assert!(
        fixture
            .root
            .join("ai-runs")
            .join(hash())
            .join("develop/run-1/report.md")
            .is_file(),
        "报告应生成"
    );
    assert!(
        fixture
            .root
            .join("ai-runs")
            .join(hash())
            .join("develop/run-1/full-game/train-games.jsonl")
            .is_file()
    );
    assert!(
        fixture
            .root
            .join("ai-runs")
            .join(hash())
            .join("develop/run-1/full-game/eval-games.jsonl")
            .is_file()
    );
}

/// 只勾选无依赖的阶段：其余阶段跳过且不产生产物，run 正常完成。
#[tokio::test]
async fn stage_selection_skips_unselected_stages() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let branch = current_branch(&fixture.root).expect("读取分支");
    let mut selected = params();
    selected.stages = Some(
        ["board-pairs", "teacher-demos", "report"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    );
    orchestrator::start(hub.clone(), Some("subset".to_string()), selected)
        .await
        .expect("启动子集 run");
    wait_status(&hub, &branch, "subset", RunStatus::Completed).await;
    let stages = load_stages(&hub.paths, &hash(), &branch, "subset");
    for (key, want) in [
        ("board-pairs", StageStatus::Done),
        ("teacher-demos", StageStatus::Done),
        ("report", StageStatus::Done),
        ("board-value", StageStatus::Skipped),
        ("behavior-cloning", StageStatus::Skipped),
        ("bc-gate", StageStatus::Skipped),
        ("recruit", StageStatus::Skipped),
        ("full-game", StageStatus::Skipped),
        ("snapshot-eval", StageStatus::Skipped),
        ("eval", StageStatus::Skipped),
    ] {
        let stage = stages.iter().find(|stage| stage.stage == key).unwrap();
        assert_eq!(stage.status, want, "{key}");
        if want == StageStatus::Skipped {
            assert_eq!(stage.note.as_deref(), Some("未选择执行"), "{key}");
        }
    }
    let run = fixture
        .root
        .join("ai-runs")
        .join(hash())
        .join("develop/subset");
    assert!(!run.join("board-value/deploy.safetensors").exists());
}

/// 勾选阶段缺少上游产物且未复用：启动前拒绝，不创建 run 目录。
#[tokio::test]
async fn stage_selection_rejects_missing_input() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let mut selected = params();
    selected.stages = Some(
        train_orchestrator::model::all_stages()
            .into_iter()
            .filter(|key| key != "recruit")
            .collect(),
    );
    let error = orchestrator::start(hub.clone(), Some("missing".to_string()), selected)
        .await
        .expect_err("缺少单座位构筑必须拒绝");
    assert_eq!(error.code(), "invalid_params");
    assert!(error.message().contains("单座位构筑"), "{error}");
    assert!(
        !fixture
            .root
            .join("ai-runs")
            .join(hash())
            .join("develop/missing")
            .exists()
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
        load_stages(&hub.paths, &hash(), &branch, "slow-run")
            .first()
            .map(|stage| stage.status == StageStatus::Running)
            .unwrap_or(false)
    })
    .await;
    let summary = orchestrator::stop(&hub, "slow-run").await.expect("停止");
    assert_eq!(summary.status, RunStatus::Cancelled);
    let meta: train_orchestrator::model::RunMeta = train_orchestrator::run_dir::read_json(
        &hub.paths
            .run_dir(&hash(), &branch, "slow-run")
            .join("run-meta.json"),
    )
    .expect("读取 run-meta");
    assert!(!train_orchestrator::process::is_alive(meta.pid));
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
            .join("ai-runs")
            .join(hash())
            .join("develop/run-2/board-value/pairs.jsonl"),
    )
    .and_then(|meta| meta.modified())
    .expect("读取时间戳");
    fs::remove_file(
        fixture
            .root
            .join("ai-runs")
            .join(hash())
            .join("develop/run-2/board-value/deploy.safetensors"),
    )
    .expect("删除中间产物");

    let (_, started, _) = orchestrator::resume(hub.clone(), "run-2", None)
        .await
        .expect("续跑");
    assert!(started);
    wait_status(&hub, &branch, "run-2", RunStatus::Completed).await;
    let stages = load_stages(&hub.paths, &hash(), &branch, "run-2");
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
                .join("ai-runs")
                .join(hash())
                .join("develop/run-2/board-value/pairs.jsonl"),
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
    let router = train_orchestrator::api::router(hub.clone());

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

/// 复用阶段产物：复用阶段跳过且下游读旧 run 路径，续跑保持跳过。
#[tokio::test]
async fn reuse_skips_source_stages_and_keeps_them_on_resume() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let branch = current_branch(&fixture.root).expect("读取分支");
    orchestrator::start(hub.clone(), Some("source".to_string()), params())
        .await
        .expect("启动来源 run");
    wait_status(&hub, &branch, "source", RunStatus::Completed).await;

    let source = fixture
        .root
        .join("ai-runs")
        .join(hash())
        .join("develop/source");
    let mut reused = params();
    reused.reuse.board_pairs = Some(source.display().to_string());
    reused.reuse.board_value = Some(source.display().to_string());
    reused.reuse.teacher_demos = Some(source.display().to_string());
    reused.reuse.behavior_cloning = Some(source.display().to_string());
    reused.reuse.recruit = Some(source.display().to_string());
    reused.stages = Some(
        ["bc-gate", "full-game", "snapshot-eval", "eval", "report"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    );

    orchestrator::start(hub.clone(), Some("reuse-run".to_string()), reused)
        .await
        .expect("启动复用 run");
    wait_status(&hub, &branch, "reuse-run", RunStatus::Completed).await;

    let stages = load_stages(&hub.paths, &hash(), &branch, "reuse-run");
    for key in [
        "board-pairs",
        "board-value",
        "teacher-demos",
        "behavior-cloning",
        "recruit",
    ] {
        let stage = stages
            .iter()
            .find(|stage| stage.stage == key)
            .expect("复用阶段存在");
        assert_eq!(stage.status, StageStatus::Skipped, "{key} 应跳过");
        assert!(
            stage
                .note
                .as_deref()
                .unwrap_or_default()
                .contains("复用已有产物"),
            "{key} 备注应写明复用：{:?}",
            stage.note
        );
    }
    assert_eq!(
        stages
            .iter()
            .find(|stage| stage.stage == "full-game")
            .expect("完整对局阶段")
            .status,
        StageStatus::Done
    );
    assert!(
        fixture
            .root
            .join("ai-runs")
            .join(hash())
            .join("develop/reuse-run/report.md")
            .is_file()
    );

    // 续跑：复用阶段仍保持跳过。
    let (_, started, _) = orchestrator::resume(hub.clone(), "reuse-run", None)
        .await
        .expect("续跑");
    assert!(!started);
    let stages = load_stages(&hub.paths, &hash(), &branch, "reuse-run");
    for key in ["board-pairs", "board-value", "recruit"] {
        let stage = stages
            .iter()
            .find(|stage| stage.stage == key)
            .expect("复用阶段存在");
        assert_eq!(stage.status, StageStatus::Skipped, "{key} 续跑后仍跳过");
    }
}

/// 复用完整对局：只跑快照评选、评测与报告，训练指标与明细读旧 run。
#[tokio::test]
async fn reuse_full_game_runs_eval_and_report() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let branch = current_branch(&fixture.root).expect("读取分支");
    orchestrator::start(hub.clone(), Some("source".to_string()), params())
        .await
        .expect("启动来源 run");
    wait_status(&hub, &branch, "source", RunStatus::Completed).await;

    let source = fixture
        .root
        .join("ai-runs")
        .join(hash())
        .join("develop/source");
    fs::create_dir_all(source.join("full-game/snapshots/00001")).expect("创建快照目录");
    fs::write(
        source.join("full-game/snapshots/00001/deploy.safetensors"),
        b"snap",
    )
    .expect("写快照");

    let mut reused = params();
    reused.reuse.full_game = Some(source.display().to_string());
    reused.stages = Some(
        train_orchestrator::model::all_stages()
            .into_iter()
            .filter(|key| key != "full-game")
            .collect(),
    );
    orchestrator::start(hub.clone(), Some("reuse-fg".to_string()), reused)
        .await
        .expect("启动复用 run");
    wait_status(&hub, &branch, "reuse-fg", RunStatus::Completed).await;

    let stages = load_stages(&hub.paths, &hash(), &branch, "reuse-fg");
    let full_game = stages
        .iter()
        .find(|stage| stage.stage == "full-game")
        .expect("完整对局阶段");
    assert_eq!(full_game.status, StageStatus::Skipped);
    assert!(
        stages
            .iter()
            .find(|stage| stage.stage == "snapshot-eval")
            .expect("快照评选")
            .status
            == StageStatus::Done
    );
    assert!(
        stages
            .iter()
            .find(|stage| stage.stage == "eval")
            .expect("最终评测")
            .status
            == StageStatus::Done
    );
    assert!(
        fixture
            .root
            .join("ai-runs")
            .join(hash())
            .join("develop/reuse-fg/full-game/best/deploy.safetensors")
            .is_file()
    );
    assert!(
        fixture
            .root
            .join("ai-runs")
            .join(hash())
            .join("develop/reuse-fg/report.md")
            .is_file()
    );

    // 旧数据候选接口：当前卡表指纹下按阶段列出产物齐备的 run。
    let router = train_orchestrator::api::router(hub.clone());
    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/reuse-options")
                .header("authorization", "Bearer test-token")
                .body(Body::empty())
                .expect("请求"),
        )
        .await
        .expect("响应");
    assert_eq!(response.status(), StatusCode::OK);
    let body = response
        .into_body()
        .collect()
        .await
        .expect("读取体")
        .to_bytes();
    let value: serde_json::Value = serde_json::from_slice(&body).expect("解析 JSON");
    let stages = value["stages"].as_array().expect("stages 数组");
    assert_eq!(stages.len(), 6);
    assert!(
        stages.iter().all(|stage| stage["options"]
            .as_array()
            .is_some_and(|options| !options.is_empty())),
        "六个阶段都应有候选：{value}"
    );
    // 复用完整对局的新 run 只引用 source 的产物，候选里去重后只剩 source 一次。
    let full_game = stages
        .iter()
        .find(|stage| stage["stage"] == "full-game")
        .expect("完整对局阶段");
    let options = full_game["options"].as_array().expect("候选数组");
    assert!(
        options.iter().all(|option| option["path"]
            .as_str()
            .unwrap_or_default()
            .contains("source")),
        "完整对局候选只应指向 source 的产物：{value}"
    );
    assert_eq!(
        options
            .iter()
            .filter(|option| option["run_id"] == "source")
            .count(),
        1,
        "完整对局候选应只保留 source 一次：{value}"
    );
    let dates: Vec<&str> = options
        .iter()
        .filter_map(|option| option["created_at"].as_str())
        .collect();
    let mut sorted = dates.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(dates, sorted, "候选应按创建时间倒序：{value}");
}

/// 复用来源缺失产物时启动前直接拒绝。
#[tokio::test]
async fn reuse_missing_source_is_rejected_before_start() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let mut params = params();
    params.reuse.recruit = Some(fixture.root.join("not-exist").display().to_string());
    params.stages = Some(
        train_orchestrator::model::all_stages()
            .into_iter()
            .filter(|key| key != "recruit")
            .collect(),
    );
    let error = orchestrator::start(hub, Some("bad-reuse".to_string()), params)
        .await
        .expect_err("缺失复用来源应报错");
    assert_eq!(error.code(), "invalid_params");
    assert!(error.message().contains("复用来源无效"), "{error}");
}

#[tokio::test]
async fn reuse_other_catalog_fingerprint_is_rejected_before_start() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let old = fixture.root.join("ai-runs/0000000000000000/develop/source");
    fs::create_dir_all(old.join("full-game")).expect("创建旧卡表目录");
    fs::write(old.join("full-game/deploy.safetensors"), b"ok").expect("写权重");
    fs::write(old.join("full-game/manifest.json"), b"{}").expect("写清单");
    let mut params = params();
    params.reuse.full_game = Some(old.display().to_string());
    params.stages = Some(
        train_orchestrator::model::all_stages()
            .into_iter()
            .filter(|key| key != "full-game")
            .collect(),
    );
    let error = orchestrator::start(hub, Some("bad-catalog".to_string()), params)
        .await
        .expect_err("不同卡表指纹的复用来源应报错");
    assert_eq!(error.code(), "invalid_params");
    assert!(error.message().contains("卡表指纹"), "{error}");
}

fn delete_request(run_id: &str) -> Request<Body> {
    Request::builder()
        .uri(format!("/api/runs/{run_id}"))
        .method("DELETE")
        .header("authorization", "Bearer test-token")
        .header("content-type", "application/json")
        .body(Body::from("{}"))
        .expect("请求")
}

/// 删除 run：被复用时拒绝；删掉引用方后来源可删，目录与日志一并移除。
#[tokio::test]
async fn delete_rejects_reused_source_and_removes_run_and_log() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let router = train_orchestrator::api::router(hub.clone());
    let branch = current_branch(&fixture.root).expect("读取分支");
    orchestrator::start(hub.clone(), Some("source".to_string()), params())
        .await
        .expect("启动来源 run");
    wait_status(&hub, &branch, "source", RunStatus::Completed).await;

    let source = hub.paths.run_dir(&hash(), &branch, "source");
    let mut reused = params();
    reused.reuse.board_pairs = Some(source.display().to_string());
    reused.reuse.board_value = Some(source.display().to_string());
    reused.reuse.teacher_demos = Some(source.display().to_string());
    reused.reuse.behavior_cloning = Some(source.display().to_string());
    reused.reuse.recruit = Some(source.display().to_string());
    reused.stages = Some(
        ["bc-gate", "full-game", "snapshot-eval", "eval", "report"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    );
    orchestrator::start(hub.clone(), Some("reuse-run".to_string()), reused)
        .await
        .expect("启动复用 run");
    wait_status(&hub, &branch, "reuse-run", RunStatus::Completed).await;

    let response = router
        .clone()
        .oneshot(delete_request("source"))
        .await
        .expect("响应");
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = response
        .into_body()
        .collect()
        .await
        .expect("读取体")
        .to_bytes();
    let text = String::from_utf8_lossy(&body);
    assert!(
        text.contains("\"conflict\"") && text.contains("reuse-run"),
        "{text}"
    );
    assert!(source.is_dir(), "被复用的来源不应删除");

    let reuse_dir = hub.paths.run_dir(&hash(), &branch, "reuse-run");
    let reuse_log = hub.paths.log_path(&branch, "reuse-run");
    assert!(reuse_log.is_file(), "复用 run 应有日志");
    let response = router
        .clone()
        .oneshot(delete_request("reuse-run"))
        .await
        .expect("响应");
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!reuse_dir.exists());
    assert!(!reuse_log.exists());

    let response = router
        .clone()
        .oneshot(delete_request("source"))
        .await
        .expect("响应");
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!source.exists());

    let response = router
        .oneshot(delete_request("source"))
        .await
        .expect("响应");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

/// 运行中的 run 不能删除；停止后可删。
#[tokio::test]
async fn delete_rejects_running_run() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let branch = current_branch(&fixture.root).expect("读取分支");
    orchestrator::start(hub.clone(), Some("slow-run".to_string()), params())
        .await
        .expect("启动");
    let error = orchestrator::delete(&hub, "slow-run").expect_err("启动中应拒绝");
    assert_eq!(error.code(), "already_running");
    wait_until(&hub, &branch, "slow-run", || {
        load_stages(&hub.paths, &hash(), &branch, "slow-run")
            .first()
            .map(|stage| stage.status == StageStatus::Running)
            .unwrap_or(false)
    })
    .await;
    let error = orchestrator::delete(&hub, "slow-run").expect_err("运行中应拒绝");
    assert_eq!(error.code(), "already_running");
    orchestrator::stop(&hub, "slow-run").await.expect("停止");
    orchestrator::delete(&hub, "slow-run").expect("停止后删除");
    assert!(!hub.paths.run_dir(&hash(), &branch, "slow-run").exists());
}
