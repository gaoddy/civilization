//! 训练进度：记录已跑局数，供续训只补剩余局数。
//!
//! 文件放在训练运行目录（`<阶段>/run/progress.json`），与检查点同目录。
//! 每批采样前原子替换一次；中断时最多重跑最后一批，不会跳过未训练的局。
//! 续训开始前先读它：`--resume` 没有进度记录时直接报错，避免把旧的
//! 「再跑满全部局数」语义当成默认行为。

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 进度文件名；与检查点、退火计划放在同一个运行目录。
pub const PROGRESS_FILE: &str = "progress.json";

/// 训练进度。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunProgress {
    #[serde(default = "default_schema")]
    pub schema: u32,
    /// 已完成的训练局数。
    pub episodes_done: usize,
    /// 已完成的更新次数（用于续训时接着编号快照与日志）。
    #[serde(default)]
    pub updates: usize,
}

fn default_schema() -> u32 {
    1
}

impl RunProgress {
    pub fn new(episodes_done: usize, updates: usize) -> Self {
        Self {
            schema: default_schema(),
            episodes_done,
            updates,
        }
    }
}

/// 进度文件路径。
pub fn progress_path(run_dir: &Path) -> PathBuf {
    run_dir.join(PROGRESS_FILE)
}

/// 读取进度；文件不存在返回 `None`。
pub fn load(run_dir: &Path) -> io::Result<Option<RunProgress>> {
    let path = progress_path(run_dir);
    match std::fs::read(&path) {
        Ok(data) => serde_json::from_slice(&data)
            .map(Some)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// 原子写入进度：先写临时文件再改名，中断不会留下半截 JSON。
pub fn save(run_dir: &Path, progress: &RunProgress) -> io::Result<()> {
    let path = progress_path(run_dir);
    let tmp = run_dir.join(format!("{PROGRESS_FILE}.tmp"));
    let body = serde_json::to_vec(progress)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    std::fs::write(&tmp, body)?;
    std::fs::rename(&tmp, &path)
}

/// 删除进度文件；不存在时视为成功。
pub fn clear(run_dir: &Path) -> io::Result<()> {
    match std::fs::remove_file(progress_path(run_dir)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("系统时钟")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "ai-train-progress-{tag}-{}-{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn progress_round_trips_and_replaces_atomically() {
        let dir = unique_dir("round-trip");
        std::fs::create_dir_all(&dir).expect("创建目录");
        assert_eq!(load(&dir).expect("读取空目录"), None);
        save(&dir, &RunProgress::new(24, 3)).expect("写入进度");
        assert_eq!(load(&dir).expect("读取进度"), Some(RunProgress::new(24, 3)));
        assert!(!dir.join("progress.json.tmp").exists());
        save(&dir, &RunProgress::new(32, 4)).expect("覆盖进度");
        assert_eq!(
            load(&dir).expect("再次读取").map(|p| p.episodes_done),
            Some(32)
        );
        clear(&dir).expect("删除进度");
        assert_eq!(load(&dir).expect("删除后读取"), None);
        clear(&dir).expect("重复删除不报错");
        std::fs::remove_dir_all(&dir).expect("清理目录");
    }

    #[test]
    fn progress_rejects_corrupt_file() {
        let dir = unique_dir("corrupt");
        std::fs::create_dir_all(&dir).expect("创建目录");
        std::fs::write(progress_path(&dir), b"{").expect("写坏文件");
        assert!(load(&dir).is_err());
        std::fs::remove_dir_all(&dir).expect("清理目录");
    }
}
