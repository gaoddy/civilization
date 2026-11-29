//! 教师演示的二进制容器：流式写、zlib 压缩、严格校验读。
//!
//! 200 局 JSONL 约 2.3 GB，逐行解析既慢又占内存；同样的字段按二进制记录
//! 存放后，因候选特征大量为零，zlib 可压到约 1/40（数百 MB 量级压缩后只剩
//! 几十 MB）。格式为固定 72 字节头 + 元数据 JSON + 一条 zlib 载荷：
//!
//! - 头：magic `CIVDEMO\0`、格式版本、flags、观测/特征宽度、动作类别槽位、
//!   决策数、候选总数、元数据长度、未压缩载荷长度、落盘长度、未压缩载荷
//!   CRC32、压缩方式、头部 CRC32；
//! - 载荷：逐条记录连续存放 `count`、`chosen`、`obs`、候选特征与五个索引
//!   数组，全部小端。
//!
//! 写入先落到 `<out>.tmp`，收尾后 `rename`，中途失败由 `Drop` 删除临时文件。
//! 读取任何一处不一致（magic、版本、维度、计数、CRC、截断、越界）都直接
//! 报错，不做容错猜测。

use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use ai_core::{ACTION_FEATURE_DIM, ACTION_KIND_SLOTS, OBS_DIM};
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use serde::{Deserialize, Serialize};

use crate::teacher::DemoRow;

/// 文件魔数，含结尾 NUL。
pub const MAGIC: [u8; 8] = *b"CIVDEMO\0";
/// 当前格式版本。
pub const FORMAT_VERSION: u32 = 1;
/// 固定头长度。
pub const HEADER_LEN: usize = 72;
/// `flags` 的 bit0：演示是在特征消融口径下采集的。
pub const FLAG_ABLATE_FEATURES: u32 = 1;
/// 已定义的 `flags` 位；出现其他位说明文件来自未知版本。
pub const KNOWN_FLAGS: u32 = FLAG_ABLATE_FEATURES;
/// 载荷不压缩（测试夹具与手工构造样本）。
pub const COMPRESSION_NONE: u32 = 0;
/// 载荷为 zlib 流；Rust 写入器固定用这一种。
pub const COMPRESSION_ZLIB: u32 = 1;
/// 解压后载荷上限，挡住损坏头部触发的巨量分配。
const MAX_PAYLOAD_LEN: u64 = 8 << 30;

/// 头部记录的唯一元数据，序列化为 JSON 放在固定头之后。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemoMetadata {
    /// 演示数据版本（`<git>-seed-<seed>`）。
    pub strategy_version: String,
    /// 卡表哈希，防止卡表变更后误用旧演示。
    pub catalog_hash: String,
    /// 产出方标识，便于区分手写夹具与正式导出。
    pub producer: String,
    /// 导出局数；仅作记录，不参与记录解析。
    pub episodes: u32,
}

/// 一次写入的统计。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrittenDemo {
    pub decisions: u32,
    pub candidates: u32,
    pub stored_bytes: u64,
}

/// 流式二进制写入器。`finish` 前文件不可用；未调用 `finish` 就丢弃会删除临时文件。
pub struct DemoBinaryWriter {
    encoder: Option<ZlibEncoder<File>>,
    tmp: PathBuf,
    final_path: PathBuf,
    metadata_bytes: Vec<u8>,
    metadata: DemoMetadata,
    flags: u32,
    decisions: u32,
    candidates: u32,
    payload_start: u64,
    uncompressed_len: u64,
    payload_crc: Crc32,
    finished: bool,
}

