//! 训练管理服务端集成测试：真实 `axum::Router`、真实子进程与可控 `ai-train` 替身。

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;
use train_orchestrator::model::{
    BASE_STAGE_KEYS, BaseMeta, BaseSource, ResumeMode, RunParams, RunStatus, StageState,
    StageStatus,
};
use train_orchestrator::run_dir::{
    HubPaths, base_archives, load_meta, load_stages, meta_log_path, new_meta, save_base_meta,
    save_meta, save_stage, stage_fingerprint, summarize, validate_base_stage,
};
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
        eval_coarse_seeds: 1,
        eval_screen_seeds: 1,
        eval_top_k: 2,
        ablate_features: false,
        resume_mode: ResumeMode::default(),
        reuse: Default::default(),
        shaping: vec![train_orchestrator::model::Shaping::default()],
        stages: Some(train_orchestrator::model::all_stages()),
        kl_coef: 0.0,
        full_game_init: train_orchestrator::model::FullGameInit::Recruit,
        recruit_mix: 0.3,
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

async fn wait_until(hub: &Hub, run_id: &str, predicate: impl Fn() -> bool) {
    for _ in 0..400 {
        if predicate() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let summary = summarize(&hub.paths, &hash(), run_id, false);
    panic!("等待超时：{:?}", summary.status);
}

async fn wait_status(hub: &Hub, run_id: &str, want: RunStatus) {
    for _ in 0..400 {
        if summarize(&hub.paths, &hash(), run_id, false).status == want {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let stages = load_stages(&hub.paths, &hash(), run_id);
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
    orchestrator::start(hub.clone(), Some("run-1".to_string()), params())
        .await
        .expect("启动");
    wait_status(&hub, "run-1", RunStatus::Completed).await;
    let stages = load_stages(&hub.paths, &hash(), "run-1");
    assert!(stages.iter().all(|stage| stage.status.is_done()));
    assert!(
        fixture
            .root
            .join("train-data")
            .join(hash())
            .join("run-1/report.md")
            .is_file(),
        "报告应生成"
    );
    assert!(
        fixture
            .root
            .join("train-data")
            .join(hash())
            .join("run-1/full-game/train-games.jsonl")
            .is_file()
    );
    assert!(
        fixture
            .root
            .join("train-data")
            .join(hash())
            .join("run-1/full-game/eval-games.jsonl")
            .is_file()
    );
}

/// 把来源 run 的基座产物复制到 `base/` 并写 `base-meta.json`。
fn promote_base(fixture: &Fixture, source: &Path) -> HubPaths {
    let hash = hash();
    let paths = HubPaths::new(&fixture.root);
    let base = paths.base_dir(&hash);
    for rel in [
        "board-value/pairs.jsonl",
        "board-value/obs.bin",
        "board-value/board-value.json",
        "board-value/deploy.safetensors",
        "board-value/manifest.json",
        "demos-0.bin",
        "demos-1.bin",
        "behavior-cloning/behavior-cloning.json",
        "behavior-cloning/deploy.safetensors",
        "recruit/eval.json",
        "recruit/deploy.safetensors",
        "recruit/manifest.json",
    ] {
        let target = base.join(rel);
        fs::create_dir_all(target.parent().expect("父目录")).expect("创建基座目录");
        fs::copy(source.join(rel), &target).expect("复制基座产物");
    }
    let mut artifacts = BTreeMap::new();
    for stage in BASE_STAGE_KEYS {
        artifacts.insert(
            stage.to_string(),
            stage_fingerprint(&base, stage).expect("基座指纹"),
        );
    }
    let meta = BaseMeta::new(
        hash.clone(),
        "2026-12-24 10:00:00",
        BaseSource::Build,
        params(),
        artifacts,
    );
    save_base_meta(&paths, &hash, &meta).expect("写基座元信息");
    paths
}

/// 分支 run 隐式共享基座：未勾选的基座阶段从 `base/` 取，run-meta 不记基座引用。
#[tokio::test]
async fn branch_run_uses_implicit_base() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    orchestrator::start(hub.clone(), Some("source".to_string()), params())
        .await
        .expect("启动来源 run");
    wait_status(&hub, "source", RunStatus::Completed).await;
    let source = fixture.root.join("train-data").join(hash()).join("source");
    promote_base(&fixture, &source);

    let mut branch = params();
    branch.stages = Some(
        ["full-game", "eval"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    );
    orchestrator::start(hub.clone(), Some("branch".to_string()), branch)
        .await
        .expect("分支 run 应使用基座启动");
    wait_status(&hub, "branch", RunStatus::Completed).await;
    let stages = load_stages(&hub.paths, &hash(), "branch");
    for key in BASE_STAGE_KEYS {
        let stage = stages
            .iter()
            .find(|stage| stage.stage == key)
            .expect("基座阶段存在");
        assert_eq!(stage.status, StageStatus::Skipped, "{key} 应跳过");
    }
    for key in ["board-pairs", "board-value", "recruit"] {
        let stage = stages
            .iter()
            .find(|stage| stage.stage == key)
            .expect("基座阶段存在");
        assert!(
            stage
                .note
                .as_deref()
                .unwrap_or_default()
                .contains("复用已有产物"),
            "{key} 备注应写明复用基座：{:?}",
            stage.note
        );
    }
    let meta: serde_json::Value = serde_json::from_slice(
        &fs::read(hub.paths.run_dir(&hash(), "branch").join("run-meta.json"))
            .expect("读取 run-meta"),
    )
    .expect("解析 run-meta");
    assert!(
        meta.get("base_id").is_none(),
        "run-meta 不应写基座引用：{meta}"
    );
}

/// 缺少基座时分支 run 启动前拒绝，并提示先建基座。
#[tokio::test]
async fn branch_run_without_base_is_rejected() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let mut branch = params();
    branch.stages = Some(
        ["full-game", "eval"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    );
    let error = orchestrator::start(hub.clone(), Some("no-base".to_string()), branch)
        .await
        .expect_err("缺基座必须拒绝");
    assert_eq!(error.code(), "invalid_params");
    assert!(error.message().contains("基座"), "{error}");
    assert!(error.message().contains("base-build"), "{error}");
    assert!(
        !fixture
            .root
            .join("train-data")
            .join(hash())
            .join("no-base")
            .exists()
    );
}

/// 只勾选无依赖的阶段：其余阶段跳过且不产生产物，run 正常完成。
#[tokio::test]
async fn stage_selection_skips_unselected_stages() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let mut selected = params();
    selected.stages = Some(
        ["board-pairs", "teacher-demos"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    );
    orchestrator::start(hub.clone(), Some("subset".to_string()), selected)
        .await
        .expect("启动子集 run");
    wait_status(&hub, "subset", RunStatus::Completed).await;
    let stages = load_stages(&hub.paths, &hash(), "subset");
    for (key, want) in [
        ("board-pairs", StageStatus::Done),
        ("teacher-demos", StageStatus::Done),
        ("board-value", StageStatus::Skipped),
        ("behavior-cloning", StageStatus::Skipped),
        ("recruit", StageStatus::Skipped),
        ("full-game", StageStatus::Skipped),
        ("eval", StageStatus::Skipped),
    ] {
        let stage = stages.iter().find(|stage| stage.stage == key).unwrap();
        assert_eq!(stage.status, want, "{key}");
        if want == StageStatus::Skipped {
            assert_eq!(stage.note.as_deref(), Some("未选择执行"), "{key}");
        }
    }
    let run = fixture.root.join("train-data").join(hash()).join("subset");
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
            .filter(|key| key != "full-game")
            .collect(),
    );
    let error = orchestrator::start(hub.clone(), Some("missing".to_string()), selected)
        .await
        .expect_err("缺少完整对局必须拒绝");
    assert_eq!(error.code(), "invalid_params");
    assert!(error.message().contains("八人完整对局"), "{error}");
    assert!(
        !fixture
            .root
            .join("train-data")
            .join(hash())
            .join("missing")
            .exists()
    );
}

#[tokio::test]
async fn stop_cancels_running_stage() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    orchestrator::start(hub.clone(), Some("slow-run".to_string()), params())
        .await
        .expect("启动");
    wait_until(&hub, "slow-run", || {
        load_stages(&hub.paths, &hash(), "slow-run")
            .first()
            .map(|stage| stage.status == StageStatus::Running)
            .unwrap_or(false)
    })
    .await;
    let summary = orchestrator::stop(&hub, "slow-run").await.expect("停止");
    assert_eq!(summary.status, RunStatus::Cancelled);
    let meta: train_orchestrator::model::RunMeta = train_orchestrator::run_dir::read_json(
        &hub.paths.run_dir(&hash(), "slow-run").join("run-meta.json"),
    )
    .expect("读取 run-meta");
    assert!(!train_orchestrator::process::is_alive(meta.pid));
}

#[tokio::test]
async fn resume_skips_completed_stages() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    orchestrator::start(hub.clone(), Some("run-2".to_string()), params())
        .await
        .expect("启动");
    wait_status(&hub, "run-2", RunStatus::Completed).await;

    let pairs_before = fs::metadata(
        fixture
            .root
            .join("train-data")
            .join(hash())
            .join("run-2/board-value/pairs.jsonl"),
    )
    .and_then(|meta| meta.modified())
    .expect("读取时间戳");
    fs::remove_file(
        fixture
            .root
            .join("train-data")
            .join(hash())
            .join("run-2/board-value/deploy.safetensors"),
    )
    .expect("删除中间产物");

    let (_, started, _) = orchestrator::resume(hub.clone(), "run-2", None)
        .await
        .expect("续跑");
    assert!(started);
    wait_status(&hub, "run-2", RunStatus::Completed).await;
    let stages = load_stages(&hub.paths, &hash(), "run-2");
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
                .join("train-data")
                .join(hash())
                .join("run-2/board-value/pairs.jsonl"),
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
    orchestrator::start(hub.clone(), Some("source".to_string()), params())
        .await
        .expect("启动来源 run");
    wait_status(&hub, "source", RunStatus::Completed).await;

    let source = fixture.root.join("train-data").join(hash()).join("source");
    let mut reused = params();
    reused.reuse.board_pairs = Some(source.display().to_string());
    reused.reuse.board_value = Some(source.display().to_string());
    reused.reuse.teacher_demos = Some(source.display().to_string());
    reused.reuse.behavior_cloning = Some(source.display().to_string());
    reused.reuse.recruit = Some(source.display().to_string());
    reused.stages = Some(
        ["full-game", "eval"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    );

    orchestrator::start(hub.clone(), Some("reuse-run".to_string()), reused)
        .await
        .expect("启动复用 run");
    wait_status(&hub, "reuse-run", RunStatus::Completed).await;

    let stages = load_stages(&hub.paths, &hash(), "reuse-run");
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
            .join("train-data")
            .join(hash())
            .join("reuse-run/report.md")
            .is_file()
    );

    // 续跑：复用阶段仍保持跳过。
    let (_, started, _) = orchestrator::resume(hub.clone(), "reuse-run", None)
        .await
        .expect("续跑");
    assert!(!started);
    let stages = load_stages(&hub.paths, &hash(), "reuse-run");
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
    orchestrator::start(hub.clone(), Some("source".to_string()), params())
        .await
        .expect("启动来源 run");
    wait_status(&hub, "source", RunStatus::Completed).await;

    let source = fixture.root.join("train-data").join(hash()).join("source");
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
    wait_status(&hub, "reuse-fg", RunStatus::Completed).await;

    let stages = load_stages(&hub.paths, &hash(), "reuse-fg");
    let full_game = stages
        .iter()
        .find(|stage| stage.stage == "full-game")
        .expect("完整对局阶段");
    assert_eq!(full_game.status, StageStatus::Skipped);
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
            .join("train-data")
            .join(hash())
            .join("reuse-fg/full-game/best/deploy.safetensors")
            .is_file()
    );
    assert!(
        fixture
            .root
            .join("train-data")
            .join(hash())
            .join("reuse-fg/report.md")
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
    let old = fixture.root.join("train-data/0000000000000000/source");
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
    orchestrator::start(hub.clone(), Some("source".to_string()), params())
        .await
        .expect("启动来源 run");
    wait_status(&hub, "source", RunStatus::Completed).await;

    let source = hub.paths.run_dir(&hash(), "source");
    let mut reused = params();
    reused.reuse.board_pairs = Some(source.display().to_string());
    reused.reuse.board_value = Some(source.display().to_string());
    reused.reuse.teacher_demos = Some(source.display().to_string());
    reused.reuse.behavior_cloning = Some(source.display().to_string());
    reused.reuse.recruit = Some(source.display().to_string());
    reused.stages = Some(
        ["full-game", "eval"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    );
    orchestrator::start(hub.clone(), Some("reuse-run".to_string()), reused)
        .await
        .expect("启动复用 run");
    wait_status(&hub, "reuse-run", RunStatus::Completed).await;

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

    let reuse_dir = hub.paths.run_dir(&hash(), "reuse-run");
    let reuse_meta = load_meta(&hub.paths, &hash(), "reuse-run").expect("元信息");
    let reuse_log = meta_log_path(&hub.paths, &reuse_meta);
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
    orchestrator::start(hub.clone(), Some("slow-run".to_string()), params())
        .await
        .expect("启动");
    let error = orchestrator::delete(&hub, "slow-run").expect_err("启动中应拒绝");
    assert_eq!(error.code(), "already_running");
    wait_until(&hub, "slow-run", || {
        load_stages(&hub.paths, &hash(), "slow-run")
            .first()
            .map(|stage| stage.status == StageStatus::Running)
            .unwrap_or(false)
    })
    .await;
    let error = orchestrator::delete(&hub, "slow-run").expect_err("运行中应拒绝");
    assert_eq!(error.code(), "already_running");
    orchestrator::stop(&hub, "slow-run").await.expect("停止");
    orchestrator::delete(&hub, "slow-run").expect("停止后删除");
    assert!(!hub.paths.run_dir(&hash(), "slow-run").exists());
}

/// 删除基座归档：非法名 400、不存在 404、正常归档删除后从列表消失。
#[tokio::test]
async fn base_archive_delete_endpoint() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let router = train_orchestrator::api::router(hub.clone());
    orchestrator::base_build(hub.clone(), base_build_options())
        .await
        .expect("首次构建基座");
    orchestrator::base_build(hub.clone(), base_build_options())
        .await
        .expect("重建基座");
    let archives = base_archives(&hub.paths, &hash());
    assert_eq!(archives.len(), 1);
    let name = archives[0].clone();

    let request = || {
        Request::builder()
            .uri(format!("/api/base/archives/{name}"))
            .method("DELETE")
            .header("authorization", "Bearer test-token")
            .header("content-type", "application/json")
            .body(Body::from("{}"))
            .expect("请求")
    };
    let response = router.clone().oneshot(request()).await.expect("响应");
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!hub.paths.catalog_runs(&hash()).join(&name).exists());
    assert!(base_archives(&hub.paths, &hash()).is_empty());

    let response = router.clone().oneshot(request()).await.expect("响应");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    let request = Request::builder()
        .uri("/api/base/archives/not-an-archive")
        .method("DELETE")
        .header("authorization", "Bearer test-token")
        .header("content-type", "application/json")
        .body(Body::from("{}"))
        .expect("请求");
    let response = router.oneshot(request).await.expect("响应");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

