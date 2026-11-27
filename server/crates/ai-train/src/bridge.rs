//! 训练批次的双缓冲共享内存：`run_dir/batch.bin` 映射为两个等长槽位。
//!
//! Rust 采样侧写满 `round % 2` 号槽位后翻转轮次；Python worker 只读稳定
//! 槽位。两个槽位互不覆盖，写入第 `r` 轮不会破坏第 `r - 1` 轮的数据。
//! 控制协议（Task 9）的 `train` 消息携带 `round` 与 `slot`，本模块只负责
//! 内存映射与槽位选择。
//!
//! 单槽长度取 [`Layout::byte_len`]（已向上补齐到 4 的倍数），因此
//! `index * slot_len` 恒为 4 的倍数，第二个槽的 f32 列相对映射基址同样对齐。

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

use memmap2::MmapMut;

use crate::batch::Layout;

/// 双缓冲共享内存。
#[derive(Debug)]
pub struct DoubleBuffer {
    file: File,
    map: MmapMut,
    layout: Layout,
}

impl DoubleBuffer {
    /// 创建（或复用）`path` 并映射 `2 * slot_len` 字节。
    ///
    /// 文件已存在时保留原内容（只按布局长度截断/扩展），因此重启进程可以
    /// 直接复用上一次的槽位。
    pub fn create(path: impl AsRef<Path>, layout: Layout) -> io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        Self::map(file, layout, true)
    }

    /// 打开已存在的双缓冲文件。
    pub fn open(path: impl AsRef<Path>, layout: Layout) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        Self::map(file, layout, false)
    }

    fn map(file: File, layout: Layout, resize: bool) -> io::Result<Self> {
        let slot_len = layout.byte_len();
        let needed = (2 * slot_len) as u64;
        let actual = file.metadata()?.len();
        if resize {
            if actual != needed {
                file.set_len(needed)?;
            }
        } else if actual < needed {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("双缓冲文件 {actual} 字节不足，至少需要 {needed} 字节"),
            ));
        }
        // SAFETY: 文件以读写打开且长度已校验；映射生命周期由 `map` 字段持有。
        let map = unsafe { MmapMut::map_mut(&file)? };
        Ok(Self { file, map, layout })
    }

    /// 布局。
    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// 单槽字节数。
    pub fn slot_len(&self) -> usize {
        self.layout.byte_len()
    }

    /// `round % 2` 号槽位的可变视图。
    pub fn slot(&mut self, round: u64) -> &mut [u8] {
        let index = (round % 2) as usize;
        let len = self.slot_len();
        let start = index * len;
        &mut self.map[start..start + len]
    }

    /// `round % 2` 号槽位的只读视图。
    pub fn slot_ref(&self, round: u64) -> &[u8] {
        let index = (round % 2) as usize;
        let len = self.slot_len();
        let start = index * len;
        &self.map[start..start + len]
    }

    /// 刷盘（`msync`），确保其它进程/重新打开可见。
    pub fn flush(&self) -> io::Result<()> {
        self.map.flush()?;
        self.file.sync_all()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use ai_core::{ACTION_FEATURE_DIM, ActionFeatures};

    use super::*;
    use crate::batch::{BatchView, BatchWriter};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir()
                .join(format!("ai-train-bridge-{}-{counter}", std::process::id()));
            fs::create_dir_all(&dir).expect("创建测试目录");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn layout() -> Layout {
        Layout {
            n_cap: 2,
            m_cap: 3,
            obs_dim: 3,
            feature_dim: 2,
            ..Layout::default()
        }
    }

    fn candidate(seed: i32) -> ActionFeatures {
        let mut values = [0.0f32; ACTION_FEATURE_DIM];
        for (index, value) in values.iter_mut().enumerate() {
            *value = seed as f32 + index as f32 / 100.0;
        }
        ActionFeatures {
            kind: u8::try_from(seed).expect("kind 非负"),
            card: seed,
            target_card: -1,
            skill: seed + 10,
            hero: seed + 20,
            values,
        }
    }

    fn write_batch(buffer: &mut DoubleBuffer, round: u64, obs: f32) {
        let layout = buffer.layout();
        let mut writer = BatchWriter::new(buffer.slot(round), layout);
        writer.set_round(u32::try_from(round).expect("轮次可表示"));
        writer.push(
            &[obs; 3],
            &[candidate(1), candidate(2)],
            1,
            0.0,
            0.0,
            0.0,
            0.0,
            false,
        );
        let _ = writer.finish();
    }

    fn obs_of(buffer: &DoubleBuffer, round: u64) -> Vec<f32> {
        BatchView::new(buffer.slot_ref(round), buffer.layout())
            .expect("槽位可解析")
            .obs(0)
    }

    #[test]
    fn alternates_slots_by_round_parity() {
        let dir = TempDir::new();
        let path = dir.path().join("batch.bin");
        let mut buffer = DoubleBuffer::create(&path, layout()).expect("创建双缓冲");

        write_batch(&mut buffer, 0, 1.0);
        write_batch(&mut buffer, 1, 2.0);
        assert_eq!(obs_of(&buffer, 0), [1.0; 3]);
        assert_eq!(obs_of(&buffer, 1), [2.0; 3]);

        // 第 2 轮与第 0 轮同槽，覆盖后不影响第 1 轮。
        write_batch(&mut buffer, 2, 3.0);
        assert_eq!(obs_of(&buffer, 0), [3.0; 3]);
        assert_eq!(obs_of(&buffer, 1), [2.0; 3]);
    }

    #[test]
    fn persists_across_reopen() {
        let dir = TempDir::new();
        let path = dir.path().join("batch.bin");
        {
            let mut buffer = DoubleBuffer::create(&path, layout()).expect("创建双缓冲");
            write_batch(&mut buffer, 0, 4.0);
            buffer.flush().expect("刷盘");
        }
        let buffer = DoubleBuffer::open(&path, layout()).expect("重新打开");
        assert_eq!(obs_of(&buffer, 0), [4.0; 3]);
    }

    #[test]
    fn file_length_is_two_slots() {
        let dir = TempDir::new();
        let path = dir.path().join("batch.bin");
        let layout = layout();
        let _buffer = DoubleBuffer::create(&path, layout).expect("创建双缓冲");
        let len = fs::metadata(&path).expect("文件元数据").len();
        assert_eq!(len, (2 * layout.byte_len()) as u64);
    }

    #[test]
    fn slot_len_is_four_byte_aligned() {
        let dir = TempDir::new();
        let path = dir.path().join("batch.bin");
        let layout = layout();
        let buffer = DoubleBuffer::create(&path, layout).expect("创建双缓冲");
        assert_eq!(buffer.slot_len(), 284);
        assert_eq!(buffer.slot_len() % 4, 0);
        let len = fs::metadata(&path).expect("文件元数据").len();
        assert_eq!(len, 568);
    }

    #[test]
    fn open_rejects_short_file() {
        let dir = TempDir::new();
        let path = dir.path().join("batch.bin");
        fs::write(&path, [0u8; 4]).expect("写短文件");
        DoubleBuffer::open(&path, layout()).expect_err("长度不足必须报错");
    }
}
