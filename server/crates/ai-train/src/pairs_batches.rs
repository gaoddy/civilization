//! 棋盘对采样批次：把启发式对局采样按批落盘，供 `board-pairs --resume` 续跑。
//!
//! 每批写完一个文件再原子更新 `pairs-progress.json`；续跑只重跑未落盘的批次，
//! 收齐全部批次后按同一随机流洗牌、配对与写观测，产物与不中断运行逐字段一致。

use std::fs;
use std::path::{Path, PathBuf};

use rule_engine::data::Catalog;
use serde::{Deserialize, Serialize};

use crate::board_pairs::{BoardSample, SampleRecord};

/// 每批采样的局数；续跑最多重跑最后一批。
pub const PAIRS_BATCH_GAMES: usize = 1000;
/// 批次文件目录名。
pub const BATCHES_DIR: &str = "pairs-batches";
/// 进度文件名。
pub const PROGRESS_FILE: &str = "pairs-progress.json";

/// 采样进度：续跑时校验参数一致后从下一批继续。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairsProgress {
    pub schema: u32,
    pub games: usize,
    pub seed: u64,
    pub batches_done: usize,
}

fn batch_path(dir: &Path, index: usize) -> PathBuf {
    dir.join(BATCHES_DIR).join(format!("batch-{index}.jsonl"))
}

fn progress_path(dir: &Path) -> PathBuf {
    dir.join(PROGRESS_FILE)
}

/// 读取进度记录；文件不存在返回 `None`。
pub fn read_progress(dir: &Path) -> Result<Option<PairsProgress>, String> {
    let path = progress_path(dir);
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|error| format!("进度记录 {} 损坏：{error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("读取进度记录 {} 失败：{error}", path.display())),
    }
}

/// 原子写入进度记录。
pub fn write_progress(dir: &Path, progress: &PairsProgress) -> Result<(), String> {
    let text = serde_json::to_string(progress)
        .map_err(|error| format!("序列化棋盘对进度失败：{error}"))?;
    write_atomic(&progress_path(dir), &text)
}

/// 原子写入一批样本。
pub fn write_batch(dir: &Path, index: usize, samples: &[BoardSample]) -> Result<(), String> {
    let path = batch_path(dir, index);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建目录失败：{error}"))?;
    }
    let mut text = String::new();
    for sample in samples {
        text.push_str(
            &serde_json::to_string(&SampleRecord::from_sample(sample))
                .map_err(|error| format!("序列化样本失败：{error}"))?,
        );
        text.push('\n');
    }
    write_atomic(&path, &text)
}

/// 读取前 `batches_done` 批样本，按批次与写入顺序还原棋盘池。
pub fn load_batches(
    dir: &Path,
    catalog: &Catalog,
    progress: &PairsProgress,
) -> Result<Vec<BoardSample>, String> {
    let mut samples = Vec::new();
    let mut next_id = 1u64;
    for batch in 0..progress.batches_done {
        let path = batch_path(dir, batch);
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("缺少批次文件 {}：{error}", path.display()))?;
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let record: SampleRecord = serde_json::from_str(line)
                .map_err(|error| format!("批次文件 {} 损坏：{error}", path.display()))?;
            samples.push(record.into_sample(catalog, &mut next_id));
        }
    }
    Ok(samples)
}

/// 清理批次目录与进度文件。
pub fn clear(dir: &Path) {
    let _ = fs::remove_dir_all(dir.join(BATCHES_DIR));
    let _ = fs::remove_file(progress_path(dir));
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text).map_err(|error| format!("写入 {} 失败：{error}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|error| format!("替换 {} 失败：{error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board_pairs::{generate_pairs, pair_pool, sample_games};

    fn catalog() -> Catalog {
        Catalog::from_json(
            include_str!("../../../data/current/cards.json"),
            include_str!("../../../data/current/heroes.json"),
            include_str!("../../../data/current/skills.json"),
            include_str!("../../../data/current/config.json"),
            include_str!("../../../data/current/taxonomy.json"),
        )
        .expect("卡表")
    }

    fn fingerprint(pairs: &[crate::board_pairs::BoardPair]) -> Vec<String> {
        pairs
            .iter()
            .map(|pair| {
                serde_json::to_string(&(
                    SampleRecord::from_sample(&pair.a),
                    SampleRecord::from_sample(&pair.b),
                    pair.a_wins,
                ))
                .expect("序列化")
            })
            .collect()
    }

    /// 中断后按批次续跑，收齐后的棋盘对与不中断运行逐对一致。
    #[test]
    fn resume_from_saved_batches_matches_full_run() {
        let catalog = catalog();
        let dir = std::env::temp_dir().join(format!(
            "ai-train-pairs-batches-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("时钟")
                .as_nanos()
        ));
        fs::create_dir_all(&dir).expect("创建目录");
        let first = sample_games(&catalog, 0, 0, 2, 1);
        write_batch(&dir, 0, &first).expect("写第一批");
        write_progress(
            &dir,
            &PairsProgress {
                schema: 1,
                games: 4,
                seed: 0,
                batches_done: 1,
            },
        )
        .expect("写进度");

        let progress = read_progress(&dir).expect("读进度").expect("进度存在");
        let mut samples = load_batches(&dir, &catalog, &progress).expect("读批次");
        samples.extend(sample_games(&catalog, 0, 2, 4, 1));
        let resumed = pair_pool(&catalog, 0, samples);
        let full = generate_pairs(&catalog, 4, 0);
        assert_eq!(fingerprint(&resumed), fingerprint(&full));

        clear(&dir);
        assert!(read_progress(&dir).expect("读进度").is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