fn base_build_options() -> train_orchestrator::orchestrator::BaseBuildOptions {
    train_orchestrator::orchestrator::BaseBuildOptions::default()
}

/// `base_build` 直接生成基座五阶段产物与 `base-meta.json`。
#[tokio::test]
async fn base_build_runs_all_base_stages() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let meta = orchestrator::base_build(hub.clone(), base_build_options())
        .await
        .expect("构建基座");
    assert_eq!(meta.catalog_hash, hash());
    assert_eq!(meta.source, BaseSource::Build);
    assert_eq!(meta.artifacts.len(), BASE_STAGE_KEYS.len());
    let base = hub.paths.base_dir(&hash());
    assert!(base.join("base-meta.json").is_file());
    for (key, value) in &meta.artifacts {
        assert!(!value.is_empty(), "{key}");
        assert!(base.join("stages").join(format!("{key}.json")).is_file());
        validate_base_stage(&hub.paths, &hash(), key).expect("指纹一致");
    }
    let gate: serde_json::Value = serde_json::from_slice(
        &fs::read(base.join("stages/behavior-cloning.json")).expect("读取门槛状态"),
    )
    .expect("解析门槛状态");
    assert_eq!(gate["gate"], "behavior-cloning");
}

/// `base-build --from-run` 硬链接基座产物；非默认参数来源需显式确认。
#[tokio::test]
async fn base_build_from_run_links_and_requires_confirm() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    orchestrator::start(hub.clone(), Some("source".to_string()), params())
        .await
        .expect("启动来源 run");
    wait_status(&hub, "source", RunStatus::Completed).await;

    let options = train_orchestrator::orchestrator::BaseBuildOptions {
        from_run: Some("source".to_string()),
        ..Default::default()
    };
    let error = orchestrator::base_build(hub.clone(), options.clone())
        .await
        .expect_err("非默认参数需要确认");
    assert_eq!(error.code(), "invalid_params");
    assert!(error.message().contains("确认"), "{error}");

    let confirmed = train_orchestrator::orchestrator::BaseBuildOptions {
        confirm: true,
        ..options
    };
    let meta = orchestrator::base_build(hub.clone(), confirmed)
        .await
        .expect("提升基座");
    assert_eq!(
        meta.source,
        BaseSource::FromRun {
            run_id: "source".to_string()
        }
    );
    let source = hub.paths.run_dir(&hash(), "source");
    let base = hub.paths.base_dir(&hash());
    use std::os::unix::fs::MetadataExt;
    let from_ino = fs::metadata(source.join("recruit/deploy.safetensors"))
        .expect("来源权重")
        .ino();
    let to_ino = fs::metadata(base.join("recruit/deploy.safetensors"))
        .expect("基座权重")
        .ino();
    assert_eq!(from_ino, to_ino, "基座产物应硬链接到来源 run");
    for key in BASE_STAGE_KEYS {
        validate_base_stage(&hub.paths, &hash(), key).expect("指纹一致");
    }
}

