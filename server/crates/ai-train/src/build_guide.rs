//! 构筑指引：从最强棋盘组合挖掘出的核心随从集合，作为势函数塑形目标。
//!
//! 指引文件由 `python -m train.build_guide` 从逐局明细生成，记录卡表指纹与
//! 每条核心组合的随从 id / 等级。训练加载时按当前卡表校验指纹与卡牌存在性，
//! 把随从 id 映射成观测里的卡牌索引，供 `GuideShaping` 直接读棋盘槽位。

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use ai_core::{CardIndex, Observation};
use rule_engine::data::{CardType, Catalog};
use serde::Deserialize;

/// 构筑指引文件结构版本；与 `train.build_guide.GUIDE_SCHEMA` 一致。
pub const GUIDE_SCHEMA: u32 = 1;

#[derive(Debug, Clone, Deserialize)]
struct GuideFile {
    schema: u32,
    catalog_hash: String,
    cores: Vec<GuideCoreFile>,
}

#[derive(Debug, Clone, Deserialize)]
struct GuideCoreFile {
    cards: Vec<GuideCardFile>,
}

#[derive(Debug, Clone, Deserialize)]
struct GuideCardFile {
    card_id: String,
}

/// 构筑指引里的一条核心组合，卡牌已映射成观测卡牌索引。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideCore {
    pub cards: Vec<GuideCard>,
    /// 核心随从里最高等级(星级)，用于衡量当前时代离解锁该组合的进度。
    pub max_level: u8,
}

/// 构筑指引里的一张随从牌。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuideCard {
    pub card: i32,
    pub level: u8,
}

/// 已校验并映射卡牌索引的构筑指引集合。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildGuide {
    cores: Vec<GuideCore>,
}

impl BuildGuide {
    /// 读取并校验构筑指引；卡表指纹必须与当前目录一致。
    pub fn load(path: &Path, catalog: &Catalog, index: &CardIndex) -> Result<Self, String> {
        let data = fs::read_to_string(path)
            .map_err(|error| format!("读取构筑指引失败 {}：{error}", path.display()))?;
        let file: GuideFile = serde_json::from_str(&data)
            .map_err(|error| format!("解析构筑指引失败 {}：{error}", path.display()))?;
        if file.schema != GUIDE_SCHEMA {
            return Err(format!(
                "构筑指引 schema {} 与环境要求 {} 不符",
                file.schema, GUIDE_SCHEMA
            ));
        }
        let actual_hash = ai_core::catalog_hash(catalog);
        if file.catalog_hash != actual_hash {
            return Err(format!(
                "构筑指引卡表指纹 {} 与当前卡表 {} 不符",
                file.catalog_hash, actual_hash
            ));
        }
        let mut cores = Vec::new();
        for raw_core in file.cores {
            let mut cards = Vec::new();
            for raw_card in raw_core.cards {
                let Some(card) = catalog.cards.get(&raw_card.card_id) else {
                    return Err(format!(
                        "构筑指引引用了卡表里不存在的卡牌 {}",
                        raw_card.card_id
                    ));
                };
                if card.card_type != CardType::Minion {
                    return Err(format!("构筑指引核心随从 {} 不是随从牌", raw_card.card_id));
                }
                let card_index = index.card(&raw_card.card_id);
                if card_index < 0 {
                    return Err(format!("卡牌 {} 在观测索引里缺失", raw_card.card_id));
                }
                cards.push(GuideCard {
                    card: card_index,
                    level: card.level,
                });
            }
            cards.sort_by_key(|card| card.card);
            cards.dedup_by_key(|card| card.card);
            if cards.is_empty() {
                continue;
            }
            let max_level = cards.iter().map(|card| card.level).max().unwrap_or(1);
            cores.push(GuideCore { cards, max_level });
        }
        if cores.is_empty() {
            return Err("构筑指引没有可用的核心组合".to_string());
        }
        Ok(Self { cores })
    }

    pub fn core_count(&self) -> usize {
        self.cores.len()
    }

    pub fn cores(&self) -> &[GuideCore] {
        &self.cores
    }

