//! 开发工具卡面读取：`GET /cards/{id}/face` 从磁盘返回 `card_<id>_face.png`。
//!
//! 卡面源在 `client/assets/common/cards/faces`，不属于服务端构建物；部署环境未提供
//! `CIVILIZATION_CARD_FACE_DIR` 或目录不存在时，所有请求返回 404。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::Response;

use crate::AppState;

/// 构建机仓库内的相对路径。
const REPO_RELATIVE: &str = "../../../client/assets/common/cards/faces";
/// 从 `server/` 工作目录出发的相对路径。
const SERVER_RELATIVE: &str = "../client/assets/common/cards/faces";
const MAX_ID_LEN: usize = 64;

/// 装配时解析一次卡面目录：环境变量优先，其次构建机仓库路径与 `server/` 下的相对路径。
pub fn resolve_dir() -> Option<Arc<PathBuf>> {
    let mut candidates = Vec::new();
    if let Some(dir) = std::env::var_os("CIVILIZATION_CARD_FACE_DIR") {
        candidates.push(PathBuf::from(dir));
    }
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join(REPO_RELATIVE));
    candidates.push(PathBuf::from(SERVER_RELATIVE));
    choose_dir(candidates).map(Arc::new)
}

fn choose_dir(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|path| path.is_dir())
}

/// 卡牌 id 只允许小写字母、数字与连字符，长度 1..=64。
fn valid_id(id: &str) -> bool {
    (1..=MAX_ID_LEN).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn file_name(id: &str) -> String {
    format!("card_{id}_face.png")
}

async fn face_from_dir(dir: &Path, id: &str) -> Response {
    if !valid_id(id) {
        return not_found();
    }
    match tokio::fs::read(dir.join(file_name(id))).await {
        Ok(bytes) => png(bytes),
        Err(_) => not_found(),
    }
}

/// `GET /cards/{id}/face`：返回卡面 PNG；无目录、无卡面或 id 不合法时 404。
pub async fn face(State(state): State<AppState>, UrlPath(id): UrlPath<String>) -> Response {
    match state.card_face_dir.as_deref() {
        Some(dir) => face_from_dir(dir, &id).await,
        None => not_found(),
    }
}

fn png(bytes: Vec<u8>) -> Response {
    let mut response = Response::new(Body::from(bytes));
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=3600"),
    );
    response
}

fn not_found() -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::NOT_FOUND;
    response
}

#[cfg(test)]
mod tests {
    use super::{choose_dir, face, valid_id};
    use crate::AppState;
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use std::sync::Arc;
    use tower::ServiceExt;

    fn temporary_dir(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("civilization-faces-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("临时目录应能创建");
        dir
    }

    #[test]
    fn ids_accept_only_safe_characters() {
        assert!(valid_id("adam-smith"));
        assert!(valid_id("a1"));
        assert!(!valid_id(""));
        assert!(!valid_id("Adam-Smith"));
        assert!(!valid_id("../adam"));
        assert!(!valid_id("adam/smith"));
        assert!(!valid_id(&"a".repeat(65)));
    }

    #[test]
    fn directory_choice_skips_missing_candidates() {
        let dir = temporary_dir("choose");
        assert_eq!(
            choose_dir(vec![dir.join("missing"), dir.clone()]),
            Some(dir.clone())
        );
        assert_eq!(choose_dir(vec![dir.join("missing")]), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn route_serves_png_and_404s_without_a_face() {
        let dir = temporary_dir("route");
        std::fs::write(dir.join("card_adam-smith_face.png"), b"png-bytes").expect("卡面应能写入");

        let mut state = AppState::new(Arc::new(crate::SystemClock)).expect("状态应能装配");
        state.card_face_dir = Some(Arc::new(dir.clone()));
        let app = crate::net::router(state);

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/cards/adam-smith/face")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("image/png")
        );
        assert!(
            response
                .headers()
                .get(header::CACHE_CONTROL)
                .is_some_and(|value| value.to_str().is_ok())
        );
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(&body[..], b"png-bytes");

        for uri in ["/cards/missing-card/face", "/cards/../secret/face"] {
            let response = app
                .clone()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
        }

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn route_404s_without_a_configured_directory() {
        let mut state = AppState::new(Arc::new(crate::SystemClock)).expect("状态应能装配");
        state.card_face_dir = None;
        let response = crate::net::router(state)
            .oneshot(
                Request::builder()
                    .uri("/cards/adam-smith/face")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn handler_rejects_uppercase_ids() {
        let dir = temporary_dir("invalid");
        let mut state = AppState::new(Arc::new(crate::SystemClock)).expect("状态应能装配");
        state.card_face_dir = Some(Arc::new(dir.clone()));
        let response = face(
            axum::extract::State(state),
            axum::extract::Path("Adam".to_string()),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let _ = std::fs::remove_dir_all(dir);
    }
}