impl DemoBinaryWriter {
    /// 创建临时文件并写入占位头、元数据与 zlib 编码器。
    pub fn create(path: &Path, metadata: DemoMetadata, flags: u32) -> Result<Self, String> {
        if flags & !KNOWN_FLAGS != 0 {
            return Err(format!("未知 flags 位：{flags:#x}"));
        }
        let metadata_bytes =
            serde_json::to_vec(&metadata).map_err(|error| format!("元数据序列化失败：{error}"))?;
        if metadata_bytes.len() > u32::MAX as usize {
            return Err("元数据超过 4 GiB".to_string());
        }
        let tmp = tmp_path(path);
        let mut file = File::create(&tmp).map_err(|error| format!("创建文件失败：{error}"))?;
        file.write_all(&[0u8; HEADER_LEN])
            .map_err(|error| format!("写入头部失败：{error}"))?;
        file.write_all(&metadata_bytes)
            .map_err(|error| format!("写入元数据失败：{error}"))?;
        let metadata_end = HEADER_LEN
            .checked_add(metadata_bytes.len())
            .ok_or_else(|| "元数据长度溢出".to_string())?;
        let aligned = align8(metadata_end);
        if aligned > metadata_end {
            file.write_all(&vec![0u8; aligned - metadata_end])
                .map_err(|error| format!("写入对齐填充失败：{error}"))?;
        }
        let payload_start = aligned as u64;
        Ok(Self {
            encoder: Some(ZlibEncoder::new(file, Compression::default())),
            tmp,
            final_path: path.to_path_buf(),
            metadata_bytes,
            metadata,
            flags,
            decisions: 0,
            candidates: 0,
            payload_start,
            uncompressed_len: 0,
            payload_crc: Crc32::new(),
            finished: false,
        })
    }

    /// 写一条演示记录；形状、下标与取值先校验，避免写出半条记录。
    pub fn write_row(&mut self, row: &DemoRow) -> Result<(), String> {
        let count = row.features.len();
        if count == 0 {
            return Err("演示行没有候选".to_string());
        }
        if row.chosen >= count {
            return Err(format!("chosen {} 越界（候选 {count}）", row.chosen));
        }
        if row.obs.len() != OBS_DIM {
            return Err(format!("obs 长度 {}，应为 {OBS_DIM}", row.obs.len()));
        }
        if row
            .features
            .iter()
            .any(|values| values.len() != ACTION_FEATURE_DIM)
        {
            return Err(format!("候选特征宽度应为 {ACTION_FEATURE_DIM}"));
        }
        for (name, values) in [
            ("cards", &row.cards),
            ("heroes", &row.heroes),
            ("skills", &row.skills),
            ("targets", &row.targets),
            ("kinds", &row.kinds),
        ] {
            if values.len() != count {
                return Err(format!("{name} 长度 {}，应为 {count}", values.len()));
            }
        }
        if row
            .kinds
            .iter()
            .any(|kind| *kind < 0 || *kind as usize >= ACTION_KIND_SLOTS)
        {
            return Err(format!("kinds 取值超出 0..{ACTION_KIND_SLOTS}"));
        }
        if row.strategy_version != self.metadata.strategy_version {
            return Err(format!(
                "演示行版本 {} 与文件元数据 {} 不一致",
                row.strategy_version, self.metadata.strategy_version
            ));
        }

        let mut buffer =
            Vec::with_capacity(8 + OBS_DIM * 4 + count * (ACTION_FEATURE_DIM * 4 + 20));
        buffer.extend_from_slice(&(count as u32).to_le_bytes());
        buffer.extend_from_slice(&(row.chosen as u32).to_le_bytes());
        for value in &row.obs {
            buffer.extend_from_slice(&value.to_le_bytes());
        }
        for features in &row.features {
            for value in features {
                buffer.extend_from_slice(&value.to_le_bytes());
            }
        }
        for values in [
            &row.cards,
            &row.heroes,
            &row.skills,
            &row.targets,
            &row.kinds,
        ] {
            for value in values {
                buffer.extend_from_slice(&value.to_le_bytes());
            }
        }
        self.encoder
            .as_mut()
            .ok_or_else(|| "写入器已结束".to_string())?
            .write_all(&buffer)
            .map_err(|error| format!("写入记录失败：{error}"))?;
        self.payload_crc.update(&buffer);
        self.decisions = self
            .decisions
            .checked_add(1)
            .ok_or_else(|| "决策数溢出".to_string())?;
        self.candidates = self
            .candidates
            .checked_add(count as u32)
            .ok_or_else(|| "候选数溢出".to_string())?;
        self.uncompressed_len = self
            .uncompressed_len
            .checked_add(buffer.len() as u64)
            .ok_or_else(|| "载荷长度溢出".to_string())?;
        Ok(())
    }

