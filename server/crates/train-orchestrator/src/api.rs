//! 执行管理者 REST 接口（训练编排全部接口）。
//!
//! 所有请求校验 Bearer token；写操作另要求 `Content-Type: application/json`。
//! 错误响应固定为 `{"error": code, "message": ...}`。

use std::sync::Arc;

use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Hub;
use crate::error::HubError;
use crate::model::{
    BASE_STAGE_KEYS, ExperimentConfig, ExperimentGroup, GameDetail, GameSource, Page, ResumeMode,
    RunDetail, RunParams, RunSummary, StageState,
};
use crate::orchestrator::{self, BaseBuildOptions};
use crate::run_dir::{
    base_archives, current_branch, load_base_meta, load_meta, load_stages, locate_run, summarize,
    validate_base_stage,
};
use crate::stats::{self, NameMap};

/// 构造训练路由；认证中间件覆盖全部接口。
pub fn router(hub: Arc<Hub>) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/base", get(base_status))
        .route("/api/base/build", post(build_base))
        .route("/api/base/archives/{name}", delete(delete_base_archive))
        .route("/api/runs", get(list_runs).post(create_run))
        .route(
            "/api/experiments",
            get(experiments_list).post(experiment_create),
        )
        .route("/api/experiments/{id}", get(experiment_detail))
        .route("/api/experiments/{id}/retry", post(experiment_retry))
        .route("/api/reuse-options", get(reuse_options))
        .route("/api/runs/{id}", get(run_detail).delete(delete_run))
        .route(
            "/api/runs/{id}/report",
            get(run_report).post(regenerate_report),
        )
        .route("/api/runs/{id}/log", get(run_log))
        .route("/api/runs/{id}/games", get(run_games))
        .route("/api/runs/{id}/heroes", get(run_heroes))
        .route("/api/runs/{id}/champions", get(run_champions))
        .route("/api/runs/{id}/champion-stats", get(run_champion_stats))
        .route("/api/runs/{id}/card-stats", get(run_card_stats))
        .route("/api/runs/{id}/economy", get(run_economy))
        .route("/api/runs/{id}/stop", post(stop_run))
        .route("/api/runs/{id}/resume", post(resume_run))
        .with_state(hub.clone())
        .layer(middleware::from_fn_with_state(hub, authorize))
}

async fn authorize(
    State(hub): State<Arc<Hub>>,
    request: Request,
    next: Next,
) -> Result<Response, HubError> {
    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default();
    if token != hub.token {
        return Err(HubError::Unauthorized("访问令牌缺失或无效".to_string()));
    }
    Ok(next.run(request).await)
}

fn require_json(headers: &HeaderMap) -> Result<(), HubError> {
    let value = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if value.starts_with("application/json") {
        Ok(())
    } else {
        Err(HubError::InvalidParams(
            "写操作需要 Content-Type: application/json".to_string(),
        ))
    }
}

async fn health(State(hub): State<Arc<Hub>>) -> Json<Value> {
    Json(json!({
        "ok": true,
        "version": env!("CARGO_PKG_VERSION"),
        "repo_root": hub.paths.repo_root.display().to_string(),
        "branch": current_branch(&hub.paths.repo_root).unwrap_or_default(),
    }))
}

async fn list_runs(State(hub): State<Arc<Hub>>) -> Json<Vec<RunSummary>> {
    let runs = crate::run_dir::list_all_runs(&hub.paths)
        .into_iter()
        .map(|(catalog_hash, run_id)| {
            let alive = load_meta(&hub.paths, &catalog_hash, &run_id)
                .map(|meta| crate::process::is_alive(meta.pid))
                .unwrap_or(false);
            summarize(&hub.paths, &catalog_hash, &run_id, alive)
        })
        .collect();
    Json(runs)
}

/// `GET /api/experiments`：当前卡表指纹下的实验组列表。
async fn experiments_list(State(hub): State<Arc<Hub>>) -> Result<Json<Value>, HubError> {
    let items = orchestrator::list_experiments(&hub.paths)?;
    Ok(Json(json!({ "items": items })))
}

async fn experiment_detail(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
) -> Result<Json<ExperimentGroup>, HubError> {
    orchestrator::load_experiment(&hub.paths, &id).map(Json)
}

/// `POST /api/experiments`：全臂校验通过后后台按提交顺序串行执行，立即返回 202。
async fn experiment_create(
    State(hub): State<Arc<Hub>>,
    headers: HeaderMap,
    body: Json<Value>,
) -> Result<(StatusCode, Json<ExperimentGroup>), HubError> {
    require_json(&headers)?;
    let config: ExperimentConfig = serde_json::from_value(body.0)
        .map_err(|error| HubError::InvalidParams(format!("实验组配置无效：{error}")))?;
    let group = orchestrator::start_experiment(&hub, config)?;
    Ok((StatusCode::ACCEPTED, Json(group)))
}

