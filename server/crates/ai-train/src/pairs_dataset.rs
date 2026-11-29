//! 单座位构筑数据：读取棋盘估值数据集（`pairs.jsonl` + `obs.bin`）。
//!
//! `pairs.jsonl` 首行是表头，记录 schema、观测维度、样本数与卡表计数；
//! 其余每行是一对棋盘，`obs_a`/`obs_b` 指向 `obs.bin` 里的行号。
//! `obs.bin` 按 `a0,b0,a1,b1,...` 顺序存小端 `f32`，每行 [`OBS_DIM`] 个。

use std::fs;
use std::path::Path;

use ai_core::OBS_DIM;
use serde::Deserialize;

use crate::DATA_SCHEMA_VERSION;
use crate::board_value::TrainError;

/// 一对棋盘在 `obs.bin` 中的行号与胜负标签。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairRow {
    /// 为真表示 `obs_a` 一方获胜。
    pub a_wins: bool,
    /// 第一份观测的行号；按布局应为 `2 * 序号`。
    pub obs_a: usize,
    /// 第二份观测的行号；按布局应为 `2 * 序号 + 1`。
    pub obs_b: usize,
}

#[derive(Deserialize)]
struct Header {
    kind: String,
    schema: u32,
    pairs: usize,
    obs_dim: usize,
    samples: usize,
    /// 观测是否在扩展特征上做过消融；旧数据集没有该字段，按关闭处理。
    #[serde(default)]
    ablate_features: bool,
}

#[derive(Deserialize)]
struct PairLine {
    a_wins: bool,
    obs_a: usize,
    obs_b: usize,
}

/// 从棋盘估值数据集目录读取棋盘对行号与全部观测向量。
///
/// `root` 是 `board-pairs` 的产物目录，内含 `pairs.jsonl` 与 `obs.bin`。
///
/// 校验表头 `schema`、`obs_dim`、`samples` 与数据行一致，并校验
/// `obs.bin` 长度正好是 `行数 × 2 × OBS_DIM × 4` 字节；任一不符都报错，
/// 避免后续训练读到错位的观测。
pub fn read_pairs_dataset(root: &Path) -> Result<(Vec<PairRow>, Vec<f32>), TrainError> {
    let pairs_path = root.join("pairs.jsonl");
    let obs_path = root.join("obs.bin");

    let text = fs::read_to_string(&pairs_path)?;
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());

    let header_line = lines
        .next()
        .ok_or_else(|| TrainError::NoData(format!("{} 缺少表头", pairs_path.display())))?;
    let header: Header = serde_json::from_str(header_line)?;
    if header.kind != "header" {
        return Err(TrainError::NoData(format!(
            "{} 首行不是表头（kind={}）",
            pairs_path.display(),
            header.kind
        )));
    }
    if header.schema != DATA_SCHEMA_VERSION {
        return Err(TrainError::NoData(format!(
            "数据 schema 版本不符：文件为 {}，当前要求 {DATA_SCHEMA_VERSION}",
            header.schema
        )));
    }
    if header.obs_dim != OBS_DIM {
        return Err(TrainError::NoData(format!(
            "obs_dim 不符：文件为 {}，当前要求 {OBS_DIM}",
            header.obs_dim
        )));
    }
    let expected_samples = header
        .pairs
        .checked_mul(2)
        .ok_or_else(|| TrainError::NoData(format!("表头 pairs 过大：{}", header.pairs)))?;
    if header.samples != expected_samples {
        return Err(TrainError::NoData(format!(
            "表头 samples 不符：samples={}，pairs={} 应为 {expected_samples}",
            header.samples, header.pairs
        )));
    }

    let mut pairs = Vec::with_capacity(header.pairs);
    for (index, line) in lines.enumerate() {
        let row: PairLine = serde_json::from_str(line)?;
        let expected_a = index * 2;
        let expected_b = expected_a + 1;
        if row.obs_a != expected_a || row.obs_b != expected_b {
            return Err(TrainError::NoData(format!(
                "第 {index} 对行号错位：obs_a={} obs_b={}，应为 obs_a={expected_a} obs_b={expected_b}",
                row.obs_a, row.obs_b
            )));
        }
        pairs.push(PairRow {
            a_wins: row.a_wins,
            obs_a: row.obs_a,
            obs_b: row.obs_b,
        });
    }
    if pairs.len() != header.pairs {
        return Err(TrainError::NoData(format!(
            "数据行数与表头不符：表头 pairs={}，实际 {}",
            header.pairs,
            pairs.len()
        )));
    }

    let bytes = fs::read(&obs_path)?;
    let expected_bytes = pairs
        .len()
        .checked_mul(2 * OBS_DIM * std::mem::size_of::<f32>())
        .ok_or_else(|| TrainError::NoData("观测数据过大".to_string()))?;
    if bytes.len() != expected_bytes {
        return Err(TrainError::NoData(format!(
            "obs.bin 长度不符：{} 字节，按 {} 行应为 {expected_bytes} 字节",
            bytes.len(),
            pairs.len() * 2
        )));
    }
    let obs = bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect();

    Ok((pairs, obs))
}