    /// 结束压缩流、回填头部、刷盘并原子重命名。
    pub fn finish(mut self) -> Result<WrittenDemo, String> {
        let encoder = self
            .encoder
            .take()
            .ok_or_else(|| "写入器已结束".to_string())?;
        let mut file = encoder
            .finish()
            .map_err(|error| format!("结束压缩流失败：{error}"))?;
        file.flush().map_err(|error| format!("刷新失败：{error}"))?;
        let stored_len = file
            .stream_position()
            .map_err(|error| format!("读取位置失败：{error}"))?
            .checked_sub(self.payload_start)
            .ok_or_else(|| "载荷长度为负".to_string())?;
        let payload_crc = self.payload_crc.checksum();

        let mut header = [0u8; HEADER_LEN];
        header[0..8].copy_from_slice(&MAGIC);
        put_u32(&mut header[8..12], FORMAT_VERSION);
        put_u32(&mut header[12..16], self.flags);
        put_u32(&mut header[16..20], OBS_DIM as u32);
        put_u32(&mut header[20..24], ACTION_FEATURE_DIM as u32);
        put_u32(&mut header[24..28], ACTION_KIND_SLOTS as u32);
        put_u32(&mut header[28..32], self.decisions);
        put_u32(&mut header[32..36], self.candidates);
        put_u32(&mut header[36..40], self.metadata_bytes.len() as u32);
        put_u64(&mut header[40..48], self.uncompressed_len);
        put_u64(&mut header[48..56], stored_len);
        put_u32(&mut header[56..60], payload_crc);
        put_u32(&mut header[64..68], COMPRESSION_ZLIB);
        let mut crc = Crc32::new();
        crc.update(&header[0..60]);
        crc.update(&header[64..72]);
        crc.update(&self.metadata_bytes);
        put_u32(&mut header[60..64], crc.checksum());

        file.seek(SeekFrom::Start(0))
            .map_err(|error| format!("定位头部失败：{error}"))?;
        file.write_all(&header)
            .map_err(|error| format!("回填头部失败：{error}"))?;
        file.sync_all()
            .map_err(|error| format!("同步文件失败：{error}"))?;
        fs::rename(&self.tmp, &self.final_path).map_err(|error| format!("重命名失败：{error}"))?;
        self.finished = true;
        Ok(WrittenDemo {
            decisions: self.decisions,
            candidates: self.candidates,
            stored_bytes: stored_len,
        })
    }
}

impl Drop for DemoBinaryWriter {
    fn drop(&mut self) {
        if !self.finished {
            let _ = fs::remove_file(&self.tmp);
        }
    }
}

/// 读回的完整演示文件。
#[derive(Debug, Clone, PartialEq)]
pub struct DemoFile {
    pub metadata: DemoMetadata,
    pub flags: u32,
    pub obs_dim: usize,
    pub feature_dim: usize,
    pub kind_slots: usize,
    pub candidates: usize,
    pub compression: u32,
    pub rows: Vec<DemoRow>,
}

/// 读取并校验整个文件。
pub fn read_all(path: &Path) -> Result<DemoFile, String> {
    let bytes = fs::read(path).map_err(|error| format!("读取文件失败：{error}"))?;
    parse(&bytes)
}

