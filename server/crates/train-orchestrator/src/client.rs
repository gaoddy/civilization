//! 执行管理者客户端：定位与自动拉起、最小 HTTP/1.1 请求与转发。
//!
//! 只用已有 `tokio` 的 TCP 流实现，不引入 HTTP 客户端依赖。

use std::path::Path;
use std::time::Duration;

use serde::de::DeserializeOwned;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::HubError;
use crate::model::ErrorBody;
use crate::process::is_alive;
use crate::run_dir::HubPaths;
use crate::supervisor::{self, SupervisorEndpoint};

/// 一次 HTTP 响应。
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// 非 2xx 时还原为 `HubError`；响应体不是标准错误体时回退为 `internal`。
    pub fn check(self) -> Result<Self, HubError> {
        if self.is_success() {
            return Ok(self);
        }
        let error = serde_json::from_slice::<ErrorBody>(&self.body)
            .ok()
            .map(|body| match body.error.as_str() {
                "unauthorized" => HubError::Unauthorized(body.message),
                "not_found" => HubError::NotFound(body.message),
                "already_running" => HubError::AlreadyRunning(body.message),
                "not_running" => HubError::NotRunning(body.message),
                "conflict" => HubError::Conflict(body.message),
                "invalid_params" => HubError::InvalidParams(body.message),
                "spawn_failed" => HubError::SpawnFailed(body.message),
                _ => HubError::Internal(body.message),
            })
            .unwrap_or_else(|| {
                HubError::Internal(format!(
                    "执行管理者返回 HTTP {}：{}",
                    self.status,
                    String::from_utf8_lossy(&self.body)
                ))
            });
        Err(error)
    }

    pub fn json<T: DeserializeOwned>(self) -> Result<T, HubError> {
        let response = self.check()?;
        serde_json::from_slice(&response.body)
            .map_err(|error| HubError::Internal(format!("解析执行管理者响应失败：{error}")))
    }
}

/// 向执行管理者发送一次请求。
pub async fn request(
    endpoint: &SupervisorEndpoint,
    method: &str,
    path_and_query: &str,
    body: Option<&[u8]>,
    content_type: Option<&str>,
) -> Result<HttpResponse, HubError> {
    let host = endpoint.host();
    let address = format!("{host}:{}", endpoint.port);
    let mut stream = tokio::time::timeout(
        Duration::from_secs(5),
        tokio::net::TcpStream::connect(&address),
    )
    .await
    .map_err(|_| HubError::Internal(format!("连接执行管理者 {address} 超时")))?
    .map_err(|error| HubError::Internal(format!("连接执行管理者 {address} 失败：{error}")))?;

    let mut head = format!(
        "{method} {path_and_query} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {}\r\nConnection: close\r\nAccept: application/json\r\n",
        endpoint.token
    );
    if let Some(content_type) = content_type {
        head.push_str(&format!("Content-Type: {content_type}\r\n"));
    }
    if let Some(body) = body {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");

    let mut payload = head.into_bytes();
    if let Some(body) = body {
        payload.extend_from_slice(body);
    }
    tokio::time::timeout(Duration::from_secs(10), stream.write_all(&payload))
        .await
        .map_err(|_| HubError::Internal("发送请求到执行管理者超时".to_string()))?
        .map_err(|error| HubError::Internal(format!("发送请求到执行管理者失败：{error}")))?;

    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(120), stream.read_to_end(&mut raw))
        .await
        .map_err(|_| HubError::Internal("读取执行管理者响应超时".to_string()))?
        .map_err(|error| HubError::Internal(format!("读取执行管理者响应失败：{error}")))?;
    parse_response(&raw)
}

fn parse_response(raw: &[u8]) -> Result<HttpResponse, HubError> {
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(|| HubError::Internal("执行管理者响应缺少头部结束标记".to_string()))?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let body = &raw[split + 4..];
    let mut lines = head.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| HubError::Internal("执行管理者响应缺少状态行".to_string()))?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse::<u16>().ok())
        .ok_or_else(|| HubError::Internal(format!("无法解析状态行：{status_line}")))?;
    let mut content_type = None;
    let mut content_length = None;
    let mut chunked = false;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        match name.as_str() {
            "content-type" => content_type = Some(value.to_string()),
            "content-length" => content_length = value.parse::<usize>().ok(),
            "transfer-encoding" => chunked = value.to_ascii_lowercase().contains("chunked"),
            _ => {}
        }
    }
    let body = if chunked {
        decode_chunked(body)?
    } else if let Some(length) = content_length {
        body[..length.min(body.len())].to_vec()
    } else {
        body.to_vec()
    };
    Ok(HttpResponse {
        status,
        content_type,
        body,
    })
}

fn decode_chunked(mut data: &[u8]) -> Result<Vec<u8>, HubError> {
    let mut out = Vec::new();
    loop {
        let Some(line_end) = data.windows(2).position(|window| window == b"\r\n") else {
            return Err(HubError::Internal("分块响应格式错误".to_string()));
        };
        let size_text = String::from_utf8_lossy(&data[..line_end]);
        let size_text = size_text.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| HubError::Internal(format!("分块大小无效：{size_text}")))?;
        data = &data[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        if data.len() < size + 2 {
            return Err(HubError::Internal("分块响应被截断".to_string()));
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size + 2..];
    }
}

async fn try_endpoint(paths: &HubPaths) -> Option<SupervisorEndpoint> {
    let endpoint = supervisor::read_endpoint(paths).ok()?;
    if !is_alive(endpoint.pid) {
        return None;
    }
    match request(&endpoint, "GET", "/api/health", None, None).await {
        Ok(response) if response.status == 200 => Some(endpoint),
        _ => None,
    }
}

/// 连接执行管理者；未运行时自动拉起并等待就绪。
pub async fn ensure_running(repo_root: &Path) -> Result<SupervisorEndpoint, HubError> {
    let paths = HubPaths::new(repo_root);
    if let Some(endpoint) = try_endpoint(&paths).await {
        return Ok(endpoint);
    }
    let bind = std::env::var("SUPERVISOR_BIND")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| supervisor::DEFAULT_BIND.to_string());
    supervisor::spawn_detached(&paths, &bind).map_err(HubError::SpawnFailed)?;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if let Some(endpoint) = try_endpoint(&paths).await {
            return Ok(endpoint);
        }
    }
    Err(HubError::SpawnFailed(
        "执行管理者已拉起但未在 5 秒内就绪，请查看 output/logs/admin/supervisor.log".to_string(),
    ))
}

/// 确保执行管理者运行后转发一次请求（供 `admin-server` 训练路由使用）。
pub async fn forward(
    repo_root: &Path,
    method: &str,
    path_and_query: &str,
    body: Option<Vec<u8>>,
    content_type: Option<String>,
) -> Result<HttpResponse, HubError> {
    let endpoint = ensure_running(repo_root).await?;
    request(
        &endpoint,
        method,
        path_and_query,
        body.as_deref(),
        content_type.as_deref(),
    )
    .await
}
