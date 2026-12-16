//! 管理平台服务端：卡牌数据、卡面与训练路由转发。
//!
//! 训练编排由独立常驻的执行管理者（`train-orchestrator serve`）负责，
//! 本进程只保留卡牌、卡面与自身端点状态文件。

pub mod api;
pub mod cards;
pub mod face;

pub use train_orchestrator::supervisor::{
    is_loopback, load_or_create_token, parse_bind, repo_looks_valid,
};
pub use train_orchestrator::{
    Hub, HubError, catalog, client, error, log_tail, model, orchestrator, process, report, run_dir,
    stages, stats, supervisor,
};

use std::fs;
use std::fs::OpenOptions;
use std::os::unix::fs::OpenOptionsExt;

use serde_json::json;

use crate::run_dir::HubPaths;

/// 构造带卡面目录的服务端状态。
pub fn new_hub(paths: HubPaths, token: String) -> Hub {
    let card_face_dir = face::resolve_dir(&paths.repo_root);
    Hub::new(paths, token).with_card_face_dir(card_face_dir)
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