/// 只读取棋盘估值数据集表头里的特征消融标记。
///
/// `train-board_value` 校准会用未消融的棋盘重新编码观测；若数据本身是消融口径，
/// 校准输入也必须同样置零，才能与 Python 在 `obs.bin` 上训练的口径一致。
pub fn read_ablate_features(root: &Path) -> Result<bool, TrainError> {
    let pairs_path = root.join("pairs.jsonl");
    let text = fs::read_to_string(&pairs_path)?;
    let header_line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .ok_or_else(|| TrainError::NoData(format!("{} 缺少表头", pairs_path.display())))?;
    let header: Header = serde_json::from_str(header_line)?;
    if header.kind != "header" {
        return Err(TrainError::NoData(format!(
            "{} 首行不是表头（kind={}）",
            pairs_path.display(),
            header.kind
        )));
    }
    Ok(header.ablate_features)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// 每个测试独占的临时目录；析构时删除。
    struct Fixture {
        dir: PathBuf,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    impl Fixture {
        fn new() -> Self {
            let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "ai-train-pairs-dataset-{}-{counter}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("创建测试目录");
            Self { dir }
        }

        fn path(&self) -> &Path {
            &self.dir
        }
    }

    fn header(schema: u32, pairs: usize, obs_dim: usize, samples: usize) -> String {
        format!(
            "{{\"kind\":\"header\",\"schema\":{schema},\"pairs\":{pairs},\"obs_dim\":{obs_dim},\"samples\":{samples}}}"
        )
    }

    fn pair(a_wins: bool, obs_a: usize, obs_b: usize) -> String {
        format!("{{\"a_wins\":{a_wins},\"obs_a\":{obs_a},\"obs_b\":{obs_b}}}")
    }

    /// `rows` 行观测，每行填同一个可区分的值：第 `i` 行全是 `i as f32`。
    fn obs_bytes(rows: usize) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(rows * OBS_DIM * 4);
        for row in 0..rows {
            let value = (row as f32).to_le_bytes();
            for _ in 0..OBS_DIM {
                bytes.extend_from_slice(&value);
            }
        }
        bytes
    }

    fn write(dir: &Path, header: &str, pairs: &[String], obs: &[u8]) {
        let mut text = String::new();
        text.push_str(header);
        text.push('\n');
        for line in pairs {
            text.push_str(line);
            text.push('\n');
        }
        fs::write(dir.join("pairs.jsonl"), text).expect("写 pairs.jsonl");
        fs::write(dir.join("obs.bin"), obs).expect("写 obs.bin");
    }

    fn write_then_read_fixture(pairs: usize) -> (Vec<PairRow>, Vec<f32>) {
        let fixture = Fixture::new();
        let lines: Vec<String> = (0..pairs)
            .map(|i| pair(i % 2 == 0, i * 2, i * 2 + 1))
            .collect();
        write(
            fixture.path(),
            &header(DATA_SCHEMA_VERSION, pairs, OBS_DIM, pairs * 2),
            &lines,
            &obs_bytes(pairs * 2),
        );
        read_pairs_dataset(fixture.path()).expect("读取 fixture")
    }

    #[test]
    fn obs_rows_are_laid_out_pairwise() {
        let (pairs, obs) = write_then_read_fixture(3);
        assert_eq!(pairs.len(), 3);
        assert_eq!(obs.len(), 3 * 2 * ai_core::OBS_DIM);
        assert_eq!(pairs[1].obs_a, 2);
        assert_eq!(pairs[1].obs_b, 3);
        // 行序按 a0,b0,a1,b1,...：第 2 行（pair 1 的 a）全为 2.0。
        assert_eq!(obs[2 * OBS_DIM], 2.0);
        assert_eq!(obs[3 * OBS_DIM], 3.0);
    }

    #[test]
    fn rejects_obs_dim_mismatch() {
        let fixture = Fixture::new();
        write(
            fixture.path(),
            &header(DATA_SCHEMA_VERSION, 1, OBS_DIM + 1, 2),
            &[pair(true, 0, 1)],
            &obs_bytes(2),
        );
        let error = read_pairs_dataset(fixture.path()).expect_err("维度不符应报错");
        assert!(error.to_string().contains("obs_dim"), "{error}");
    }

    #[test]
    fn rejects_truncated_obs_file() {
        let fixture = Fixture::new();
        write(
            fixture.path(),
            &header(DATA_SCHEMA_VERSION, 1, OBS_DIM, 2),
            &[pair(true, 0, 1)],
            &obs_bytes(1),
        );
        let error = read_pairs_dataset(fixture.path()).expect_err("文件截断应报错");
        assert!(error.to_string().contains("长度"), "{error}");
    }

    #[test]
    fn rejects_unknown_schema_version() {
        let fixture = Fixture::new();
        write(
            fixture.path(),
            &header(DATA_SCHEMA_VERSION - 1, 1, OBS_DIM, 2),
            &[pair(true, 0, 1)],
            &obs_bytes(2),
        );
        let error = read_pairs_dataset(fixture.path()).expect_err("版本不符应报错");
        assert!(error.to_string().contains("schema"), "{error}");
    }

    #[test]
    fn rejects_missorted_obs_rows() {
        let fixture = Fixture::new();
        write(
            fixture.path(),
            &header(DATA_SCHEMA_VERSION, 1, OBS_DIM, 2),
            &[pair(true, 1, 0)],
            &obs_bytes(2),
        );
        let error = read_pairs_dataset(fixture.path()).expect_err("行号错位应报错");
        assert!(error.to_string().contains("obs_a"), "{error}");
    }

    #[test]
    fn reads_ablation_flag_from_header_with_default_off() {
        let fixture = Fixture::new();
        let with_flag = format!(
            "{{\"kind\":\"header\",\"schema\":{DATA_SCHEMA_VERSION},\"pairs\":0,\"obs_dim\":{OBS_DIM},\"samples\":0,\"ablate_features\":true}}"
        );
        write(fixture.path(), &with_flag, &[], &[]);
        assert!(
            read_ablate_features(fixture.path()).expect("读取消融标记"),
            "header 里的 true 应被读出"
        );

        // 旧数据集没有该字段，必须按关闭处理。
        write(
            fixture.path(),
            &header(DATA_SCHEMA_VERSION, 0, OBS_DIM, 0),
            &[],
            &[],
        );
        assert!(
            !read_ablate_features(fixture.path()).expect("读取缺省消融标记"),
            "缺省必须是关闭"
        );
    }
}