/// `POST /api/experiments/{id}/retry`：单独重跑组内失败的臂。
async fn experiment_retry(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<(StatusCode, Json<ExperimentGroup>), HubError> {
    require_json(&headers)?;
    let group = orchestrator::retry_experiment(&hub, &id)?;
    Ok((StatusCode::ACCEPTED, Json(group)))
}

/// `GET /api/base`：本卡表指纹的基座状态、元信息与历史归档。
async fn base_status(State(hub): State<Arc<Hub>>) -> Json<Value> {
    let catalog_hash = crate::catalog::current_catalog_hash();
    let meta = load_base_meta(&hub.paths, &catalog_hash).ok();
    let exists = hub.paths.base_meta_path(&catalog_hash).is_file();
    let valid = exists.then(|| {
        BASE_STAGE_KEYS
            .iter()
            .all(|key| validate_base_stage(&hub.paths, &catalog_hash, key).is_ok())
    });
    Json(json!({
        "catalog_hash": catalog_hash,
        "exists": exists,
        "building": orchestrator::base_building(&hub),
        "valid": valid,
        "meta": meta,
        "archives": base_archives(&hub.paths, &catalog_hash),
    }))
}

/// `POST /api/base/build`：校验后后台构建基座，立即返回 202。
async fn build_base(
    State(hub): State<Arc<Hub>>,
    headers: HeaderMap,
    body: Json<Value>,
) -> Result<(StatusCode, Json<Value>), HubError> {
    require_json(&headers)?;
    let value = body.0;
    let from_run = match value.get("from_run") {
        None | Some(Value::Null) => None,
        Some(Value::String(run_id)) => Some(run_id.trim().to_string()),
        Some(_) => {
            return Err(HubError::InvalidParams("from_run 必须是字符串".to_string()));
        }
    };
    let options = BaseBuildOptions {
        from_run,
        no_archive: value
            .get("no_archive")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        confirm: value
            .get("confirm")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };
    orchestrator::start_base_build(&hub, options)?;
    Ok((StatusCode::ACCEPTED, Json(json!({"started": true}))))
}

/// `DELETE /api/base/archives/{name}`：删除基座归档；仍被 run 引用时拒绝。
async fn delete_base_archive(
    State(hub): State<Arc<Hub>>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, HubError> {
    require_json(&headers)?;
    if !name.starts_with("base.old-") || name.contains('/') || name.contains("..") {
        return Err(HubError::InvalidParams(format!("基座归档名无效：{name}")));
    }
    let catalog_hash = crate::catalog::current_catalog_hash();
    let dir = hub.paths.catalog_runs(&catalog_hash).join(&name);
    if !dir.is_dir() {
        return Err(HubError::NotFound(format!("基座归档不存在：{name}")));
    }
    let dependents = crate::stages::reuse_dependents(&hub.paths, &dir);
    if !dependents.is_empty() {
        return Err(HubError::Conflict(format!(
            "基座归档 {name} 仍被 run {} 引用，不能删除",
            dependents.join("、")
        )));
    }
    std::fs::remove_dir_all(&dir)
        .map_err(|error| HubError::Internal(format!("删除基座归档失败：{error}")))?;
    Ok(Json(json!({
        "ok": true,
        "message": format!("已删除基座归档 {name}"),
    })))
}

/// 在仓库全部卡表指纹目录中定位 run；返回卡表指纹。
fn locate(hub: &Hub, run_id: &str) -> Option<String> {
    locate_run(&hub.paths, run_id)
}

fn locate_or_error(hub: &Hub, run_id: &str) -> Result<String, HubError> {
    locate(hub, run_id).ok_or_else(|| HubError::NotFound(format!("run 不存在：{run_id}")))
}

async fn run_detail(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
) -> Result<Json<RunDetail>, HubError> {
    let catalog_hash = locate_or_error(&hub, &id)?;
    let meta = load_meta(&hub.paths, &catalog_hash, &id);
    let alive = meta
        .as_ref()
        .map(|meta| crate::process::is_alive(meta.pid))
        .unwrap_or(false);
    let stages: Vec<_> = load_stages(&hub.paths, &catalog_hash, &id)
        .into_iter()
        .map(|mut stage| {
            stage.progress = meta.as_ref().and_then(|meta| {
                crate::stages::stage_progress(&hub.paths, meta, &stage.stage, &stage)
            });
            stage
        })
        .collect();
    let process = meta
        .as_ref()
        .map(|meta| crate::process::probe(meta.pid))
        .unwrap_or_default();
    Ok(Json(RunDetail {
        run: summarize(&hub.paths, &catalog_hash, &id, alive),
        meta,
        stages,
        process,
        metrics: crate::report::public_metrics(&hub.paths, &catalog_hash, &id),
        disk_free_bytes: crate::process::disk_free_bytes(&hub.paths.repo_root),
    }))
}

/// `GET /api/reuse-options`：启动表单的旧数据候选，按阶段归组。
///
/// 只列当前卡表指纹下产物齐备的 run；客户端不再传来源 run。
async fn reuse_options(State(hub): State<Arc<Hub>>) -> Json<Value> {
    Json(json!({
        "catalog_hash": crate::catalog::current_catalog_hash(),
        "stages": crate::stages::reuse_options(&hub.paths),
    }))
}

#[derive(Debug, Deserialize)]
struct SourceQuery {
    source: Option<String>,
    role: Option<String>,
}

fn source(query: &SourceQuery) -> Result<GameSource, HubError> {
    let value = query.source.as_deref().unwrap_or("train");
    GameSource::parse(value)
        .ok_or_else(|| HubError::InvalidParams(format!("source 只支持 eval 或 train：{value}")))
}

#[derive(Debug, Deserialize)]
struct LimitQuery {
    source: Option<String>,
    limit: Option<usize>,
}

async fn run_report(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
    Query(query): Query<SourceQuery>,
) -> Result<Json<crate::model::Report>, HubError> {
    let catalog_hash = locate_or_error(&hub, &id)?;
    let source = source(&query)?;
    Ok(Json(crate::report::build(
        &hub.paths,
        &catalog_hash,
        &id,
        source,
        query.role.as_deref().filter(|role| !role.is_empty()),
    )?))
}

async fn regenerate_report(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, HubError> {
    require_json(&headers)?;
    let catalog_hash = locate_or_error(&hub, &id)?;
    crate::report::write_markdown(&hub.paths, &catalog_hash, &id)?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Debug, Deserialize)]
struct LogQuery {
    tail: Option<usize>,
}

async fn run_log(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
    Query(query): Query<LogQuery>,
) -> Result<Json<Value>, HubError> {
    let catalog_hash = locate_or_error(&hub, &id)?;
    let path = match load_meta(&hub.paths, &catalog_hash, &id) {
        Some(meta) => crate::log_tail::resolve_log(&hub.paths, &meta),
        None => {
            let branch =
                current_branch(&hub.paths.repo_root).unwrap_or_else(|_| "local".to_string());
            hub.paths.log_path(&branch, &id)
        }
    };
    let lines = query.tail.unwrap_or(500).clamp(1, 5000);
    Ok(Json(json!({
        "path": path.display().to_string(),
        "tail": crate::log_tail::tail(&path, lines),
    })))
}

#[derive(Debug, Deserialize)]
struct PageQuery {
    source: Option<String>,
    role: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
}

async fn run_games(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
    Query(query): Query<PageQuery>,
) -> Result<Json<Page<GameDetail>>, HubError> {
    let catalog_hash = locate_or_error(&hub, &id)?;
    let source = source(&SourceQuery {
        source: query.source,
        role: query.role,
    })?;
    let path = hub
        .paths
        .run_dir(&catalog_hash, &id)
        .join("full-game")
        .join(source.file_name());
    let details = stats::load_details(&path);
    let offset = query.offset.unwrap_or(0);
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let total = details.games.len();
    let items = details.games.into_iter().skip(offset).take(limit).collect();
    Ok(Json(Page {
        items,
        offset,
        limit,
        total,
        skipped_lines: details.skipped_lines,
    }))
}

fn details_for(hub: &Hub, catalog_hash: &str, id: &str, source: GameSource) -> stats::DetailSet {
    let path = hub
        .paths
        .run_dir(catalog_hash, id)
        .join("full-game")
        .join(source.file_name());
    stats::load_details(&path)
}

async fn run_heroes(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
    Query(query): Query<SourceQuery>,
) -> Result<Json<Value>, HubError> {
    let catalog_hash = locate_or_error(&hub, &id)?;
    let source = source(&query)?;
    let names = NameMap::load(&hub.paths.repo_root);
    let details = details_for(&hub, &catalog_hash, &id, source);
    let heroes = stats::hero_stats(
        &details.games,
        query.role.as_deref().filter(|role| !role.is_empty()),
        &names,
    );
    Ok(Json(json!({
        "items": heroes,
        "skipped_lines": details.skipped_lines,
    })))
}

async fn run_champions(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
    Query(query): Query<LimitQuery>,
) -> Result<Json<Value>, HubError> {
    let catalog_hash = locate_or_error(&hub, &id)?;
    let source = source(&SourceQuery {
        source: query.source,
        role: None,
    })?;
    let names = NameMap::load(&hub.paths.repo_root);
    let details = details_for(&hub, &catalog_hash, &id, source);
    let limit = query.limit.unwrap_or(100).clamp(1, 1000);
    Ok(Json(json!({
        "items": stats::champions(&details.games, &names, limit),
        "skipped_lines": details.skipped_lines,
    })))
}

async fn run_champion_stats(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
    Query(query): Query<SourceQuery>,
) -> Result<Json<Value>, HubError> {
    let catalog_hash = locate_or_error(&hub, &id)?;
    let source = source(&query)?;
    let names = NameMap::load(&hub.paths.repo_root);
    let details = details_for(&hub, &catalog_hash, &id, source);
    Ok(Json(json!({
        "items": stats::champion_stats(&details.games, &names),
        "skipped_lines": details.skipped_lines,
    })))
}

async fn run_card_stats(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
    Query(query): Query<SourceQuery>,
) -> Result<Json<Value>, HubError> {
    let catalog_hash = locate_or_error(&hub, &id)?;
    let source = source(&query)?;
    let names = NameMap::load(&hub.paths.repo_root);
    let details = details_for(&hub, &catalog_hash, &id, source);
    Ok(Json(json!({
        "items": stats::card_stats(&details.games, query.role.as_deref().filter(|role| !role.is_empty()), &names),
        "skipped_lines": details.skipped_lines,
    })))
}

async fn run_economy(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
    Query(query): Query<PageQuery>,
) -> Result<Json<Value>, HubError> {
    let catalog_hash = locate_or_error(&hub, &id)?;
    let source = source(&SourceQuery {
        source: query.source,
        role: None,
    })?;
    let names = NameMap::load(&hub.paths.repo_root);
    let details = details_for(&hub, &catalog_hash, &id, source);
    let offset = query.offset.unwrap_or(0);
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    let (items, total) = stats::economy_rows(
        &details.games,
        query.role.as_deref().filter(|role| !role.is_empty()),
        &names,
        offset,
        limit,
    );
    Ok(Json(json!({
        "items": items,
        "offset": offset,
        "limit": limit,
        "total": total,
        "averages": stats::economy_averages(&details.games),
        "skipped_lines": details.skipped_lines,
    })))
}

async fn create_run(
    State(hub): State<Arc<Hub>>,
    headers: HeaderMap,
    body: Json<Value>,
) -> Result<(StatusCode, Json<RunSummary>), HubError> {
    require_json(&headers)?;
    let mut value = body.0;
    let run_id = match value
        .as_object_mut()
        .and_then(|object| object.remove("run_id"))
    {
        None => None,
        Some(Value::String(run_id)) => {
            let run_id = run_id.trim().to_string();
            (!run_id.is_empty()).then_some(run_id)
        }
        Some(_) => {
            return Err(HubError::InvalidParams("run_id 必须是字符串".to_string()));
        }
    };
    let params: RunParams = serde_json::from_value(value)
        .map_err(|error| HubError::InvalidParams(format!("训练参数无效：{error}")))?;
    let summary = crate::orchestrator::start(hub, run_id, params).await?;
    Ok((StatusCode::CREATED, Json(summary)))
}

async fn stop_run(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<RunSummary>, HubError> {
    require_json(&headers)?;
    Ok(Json(crate::orchestrator::stop(&hub, &id).await?))
}

async fn delete_run(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, HubError> {
    require_json(&headers)?;
    crate::orchestrator::delete(&hub, &id)?;
    Ok(Json(json!({
        "ok": true,
        "message": format!("已删除 {id}"),
    })))
}

async fn resume_run(
    State(hub): State<Arc<Hub>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, HubError> {
    require_json(&headers)?;
    let mode = match body.get("mode") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(ResumeMode::parse(text).ok_or_else(|| {
            HubError::InvalidParams(format!(
                "续跑模式只支持 restart-stage 或 continue-stage：{text}"
            ))
        })?),
        Some(_) => {
            return Err(HubError::InvalidParams("续跑模式必须是字符串".to_string()));
        }
    };
    let (summary, started, mode) = crate::orchestrator::resume(hub, &id, mode).await?;
    Ok(Json(json!({
        "started": started,
        "mode": mode.as_str(),
        "message": if started {
            format!("已按「{}」续跑", mode.label())
        } else {
            "已完成全部阶段，无需重启".to_string()
        },
        "run": summary,
    })))
}

/// 阶段状态原始值（测试与调试）。
pub fn stages_of(hub: &Hub, catalog_hash: &str, run_id: &str) -> Vec<StageState> {
    load_stages(&hub.paths, catalog_hash, run_id)
}

/// run 派生状态（测试与调试）。
pub fn status_of(hub: &Hub, catalog_hash: &str, run_id: &str) -> crate::model::RunStatus {
    crate::run_dir::run_dir_status(&hub.paths, catalog_hash, run_id)
}
