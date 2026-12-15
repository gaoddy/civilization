//! 管理平台服务端库：训练 run 目录、编排、进程、统计、报告、卡牌数据与 REST 接口。
//!
//! 二进制入口见 `main.rs`；本文件只负责把各模块装配成一个可测试的 `Hub`。

pub mod api;
pub mod cards;
pub mod catalog;
pub mod error;
pub mod face;
pub mod log_tail;
pub mod model;
pub mod orchestrator;
pub mod process;
pub mod report;
pub mod run_dir;
pub mod stages;
pub mod stats;

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::json;

use crate::run_dir::HubPaths;

/// 服务端共享状态。
pub struct Hub {
    pub paths: HubPaths,
    pub token: String,
    /// 本进程内正在启动或运行的 run；进程存活判断仍以 PID 为准。
    pub active: Mutex<HashSet<String>>,
    /// 卡面目录；未找到时 `/api/cards/{id}/face` 返回 404。
    pub card_face_dir: Option<Arc<PathBuf>>,
}

impl Hub {
    pub fn new(paths: HubPaths, token: String) -> Self {
        let card_face_dir = face::resolve_dir(&paths.repo_root);
        Self {
            paths,
            token,
            active: Mutex::new(HashSet::new()),
            card_face_dir,
        }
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

/// 写 `endpoint.json`；只对本机有意义。
pub fn write_endpoint(paths: &HubPaths, bind: &str, port: u16, token: &str) -> Result<(), String> {
    let path = paths.endpoint_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建状态目录失败：{error}"))?;
    }
    let data = serde_json::to_vec_pretty(&json!({
        "schema": model::SCHEMA_VERSION,
        "bind": bind,
        "port": port,
        "token": token,
        "pid": std::process::id(),
        "started_at": run_dir::now_string(),
    }))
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

/// 单实例锁：持有返回的文件即持有 `flock`；进程退出自动释放。
pub fn acquire_lock(paths: &HubPaths) -> Result<fs::File, String> {
    let path = paths.lock_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建状态目录失败：{error}"))?;
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|error| format!("打开实例锁失败 {}：{error}", path.display()))?;
    // SAFETY: `flock` 只操作文件描述符，不访问内存；锁随文件关闭释放。
    let locked = unsafe {
        libc::flock(
            std::os::fd::AsRawFd::as_raw_fd(&file),
            libc::LOCK_EX | libc::LOCK_NB,
        )
    };
    if locked != 0 {
        return Err(format!(
            "已有 admin-server 实例在使用 {}，本进程退出",
            path.display()
        ));
    }
    Ok(file)
}

/// 解析监听地址；返回 `(bind, port)`。
pub fn parse_bind(value: &str) -> Result<(std::net::IpAddr, u16), String> {
    let address: std::net::SocketAddr = value
        .parse()
        .map_err(|_| format!("无法解析监听地址：{value}"))?;
    Ok((address.ip(), address.port()))
}

/// 判断监听地址是否为回环地址。
pub fn is_loopback(ip: &std::net::IpAddr) -> bool {
    ip.is_loopback()
}

/// 仓库根是否具备训练入口（供启动检查）。
pub fn repo_looks_valid(repo_root: &Path) -> bool {
    repo_root.join("server").is_dir()
}
