//! admin-server HTTP 客户端与本机自动拉起。
//!
//! 客户端只做请求与展示：所有统计与报告都由服务端计算。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::Value;

/// 仓库根：`admin/admin-app` 往上两级。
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

/// 默认服务器地址：Surge Ponte 域名，经 Ponte 转发到本机 `127.0.0.1:8790`。
pub const DEFAULT_BASE: &str = "http://mac.sgponte:8790";

/// Surge Ponte 本机别名主机名；与回环地址等价，自动读本机 endpoint 令牌。
pub const LOCAL_ALIAS_HOST: &str = "mac.sgponte";

/// 规范化服务器地址：补 `http://`、去尾部斜杠。
pub fn normalize_base(input: &str) -> String {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return DEFAULT_BASE.to_string();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    }
}

/// 地址是否指向本机。
///
/// 用 URL 解析而不是按 `:` 切分，`http://[::1]:8790` 这类带端口的 IPv6 回环也能识别。
pub fn is_loopback(base: &str) -> bool {
    let normalized = normalize_base(base);
    let Ok(url) = reqwest::Url::parse(&normalized) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    if host.eq_ignore_ascii_case("localhost") || host.eq_ignore_ascii_case(LOCAL_ALIAS_HOST) {
        return true;
    }
    host.trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<std::net::IpAddr>()
        .map(|ip| ip.is_loopback())
        .unwrap_or(false)
}

/// `output/admin/endpoint.json` 的固定位置。
fn endpoint_path() -> PathBuf {
    repo_root().join("output/admin/endpoint.json")
}

/// admin-server 启动时写出的端点信息。
#[derive(Debug, Clone, PartialEq, Eq)]
struct Endpoint {
    pid: u32,
    port: u16,
    token: String,
}

fn parse_endpoint(data: &[u8]) -> Option<Endpoint> {
    let value: Value = serde_json::from_slice(data).ok()?;
    let pid = u32::try_from(value.get("pid")?.as_u64()?).ok()?;
    if pid == 0 {
        return None;
    }
    let port = u16::try_from(value.get("port")?.as_u64()?).ok()?;
    let token = value
        .get("token")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    Some(Endpoint { pid, port, token })
}

fn read_endpoint() -> Option<Endpoint> {
    parse_endpoint(&fs::read(endpoint_path()).ok()?)
}

