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

/// 续训起始局数：检查点与进度记录的局数可能错开，续训以检查点状态为准。
///
/// - 进度记录每批采样前就前进，检查点每 N 轮才落一次，所以中断时进度可能
///   领先检查点（检查点之后训练过的批次不在已恢复的状态里），续训要回退到
///   检查点的局数补跑中间差额；
/// - 反过来检查点也可能领先进度（批次训练完写检查点后还没来得及写下一条
///   进度就中断），此时那几局已经算进检查点状态，不应重跑。
/// - 旧检查点没有 `episodes_done` 元数据时 `checkpoint` 为 `None`，回落到
///   进度记录的局数，保持旧续训行为。
pub fn resume_start(saved: usize, checkpoint: Option<usize>) -> ResumeStart {
    ResumeStart {
        episodes: checkpoint.unwrap_or(saved),
        saved,
    }
}

/// 续训起始局数的计算结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResumeStart {
    /// 本次续训起始局数。
    pub episodes: usize,
    /// 进度记录里的已完成局数；与 `episodes` 不同说明按检查点对齐过。
    pub saved: usize,
}

/// 删除进度文件；不存在时视为成功。
pub fn clear(run_dir: &Path) -> io::Result<()> {
    match std::fs::remove_file(progress_path(run_dir)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// 打印统一格式的阶段进度行：`进度[阶段名]：已完成/总数 单位（说明）`。
///
/// 管理端按 `进度[阶段名]` 解析阶段卡片里的运行中进度；改格式要同步
/// `admin-server` 的进度解析器。
pub fn print_progress(stage: &str, done: usize, total: usize, unit: &str, detail: Option<&str>) {
    match detail.filter(|text| !text.is_empty()) {
        Some(detail) => println!("进度[{stage}]：{done}/{total} {unit}（{detail}）"),
        None => println!("进度[{stage}]：{done}/{total} {unit}"),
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

    #[test]
    fn resume_start_rolls_back_to_checkpoint_episodes() {
        let start = resume_start(1552, Some(1400));
        assert_eq!(
            start,
            ResumeStart {
                episodes: 1400,
                saved: 1552,
            },
            "进度领先检查点时回退到检查点补跑"
        );
    }

    #[test]
    fn resume_start_keeps_checkpoint_when_checkpoint_is_ahead() {
        let start = resume_start(1544, Some(1552));
        assert_eq!(
            start,
            ResumeStart {
                episodes: 1552,
                saved: 1544,
            },
            "检查点已包含这 8 局，不应重跑"
        );
    }

    #[test]
    fn resume_start_falls_back_to_progress_for_old_checkpoint() {
        let start = resume_start(1552, None);
        assert_eq!(
            start,
            ResumeStart {
                episodes: 1552,
                saved: 1552,
            },
            "旧检查点没有局数元数据，按进度记录续训"
        );
    }
}