/// 重建基座前旧 `base/` 归档为 `base.old-*`；`--no-archive` 不归档；
/// 存在未完成 run 时拒绝重建。
#[tokio::test]
async fn base_rebuild_archives_and_rejects_unfinished_runs() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    orchestrator::base_build(hub.clone(), base_build_options())
        .await
        .expect("首次构建基座");

    // 造一条未完成的 run，阻止重建。
    let pending_id = "pending-run";
    let meta = new_meta(&hub.paths, pending_id, RunParams::default());
    let run_dir = hub.paths.run_dir(&hash(), pending_id);
    fs::create_dir_all(run_dir.join("stages")).expect("创建 run 目录");
    save_meta(&hub.paths, &meta);
    save_stage(
        &hub.paths,
        &hash(),
        pending_id,
        &StageState::pending("board-pairs"),
    )
    .expect("写入待执行阶段");
    let error = orchestrator::base_build(hub.clone(), base_build_options())
        .await
        .expect_err("未完成 run 应拒绝重建");
    assert!(error.message().contains("未完成 run"), "{error}");
    fs::remove_dir_all(&run_dir).expect("清理未完成 run");

    orchestrator::base_build(hub.clone(), base_build_options())
        .await
        .expect("重建基座");
    let archives = base_archives(&hub.paths, &hash());
    assert_eq!(archives.len(), 1, "旧基座应归档");
    assert!(archives[0].starts_with("base.old-"));

    let no_archive = train_orchestrator::orchestrator::BaseBuildOptions {
        no_archive: true,
        ..Default::default()
    };
    orchestrator::base_build(hub.clone(), no_archive)
        .await
        .expect("跳过归档重建");
    assert_eq!(
        base_archives(&hub.paths, &hash()).len(),
        1,
        "no-archive 不应新增归档"
    );
}

