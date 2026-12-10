//! 权重格式：单个 safetensors 文件。
//!
//! 张量统一为 `F32`、一维形状 `[len]`；文件 metadata 记录 schema/weights
//! 版本与三张嵌入表的条目数。加载时两套版本都必须与当前二进制一致，
//! 旧版「JSON 清单 + `.bin`」格式不再兼容。

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use ai_core::CardIndex;
use safetensors::tensor::TensorView;
use safetensors::{Dtype, SafeTensors, serialize_to_file};

use crate::ModelError;

/// 权重格式版本；观测布局或张量语义变化时递增。
///
/// 2：观测维度 250 → 431（补齐商店可购买性、关键词、技能次数、待选与对手座位）。
/// 3：候选特征 24 → 40 且动作头改为「候选自注意力 + 类别/组内两层头」，
///    `cand.1` 由 `kind.*`、`group.*`、`attn.*` 取代。
/// 4：观测输入归一化（索引/玩法位），`OBS_DIM` 431 → 443，`trunk.0.*` 输入维度随之变化。
/// 5：效果层 R1–R6 带来的观测/候选布局变化。
/// 6：估值前向接入英雄嵌入（`value.0` 的输入语义变化：主干前 `card_emb`
///    维叠加 `hero.emb`），旧权重的估值读数不再兼容。
/// 7：吸收关键词位带来的观测维度变化（`OBS_DIM` 560 → 567），旧权重输入维度不兼容。
pub const WEIGHTS_VERSION: u32 = 7;

/// 落盘文件名；`save` 收到目录时写到 `<目录>/deploy.safetensors`。
pub const WEIGHTS_FILE: &str = "deploy.safetensors";

const META_SCHEMA_VERSION: &str = "schema_version";
const META_WEIGHTS_VERSION: &str = "weights_version";
const META_CARD_COUNT: &str = "card_count";
const META_HERO_COUNT: &str = "hero_count";
const META_SKILL_COUNT: &str = "skill_count";

/// 一份模型权重。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Weights {
    pub tensors: BTreeMap<String, Vec<f32>>,
    /// 卡牌嵌入表条目数。
    pub card_count: usize,
    /// 英雄嵌入表条目数。
    pub hero_count: usize,
    /// 技能嵌入表条目数。
    pub skill_count: usize,
}

impl Weights {
    /// 写入权重；`path` 可以是文件，也可以是目录。
    ///
    /// 传入目录（或没有扩展名的路径）时写到 `<目录>/deploy.safetensors`；
    /// 传入文件路径时按该文件写。写入前先校验所有张量都是有限值：训练发散
    /// 得到的 NaN 权重一旦落盘，加载端的 ReLU 会把 NaN 吃掉，评测会给出一个
    /// 看起来正常的分数，掩盖真正的故障。
    pub fn save(&self, path: &Path) -> Result<(), ModelError> {
        for (name, data) in &self.tensors {
            if let Some(index) = data.iter().position(|value| !value.is_finite()) {
                return Err(ModelError::NonFinite(format!("{name}（第 {index} 项）")));
            }
        }

        let path = resolve_write_path(path);
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }

        let mut metadata = HashMap::new();
        metadata.insert(
            META_SCHEMA_VERSION.to_string(),
            ai_core::SCHEMA_VERSION.to_string(),
        );
        metadata.insert(
            META_WEIGHTS_VERSION.to_string(),
            WEIGHTS_VERSION.to_string(),
        );
        metadata.insert(META_CARD_COUNT.to_string(), self.card_count.to_string());
        metadata.insert(META_HERO_COUNT.to_string(), self.hero_count.to_string());
        metadata.insert(META_SKILL_COUNT.to_string(), self.skill_count.to_string());

