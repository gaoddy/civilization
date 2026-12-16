//! 管理平台服务端测试：本地路由保留，训练路由转发给执行管理者。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use admin_server::run_dir::HubPaths;
use admin_server::{Hub, supervisor};
use axum::body::Body;
use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use http_body_util::BodyExt;
use tower::ServiceExt;

#[derive(Debug, Clone)]
struct Captured {
    method: String,
    path: String,
    body: String,
    authorization: String,
}

async fn stub_supervisor() -> (u16, Arc<Mutex<Vec<Captured>>>) {
    let captured: Arc<Mutex<Vec<Captured>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = captured.clone();
    let app = axum::Router::new().fallback(move |request: Request| {
        let sink = sink.clone();
        async move {
            let (parts, body) = request.into_parts();
            let bytes = axum::body::to_bytes(body, 1024 * 1024)
                .await
                .unwrap_or_default();
            let authorization = parts
                .headers
                .get(header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_string();
            if authorization != format!("Bearer {}", STUB_TOKEN) {
                return (
                    StatusCode::UNAUTHORIZED,
                    [("content-type", "application/json")],
                    r#"{"error":"unauthorized","message":"bad token"}"#.to_string(),
                )
                    .into_response();
            }
            let path = parts
                .uri
                .path_and_query()
                .map(|value| value.as_str().to_string())
                .unwrap_or_default();
            if path == "/api/health" {
                return (
                    StatusCode::OK,
                    [("content-type", "application/json")],
                    r#"{"ok":true}"#.to_string(),
                )
                    .into_response();
            }
            sink.lock().unwrap().push(Captured {
                method: parts.method.as_str().to_string(),
                path: path.clone(),
                body: String::from_utf8_lossy(&bytes).to_string(),
                authorization,
            });
            let payload = serde_json::json!({
                "ok": true,
                "forwarded_path": path,
            });
            (
                StatusCode::CREATED,
                [("content-type", "application/json")],
                payload.to_string(),
            )
                .into_response()
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("监听替身");
    let port = listener.local_addr().expect("读取端口").port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (port, captured)
}

const ADMIN_TOKEN: &str = "admin-token";
const STUB_TOKEN: &str = "supervisor-token";

fn fixture(port: u16) -> (tempfile::TempDir, Arc<Hub>) {
    let dir = tempfile::tempdir().expect("创建临时目录");
    let root = dir.path().to_path_buf();
    let paths = HubPaths::new(&root);
    supervisor::write_endpoint(&paths, "127.0.0.1", port, STUB_TOKEN).expect("写端点");
    let hub = Arc::new(Hub::new(paths, ADMIN_TOKEN.to_string()));
    (dir, hub)
}

fn request(method: &str, path: &str, token: Option<&str>, body: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    builder
        .body(
            body.map(|text| Body::from(text.to_string()))
                .unwrap_or_default(),
        )
        .expect("构造请求")
}

async fn send(router: &axum::Router, request: Request<Body>) -> (StatusCode, Vec<u8>) {
    let response = router.clone().oneshot(request).await.expect("请求");
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("读取响应")
        .to_bytes();
    (status, bytes.to_vec())
}

#[tokio::test]
async fn local_routes_keep_token_check() {
    let (port, _) = stub_supervisor().await;
    let (_dir, hub) = fixture(port);
    let router = admin_server::api::router(hub);

    let (status, _) = send(&router, request("GET", "/api/health", None, None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, body) = send(
        &router,
        request("GET", "/api/health", Some(ADMIN_TOKEN), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: serde_json::Value = serde_json::from_slice(&body).expect("JSON");
    assert_eq!(value["ok"], true);
}

#[tokio::test]
async fn training_routes_forward_to_supervisor() {
    let (port, captured) = stub_supervisor().await;
    let (_dir, hub) = fixture(port);
    let router = admin_server::api::router(hub);

    let (status, body) = send(
        &router,
        request(
            "POST",
            "/api/runs?branch=develop",
            Some(ADMIN_TOKEN),
            Some(r#"{"run_id":"run-1","seed":7}"#),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let value: serde_json::Value = serde_json::from_slice(&body).expect("JSON");
    assert_eq!(value["forwarded_path"], "/api/runs?branch=develop");

    let (status, _) = send(
        &router,
        request("DELETE", "/api/runs/run-1", Some(ADMIN_TOKEN), None),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send(
        &router,
        request("GET", "/api/reuse-options", Some(ADMIN_TOKEN), None),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let captured = captured.lock().unwrap().clone();
    assert_eq!(captured.len(), 3);
    assert_eq!(captured[0].method, "POST");
    assert_eq!(captured[0].path, "/api/runs?branch=develop");
    assert!(captured[0].body.contains("\"run_id\":\"run-1\""));
    assert_eq!(captured[0].authorization, format!("Bearer {STUB_TOKEN}"));
    assert_eq!(captured[1].method, "DELETE");
    assert_eq!(captured[1].path, "/api/runs/run-1");
    assert_eq!(captured[2].path, "/api/reuse-options");
}

#[tokio::test]
async fn unknown_route_is_not_forwarded() {
    let (port, captured) = stub_supervisor().await;
    let (_dir, hub) = fixture(port);
    let router = admin_server::api::router(hub);

    let (status, body) = send(
        &router,
        request("GET", "/api/unknown", Some(ADMIN_TOKEN), None),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let value: serde_json::Value = serde_json::from_slice(&body).expect("JSON");
    assert_eq!(value["error"], "not_found");
    assert!(captured.lock().unwrap().is_empty());
}

/// 执行管理者端点不存在且二进制缺失时，训练请求返回明确错误。
#[tokio::test]
async fn missing_supervisor_reports_spawn_failure() {
    let dir = tempfile::tempdir().expect("创建临时目录");
    let hub = Arc::new(Hub::new(HubPaths::new(dir.path()), ADMIN_TOKEN.to_string()));
    let router = admin_server::api::router(hub);
    let (status, body) = send(
        &router,
        request("GET", "/api/runs", Some(ADMIN_TOKEN), None),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let value: serde_json::Value = serde_json::from_slice(&body).expect("JSON");
    assert_eq!(value["error"], "spawn_failed");
    assert!(
        value["message"]
            .as_str()
            .unwrap_or_default()
            .contains("make admin-build"),
        "{value}"
    );
}

#[tokio::test]
async fn waits_for_supervisor_health() {
    let (port, _) = stub_supervisor().await;
    let (_dir, hub) = fixture(port);
    let endpoint = supervisor::read_endpoint(&hub.paths).expect("读取端点");
    let response = tokio::time::timeout(
        Duration::from_secs(2),
        admin_server::client::request(&endpoint, "GET", "/api/health", None, None),
    )
    .await
    .expect("不超时")
    .expect("请求成功");
    assert_eq!(response.status, StatusCode::OK.as_u16());
}
