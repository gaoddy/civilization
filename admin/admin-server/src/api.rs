//! 管理平台 REST 接口。
//!
//! 卡牌、卡面与自身健康检查由本进程处理；训练路由（`/api/runs*`、`/api/reuse-options`）
//! 转发给独立常驻的训练任务执行管理者。所有请求校验 Bearer token。

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};

use crate::Hub;
use crate::error::HubError;
use crate::run_dir::current_branch;

/// 构造路由；认证中间件覆盖全部接口。
pub fn router(hub: Arc<Hub>) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/cards", get(crate::cards::cards))
        .route("/api/cards/{id}", get(crate::cards::card))
        .route("/api/cards/{id}/face", get(crate::face::face))
        .route("/api/skills", get(crate::cards::skills))
        .route("/api/skills/{id}", get(crate::cards::skill))
        .fallback(proxy_training)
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

async fn health(State(hub): State<Arc<Hub>>) -> Json<Value> {
    Json(json!({
        "ok": true,
        "version": env!("CARGO_PKG_VERSION"),
        "repo_root": hub.paths.repo_root.display().to_string(),
        "branch": current_branch(&hub.paths.repo_root).unwrap_or_default(),
    }))
}

/// 训练路由转发：路径与语义不变，执行由执行管理者负责。
async fn proxy_training(State(hub): State<Arc<Hub>>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let path = parts
        .uri
        .path_and_query()
        .map(|value| value.as_str().to_string())
        .unwrap_or_else(|| parts.uri.path().to_string());
    let is_training = path == "/api/reuse-options"
        || path.starts_with("/api/runs")
        || path == "/api/base"
        || path.starts_with("/api/base/")
        || path == "/api/experiments"
        || path.starts_with("/api/experiments/");
    if !is_training {
        return HubError::NotFound(format!("接口不存在：{}", parts.uri.path())).into_response();
    }
    let body: Bytes = match axum::body::to_bytes(body, 8 * 1024 * 1024).await {
        Ok(bytes) => bytes,
        Err(error) => {
            return HubError::InvalidParams(format!("读取请求体失败：{error}")).into_response();
        }
    };
    let content_type = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let forward_body = if body.is_empty() {
        None
    } else {
        Some(body.to_vec())
    };
    match crate::client::forward(
        &hub.paths.repo_root,
        parts.method.as_str(),
        &path,
        forward_body,
        content_type,
    )
    .await
    {
        Ok(response) => {
            let status = StatusCode::from_u16(response.status).unwrap_or(StatusCode::BAD_GATEWAY);
            let content_type = response
                .content_type
                .unwrap_or_else(|| "application/json".to_string());
            (
                status,
                [(header::CONTENT_TYPE, content_type)],
                response.body,
            )
                .into_response()
        }
        Err(error) => error.into_response(),
    }
}