/// 从内存字节解析演示文件；测试与工具直接复用。
pub fn parse(bytes: &[u8]) -> Result<DemoFile, String> {
    if bytes.len() < HEADER_LEN {
        return Err(format!(
            "文件只有 {} 字节，不足固定头 {HEADER_LEN}",
            bytes.len()
        ));
    }
    if bytes[0..8] != MAGIC {
        return Err("magic 不符，不是教师演示二进制文件".to_string());
    }
    let version = read_u32(bytes, 8)?;
    if version != FORMAT_VERSION {
        return Err(format!("格式版本 {version}，当前只支持 {FORMAT_VERSION}"));
    }
    let flags = read_u32(bytes, 12)?;
    if flags & !KNOWN_FLAGS != 0 {
        return Err(format!("未知 flags 位：{flags:#x}"));
    }
    let obs_dim = read_u32(bytes, 16)? as usize;
    let feature_dim = read_u32(bytes, 20)? as usize;
    let kind_slots = read_u32(bytes, 24)? as usize;
    let decisions = read_u32(bytes, 28)? as usize;
    let candidates = read_u32(bytes, 32)? as usize;
    let metadata_len = read_u32(bytes, 36)? as usize;
    let payload_len = read_u64(bytes, 40)?;
    let stored_len = read_u64(bytes, 48)?;
    let payload_crc = read_u32(bytes, 56)?;
    let header_crc = read_u32(bytes, 60)?;
    let compression = read_u32(bytes, 64)?;
    if obs_dim == 0
        || obs_dim > 4096
        || feature_dim == 0
        || feature_dim > 4096
        || kind_slots == 0
        || kind_slots > 64
    {
        return Err(format!(
            "维度不合理：obs {obs_dim}、feature {feature_dim}、kind {kind_slots}"
        ));
    }
    if payload_len > MAX_PAYLOAD_LEN {
        return Err(format!("载荷长度 {payload_len} 超过上限 {MAX_PAYLOAD_LEN}"));
    }
    let metadata_end = HEADER_LEN
        .checked_add(metadata_len)
        .ok_or_else(|| "元数据长度溢出".to_string())?;
    if metadata_end > bytes.len() {
        return Err("元数据长度超出文件".to_string());
    }
    let header_len = align8(metadata_end);
    if header_len > bytes.len() {
        return Err("头部对齐后超出文件".to_string());
    }
    let mut crc = Crc32::new();
    crc.update(&bytes[0..60]);
    crc.update(&bytes[64..72]);
    crc.update(&bytes[HEADER_LEN..metadata_end]);
    if crc.checksum() != header_crc {
        return Err("头部 CRC 不符".to_string());
    }
    if bytes[metadata_end..header_len]
        .iter()
        .any(|byte| *byte != 0)
    {
        return Err("头部对齐填充应为 0".to_string());
    }
    if stored_len != (bytes.len() - header_len) as u64 {
        return Err(format!(
            "载荷长度（存储）{stored_len} 与文件剩余 {} 不一致",
            bytes.len() - header_len
        ));
    }
    let stored = &bytes[header_len..];
    let payload: Cow<'_, [u8]> = match compression {
        COMPRESSION_NONE => {
            if stored_len != payload_len {
                return Err(format!(
                    "未压缩载荷长度 {stored_len} 与头部声明 {payload_len} 不符"
                ));
            }
            Cow::Borrowed(stored)
        }
        COMPRESSION_ZLIB => {
            let mut decoder = ZlibDecoder::new(stored);
            let mut raw = Vec::with_capacity(payload_len.min(64 << 20) as usize);
            decoder
                .by_ref()
                .take(payload_len + 1)
                .read_to_end(&mut raw)
                .map_err(|error| format!("解压失败：{error}"))?;
            if raw.len() as u64 != payload_len {
                return Err(format!(
                    "解压后长度 {} 与头部声明 {payload_len} 不符",
                    raw.len()
                ));
            }
            Cow::Owned(raw)
        }
        other => return Err(format!("未知压缩方式：{other}")),
    };
    let mut payload_crc_calc = Crc32::new();
    payload_crc_calc.update(&payload);
    if payload_crc_calc.checksum() != payload_crc {
        return Err("载荷 CRC 不符".to_string());
    }
    let metadata: DemoMetadata = serde_json::from_slice(&bytes[HEADER_LEN..metadata_end])
        .map_err(|error| format!("元数据解析失败：{error}"))?;

    let record_min = 8 + obs_dim * 4 + feature_dim * 4 + 20;
    if decisions
        .checked_mul(record_min)
        .is_none_or(|minimum| minimum > payload.len())
    {
        return Err(format!(
            "决策数 {decisions} 与载荷长度 {} 不符",
            payload.len()
        ));
    }

    let mut rows = Vec::with_capacity(decisions);
    let mut offset = 0usize;
    let mut total_candidates = 0usize;
    for index in 0..decisions {
        let count = read_u32_at(&payload, &mut offset, "count")? as usize;
        if count == 0 {
            return Err(format!("第 {index} 条记录 count 为 0"));
        }
        let chosen = read_u32_at(&payload, &mut offset, "chosen")? as usize;
        if chosen >= count {
            return Err(format!("第 {index} 条记录 chosen {chosen} 越界（{count}）"));
        }
        let obs_bytes = obs_dim
            .checked_mul(4)
            .ok_or_else(|| "obs 长度溢出".to_string())?;
        let obs = read_f32_slice(&payload, &mut offset, obs_bytes / 4)?;
        let feature_bytes = count_bytes(count, feature_dim, 4, "features")?;
        let features = read_f32_slice(&payload, &mut offset, feature_bytes / 4)?;
        let features = features.chunks_exact(feature_dim).map(Vec::from).collect();
        let cards = read_i32_slice(&payload, &mut offset, count)?;
        let heroes = read_i32_slice(&payload, &mut offset, count)?;
        let skills = read_i32_slice(&payload, &mut offset, count)?;
        let targets = read_i32_slice(&payload, &mut offset, count)?;
        let kinds = read_i32_slice(&payload, &mut offset, count)?;
        if kinds
            .iter()
            .any(|kind| *kind < 0 || *kind as usize >= kind_slots)
        {
            return Err(format!("第 {index} 条记录 kinds 超出 0..{kind_slots}"));
        }
        total_candidates = total_candidates
            .checked_add(count)
            .ok_or_else(|| "候选数累计溢出".to_string())?;
        rows.push(DemoRow {
            obs,
            features,
            cards,
            heroes,
            skills,
            targets,
            kinds,
            chosen,
            strategy_version: metadata.strategy_version.clone(),
        });
    }
    if offset != payload.len() {
        return Err(format!(
            "解析到 {offset} 字节，载荷共 {} 字节：尾部有多余数据",
            payload.len()
        ));
    }
    if total_candidates != candidates {
        return Err(format!(
            "头部候选数 {candidates}，记录累计 {total_candidates}"
        ));
    }
    Ok(DemoFile {
        metadata,
        flags,
        obs_dim,
        feature_dim,
        kind_slots,
        candidates,
        compression,
        rows,
    })
}

