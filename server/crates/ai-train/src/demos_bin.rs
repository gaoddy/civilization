//! 教师演示的二进制容器（格式 v2，列式）的写出与严格校验读取。
//!
//! v1 逐条记录 + zlib 压缩在 Python 侧要逐条解析才能训练；v2 改为按列存放，
//! Python 用 `mmap` + `np.frombuffer` 零拷贝读取。格式全部小端：
//!
//! - 136 字节固定头：magic `CIVDEMO\0`、格式版本、flags、观测/特征宽度、
//!   动作类别槽位、决策数、候选总数、元数据长度、九个区块偏移、数据 CRC 与
//!   头部 CRC；
//! - 元数据 JSON(`strategy_version`、`catalog_hash`、`producer`、`episodes`),
//!   补齐到 8 字节对齐；
//! - 列式区块，每块按 8 字节对齐、顺序固定：`obs` `f32[decisions × obs_dim]`、
//!   `offsets` `u64[decisions+1]`（候选累计起点）、`chosen` `u32[decisions]`、
//!   `features` `f32[candidates × feature_dim]`、
//!   `cards/heroes/skills/targets/kinds` `i32[candidates]`。
//!
//! 写出先落到 `<out>.tmp`，收尾后 `rename`，中途失败由 `Drop` 删除临时文件。
//! 写入器按列缓冲整片数据（250 局约 4 GiB，对应 64 GiB 本机内存）；读取任何
//! 一处不一致（magic、版本、维度、区块偏移/长度、CRC、截断、越界）都直接报错。

use std::fs::{self, File};
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use ai_core::{ACTION_FEATURE_DIM, ACTION_KIND_SLOTS, OBS_DIM};
use serde::{Deserialize, Serialize};

use crate::teacher::DemoRow;

/// 文件魔数，含结尾 NUL。
pub const MAGIC: [u8; 8] = *b"CIVDEMO\0";
/// 当前格式版本。
pub const FORMAT_VERSION: u32 = 2;
/// 固定头长度。
pub const HEADER_LEN: usize = 136;
/// `flags` 的 bit0：演示是在特征消融口径下采集的。
pub const FLAG_ABLATE_FEATURES: u32 = 1;
/// 已定义的 `flags` 位；出现其他位说明文件来自未知版本。
pub const KNOWN_FLAGS: u32 = FLAG_ABLATE_FEATURES;
/// 单个文件体积上限，挡住损坏头部触发的巨量分配。
const MAX_FILE_BYTES: u64 = 16 << 30;
/// 维度合理性上限。
const MAX_DIMENSION: u64 = 4096;
const MAX_KIND_SLOTS: u64 = 64;
/// 固定头里各区块偏移字段的起始位置。
const SECTION_FIELDS: [(&str, usize); 9] = [
    ("obs", 52),
    ("offsets", 60),
    ("chosen", 68),
    ("features", 76),
    ("cards", 84),
    ("heroes", 92),
    ("skills", 100),
    ("targets", 108),
    ("kinds", 116),
];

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

/// 列式二进制写入器。`finish` 前文件不可用；未调用 `finish` 就丢弃不会留下文件。
pub struct DemoBinaryWriter {
    tmp: PathBuf,
    final_path: PathBuf,
    metadata_bytes: Vec<u8>,
    metadata: DemoMetadata,
    flags: u32,
    obs: Vec<f32>,
    offsets: Vec<u64>,
    chosen: Vec<u32>,
    features: Vec<f32>,
    cards: Vec<i32>,
    heroes: Vec<i32>,
    skills: Vec<i32>,
    targets: Vec<i32>,
    kinds: Vec<i32>,
    candidates: usize,
    finished: bool,
}