/// 读取新实例写出的 endpoint；文件不是原子写，解析失败时短暂重试。
fn read_endpoint_until(deadline: Instant) -> Option<Endpoint> {
    loop {
        if let Some(endpoint) = read_endpoint() {
            return Some(endpoint);
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// 读本机 `output/admin/endpoint.json` 的 token。
pub fn endpoint_token() -> Option<String> {
    read_endpoint()
        .map(|endpoint| endpoint.token)
        .filter(|token| !token.is_empty())
}

/// `ps` 的单次进程快照。
#[derive(Debug, Clone, PartialEq, Eq)]
struct ProcessProbe {
    stat: String,
    command: String,
}

fn parse_process_probe(text: &str) -> Option<ProcessProbe> {
    let line = text.lines().find(|line| !line.trim().is_empty())?;
    let mut fields = line.trim().splitn(2, char::is_whitespace);
    let stat = fields.next()?.to_string();
    let command = fields.next().unwrap_or_default().trim().to_string();
    Some(ProcessProbe { stat, command })
}

/// 一次 `ps` 同时取状态与命令；`-ww` 避免长命令被截断。
fn probe_process(pid: u32) -> Option<ProcessProbe> {
    if pid == 0 {
        return None;
    }
    let output = std::process::Command::new("/bin/ps")
        .args(["-ww", "-p", &pid.to_string(), "-o", "stat=,command="])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_process_probe(&text)
}

/// 僵尸进程不再占用端口与锁；`ps -p` 仍能查到它，必须按已死处理。
fn stat_is_dead(stat: &str) -> bool {
    let stat = stat.trim();
    stat.is_empty() || stat.starts_with('Z') || stat.starts_with('X')
}

fn is_admin_server_command(command: &str) -> bool {
    command.contains("admin-server")
}

fn process_running(pid: u32) -> bool {
    probe_process(pid).is_some_and(|probe| !stat_is_dead(&probe.stat))
}

fn endpoint_is_alive() -> bool {
    read_endpoint().is_some_and(|endpoint| process_running(endpoint.pid))
}

/// 向单个 PID 发信号。不能按进程组发：训练进程在独立会话里，admin-app 自身与服务端同组。
fn signal(pid: u32, signal: &str) -> Result<(), String> {
    let output = std::process::Command::new("/bin/kill")
        .args([signal, &pid.to_string()])
        .output()
        .map_err(|error| format!("调用 kill 失败：{error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if message.contains("No such process") {
        return Ok(());
    }
    Err(format!("向进程 {pid} 发送 {signal} 失败：{message}"))
}

fn wait_stopped(pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if !process_running(pid) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// 训练编排链由服务端进程推进；重启会让运行中的 run 停在半途。
fn active_run_ids(runs: &Value) -> Vec<String> {
    runs.as_array()
        .map(|runs| {
            runs.iter()
                .filter(|run| {
                    matches!(
                        run.get("status").and_then(Value::as_str),
                        Some("pending" | "running")
                    )
                })
                .filter_map(|run| {
                    run.get("run_id")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 本机自动拉起 admin-server；失败时返回错误文本。
pub fn launch_server(base: &str) -> Result<(), String> {
    let root = repo_root();
    let bind = server_bind(base);
    let binary = root.join("admin/target/release/admin-server");
    if !binary.is_file() {
        return Err(format!(
            "缺少 admin-server 二进制 {}，请先执行 cargo build --release -p admin-server",
            binary.display()
        ));
    }
    if endpoint_is_alive() {
        return Ok(());
    }
    let log_dir = root.join("output/logs/admin");
    fs::create_dir_all(&log_dir).map_err(|error| format!("创建日志目录失败：{error}"))?;
    let log = log_dir.join("admin-server.log");
    let out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .map_err(|error| format!("打开服务端日志失败：{error}"))?;
    let err = out
        .try_clone()
        .map_err(|error| format!("复制日志句柄失败：{error}"))?;
    let mut child = std::process::Command::new(&binary)
        .args(["serve", "--repo-root"])
        .arg(&root)
        .args(["--bind", &bind])
        .current_dir(&root)
        .stdin(std::process::Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|error| format!("启动 admin-server 失败：{error}"))?;
    // 客户端不等待服务端；交给分离线程回收，否则下次重启结束旧进程后会留下僵尸。
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    // 等端点文件出现，最多 5 秒。
    for _ in 0..50 {
        if endpoint_path().is_file() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("admin-server 已启动但未写出 endpoint.json".to_string())
}

/// 本机重启结果：`was_running` 区分「已重启」与「已启动」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestartOutcome {
    pub was_running: bool,
    pub pid: u32,
}

/// 本机重启 admin-server：结束旧进程后按当前地址重新拉起，等健康检查通过。
///
/// 只对旧 PID 发信号；训练进程在独立会话里，不能被进程组信号波及。
pub fn restart_server(base: &str) -> Result<RestartOutcome, String> {
    if !is_loopback(base) {
        return Err("只有本机地址支持重启服务器".to_string());
    }
    let bind = server_bind(base);
    let bind_port = bind
        .rsplit_once(':')
        .and_then(|(_, port)| port.parse::<u16>().ok())
        .unwrap_or(8790);
    let mut was_running = false;
    if let Some(endpoint) = read_endpoint()
        && process_running(endpoint.pid)
    {
        if endpoint.port != bind_port {
            return Err(format!(
                "端点记录的服务端监听端口 {}，与当前地址 {} 不一致；请确认地址后重试，或删除 output/admin/endpoint.json",
                endpoint.port, bind
            ));
        }
        if let Some(probe) = probe_process(endpoint.pid) {
            if !is_admin_server_command(&probe.command) {
                return Err(format!(
                    "端点记录的本机进程 {} 不是 admin-server，已取消重启；可删除 output/admin/endpoint.json 后重试",
                    endpoint.pid
                ));
            }
            if let Ok(runs) = get(base, &endpoint.token, "/api/runs") {
                let ids = active_run_ids(&runs);
                if !ids.is_empty() {
                    return Err(format!(
                        "有训练正在运行（{}），请先停止后再重启服务器",
                        ids.join("、")
                    ));
                }
            }
            signal(endpoint.pid, "-TERM")?;
            if !wait_stopped(endpoint.pid, Duration::from_secs(10)) {
                signal(endpoint.pid, "-KILL")?;
                if !wait_stopped(endpoint.pid, Duration::from_secs(5)) {
                    return Err(format!(
                        "无法结束旧的 admin-server 进程 {}；已保留 endpoint.json，可稍后重试",
                        endpoint.pid
                    ));
                }
            }
            was_running = true;
        }
    }
    // 旧 endpoint 会让 `launch_server` 把旧文件当成新实例；确认旧进程退出（或本就没有）后再清除。
    if endpoint_path().is_file() {
        fs::remove_file(endpoint_path())
            .map_err(|error| format!("删除旧 endpoint.json 失败：{error}"))?;
    }
    launch_server(base)?;
    let endpoint = read_endpoint_until(Instant::now() + Duration::from_secs(10))
        .ok_or_else(|| "admin-server 已启动但未写出 endpoint.json".to_string())?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match get(base, &endpoint.token, "/api/health") {
            Ok(_) => {
                return Ok(RestartOutcome {
                    was_running,
                    pid: endpoint.pid,
                });
            }
            Err(error) => {
                if Instant::now() >= deadline {
                    return Err(format!(
                        "admin-server 已启动但健康检查未通过（token 可能不一致）：{error}"
                    ));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// 从客户端地址取服务端监听地址；缺省端口 8790。
///
/// admin-server 只接受数字 IP，`localhost` 必须映射成 `127.0.0.1`。
pub fn server_bind(base: &str) -> String {
    let normalized = normalize_base(base);
    let url = reqwest::Url::parse(&normalized).ok();
    let host = match url.as_ref().and_then(|url| url.host_str()) {
        Some(host)
            if host.eq_ignore_ascii_case("localhost")
                || host.eq_ignore_ascii_case(LOCAL_ALIAS_HOST) =>
        {
            "127.0.0.1".to_string()
        }
        Some(host) if !host.is_empty() => {
            if host.contains(':') && !host.starts_with('[') {
                format!("[{host}]")
            } else {
                host.to_string()
            }
        }
        _ => "127.0.0.1".to_string(),
    };
    let port = url.as_ref().and_then(|url| url.port()).unwrap_or(8790);
    format!("{host}:{port}")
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
        "DELETE" => client()
            .delete(&url)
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

pub fn delete(base: &str, token: &str, path: &str) -> Result<Value, String> {
    send("DELETE", base, token, path, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_adds_scheme_and_strips_slash() {
        assert_eq!(normalize_base("127.0.0.1:8790/"), "http://127.0.0.1:8790");
        assert_eq!(normalize_base("http://x:1"), "http://x:1");
        assert_eq!(normalize_base("  "), DEFAULT_BASE);
    }

    #[test]
    fn bind_from_base() {
        assert_eq!(server_bind("http://127.0.0.1:8791"), "127.0.0.1:8791");
        assert_eq!(server_bind("http://localhost"), "127.0.0.1:8790");
        assert_eq!(server_bind("http://localhost:8792"), "127.0.0.1:8792");
        assert_eq!(server_bind("http://mac.sgponte"), "127.0.0.1:8790");
        assert_eq!(server_bind("http://mac.sgponte:8792"), "127.0.0.1:8792");
        assert_eq!(server_bind("http://[::1]:8790"), "[::1]:8790");
        assert_eq!(server_bind("http://[::1]"), "[::1]:8790");
    }

    #[test]
    fn loopback_detection() {
        assert!(is_loopback("http://127.0.0.1:8790"));
        assert!(is_loopback("http://localhost:8790"));
        assert!(is_loopback("http://[::1]:8790"));
        assert!(is_loopback(DEFAULT_BASE));
        assert!(is_loopback("http://MAC.SGPONTE:8790"));
        assert!(!is_loopback("http://10.0.0.2:8790"));
        assert!(!is_loopback("http://[::2]:8790"));
    }

    #[test]
    fn endpoint_parse_requires_pid_and_port() {
        assert_eq!(
            parse_endpoint(br#"{"pid": 7, "port": 8790, "token": "abc"}"#),
            Some(Endpoint {
                pid: 7,
                port: 8790,
                token: "abc".to_string(),
            })
        );
        assert_eq!(parse_endpoint(br#"{"port": 8790, "token": "abc"}"#), None);
        assert_eq!(parse_endpoint(br#"{"pid": 0, "port": 8790}"#), None);
        assert_eq!(parse_endpoint(br#"{"pid": 7, "port": "x"}"#), None);
        assert_eq!(parse_endpoint(b"not json"), None);
    }

    #[test]
    fn zombie_and_dead_states() {
        assert!(stat_is_dead("Z"));
        assert!(stat_is_dead("Z+"));
        assert!(stat_is_dead("X"));
        assert!(stat_is_dead(""));
        assert!(!stat_is_dead("S"));
        assert!(!stat_is_dead("S+"));
        assert!(!stat_is_dead("R+"));
    }

    #[test]
    fn process_probe_parsing() {
        let probe = parse_process_probe("S+   /path/to/admin-server serve --bind 127.0.0.1:8790\n");
        assert_eq!(
            probe,
            Some(ProcessProbe {
                stat: "S+".to_string(),
                command: "/path/to/admin-server serve --bind 127.0.0.1:8790".to_string(),
            })
        );
        assert!(is_admin_server_command("/path/to/admin-server serve"));
        assert!(!is_admin_server_command("python3 train.py"));
    }

    #[test]
    fn process_running_checks_self_and_absent_pid() {
        assert!(process_running(std::process::id()));
        assert!(!process_running(u32::MAX - 1));
    }

    #[test]
    fn active_runs_only_include_unfinished() {
        let runs = serde_json::json!([
            {"run_id": "a", "status": "running"},
            {"run_id": "b", "status": "pending"},
            {"run_id": "c", "status": "completed"},
            {"run_id": "d", "status": "failed"}
        ]);
        assert_eq!(active_run_ids(&runs), vec!["a", "b"]);
        assert!(active_run_ids(&serde_json::json!([])).is_empty());
        assert!(active_run_ids(&Value::Null).is_empty());
    }

    #[test]
    fn restart_rejects_non_loopback() {
        let error = restart_server("http://10.0.0.2:8790").unwrap_err();
        assert!(error.contains("本机"), "{error}");
    }
}