fn count_bytes(count: usize, width: usize, item: usize, name: &str) -> Result<usize, String> {
    count
        .checked_mul(width)
        .and_then(|value| value.checked_mul(item))
        .ok_or_else(|| format!("{name} 长度溢出"))
}

fn read_u32_at(bytes: &[u8], offset: &mut usize, name: &str) -> Result<u32, String> {
    let end = offset
        .checked_add(4)
        .ok_or_else(|| format!("{name} 偏移溢出"))?;
    let slice = bytes
        .get(*offset..end)
        .ok_or_else(|| format!("{name} 截断于 {}", *offset))?;
    *offset = end;
    Ok(u32::from_le_bytes(slice.try_into().expect("4 字节")))
}

fn read_f32_slice(bytes: &[u8], offset: &mut usize, count: usize) -> Result<Vec<f32>, String> {
    let end = offset
        .checked_add(count * 4)
        .ok_or_else(|| "浮点数组偏移溢出".to_string())?;
    let slice = bytes
        .get(*offset..end)
        .ok_or_else(|| format!("浮点数组截断于 {}", *offset))?;
    *offset = end;
    Ok(slice
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes(chunk.try_into().expect("4 字节")))
        .collect())
}

fn read_i32_slice(bytes: &[u8], offset: &mut usize, count: usize) -> Result<Vec<i32>, String> {
    let end = offset
        .checked_add(count * 4)
        .ok_or_else(|| "索引数组偏移溢出".to_string())?;
    let slice = bytes
        .get(*offset..end)
        .ok_or_else(|| format!("索引数组截断于 {}", *offset))?;
    *offset = end;
    Ok(slice
        .chunks_exact(4)
        .map(|chunk| i32::from_le_bytes(chunk.try_into().expect("4 字节")))
        .collect())
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| format!("头部字段截断于 {offset}"))?;
    Ok(u32::from_le_bytes(slice.try_into().expect("4 字节")))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, String> {
    let slice = bytes
        .get(offset..offset + 8)
        .ok_or_else(|| format!("头部字段截断于 {offset}"))?;
    Ok(u64::from_le_bytes(slice.try_into().expect("8 字节")))
}