        // safetensors 的视图借用字节缓冲；缓冲必须活到序列化结束。
        let buffers: Vec<(&str, Vec<u8>)> = self
            .tensors
            .iter()
            .map(|(name, data)| {
                let mut bytes = Vec::with_capacity(data.len() * 4);
                for value in data {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                (name.as_str(), bytes)
            })
            .collect();
        let views = buffers
            .iter()
            .map(|(name, bytes)| {
                let len = bytes.len() / 4;
                TensorView::new(Dtype::F32, vec![len], bytes)
                    .map(|view| (*name, view))
                    .map_err(|error| ModelError::Format(format!("构造张量 {name} 失败：{error}")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        serialize_to_file(views, Some(metadata), &path).map_err(|error| {
            ModelError::Format(format!("写入 {} 失败：{error}", path.display()))
        })?;
        Ok(())
    }

    /// 读取权重并校验 metadata 中的两套版本。
    ///
    /// `path` 可以是文件，也可以是目录（目录下取 `deploy.safetensors`）。
    pub fn load(path: &Path) -> Result<Self, ModelError> {
        let path = resolve_read_path(path);
        let bytes = fs::read(&path).map_err(|error| {
            let mut message = format!("读取权重文件 {} 失败：{error}", display_path(&path));
            // 目录被改写成 deploy.safetensors 后，旧产物目录只剩 weights.json：
            // 只报「文件不存在」会让人以为路径没找对，必须点名旧格式。
            if error.kind() == std::io::ErrorKind::NotFound
                && let Some(legacy) = path
                    .parent()
                    .map(|parent| parent.join("weights.json"))
                    .filter(|legacy| legacy.is_file())
            {
                message.push_str(&format!(
                    "；同目录存在 {}。旧版权重为 weights.json，格式已改，需重新导出",
                    legacy.display()
                ));
            }
            // 保留原 IO 错误的 kind，调用方仍能按 NotFound 等语义判断。
            ModelError::Io(std::io::Error::new(error.kind(), message))
        })?;
        if looks_like_json(&bytes) {
            return Err(ModelError::Format(format!(
                "{} 是旧版 JSON 权重，当前只支持 safetensors，需要重新导出",
                path.display()
            )));
        }
        let (_, header) = SafeTensors::read_metadata(&bytes).map_err(|error| {
            ModelError::Format(format!(
                "解析权重文件 {} 失败（{error}）；旧版 JSON 权重与损坏文件都不受支持，需要重新导出",
                path.display()
            ))
        })?;
        let tensors_file = SafeTensors::deserialize(&bytes).map_err(|error| {
            ModelError::Format(format!(
                "解析权重文件 {} 失败（{error}）；旧版 JSON 权重与损坏文件都不受支持，需要重新导出",
                path.display()
            ))
        })?;

        let metadata = header.metadata();
        let metadata = metadata.as_ref().ok_or_else(|| {
            ModelError::Format(format!(
                "权重文件 {} 缺少版本 metadata，需要重新导出",
                path.display()
            ))
        })?;
        let weights_version = metadata_u32(metadata, META_WEIGHTS_VERSION)?;
        if weights_version != WEIGHTS_VERSION {
            return Err(ModelError::Version(weights_version));
        }
        let schema_version = metadata_u32(metadata, META_SCHEMA_VERSION)?;
        if schema_version != ai_core::SCHEMA_VERSION {
            return Err(ModelError::SchemaVersion(schema_version));
        }

        let mut tensors = BTreeMap::new();
        for (name, view) in tensors_file.iter() {
            if view.dtype() != Dtype::F32 {
                return Err(ModelError::Shape(format!(
                    "张量 {name} 类型 {:?} 不是 F32",
                    view.dtype()
                )));
            }
            let shape = view.shape();
            if shape.len() != 1 {
                return Err(ModelError::Shape(format!(
                    "张量 {name} 形状 {shape:?} 不是一维"
                )));
            }
            let len = shape[0];
            let expected = len
                .checked_mul(4)
                .ok_or_else(|| ModelError::Shape(format!("张量 {name} 长度溢出")))?;
            if view.data().len() != expected {
                return Err(ModelError::Shape(format!(
                    "张量 {name} 数据 {} 字节，与形状 {shape:?} 不符",
                    view.data().len()
                )));
            }
            let mut data = Vec::with_capacity(len);
            for chunk in view.data().chunks_exact(4) {
                data.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
            }
            // 长度对得上不代表内容有效：发散训练的产物会在这里被挡住。
            if let Some(index) = data.iter().position(|value| !value.is_finite()) {
                return Err(ModelError::NonFinite(format!("{name}（第 {index} 项）")));
            }
            tensors.insert(name.to_string(), data);
        }

        Ok(Self {
            tensors,
            card_count: metadata_usize(metadata, META_CARD_COUNT)?,
            hero_count: metadata_usize(metadata, META_HERO_COUNT)?,
            skill_count: metadata_usize(metadata, META_SKILL_COUNT)?,
        })
    }

    /// 嵌入表条目数必须与目录索引一致，否则拒绝使用。
    pub fn validate(&self, index: &CardIndex) -> Result<(), ModelError> {
        let expected = (index.card_count(), index.hero_count(), index.skill_count());
        let actual = (self.card_count, self.hero_count, self.skill_count);
        if expected != actual {
            return Err(ModelError::Shape(format!(
                "嵌入表 {actual:?} 与目录 {expected:?} 不符"
            )));
        }
        Ok(())
    }

    /// 设置或替换一个张量。
    pub fn set(&mut self, name: &str, data: Vec<f32>) {
        self.tensors.insert(name.to_string(), data);
    }

    /// 读取一个张量。
    pub fn get(&self, name: &str) -> Option<&[f32]> {
        self.tensors.get(name).map(Vec::as_slice)
    }
}

/// 写入路径：目录（或没有扩展名的路径）落 `deploy.safetensors`，文件路径原样使用。
fn resolve_write_path(path: &Path) -> PathBuf {
    if path.is_dir() || path.extension().is_none() {
        path.join(WEIGHTS_FILE)
    } else {
        path.to_path_buf()
    }
}

/// 读取路径：目录落 `deploy.safetensors`，文件路径原样使用。
fn resolve_read_path(path: &Path) -> PathBuf {
    if path.is_dir() {
        path.join(WEIGHTS_FILE)
    } else {
        path.to_path_buf()
    }
}

/// 错误信息里的完整路径；相对路径转绝对，失败时回退原样。
fn display_path(path: &Path) -> String {
    std::path::absolute(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .display()
        .to_string()
}

/// safetensors 以 8 字节小端头长开头；JSON 清单则以 `{`/`[` 开头。
fn looks_like_json(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .find(|byte| !byte.is_ascii_whitespace())
        .is_some_and(|byte| matches!(byte, b'{' | b'['))
}

fn metadata_u32(metadata: &HashMap<String, String>, key: &str) -> Result<u32, ModelError> {
    let value = metadata
        .get(key)
        .ok_or_else(|| ModelError::Format(format!("权重 metadata 缺少 {key}，需要重新导出")))?;
    value.parse().map_err(|_| {
        ModelError::Format(format!(
            "权重 metadata {key}={value} 不是整数，需要重新导出"
        ))
    })
}

fn metadata_usize(metadata: &HashMap<String, String>, key: &str) -> Result<usize, ModelError> {
    let value = metadata
        .get(key)
        .ok_or_else(|| ModelError::Format(format!("权重 metadata 缺少 {key}，需要重新导出")))?;
    value.parse().map_err(|_| {
        ModelError::Format(format!(
            "权重 metadata {key}={value} 不是整数，需要重新导出"
        ))
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use safetensors::Dtype;
    use safetensors::tensor::TensorView;
    use tempfile::tempdir;

    use super::*;

    /// 一份非空的小权重，覆盖张量、条目数与 metadata 的完整写读路径。
    fn sample_weights() -> Weights {
        let mut weights = Weights {
            card_count: 7,
            hero_count: 3,
            skill_count: 2,
            ..Weights::default()
        };
        weights.set("trunk.0.weight", vec![0.0, 0.5, -0.25]);
        weights
    }

    /// 用给定版本号直接写一份 safetensors，绕开 `save` 的当前版本常量。
    fn write_with_versions(path: &Path, weights_version: u32, schema_version: u32) {
        let raw: Vec<u8> = [0.0f32, 0.5, -0.25]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        let view = TensorView::new(Dtype::F32, vec![3], &raw).expect("张量视图");
        let mut metadata = HashMap::new();
        metadata.insert("schema_version".to_string(), schema_version.to_string());
        metadata.insert("weights_version".to_string(), weights_version.to_string());
        metadata.insert("card_count".to_string(), "0".to_string());
        metadata.insert("hero_count".to_string(), "0".to_string());
        metadata.insert("skill_count".to_string(), "0".to_string());
        safetensors::serialize_to_file(vec![("trunk.0.weight", view)], Some(metadata), path)
            .expect("写入测试权重");
    }

    #[test]
    fn safetensors_round_trip_preserves_tensors_and_counts() {
        let dir = tempdir().expect("临时目录");
        let path = dir.path().join("weights.safetensors");
        let weights = sample_weights();
        weights.save(&path).expect("写入");
        let loaded = Weights::load(&path).expect("读取");
        assert_eq!(loaded, weights);
    }

    #[test]
    fn safetensors_data_section_is_four_byte_aligned() {
        let dir = tempdir().expect("临时目录");
        let path = dir.path().join("weights.safetensors");
        sample_weights().save(&path).expect("写入");
        let bytes = std::fs::read(&path).expect("读文件");
        let header_len = u64::from_le_bytes(bytes[0..8].try_into().expect("头")) as usize;
        assert_eq!((8 + header_len) % 4, 0);
    }

    #[test]
    fn directory_path_writes_deploy_safetensors() {
        let dir = tempdir().expect("临时目录");
        let out = dir.path().join("model");
        std::fs::create_dir_all(&out).expect("建目录");
        let weights = sample_weights();
        weights.save(&out).expect("写入目录");

        assert!(
            out.join(WEIGHTS_FILE).is_file(),
            "目录下应写 deploy.safetensors"
        );
        assert_eq!(Weights::load(&out).expect("按目录读取"), weights);
        assert_eq!(
            Weights::load(&out.join(WEIGHTS_FILE)).expect("按文件读取"),
            weights
        );
    }

    /// 旧版本权重必须被拒绝：布局变了却按旧偏移量读张量，加载端会静默错位。
    #[test]
    fn rejects_older_weights_version() {
        let dir = tempdir().expect("临时目录");
        let path = dir.path().join("deploy.safetensors");
        write_with_versions(&path, WEIGHTS_VERSION - 1, ai_core::SCHEMA_VERSION);

        let error = Weights::load(&path).expect_err("旧版本必须拒绝");
        assert!(error.to_string().contains("版本"), "{error}");
        assert!(error.to_string().contains("重新导出"), "{error}");
    }

    /// 观测/候选布局变化时 schema 也会变；schema 不符同样不能用。
    #[test]
    fn rejects_schema_version_mismatch() {
        let dir = tempdir().expect("临时目录");
        let path = dir.path().join("deploy.safetensors");
        write_with_versions(&path, WEIGHTS_VERSION, ai_core::SCHEMA_VERSION - 1);

        let error = Weights::load(&path).expect_err("旧 schema 必须拒绝");
        assert!(error.to_string().contains("schema"), "{error}");
        assert!(error.to_string().contains("版本"), "{error}");
        assert!(error.to_string().contains("重新导出"), "{error}");
    }

    /// 旧的 JSON 清单 + `.bin` 不再兼容，必须直接提示重新导出。
    #[test]
    fn rejects_legacy_json_weights_with_reexport_hint() {
        let dir = tempdir().expect("临时目录");
        let path = dir.path().join(WEIGHTS_FILE);
        std::fs::write(
            &path,
            br#"{"version":5,"card_count":0,"hero_count":0,"skill_count":0,"tensors":{}}"#,
        )
        .expect("写旧格式");

        let error = Weights::load(&path).expect_err("旧格式必须拒绝");
        assert!(error.to_string().contains("重新导出"), "{error}");
    }

    /// 目录里的旧版权重不再是读取目标：错误必须指出实际查找的路径，并提示
    /// 旧格式需要重新导出；IO 错误类型不能被错误信息包装吞掉。
    #[test]
    fn missing_weights_reports_resolved_path_and_legacy_hint() {
        let dir = tempdir().expect("临时目录");
        let model = dir.path().join("model");
        std::fs::create_dir_all(&model).expect("建目录");
        std::fs::write(model.join("weights.json"), b"{}").expect("写旧权重");

        let error = Weights::load(&model).expect_err("缺 deploy.safetensors 必须失败");
        match &error {
            ModelError::Io(source) => assert_eq!(
                source.kind(),
                std::io::ErrorKind::NotFound,
                "应保留原有 IO 错误类型"
            ),
            other => panic!("应保留 IO 错误变体，实际 {other:?}"),
        }
        let message = error.to_string();
        assert!(message.contains("deploy.safetensors"), "{message}");
        assert!(
            message.contains(&model.display().to_string()),
            "错误信息应带完整的查找路径：{message}"
        );
        assert!(message.contains("weights.json"), "{message}");
        assert!(message.contains("重新导出"), "{message}");
    }

    /// 没有 metadata 的文件无法确认布局版本，同样拒绝。
    #[test]
    fn rejects_safetensors_without_metadata() {
        let dir = tempdir().expect("临时目录");
        let path = dir.path().join("deploy.safetensors");
        let raw = [1.0f32]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<_>>();
        let view = TensorView::new(Dtype::F32, vec![1], &raw).expect("张量视图");
        safetensors::serialize_to_file(vec![("trunk.0.weight", view)], None, &path).expect("写入");

        let error = Weights::load(&path).expect_err("缺少 metadata 必须拒绝");
        assert!(error.to_string().contains("重新导出"), "{error}");
    }
}
