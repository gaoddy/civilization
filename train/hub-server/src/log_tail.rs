//! 日志尾部读取：从文件末尾按块倒读，避免把整份训练日志读进内存。

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const CHUNK: usize = 64 * 1024;

/// 读取日志尾部 `lines` 行；文件不存在时返回空串。
pub fn tail(path: &Path, lines: usize) -> String {
    let Ok(mut file) = File::open(path) else {
        return String::new();
    };
    let Ok(length) = file.metadata().map(|metadata| metadata.len()) else {
        return String::new();
    };
    let mut offset = length;
    let mut data = Vec::new();
    while offset > 0 {
        let read = CHUNK.min(offset as usize);
        offset -= read as u64;
        if file.seek(SeekFrom::Start(offset)).is_err() {
            break;
        }
        let mut buffer = vec![0u8; read];
        if file.read_exact(&mut buffer).is_err() {
            break;
        }
        buffer.extend_from_slice(&data);
        data = buffer;
        if data.iter().filter(|byte| **byte == b'\n').count() > lines {
            break;
        }
    }
    let text = String::from_utf8_lossy(&data).to_string();
    let collected: Vec<&str> = text.lines().collect();
    let start = collected.len().saturating_sub(lines);
    collected[start..].join("\n")
}

/// 当前 run 的日志路径：新日志优先，旧 run 回退 `ai-all-<run_id>.log`。
pub fn resolve_log(paths: &crate::run_dir::HubPaths, branch: &str, run_id: &str) -> PathBuf {
    let current = paths.log_path(branch, run_id);
    if current.is_file() {
        return current;
    }
    let legacy = paths.legacy_log_path(branch, run_id);
    if legacy.is_file() {
        return legacy;
    }
    current
}
