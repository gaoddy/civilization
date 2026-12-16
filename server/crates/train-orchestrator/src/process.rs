//! 训练子进程的启动、存活探测与停止。
//!
//! 训练进程放在独立进程组与会话中，停止时对整组发信号；
//! 服务端或客户端退出不影响训练继续运行。

use std::fs::OpenOptions;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use crate::model::ProcessInfo;

/// 启动训练子进程并重定向 stdout/stderr 到日志。
///
/// 返回的子进程句柄只用于等待；训练本身独立于服务端运行，
/// 服务端退出后由 `run-meta.json` 的 PID 恢复监控。
pub fn spawn_training(
    program: &Path,
    args: &[String],
    log_path: &Path,
    catalog_hash: &str,
) -> Result<tokio::process::Child, String> {
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("创建日志目录失败：{error}"))?;
    }
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .map_err(|error| format!("打开日志失败 {}：{error}", log_path.display()))?;
    let stderr = log
        .try_clone()
        .map_err(|error| format!("复制日志句柄失败：{error}"))?;

    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .env("CIVILIZATION_CATALOG_HASH", catalog_hash)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(stderr));
    // 独立会话：服务端/终端退出时不向训练进程组转发 SIGHUP。
    // SAFETY: `setsid` 是 async-signal-safe 的系统调用；pre_exec 闭包只调用它，
    // 不分配内存、不加锁，失败时返回的错误由标准库转交。
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
        .kill_on_drop(false)
        .spawn()
        .map_err(|error| format!("启动训练进程失败：{error}"))
}

/// 用 `kill(pid, 0)` 判断进程是否存在；权限不足也视为存在。
pub fn is_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    // SAFETY: `kill` 只读取/发送信号，不涉及内存访问。
    let result = unsafe { libc::kill(pid as libc::pid_t, 0) };
    result == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// 读取训练进程组的 CPU、RSS 与已用时长；进程不存在时返回全空。
///
/// 进程树按同一进程组累计：`ai-train` 与它启动的 Python worker 共享 pgid。
pub fn probe(pid: u32) -> ProcessInfo {
    if !is_alive(pid) {
        return ProcessInfo {
            alive: false,
            pid: Some(pid).filter(|pid| *pid != 0),
            ..ProcessInfo::default()
        };
    }
    let output = std::process::Command::new("ps")
        .args(["-A", "-o", "pid=,pgid=,%cpu=,rss=,etime=,command="])
        .output();
    let Ok(output) = output else {
        return ProcessInfo {
            alive: true,
            pid: Some(pid),
            ..ProcessInfo::default()
        };
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let rows: Vec<(u32, u32, f64, u64, String)> = text
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            Some((
                fields.next()?.parse().ok()?,
                fields.next()?.parse().ok()?,
                fields.next()?.parse().ok()?,
                fields.next()?.parse().ok()?,
                fields.next()?.to_string(),
            ))
        })
        .collect();
    let Some(main) = rows.iter().find(|row| row.0 == pid) else {
        return ProcessInfo {
            alive: true,
            pid: Some(pid),
            ..ProcessInfo::default()
        };
    };
    let pgid = main.1;
    let mut cpu = 0.0f64;
    let mut rss_kib = 0u64;
    for row in rows.iter().filter(|row| row.1 == pgid) {
        cpu += row.2;
        // `ps` 的 rss 单位是 KiB。
        rss_kib = rss_kib.saturating_add(row.3);
    }
    ProcessInfo {
        alive: true,
        pid: Some(pid),
        pgid: Some(pgid),
        cpu_percent: Some(cpu),
        rss_bytes: Some(rss_kib * 1024),
        elapsed: Some(main.4.clone()),
    }
}

/// 读取路径所在文件系统当前可用空间（字节）；读取失败时返回空。
pub fn disk_free_bytes(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
    // SAFETY: `statvfs` 只写入传入的缓冲区，`c_path` 以 NUL 结尾。
    let result = unsafe { libc::statvfs(c_path.as_ptr(), stat.as_mut_ptr()) };
    if result != 0 {
        return None;
    }
    // SAFETY: `statvfs` 返回 0 时已初始化全部字段。
    let stat = unsafe { stat.assume_init() };
    let bytes = u128::from(stat.f_bavail) * u128::from(stat.f_frsize);
    u64::try_from(bytes).ok()
}

/// 向进程组发送信号；返回是否发送成功。
pub fn signal_group(pgid: u32, signal: libc::c_int) -> bool {
    if pgid == 0 {
        return false;
    }
    // SAFETY: 负 PID 表示向整个进程组发信号；只发送信号，不访问内存。
    unsafe { libc::kill(-(pgid as libc::pid_t), signal) == 0 }
}

/// 停止训练：先 `SIGTERM`，10 秒内未退出再 `SIGKILL`。
///
/// 返回是否在超时前退出（`SIGKILL` 后仍执行一次确认）。
pub async fn stop_training(pid: u32, pgid: u32) -> bool {
    if !is_alive(pid) {
        return true;
    }
    signal_group(pgid, libc::SIGTERM);
    if wait_exit(pid, Duration::from_secs(10)).await {
        return true;
    }
    signal_group(pgid, libc::SIGKILL);
    wait_exit(pid, Duration::from_secs(5)).await
}

async fn wait_exit(pid: u32, timeout: Duration) -> bool {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if !is_alive(pid) {
            return true;
        }
        if tokio::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_free_bytes_reads_existing_filesystem() {
        let free = disk_free_bytes(Path::new(".")).expect("当前目录所在文件系统可读");
        assert!(free > 0, "可用空间应大于 0：{free}");
    }

    #[test]
    fn disk_free_bytes_returns_none_for_missing_path() {
        assert!(disk_free_bytes(Path::new("/definitely/missing/path")).is_none());
    }
}
