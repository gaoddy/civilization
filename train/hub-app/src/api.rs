//! hub-server HTTP 客户端与本机自动拉起。
//!
//! 客户端只做请求与展示：所有统计与报告都由服务端计算。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::Value;

/// 仓库根：`train/hub-app` 往上两级。
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn client() -> &'static reqwest::blocking::Client {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_default()
    })
}

/// 规范化服务器地址：补 `http://`、去尾部斜杠。
pub fn normalize_base(input: &str) -> String {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return "http://127.0.0.1:8790".to_string();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    }
}

/// 地址是否指向本机。
pub fn is_loopback(base: &str) -> bool {
    let rest = base
        .strip_prefix("http://")
        .or_else(|| base.strip_prefix("https://"))
        .unwrap_or(base);
    let host = rest
        .split('/')
        .next()
        .unwrap_or(rest)
        .split(':')
        .next()
        .unwrap_or(rest);
    matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]")
}

/// 读本机 `output/train-hub/endpoint.json` 的 token。
pub fn endpoint_token() -> Option<String> {
    let path = repo_root().join("output/train-hub/endpoint.json");
    let data = fs::read(path).ok()?;
    let value: Value = serde_json::from_slice(&data).ok()?;
    value
        .get("token")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn endpoint_is_alive() -> bool {
    let path = repo_root().join("output/train-hub/endpoint.json");
    let Ok(data) = fs::read(path) else {
        return false;
    };
    let Ok(value) = serde_json::from_slice::<Value>(&data) else {
        return false;
    };
    let Some(pid) = value.get("pid").and_then(Value::as_u64) else {
        return false;
    };
    std::process::Command::new("ps")
        .args(["-p", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// 本机自动拉起 hub-server；失败时返回错误文本。
pub fn launch_server(base: &str) -> Result<(), String> {
    let root = repo_root();
    let bind = server_bind(base);
    let binary = root.join("train/target/release/hub-server");
    if !binary.is_file() {
        return Err(format!(
            "缺少 hub-server 二进制 {}，请先执行 cargo build --release -p hub-server",
            binary.display()
        ));
    }
    if endpoint_is_alive() {
        return Ok(());
    }
    let log_dir = root.join("output/logs/train-hub");
    fs::create_dir_all(&log_dir).map_err(|error| format!("创建日志目录失败：{error}"))?;
    let log = log_dir.join("hub-server.log");
    let out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .map_err(|error| format!("打开服务端日志失败：{error}"))?;
    let err = out
        .try_clone()
        .map_err(|error| format!("复制日志句柄失败：{error}"))?;
    std::process::Command::new(&binary)
        .args(["serve", "--repo-root"])
        .arg(&root)
        .args(["--bind", &bind])
        .current_dir(&root)
        .stdin(std::process::Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|error| format!("启动 hub-server 失败：{error}"))?;
    // 等端点文件出现，最多 5 秒。
    for _ in 0..50 {
        if root.join("output/train-hub/endpoint.json").is_file() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("hub-server 已启动但未写出 endpoint.json".to_string())
}

/// 从客户端地址取服务端监听地址；缺省端口 8790。
pub fn server_bind(base: &str) -> String {
    let rest = base
        .strip_prefix("http://")
        .or_else(|| base.strip_prefix("https://"))
        .unwrap_or(base);
    let host_port = rest.split('/').next().unwrap_or(rest);
    if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{host_port}:8790")
    }
}

fn send(
    method: &str,
    base: &str,
    token: &str,
    path: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    let url = format!("{}{}", normalize_base(base), path);
    let mut request = match method {
        "GET" => client().get(&url),
        "POST" => client()
            .post(&url)
            .header("content-type", "application/json")
            .json(&body.unwrap_or_else(|| Value::Object(Default::default()))),
        other => return Err(format!("不支持的请求方法：{other}")),
    };
    if !token.is_empty() {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .map_err(|error| format!("连接 {url} 失败：{error}"))?;
    let status = response.status();
    let text = response
        .text()
        .map_err(|error| format!("读取响应失败：{error}"))?;
    let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !status.is_success() {
        let code = value.get("error").and_then(Value::as_str).unwrap_or("http");
        let message = value
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or(text.trim());
        return Err(format!("{code}：{message}"));
    }
    Ok(value)
}

pub fn get(base: &str, token: &str, path: &str) -> Result<Value, String> {
    send("GET", base, token, path, None)
}

pub fn post(base: &str, token: &str, path: &str, body: Value) -> Result<Value, String> {
    send("POST", base, token, path, Some(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_adds_scheme_and_strips_slash() {
        assert_eq!(normalize_base("127.0.0.1:8790/"), "http://127.0.0.1:8790");
        assert_eq!(normalize_base("http://x:1"), "http://x:1");
        assert_eq!(normalize_base("  "), "http://127.0.0.1:8790");
    }

    #[test]
    fn bind_from_base() {
        assert_eq!(server_bind("http://127.0.0.1:8791"), "127.0.0.1:8791");
        assert_eq!(server_bind("http://localhost"), "localhost:8790");
    }

    #[test]
    fn loopback_detection() {
        assert!(is_loopback("http://127.0.0.1:8790"));
        assert!(is_loopback("http://localhost:8790"));
        assert!(!is_loopback("http://10.0.0.2:8790"));
    }
}
