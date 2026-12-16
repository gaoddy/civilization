//! 训练任务执行管理者：独立常驻进程，独占训练编排与训练 REST 接口。
//!
//! 单实例锁与端点文件位于 `output/admin/supervisor.{lock,json}`；启动时先恢复
//! 未完成的 run（挂接存活进程或自动阶段内续跑），再开始对外服务。

use std::fs;
use std::fs::OpenOptions;
use std::io::Read;
use std::net::IpAddr;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::Hub;
use crate::model;
use crate::run_dir::{HubPaths, now_string};

/// 执行管理者端点文件 `output/admin/supervisor.json`。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupervisorEndpoint {
    pub schema: u32,
    pub bind: String,
    pub port: u16,
    pub token: String,
    pub pid: u32,
    #[serde(default)]
    pub started_at: String,
}

impl SupervisorEndpoint {
    /// 客户端连接用的主机名：回环地址统一用 `127.0.0.1`。
    pub fn host(&self) -> String {
        self.bind
            .parse::<IpAddr>()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|_| "127.0.0.1".to_string())
    }
}

/// 读取或生成访问令牌；文件权限 `0600`。
pub fn load_or_create_token(paths: &HubPaths) -> Result<String, String> {
    let path = paths.token_path();
    if let Ok(token) = fs::read_to_string(&path) {
        let token = token.trim().to_string();
        if !token.is_empty() {
            return Ok(token);
        }
    }
    let token = random_hex()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建状态目录失败：{error}"))?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(|error| format!("写入令牌失败 {}：{error}", path.display()))?;
    use std::io::Write;
    file.write_all(token.as_bytes())
        .map_err(|error| format!("写入令牌失败：{error}"))?;
    Ok(token)
}

fn random_hex() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    let mut file =
        fs::File::open("/dev/urandom").map_err(|error| format!("读取随机数失败：{error}"))?;
    file.read_exact(&mut bytes)
        .map_err(|error| format!("读取随机数失败：{error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// 解析监听地址；返回 `(bind, port)`。
pub fn parse_bind(value: &str) -> Result<(IpAddr, u16), String> {
    let address: std::net::SocketAddr = value
        .parse()
        .map_err(|_| format!("无法解析监听地址：{value}"))?;
    Ok((address.ip(), address.port()))
}

/// 判断监听地址是否为回环地址。
pub fn is_loopback(ip: &IpAddr) -> bool {
    ip.is_loopback()
}

/// 仓库根是否具备训练入口（供启动检查）。
pub fn repo_looks_valid(repo_root: &Path) -> bool {
    repo_root.join("server").is_dir()
}

/// 写执行管理者端点文件；只对本机有意义。
pub fn write_endpoint(paths: &HubPaths, bind: &str, port: u16, token: &str) -> Result<(), String> {
    let path = paths.supervisor_endpoint_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建状态目录失败：{error}"))?;
    }
    let data = serde_json::to_vec_pretty(&SupervisorEndpoint {
        schema: model::SCHEMA_VERSION,
        bind: bind.to_string(),
        port,
        token: token.to_string(),
        pid: std::process::id(),
        started_at: now_string(),
    })
    .map_err(|error| format!("序列化端点失败：{error}"))?;
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(|error| format!("写入端点失败 {}：{error}", path.display()))?;
    use std::io::Write;
    file.write_all(&data)
        .map_err(|error| format!("写入端点失败：{error}"))
}

/// 读取执行管理者端点文件。
pub fn read_endpoint(paths: &HubPaths) -> Result<SupervisorEndpoint, String> {
    let path = paths.supervisor_endpoint_path();
    let data = fs::read(&path)
        .map_err(|error| format!("读取执行管理者端点失败 {}：{error}", path.display()))?;
    serde_json::from_slice(&data).map_err(|error| format!("解析执行管理者端点失败：{error}"))
}

/// 单实例锁：持有返回的文件即持有 `flock`；进程退出自动释放。
pub fn acquire_lock(paths: &HubPaths) -> Result<fs::File, String> {
    let path = paths.supervisor_lock_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建状态目录失败：{error}"))?;
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|error| format!("打开执行管理者锁失败 {}：{error}", path.display()))?;
    // SAFETY: `flock` 只操作文件描述符，不访问内存；锁随文件关闭释放。
    let locked = unsafe {
        libc::flock(
            std::os::fd::AsRawFd::as_raw_fd(&file),
            libc::LOCK_EX | libc::LOCK_NB,
        )
    };
    if locked != 0 {
        return Err(format!(
            "已有训练任务执行管理者在使用 {}，本进程退出",
            path.display()
        ));
    }
    Ok(file)
}

/// 在独立会话中拉起执行管理者进程（供客户端自动拉起）。
pub fn spawn_detached(paths: &HubPaths, bind: &str) -> Result<(), String> {
    let binary = paths.train_orchestrator_bin();
    if !binary.is_file() {
        return Err(format!(
            "缺少执行管理者二进制 {}，请先执行 make admin-build",
            binary.display()
        ));
    }
    let log_path = paths.supervisor_log_path();
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建日志目录失败：{error}"))?;
    }
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|error| format!("打开执行管理者日志失败 {}：{error}", log_path.display()))?;
    let stderr = log
        .try_clone()
        .map_err(|error| format!("复制日志句柄失败：{error}"))?;
    let mut command = std::process::Command::new(&binary);
    command
        .args(["serve", "--repo-root"])
        .arg(&paths.repo_root)
        .args(["--bind", bind])
        .current_dir(&paths.repo_root)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(log))
        .stderr(std::process::Stdio::from(stderr));
    use std::os::unix::process::CommandExt;
    // SAFETY: `setsid` 是 async-signal-safe 的系统调用；pre_exec 闭包只调用它。
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("启动执行管理者失败：{error}"))
}

/// 默认监听地址。
pub const DEFAULT_BIND: &str = "127.0.0.1:8791";

/// 启动执行管理者：加锁、写端点、恢复未完成 run，再开始对外服务。
pub async fn serve(
    repo_root: PathBuf,
    bind: String,
    explicit_token: Option<String>,
) -> Result<(), String> {
    if !repo_looks_valid(&repo_root) {
        return Err(format!(
            "仓库根 {} 下没有 server/ 目录，请用 --repo-root 指定文明战旗仓库",
            repo_root.display()
        ));
    }
    let paths = HubPaths::new(&repo_root);
    let (ip, port) = parse_bind(&bind)?;
    let loopback = is_loopback(&ip);
    if !loopback && explicit_token.is_none() {
        return Err(format!(
            "监听非回环地址 {bind} 必须显式提供 --token 或 ADMIN_TOKEN"
        ));
    }
    let token = match explicit_token {
        Some(token) => token,
        None => load_or_create_token(&paths)?,
    };
    let _lock = acquire_lock(&paths)?;
    let listener = tokio::net::TcpListener::bind((ip, port))
        .await
        .map_err(|error| format!("监听 {bind} 失败：{error}"))?;
    let local = listener
        .local_addr()
        .map_err(|error| format!("读取监听地址失败：{error}"))?;
    write_endpoint(&paths, &local.ip().to_string(), local.port(), &token)?;
    let hub = Arc::new(Hub::new(HubPaths::new(&repo_root), token));
    let notes = crate::orchestrator::recover(hub.clone()).await;
    for note in &notes {
        println!("train-orchestrator: {note}");
    }
    println!(
        "train-orchestrator: 执行管理者监听 http://{}，仓库 {}",
        local,
        repo_root.display()
    );
    axum::serve(listener, crate::api::router(hub))
        .await
        .map_err(|error| format!("服务退出：{error}"))
}