    /// 棋盘与指引核心组合的匹配度，落在 `[0, 1]`。
    ///
    /// 对每条核心组合计算：已有核心随从覆盖率 × 时代就绪度
    /// `min(1, 当前时代 / 核心最高等级)`。取所有核心组合里最大的一条。
    /// 只有至少命中一张核心随从时才计分，避免单纯升时代带来的奖励。
    pub fn potential(&self, obs: &Observation) -> f32 {
        if self.cores.is_empty() {
            return 0.0;
        }
        let mut present: HashSet<i32> = HashSet::new();
        for slot in &obs.board {
            if slot.valid > 0.5 && slot.card >= 0 {
                present.insert(slot.card);
            }
        }
        if present.is_empty() {
            return 0.0;
        }
        let era = f32::from(obs.era.max(1));
        let mut best = 0.0f32;
        for core in &self.cores {
            let matched = core
                .cards
                .iter()
                .filter(|card| present.contains(&card.card))
                .count();
            if matched == 0 {
                continue;
            }
            let coverage = matched as f32 / core.cards.len() as f32;
            let readiness = (era / f32::from(core.max_level.max(1))).min(1.0);
            best = best.max(coverage * readiness);
        }
        best.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ai_core::{OBS_DIM, Slot};
    use std::path::PathBuf;

    fn catalog() -> Catalog {
        Catalog::from_json(
            include_str!("../../../data/current/cards.json"),
            include_str!("../../../data/current/heroes.json"),
            include_str!("../../../data/current/skills.json"),
            include_str!("../../../data/current/config.json"),
            include_str!("../../../data/current/taxonomy.json"),
        )
        .expect("当前卡表可解析")
    }

    fn unique_path(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "build-guide-{tag}-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("系统时钟")
                .as_nanos()
        ))
    }

    fn write_guide(path: &Path, catalog: &Catalog, cores: serde_json::Value) {
        let file = serde_json::json!({
            "schema": GUIDE_SCHEMA,
            "catalog_hash": ai_core::catalog_hash(catalog),
            "cores": cores,
        });
        fs::write(path, serde_json::to_string(&file).expect("序列化")).expect("写指引");
    }

    fn observation(era: u8, cards: &[i32]) -> Observation {
        let mut obs = Observation {
            era,
            ..Default::default()
        };
        for (slot, card) in obs.board.iter_mut().zip(cards) {
            if *card >= 0 {
                *slot = Slot {
                    card: *card,
                    valid: 1.0,
                    ..Slot::default()
                };
            }
        }
        obs
    }

    #[test]
    fn load_maps_cards_and_rejects_bad_catalog_hash() {
        let catalog = catalog();
        let index = CardIndex::build(&catalog);
        let path = unique_path("load");
        write_guide(
            &path,
            &catalog,
            serde_json::json!([{"cards": [{"card_id": "e-coli"}, {"card_id": "bacteria-aura"}]}]),
        );
        let guide = BuildGuide::load(&path, &catalog, &index).expect("加载指引");
        assert_eq!(guide.core_count(), 1);
        assert_eq!(guide.cores()[0].cards.len(), 2);
        assert_eq!(guide.cores()[0].max_level, 4);
        let _ = fs::remove_file(&path);

        let bad = unique_path("bad-hash");
        fs::write(
            &bad,
            serde_json::json!({
                "schema": GUIDE_SCHEMA,
                "catalog_hash": "0000000000000000",
                "cores": [{"cards": [{"card_id": "e-coli"}]}],
            })
            .to_string(),
        )
        .expect("写坏指引");
        assert!(BuildGuide::load(&bad, &catalog, &index).is_err());
        let _ = fs::remove_file(&bad);
    }

    #[test]
    fn potential_rewards_coverage_and_era_readiness() {
        let catalog = catalog();
        let index = CardIndex::build(&catalog);
        let path = unique_path("potential");
        write_guide(
            &path,
            &catalog,
            serde_json::json!([{"cards": [{"card_id": "e-coli"}, {"card_id": "bacteria-aura"}]}]),
        );
        let guide = BuildGuide::load(&path, &catalog, &index).expect("加载指引");
        let _ = fs::remove_file(&path);
        let ecoli = index.card("e-coli");
        let aura = index.card("bacteria-aura");
        assert_eq!(guide.potential(&observation(1, &[])), 0.0);
        let partial_early = guide.potential(&observation(1, &[ecoli]));
        let partial_ready = guide.potential(&observation(4, &[ecoli]));
        let full = guide.potential(&observation(4, &[ecoli, aura]));
        assert!(partial_early > 0.0);
        assert!(partial_ready > partial_early, "高星核心随时代提升");
        assert!((full - 1.0).abs() < f32::EPSILON);
        let _ = OBS_DIM;
    }
}