/// 基座 HTTP 接口：状态查询与后台构建。
#[tokio::test]
async fn base_api_status_and_background_build() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    let router = train_orchestrator::api::router(hub.clone());
    let request = Request::builder()
        .uri("/api/base")
        .header("authorization", "Bearer test-token")
        .body(Body::empty())
        .expect("请求");
    let response = router.clone().oneshot(request).await.expect("响应");
    let body = response
        .into_body()
        .collect()
        .await
        .expect("读取体")
        .to_bytes();
    let value: serde_json::Value = serde_json::from_slice(&body).expect("解析");
    assert_eq!(value["exists"], false);
    assert_eq!(value["building"], false);

    let request = Request::builder()
        .uri("/api/base/build")
        .method("POST")
        .header("authorization", "Bearer test-token")
        .header("content-type", "application/json")
        .body(Body::from("{}"))
        .expect("请求");
    let response = router.clone().oneshot(request).await.expect("响应");
    assert_eq!(response.status(), StatusCode::ACCEPTED);

    for _ in 0..400 {
        let request = Request::builder()
            .uri("/api/base")
            .header("authorization", "Bearer test-token")
            .body(Body::empty())
            .expect("请求");
        let response = router.clone().oneshot(request).await.expect("响应");
        let body = response
            .into_body()
            .collect()
            .await
            .expect("读取体")
            .to_bytes();
        let value: serde_json::Value = serde_json::from_slice(&body).expect("解析");
        if value["exists"] == true && value["building"] == false {
            assert_eq!(value["valid"], true);
            assert_eq!(value["meta"]["catalog_hash"], hash());
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("等待基座构建超时");
}

/// 等待实验组记录进入 `completed` 终态。
async fn wait_experiment(hub: &Hub, group_id: &str) -> train_orchestrator::model::ExperimentGroup {
    for _ in 0..400 {
        if let Ok(group) = orchestrator::load_experiment(&hub.paths, group_id)
            && group.status.as_deref() == Some("completed")
        {
            return group;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let group = orchestrator::load_experiment(&hub.paths, group_id).ok();
    panic!("等待实验组超时：{group:?}");
}

fn experiment_config(
    group_id: &str,
    arms: serde_json::Value,
) -> train_orchestrator::model::ExperimentConfig {
    serde_json::from_value(serde_json::json!({
        "group_id": group_id,
        "common": {
            "seed": 1,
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
            "eval_coarse_seeds": 1,
            "eval_screen_seeds": 1,
            "eval_top_k": 1,
            "kl_coef": 0.0,
            "shaping": ["enhanced", "rule"]
        },
        "arms": arms
    }))
    .expect("实验组配置")
}

/// fan-out 组：全臂校验后串行执行，写 experiments/<group_id>.json 与成员 run-meta 反向关联。
#[tokio::test]
async fn experiment_fanout_runs_arms_serially_and_records_results() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    orchestrator::base_build(hub.clone(), base_build_options())
        .await
        .expect("构建基座");
    let config = experiment_config(
        "exp-test",
        serde_json::json!([
            {"label": "baseline", "overrides": {}},
            {"label": "rule-only", "overrides": {"shaping": ["rule"]}}
        ]),
    );
    let group = orchestrator::start_experiment(&hub, config).expect("启动实验组");
    assert_eq!(group.group_id, "exp-test");
    assert_eq!(group.arms.len(), 2);
    assert_eq!(group.arms[0].run_id, "exp-test-a1-baseline");
    assert_eq!(group.arms[1].run_id, "exp-test-a2-rule-only");
    assert_eq!(group.status.as_deref(), Some("running"));
    assert!(!group.base_fingerprint.is_empty());

    let group = wait_experiment(&hub, "exp-test").await;
    assert_eq!(group.eval["seeds"], 1);
    assert_eq!(group.eval["anchors"], serde_json::json!(["heuristic"]));
    assert_eq!(group.eval["decode"], "greedy");
    assert_eq!(
        group.common["stages"],
        serde_json::json!(["full-game", "eval"])
    );
    for arm in &group.arms {
        assert_eq!(arm.status, "completed", "{}", arm.label);
        assert_eq!(arm.advantage, Some(0.0));
        assert_eq!(arm.ci, Some(0.0));
        assert_eq!(arm.mean_placement, Some(1.5));
        assert!(
            arm.best_snapshot
                .as_deref()
                .is_some_and(|path| path.ends_with("deploy.safetensors")),
            "{:?}",
            arm.best_snapshot
        );
        let meta = load_meta(&hub.paths, &hash(), &arm.run_id).expect("成员 run meta");
        assert_eq!(meta.experiment_group.as_deref(), Some("exp-test"));
        let eval: serde_json::Value = serde_json::from_slice(
            &fs::read(
                hub.paths
                    .run_dir(&hash(), &arm.run_id)
                    .join("full-game/eval.json"),
            )
            .expect("读取最终评测"),
        )
        .expect("解析最终评测");
        assert!(eval["tiers"]["coarse"].is_object());
        assert!(eval["tiers"]["screen"].is_object());
    }
    assert_eq!(
        group.arms[1].overrides["shaping"],
        serde_json::json!(["rule"])
    );
    assert!(
        hub.paths
            .catalog_runs(&hash())
            .join("experiments/exp-test.json")
            .is_file()
    );
}

/// 任一臂参数无效时整体拒绝，不创建实验组与任何成员 run。
#[tokio::test]
async fn experiment_rejects_whole_group_when_any_arm_invalid() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    orchestrator::base_build(hub.clone(), base_build_options())
        .await
        .expect("构建基座");
    let config = experiment_config(
        "exp-bad",
        serde_json::json!([
            {"label": "ok", "overrides": {}},
            {"label": "typo", "overrides": {"not_a_param": 1}}
        ]),
    );
    let error = orchestrator::start_experiment(&hub, config).expect_err("未知参数应拒绝");
    assert_eq!(error.code(), "invalid_params");
    assert!(error.message().contains("typo"), "{error}");
    assert!(
        !hub.paths
            .catalog_runs(&hash())
            .join("experiments/exp-bad.json")
            .exists()
    );
    assert!(!hub.paths.run_dir(&hash(), "exp-bad-a1-ok").exists());

    let config = experiment_config(
        "exp-bad-shaping",
        serde_json::json!([
            {"label": "ok", "overrides": {}},
            {"label": "empty-shaping", "overrides": {"shaping": []}}
        ]),
    );
    let error = orchestrator::start_experiment(&hub, config).expect_err("空势函数应拒绝");
    assert_eq!(error.code(), "invalid_params");
    assert!(error.message().contains("势函数"), "{error}");
}

/// 单臂失败不阻塞后续臂；组结束后可只重跑失败臂。
#[tokio::test]
async fn experiment_retry_reruns_failed_arms_only() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    orchestrator::base_build(hub.clone(), base_build_options())
        .await
        .expect("构建基座");
    let missing_guide = fixture.root.join("missing-guide.json");
    let config = experiment_config(
        "exp-retry",
        serde_json::json!([
            {"label": "good", "overrides": {}},
            {
                "label": "needs-guide",
                "overrides": {
                    "shaping": ["guide"],
                    "build_guide": missing_guide.display().to_string()
                }
            },
            {"label": "after-failed", "overrides": {"shaping": ["rule"]}}
        ]),
    );
    orchestrator::start_experiment(&hub, config).expect("启动实验组");
    let group = wait_experiment(&hub, "exp-retry").await;
    assert_eq!(group.arms[0].status, "completed");
    assert_eq!(group.arms[1].status, "failed");
    assert!(
        group.arms[1]
            .error
            .as_deref()
            .is_some_and(|error| error.contains("构筑指引")),
        "{:?}",
        group.arms[1].error
    );
    assert_eq!(group.arms[2].status, "completed", "单臂失败不应阻塞后续臂");

    // 补上构筑指引后只重跑失败臂。
    fs::write(&missing_guide, b"{}").expect("写构筑指引");
    let started = orchestrator::retry_experiment(&hub, "exp-retry").expect("重跑失败臂");
    assert_eq!(started.status.as_deref(), Some("running"));
    assert_eq!(started.arms[1].status, "pending");
    assert_eq!(started.arms[0].status, "completed");
    let group = wait_experiment(&hub, "exp-retry").await;
    assert_eq!(group.arms[1].status, "completed");
    assert_eq!(group.arms[1].advantage, Some(0.0));
    assert_eq!(group.arms[0].status, "completed");
    assert_eq!(group.arms[2].status, "completed");
}