impl DemoBinaryWriter {
    /// 准备写入器；创建文件推迟到 `finish`，避免空转留下临时文件。
    pub fn create(path: &Path, metadata: DemoMetadata, flags: u32) -> Result<Self, String> {
        if flags & !KNOWN_FLAGS != 0 {
            return Err(format!("未知 flags 位：{flags:#x}"));
        }
        let metadata_bytes =
            serde_json::to_vec(&metadata).map_err(|error| format!("元数据序列化失败：{error}"))?;
        let tmp = tmp_path(path);
        Ok(Self {
            tmp,
            final_path: path.to_path_buf(),
            metadata_bytes,
            metadata,
            flags,
            obs: Vec::new(),
            offsets: vec![0],
            chosen: Vec::new(),
            features: Vec::new(),
            cards: Vec::new(),
            heroes: Vec::new(),
            skills: Vec::new(),
            targets: Vec::new(),
            kinds: Vec::new(),
            candidates: 0,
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

        self.obs.extend_from_slice(&row.obs);
        for features in &row.features {
            self.features.extend_from_slice(features);
        }
        self.chosen.push(row.chosen as u32);
        self.cards.extend_from_slice(&row.cards);
        self.heroes.extend_from_slice(&row.heroes);
        self.skills.extend_from_slice(&row.skills);
        self.targets.extend_from_slice(&row.targets);
        self.kinds.extend_from_slice(&row.kinds);
        self.candidates = self
            .candidates
            .checked_add(count)
            .ok_or_else(|| "候选数溢出".to_string())?;
        self.offsets.push(self.candidates as u64);
        Ok(())
    }

    /// 按列写出文件、回填头部、刷盘并原子重命名。
    pub fn finish(mut self) -> Result<WrittenDemo, String> {
        let decisions = self.chosen.len();
        if decisions == 0 {
            return Err("还没有写入任何演示记录".to_string());
        }
        if decisions > u32::MAX as usize || self.candidates > u32::MAX as usize {
            return Err("决策数或候选数超过 u32".to_string());
        }
        let metadata_end = HEADER_LEN
            .checked_add(self.metadata_bytes.len())
            .ok_or_else(|| "元数据长度溢出".to_string())?;
        let header_len = align8(metadata_end);

        let mut file = File::create(&self.tmp).map_err(|error| format!("创建文件失败：{error}"))?;
        {
            let mut writer = BufWriter::new(&mut file);
            writer
                .write_all(&[0u8; HEADER_LEN])
                .map_err(|error| format!("写入头部失败：{error}"))?;
            writer
                .write_all(&self.metadata_bytes)
                .map_err(|error| format!("写入元数据失败：{error}"))?;
            let pad = header_len - metadata_end;
            writer
                .write_all(&[0u8; 8][..pad])
                .map_err(|error| format!("写入对齐填充失败：{error}"))?;
            writer
                .flush()
                .map_err(|error| format!("刷新失败：{error}"))?;
        }

        let lengths = [
            self.obs.len() * 4,
            self.offsets.len() * 8,
            self.chosen.len() * 4,
            self.features.len() * 4,
            self.cards.len() * 4,
            self.heroes.len() * 4,
            self.skills.len() * 4,
            self.targets.len() * 4,
            self.kinds.len() * 4,
        ];
        let mut positions = [0usize; 9];
        let mut cursor = header_len;
        for (index, length) in lengths.iter().enumerate() {
            positions[index] = cursor;
            cursor = cursor
                .checked_add(*length)
                .ok_or_else(|| "区块长度溢出".to_string())?;
            cursor = align8(cursor);
        }

        let mut crc = Crc32::new();
        {
            let mut writer = BufWriter::new(&mut file);
            writer
                .seek(SeekFrom::Start(header_len as u64))
                .map_err(|error| format!("定位区块失败：{error}"))?;
            let mut cursor = header_len;
            let sections = [
                Section::F32(&self.obs),
                Section::U64(&self.offsets),
                Section::U32(&self.chosen),
                Section::F32(&self.features),
                Section::I32(&self.cards),
                Section::I32(&self.heroes),
                Section::I32(&self.skills),
                Section::I32(&self.targets),
                Section::I32(&self.kinds),
            ];
            for section in sections.iter() {
                section
                    .write(&mut writer, &mut crc)
                    .map_err(|error| format!("写入区块失败：{error}"))?;
                cursor += section.len();
                let pad = align8(cursor) - cursor;
                if pad > 0 {
                    let zeros = [0u8; 8];
                    crc.update(&zeros[..pad]);
                    writer
                        .write_all(&zeros[..pad])
                        .map_err(|error| format!("写入区块填充失败：{error}"))?;
                    cursor += pad;
                }
            }
            writer
                .flush()
                .map_err(|error| format!("刷新失败：{error}"))?;
        }
        file.sync_all()
            .map_err(|error| format!("同步文件失败：{error}"))?;

        let mut header = [0u8; HEADER_LEN];
        header[0..8].copy_from_slice(&MAGIC);
        put_u32(&mut header[8..12], FORMAT_VERSION);
        put_u32(&mut header[12..16], self.flags);
        put_u32(&mut header[16..20], OBS_DIM as u32);
        put_u32(&mut header[20..24], ACTION_FEATURE_DIM as u32);
        put_u32(&mut header[24..28], ACTION_KIND_SLOTS as u32);
        put_u64(&mut header[28..36], decisions as u64);
        put_u64(&mut header[36..44], self.candidates as u64);
        put_u64(&mut header[44..52], self.metadata_bytes.len() as u64);
        for ((_, field), position) in SECTION_FIELDS.iter().zip(positions.iter()) {
            put_u64(&mut header[*field..*field + 8], *position as u64);
        }
        put_u32(&mut header[124..128], crc.checksum());
        let mut header_crc = Crc32::new();
        header_crc.update(&header[0..128]);
        header_crc.update(&header[132..HEADER_LEN]);
        header_crc.update(&self.metadata_bytes);
        put_u32(&mut header[128..132], header_crc.checksum());
        put_u32(&mut header[132..HEADER_LEN], 0);

        file.seek(SeekFrom::Start(0))
            .map_err(|error| format!("定位头部失败：{error}"))?;
        file.write_all(&header)
            .map_err(|error| format!("回填头部失败：{error}"))?;
        file.sync_all()
            .map_err(|error| format!("同步文件失败：{error}"))?;
        fs::rename(&self.tmp, &self.final_path).map_err(|error| format!("重命名失败：{error}"))?;
        self.finished = true;
        Ok(WrittenDemo {
            decisions: decisions as u32,
            candidates: self.candidates as u32,
            stored_bytes: cursor as u64,
        })
    }
}

/// 一个待写区块；按类型把缓冲转成小端字节流。
enum Section<'a> {
    F32(&'a [f32]),
    U32(&'a [u32]),
    U64(&'a [u64]),
    I32(&'a [i32]),
}

impl Section<'_> {
    fn len(&self) -> usize {
        match self {
            Section::F32(values) => values.len() * 4,
            Section::U32(values) => values.len() * 4,
            Section::U64(values) => values.len() * 8,
            Section::I32(values) => values.len() * 4,
        }
    }

    fn write<W: Write>(&self, writer: &mut W, crc: &mut Crc32) -> std::io::Result<()> {
        match self {
            Section::F32(values) => {
                write_le_chunks(writer, crc, values.iter().map(|v| v.to_le_bytes()))
            }
            Section::U32(values) => {
                write_le_chunks(writer, crc, values.iter().map(|v| v.to_le_bytes()))
            }
            Section::U64(values) => {
                write_le_chunks(writer, crc, values.iter().map(|v| v.to_le_bytes()))
            }
            Section::I32(values) => {
                write_le_chunks(writer, crc, values.iter().map(|v| v.to_le_bytes()))
            }
        }
    }
}

fn write_le_chunks<W: Write, const N: usize>(
    writer: &mut W,
    crc: &mut Crc32,
    chunks: impl Iterator<Item = [u8; N]>,
) -> std::io::Result<()> {
    let mut buffer = [0u8; 4096];
    let mut filled = 0usize;
    for bytes in chunks {
        if filled + N > buffer.len() {
            crc.update(&buffer[..filled]);
            writer.write_all(&buffer[..filled])?;
            filled = 0;
        }
        buffer[filled..filled + N].copy_from_slice(&bytes);
        filled += N;
    }
    if filled > 0 {
        crc.update(&buffer[..filled]);
        writer.write_all(&buffer[..filled])?;
    }
    Ok(())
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
    pub decisions: usize,
    pub candidates: usize,
    pub rows: Vec<DemoRow>,
}

/// 读取并校验整个文件。
pub fn read_all(path: &Path) -> Result<DemoFile, String> {
    let bytes = fs::read(path).map_err(|error| format!("读取文件失败：{error}"))?;
    parse(&bytes)
}

/// 从内存字节解析演示文件；测试与工具直接复用。
pub fn parse(bytes: &[u8]) -> Result<DemoFile, String> {
    let size = bytes.len();
    if size < HEADER_LEN {
        return Err(format!("文件只有 {size} 字节，不足固定头 {HEADER_LEN}"));
    }
    if bytes[0..8] != MAGIC {
        return Err("magic 不符，不是教师演示二进制文件".to_string());
    }
    let version = read_u32(bytes, 8)?;
    if version != FORMAT_VERSION {
        if version == 1 {
            return Err("旧格式 v1，当前只支持 v2；请重新生成演示".to_string());
        }
        return Err(format!("格式版本 {version}，当前只支持 {FORMAT_VERSION}"));
    }
    let flags = read_u32(bytes, 12)?;
    if flags & !KNOWN_FLAGS != 0 {
        return Err(format!("未知 flags 位：{flags:#x}"));
    }
    let obs_dim = read_u32(bytes, 16)? as usize;
    let feature_dim = read_u32(bytes, 20)? as usize;
    let kind_slots = read_u32(bytes, 24)? as usize;
    let decisions = read_u64(bytes, 28)?;
    let candidates = read_u64(bytes, 36)?;
    let metadata_len = read_u64(bytes, 44)?;
    let mut offsets = [0u64; 9];
    for (index, (_, field)) in SECTION_FIELDS.iter().enumerate() {
        offsets[index] = read_u64(bytes, *field)?;
    }
    let data_crc = read_u32(bytes, 124)?;
    let header_crc = read_u32(bytes, 128)?;
    let _reserved = read_u32(bytes, 132)?;

    if obs_dim == 0
        || obs_dim as u64 > MAX_DIMENSION
        || feature_dim == 0
        || feature_dim as u64 > MAX_DIMENSION
        || kind_slots == 0
        || kind_slots as u64 > MAX_KIND_SLOTS
    {
        return Err(format!(
            "维度不合理：obs {obs_dim}、feature {feature_dim}、kind {kind_slots}"
        ));
    }
    if decisions == 0 {
        return Err("没有演示记录".to_string());
    }
    if size as u64 > MAX_FILE_BYTES {
        return Err(format!("文件体积 {size} 超过上限 {MAX_FILE_BYTES}"));
    }
    let decisions = usize::try_from(decisions).map_err(|_| "决策数超出地址空间".to_string())?;
    let candidates = usize::try_from(candidates).map_err(|_| "候选数超出地址空间".to_string())?;
    let metadata_len =
        usize::try_from(metadata_len).map_err(|_| "元数据长度超出地址空间".to_string())?;

    let metadata_end = HEADER_LEN
        .checked_add(metadata_len)
        .ok_or_else(|| "元数据长度溢出".to_string())?;
    if metadata_end > size {
        return Err("元数据长度超出文件".to_string());
    }
    let header_len = align8(metadata_end);
    if header_len > size {
        return Err("头部对齐后超出文件".to_string());
    }
    let mut crc = Crc32::new();
    crc.update(&bytes[0..128]);
    crc.update(&bytes[132..HEADER_LEN]);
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

    let obs_len = mul(decisions, obs_dim, 4)?;
    let offsets_len = mul(decisions.checked_add(1).ok_or("决策数溢出")?, 1, 8)?;
    let chosen_len = mul(decisions, 1, 4)?;
    let features_len = mul(candidates, feature_dim, 4)?;
    let index_len = mul(candidates, 1, 4)?;
    let lengths = [
        obs_len,
        offsets_len,
        chosen_len,
        features_len,
        index_len,
        index_len,
        index_len,
        index_len,
        index_len,
    ];
    let mut position = header_len;
    for (index, (name, _)) in SECTION_FIELDS.iter().enumerate() {
        if offsets[index] as usize != position {
            return Err(format!(
                "{name} 区块偏移 {}，应为 {position}",
                offsets[index]
            ));
        }
        position = align8(
            position
                .checked_add(lengths[index])
                .ok_or_else(|| "区块长度溢出".to_string())?,
        );
    }
    if position != size {
        return Err(format!(
            "文件长度 {size} 与区块累计 {position} 不符：尾部有多余或截断数据"
        ));
    }
    let mut data_crc_calc = Crc32::new();
    data_crc_calc.update(&bytes[header_len..]);
    if data_crc_calc.checksum() != data_crc {
        return Err("数据 CRC 不符".to_string());
    }

    let metadata: DemoMetadata = serde_json::from_slice(&bytes[HEADER_LEN..metadata_end])
        .map_err(|error| format!("元数据解析失败：{error}"))?;

    let obs = read_f32_slice(bytes, offsets[0] as usize, decisions * obs_dim)?;
    let candidate_offsets = read_u64_slice(bytes, offsets[1] as usize, decisions + 1)?;
    let chosen_values = read_u32_slice(bytes, offsets[2] as usize, decisions)?;
    let features = read_f32_slice(bytes, offsets[3] as usize, candidates * feature_dim)?;
    let cards = read_i32_slice(bytes, offsets[4] as usize, candidates)?;
    let heroes = read_i32_slice(bytes, offsets[5] as usize, candidates)?;
    let skills = read_i32_slice(bytes, offsets[6] as usize, candidates)?;
    let targets = read_i32_slice(bytes, offsets[7] as usize, candidates)?;
    let kinds = read_i32_slice(bytes, offsets[8] as usize, candidates)?;

    if candidate_offsets[0] != 0 {
        return Err("候选偏移首元素应为 0".to_string());
    }
    let mut total_candidates = 0usize;
    for (index, offset) in candidate_offsets.iter().enumerate().skip(1) {
        if *offset <= candidate_offsets[index - 1] {
            return Err(format!("第 {} 条记录的候选区间为空或倒退", index - 1));
        }
        total_candidates =
            usize::try_from(*offset).map_err(|_| "候选偏移超出地址空间".to_string())?;
    }
    if total_candidates != candidates {
        return Err(format!(
            "头部候选数 {candidates}，偏移累计 {total_candidates}"
        ));
    }
    for (index, chosen) in chosen_values.iter().enumerate() {
        let start = candidate_offsets[index] as usize;
        let end = candidate_offsets[index + 1] as usize;
        if *chosen as usize >= end - start {
            return Err(format!(
                "第 {index} 条记录 chosen {chosen} 越界（{}）",
                end - start
            ));
        }
    }
    if kinds
        .iter()
        .any(|kind| *kind < 0 || *kind as usize >= kind_slots)
    {
        return Err(format!("kinds 超出 0..{kind_slots}"));
    }
    if obs.iter().any(|value| !value.is_finite()) || features.iter().any(|value| !value.is_finite())
    {
        return Err("观测或候选特征含非有限值".to_string());
    }

    let mut rows = Vec::with_capacity(decisions);
    for index in 0..decisions {
        let start = candidate_offsets[index] as usize;
        let end = candidate_offsets[index + 1] as usize;
        let count = end - start;
        let obs_row = obs[index * obs_dim..(index + 1) * obs_dim].to_vec();
        let feature_rows = features[start * feature_dim..end * feature_dim]
            .chunks_exact(feature_dim)
            .map(Vec::from)
            .collect();
        rows.push(DemoRow {
            obs: obs_row,
            features: feature_rows,
            cards: cards[start..end].to_vec(),
            heroes: heroes[start..end].to_vec(),
            skills: skills[start..end].to_vec(),
            targets: targets[start..end].to_vec(),
            kinds: kinds[start..end].to_vec(),
            chosen: chosen_values[index] as usize,
            strategy_version: metadata.strategy_version.clone(),
        });
        debug_assert_eq!(count, rows.last().expect("刚推入").kinds.len());
    }
    Ok(DemoFile {
        metadata,
        flags,
        obs_dim,
        feature_dim,
        kind_slots,
        decisions,
        candidates,
        rows,
    })
}

fn mul(count: usize, width: usize, item: usize) -> Result<usize, String> {
    count
        .checked_mul(width)
        .and_then(|value| value.checked_mul(item))
        .ok_or_else(|| "区块长度溢出".to_string())
}

fn read_f32_slice(bytes: &[u8], offset: usize, count: usize) -> Result<Vec<f32>, String> {
    let slice = bytes
        .get(
            offset
                ..offset
                    .checked_add(count.checked_mul(4).ok_or("浮点数组长度溢出")?)
                    .ok_or("浮点数组偏移溢出")?,
        )
        .ok_or_else(|| format!("浮点数组截断于 {offset}"))?;
    Ok(slice
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes(chunk.try_into().expect("4 字节")))
        .collect())
}

fn read_u32_slice(bytes: &[u8], offset: usize, count: usize) -> Result<Vec<u32>, String> {
    let slice = bytes
        .get(
            offset
                ..offset
                    .checked_add(count.checked_mul(4).ok_or("无符号数组长度溢出")?)
                    .ok_or("无符号数组偏移溢出")?,
        )
        .ok_or_else(|| format!("无符号数组截断于 {offset}"))?;
    Ok(slice
        .chunks_exact(4)
        .map(|chunk| u32::from_le_bytes(chunk.try_into().expect("4 字节")))
        .collect())
}

fn read_u64_slice(bytes: &[u8], offset: usize, count: usize) -> Result<Vec<u64>, String> {
    let slice = bytes
        .get(
            offset
                ..offset
                    .checked_add(count.checked_mul(8).ok_or("偏移数组长度溢出")?)
                    .ok_or("偏移数组偏移溢出")?,
        )
        .ok_or_else(|| format!("偏移数组截断于 {offset}"))?;
    Ok(slice
        .chunks_exact(8)
        .map(|chunk| u64::from_le_bytes(chunk.try_into().expect("8 字节")))
        .collect())
}

fn read_i32_slice(bytes: &[u8], offset: usize, count: usize) -> Result<Vec<i32>, String> {
    let slice = bytes
        .get(
            offset
                ..offset
                    .checked_add(count.checked_mul(4).ok_or("索引数组长度溢出")?)
                    .ok_or("索引数组偏移溢出")?,
        )
        .ok_or_else(|| format!("索引数组截断于 {offset}"))?;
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

    /// 重算两级 CRC；用于构造“CRC 正确但语义非法”的样本。
    fn reseal(data: &mut [u8]) {
        let metadata_len = read_u64(data, 44).expect("元数据长度") as usize;
        let header_len = align8(HEADER_LEN + metadata_len);
        let mut crc = Crc32::new();
        crc.update(&data[header_len..]);
        put_u32(&mut data[124..128], crc.checksum());
        let mut header_crc = Crc32::new();
        header_crc.update(&data[0..128]);
        header_crc.update(&data[132..HEADER_LEN]);
        header_crc.update(&data[HEADER_LEN..HEADER_LEN + metadata_len]);
        put_u32(&mut data[128..132], header_crc.checksum());
    }

    fn write_single(name: &str, kinds: &[i32]) -> (PathBuf, Vec<u8>) {
        let path = temp_path(name);
        let mut writer = DemoBinaryWriter::create(&path, metadata(), 0).expect("创建写入器");
        writer.write_row(&row(kinds, 0)).expect("写入记录");
        writer.finish().expect("收尾");
        let bytes = fs::read(&path).expect("读取文件");
        (path, bytes)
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
        assert_eq!(
            stats.stored_bytes,
            fs::metadata(&path).expect("元数据").len()
        );

        let file = read_all(&path).expect("读取");
        assert_eq!(file.flags, FLAG_ABLATE_FEATURES);
        assert_eq!(file.obs_dim, OBS_DIM);
        assert_eq!(file.feature_dim, ACTION_FEATURE_DIM);
        assert_eq!(file.kind_slots, ACTION_KIND_SLOTS);
        assert_eq!(file.decisions, 2);
        assert_eq!(file.candidates, 4);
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
        let (path, good) = write_single("corrupt.bin", &[0, 1, 2]);

        let mut bad_magic = good.clone();
        bad_magic[0] = b'X';
        assert!(parse(&bad_magic).expect_err("magic").contains("magic"));

        let mut bad_version = good.clone();
        put_u32(&mut bad_version[8..12], FORMAT_VERSION + 1);
        assert!(parse(&bad_version).expect_err("版本").contains("版本"));

        let mut legacy = good.clone();
        put_u32(&mut legacy[8..12], 1);
        assert!(parse(&legacy).expect_err("v1").contains("旧格式 v1"));

        let mut bad_crc = good.clone();
        let last = bad_crc.len() - 1;
        bad_crc[last] ^= 0xFF;
        assert!(parse(&bad_crc).expect_err("数据 CRC").contains("数据 CRC"));

        let truncated = &good[..good.len() - 4];
        assert!(parse(truncated).expect_err("截断").contains("文件长度"));

        let mut extra = good.clone();
        extra.push(0);
        assert!(parse(&extra).expect_err("尾部").contains("文件长度"));

        let mut bad_header_crc = good.clone();
        bad_header_crc[HEADER_LEN] ^= 0xFF;
        assert!(
            parse(&bad_header_crc)
                .expect_err("头部 CRC")
                .contains("头部 CRC")
        );

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn reader_rejects_semantic_corruption() {
        let (path, good) = write_single("semantic.bin", &[0, 1]);
        let offsets_offset = read_u64(&good, 60).expect("offsets 偏移") as usize;
        let chosen_offset = read_u64(&good, 68).expect("chosen 偏移") as usize;
        let kinds_offset = read_u64(&good, 116).expect("kinds 偏移") as usize;

        let mut zero_count = good.clone();
        put_u64(&mut zero_count[offsets_offset + 8..offsets_offset + 16], 0);
        reseal(&mut zero_count);
        assert!(
            parse(&zero_count)
                .expect_err("count")
                .contains("候选区间为空")
        );

        let mut bad_offsets = good.clone();
        put_u64(&mut bad_offsets[offsets_offset + 8..offsets_offset + 16], 3);
        reseal(&mut bad_offsets);
        assert!(parse(&bad_offsets).expect_err("累计").contains("偏移累计"));

        let mut bad_chosen = good.clone();
        put_u32(&mut bad_chosen[chosen_offset..chosen_offset + 4], 2);
        reseal(&mut bad_chosen);
        assert!(parse(&bad_chosen).expect_err("chosen").contains("chosen"));

        let mut bad_kind = good.clone();
        put_u32(&mut bad_kind[kinds_offset..kinds_offset + 4], 99);
        reseal(&mut bad_kind);
        assert!(parse(&bad_kind).expect_err("kinds").contains("kinds"));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn crc_matches_reference_vector() {
        let mut crc = Crc32::new();
        crc.update(b"123456789");
        assert_eq!(crc.checksum(), 0xCBF4_3926);
    }
}