fn put_u32(target: &mut [u8], value: u32) {
    target[..4].copy_from_slice(&value.to_le_bytes());
}

fn put_u64(target: &mut [u8], value: u64) {
    target[..8].copy_from_slice(&value.to_le_bytes());
}

fn align8(value: usize) -> usize {
    (value + 7) & !7
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".tmp");
    PathBuf::from(name)
}

/// 标准 IEEE CRC32（反射多项式 `0xEDB88320`），与 Python `zlib.crc32` 一致。
#[derive(Debug, Clone)]
pub struct Crc32 {
    state: u32,
}

impl Crc32 {
    pub fn new() -> Self {
        Self { state: 0xFFFF_FFFF }
    }

    pub fn update(&mut self, bytes: &[u8]) {
        let mut state = self.state;
        for byte in bytes {
            let index = ((state ^ u32::from(*byte)) & 0xFF) as usize;
            state = (state >> 8) ^ CRC_TABLE[index];
        }
        self.state = state;
    }

    pub fn checksum(&self) -> u32 {
        self.state ^ 0xFFFF_FFFF
    }
}

impl Default for Crc32 {
    fn default() -> Self {
        Self::new()
    }
}

const CRC_TABLE: [u32; 256] = build_crc_table();

const fn build_crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0usize;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 {
                0xEDB8_8320 ^ (value >> 1)
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata() -> DemoMetadata {
        DemoMetadata {
            strategy_version: "abc-seed-0".to_string(),
            catalog_hash: "hash".to_string(),
            producer: "test".to_string(),
            episodes: 1,
        }
    }

    fn row(kinds: &[i32], chosen: usize) -> DemoRow {
        DemoRow {
            obs: (0..OBS_DIM).map(|index| index as f32).collect(),
            features: kinds
                .iter()
                .enumerate()
                .map(|(index, _)| vec![index as f32; ACTION_FEATURE_DIM])
                .collect(),
            cards: kinds.iter().map(|kind| kind + 1).collect(),
            heroes: kinds.iter().map(|kind| kind + 2).collect(),
            skills: kinds.iter().map(|kind| kind + 3).collect(),
            targets: kinds.iter().map(|kind| kind + 4).collect(),
            kinds: kinds.to_vec(),
            chosen,
            strategy_version: "abc-seed-0".to_string(),
        }
    }

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ai-train-demos-bin-{}-{name}", std::process::id()))
    }

    #[test]
    fn round_trip_preserves_every_field() {
        let path = temp_path("round-trip.bin");
        let mut writer =
            DemoBinaryWriter::create(&path, metadata(), FLAG_ABLATE_FEATURES).expect("创建写入器");
        let rows = [row(&[0, 5, 6], 2), row(&[14], 0)];
        for item in &rows {
            writer.write_row(item).expect("写入记录");
        }
        let stats = writer.finish().expect("收尾");
        assert_eq!(stats.decisions, 2);
        assert_eq!(stats.candidates, 4);
        assert!(stats.stored_bytes > 0);

        let file = read_all(&path).expect("读取");
        assert_eq!(file.flags, FLAG_ABLATE_FEATURES);
        assert_eq!(file.obs_dim, OBS_DIM);
        assert_eq!(file.feature_dim, ACTION_FEATURE_DIM);
        assert_eq!(file.kind_slots, ACTION_KIND_SLOTS);
        assert_eq!(file.candidates, 4);
        assert_eq!(file.compression, COMPRESSION_ZLIB);
        assert_eq!(file.metadata, metadata());
        assert_eq!(file.rows, rows);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn writer_rejects_invalid_rows() {
        let path = temp_path("invalid-rows.bin");
        let mut writer = DemoBinaryWriter::create(&path, metadata(), 0).expect("创建写入器");
        let mut empty = row(&[0], 0);
        empty.features.clear();
        empty.cards.clear();
        empty.heroes.clear();
        empty.skills.clear();
        empty.targets.clear();
        empty.kinds.clear();
        assert!(
            writer
                .write_row(&empty)
                .expect_err("空候选")
                .contains("没有候选")
        );
        let mut out_of_range = row(&[0, 1], 2);
        assert!(
            writer
                .write_row(&out_of_range)
                .expect_err("越界")
                .contains("chosen")
        );
        out_of_range.chosen = 0;
        out_of_range.kinds[1] = ACTION_KIND_SLOTS as i32;
        assert!(
            writer
                .write_row(&out_of_range)
                .expect_err("kinds")
                .contains("kinds")
        );
        let wrong_version = DemoRow {
            strategy_version: "other".to_string(),
            ..row(&[0], 0)
        };
        assert!(
            writer
                .write_row(&wrong_version)
                .expect_err("版本")
                .contains("不一致")
        );
        // 未 finish：临时文件必须被清掉，正式文件不存在。
        drop(writer);
        assert!(!path.exists());
        assert!(!tmp_path(&path).exists());
    }

    #[test]
    fn reader_rejects_corruption_and_truncation() {
        let path = temp_path("corrupt.bin");
        let mut writer = DemoBinaryWriter::create(&path, metadata(), 0).expect("创建写入器");
        writer.write_row(&row(&[0, 1, 2], 1)).expect("写入记录");
        writer.finish().expect("收尾");
        let good = fs::read(&path).expect("读取文件");

        let mut bad_magic = good.clone();
        bad_magic[0] = b'X';
        assert!(parse(&bad_magic).expect_err("magic").contains("magic"));

        let mut bad_version = good.clone();
        put_u32(&mut bad_version[8..12], FORMAT_VERSION + 1);
        assert!(parse(&bad_version).expect_err("版本").contains("版本"));

        let mut bad_crc = good.clone();
        let last = bad_crc.len() - 1;
        bad_crc[last] ^= 0xFF;
        // 压缩载荷被改动时可能先触发 zlib 校验失败或载荷 CRC 不符。
        assert!(parse(&bad_crc).is_err());

        let truncated = &good[..good.len() - 4];
        assert!(parse(truncated).is_err());

        let mut extra = good.clone();
        extra.push(0);
        assert!(parse(&extra).expect_err("尾部").contains("载荷长度"));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn header_counts_must_match_records() {
        let path = temp_path("counts.bin");
        let mut writer = DemoBinaryWriter::create(&path, metadata(), 0).expect("创建写入器");
        writer.write_row(&row(&[0, 1], 0)).expect("写入记录");
        writer.finish().expect("收尾");
        let mut good = fs::read(&path).expect("读取文件");
        let metadata_len = read_u32(&good, 36).expect("元数据长度") as usize;
        put_u32(&mut good[32..36], 99);
        // 重算头部 CRC，让解析走到计数核对而不是先被 CRC 拦住。
        let mut crc = Crc32::new();
        crc.update(&good[0..60]);
        crc.update(&good[64..72]);
        crc.update(&good[HEADER_LEN..HEADER_LEN + metadata_len]);
        put_u32(&mut good[60..64], crc.checksum());
        assert!(parse(&good).expect_err("候选数").contains("候选数"));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn crc_matches_reference_vector() {
        let mut crc = Crc32::new();
        crc.update(b"123456789");
        assert_eq!(crc.checksum(), 0xCBF4_3926);
    }
}