/// R4 变体臂：跳过 recruit，从行为克隆基座权重起跑。
#[tokio::test]
async fn branch_run_can_init_full_game_from_behavior_cloning() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    orchestrator::base_build(hub.clone(), base_build_options())
        .await
        .expect("构建基座");
    let mut branch = params();
    branch.stages = Some(
        ["full-game", "eval"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    );
    branch.full_game_init = train_orchestrator::model::FullGameInit::BehaviorCloning;
    branch.kl_coef = 0.0;
    orchestrator::start(hub.clone(), Some("r4-variant".to_string()), branch)
        .await
        .expect("启动 R4 变体");
    wait_status(&hub, "r4-variant", RunStatus::Completed).await;
    let stages = load_stages(&hub.paths, &hash(), "r4-variant");
    let recruit = stages
        .iter()
        .find(|stage| stage.stage == "recruit")
        .expect("单座位构筑阶段");
    assert_eq!(recruit.status, StageStatus::Skipped);
    assert!(
        hub.paths
            .run_dir(&hash(), "r4-variant")
            .join("full-game/eval.json")
            .is_file()
    );
}

/// R5 变体臂：跳过行为克隆，单座位构筑由棋盘估值初始化、kl_coef 归零。
#[tokio::test]
async fn branch_run_can_skip_behavior_cloning() {
    let fixture = fixture();
    let hub = hub_for(&fixture);
    orchestrator::base_build(hub.clone(), base_build_options())
        .await
        .expect("构建基座");
    let mut branch = params();
    branch.stages = Some(
        ["recruit", "full-game", "eval"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    );
    branch.kl_coef = 0.0;
    orchestrator::start(hub.clone(), Some("r5-variant".to_string()), branch)
        .await
        .expect("启动 R5 变体");
    wait_status(&hub, "r5-variant", RunStatus::Completed).await;
    let stages = load_stages(&hub.paths, &hash(), "r5-variant");
    let bc = stages
        .iter()
        .find(|stage| stage.stage == "behavior-cloning")
        .expect("行为克隆阶段");
    assert_eq!(bc.status, StageStatus::Skipped);
    assert!(
        !bc.note
            .as_deref()
            .unwrap_or_default()
            .contains("复用已有产物"),
        "R5 不应取基座行为克隆：{:?}",
        bc.note
    );
    assert!(
        hub.paths
            .run_dir(&hash(), "r5-variant")
            .join("recruit/eval.json")
            .is_file()
    );
    assert!(
        hub.paths
            .run_dir(&hash(), "r5-variant")
            .join("full-game/eval.json")
            .is_file()
    );
}
