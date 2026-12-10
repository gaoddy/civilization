//! 卡牌协同关系表：卡牌-卡牌、卡牌-英雄的 `0..=10` 相关性。
//!
//! 关系由训练侧自博弈统计生成，随卡表提交；规则引擎只读取，不在运行时训练或
//! 读取模型权重。表缺失或为空时所有相关性为 0，商店行为回到完全随机。

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::data::{Card, HeroCard};
use crate::error::CatalogError;

/// 关系表文件格式版本。
pub const RELATIONS_SCHEMA_VERSION: u32 = 1;

/// 相关性上限；「最相关」策略只取该值。
pub const MAX_RELEVANCE: u8 = 10;

/// 商店刷新策略。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShopStrategy {
    /// 完全随机：按星级权重与同星级候选均匀抽取。
    Random,
    /// 最相关：优先在该星级候选中取与上下文相关性为 10 的卡，没有时回落随机。
    #[default]
    MostRelevant,
}

/// 只读协同关系表。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Relations {
    /// 卡牌 id → 关联卡牌 id → 相关性。
    card_card: BTreeMap<String, BTreeMap<String, u8>>,
    /// 卡牌 id → 英雄 id → 相关性。
    card_hero: BTreeMap<String, BTreeMap<String, u8>>,
    /// 生成时写入的卡表指纹，供加载与数据校验比对。
    catalog_hash: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRelations {
    schema_version: u32,
    catalog_hash: String,
    /// 生成口径；规则引擎只读取关系，不参与判定。
    #[serde(default)]
    #[allow(dead_code, reason = "生成物元数据随文件保留，加载期不读取")]
    generated: serde_json::Value,
    #[serde(default)]
    card_card: BTreeMap<String, BTreeMap<String, u8>>,
    #[serde(default)]
    card_hero: BTreeMap<String, BTreeMap<String, u8>>,
}

impl Relations {
    /// 从 `relations.json` 文本建立关系表，并校验所有 id 都存在于当前目录。
    ///
    /// # Errors
    ///
    /// JSON 无法解析、`schema_version` 不支持、值越界或 id 不在目录中时返回错误。
    pub fn from_json(
        raw: &str,
        cards: &BTreeMap<String, Card>,
        heroes: &BTreeMap<String, HeroCard>,
    ) -> Result<Self, CatalogError> {
        let parsed: RawRelations =
            serde_json::from_str(raw).map_err(|err| CatalogError::File("relations.json", err))?;
        if parsed.schema_version != RELATIONS_SCHEMA_VERSION {
            return Err(CatalogError::Rule(format!(
                "relations.json: 不支持的 schema_version {}（期望 {RELATIONS_SCHEMA_VERSION}）",
                parsed.schema_version
            )));
        }
        validate_rows(
            "card_card",
            &parsed.card_card,
            cards.keys(),
            Some(cards.keys()),
        )?;
        validate_rows(
            "card_hero",
            &parsed.card_hero,
            cards.keys(),
            Some(heroes.keys()),
        )?;
        Ok(Self {
            card_card: parsed.card_card,
            card_hero: parsed.card_hero,
            catalog_hash: Some(parsed.catalog_hash),
        })
    }

    /// 关系表是否为空；空表时所有相关性为 0。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.card_card.is_empty() && self.card_hero.is_empty()
    }

    /// 生成时写入的卡表指纹。
    #[must_use]
    pub fn catalog_hash(&self) -> Option<&str> {
        self.catalog_hash.as_deref()
    }

    /// 候选卡与玩家上下文的最大相关性。
    ///
    /// 上下文由英雄、棋盘与手牌的卡牌 id 组成：先对每张卡取双向关系的最大值，
    /// 再与英雄关系取最大值。候选卡自身不参与比较。
    pub fn relevance<'a, I>(&self, card: &str, hero: Option<&str>, context: I) -> u8
    where
        I: IntoIterator<Item = &'a String>,
    {
        let mut best = 0u8;
        let row = self.card_card.get(card);
        for other in context {
            if other == card {
                continue;
            }
            if let Some(relevance) = row.and_then(|row| row.get(other)).copied() {
                best = best.max(relevance);
            }
            if let Some(relevance) = self
                .card_card
                .get(other)
                .and_then(|reverse| reverse.get(card))
                .copied()
            {
                best = best.max(relevance);
            }
            if best == MAX_RELEVANCE {
                return MAX_RELEVANCE;
            }
        }
        if let (Some(hero), Some(row)) = (hero, self.card_hero.get(card)) {
            best = best.max(row.get(hero).copied().unwrap_or(0));
        }
        best
    }
}

/// 校验关系表的一层映射：键与值都必须在允许集合内，值在 `0..=10`。
fn validate_rows<'a>(
    table: &'static str,
    rows: &BTreeMap<String, BTreeMap<String, u8>>,
    keys: impl Iterator<Item = &'a String>,
    values: Option<impl Iterator<Item = &'a String>>,
) -> Result<(), CatalogError> {
    let keys: BTreeSet<&str> = keys.map(String::as_str).collect();
    let values: Option<BTreeSet<&str>> = values.map(|values| values.map(String::as_str).collect());
    for (key, row) in rows {
        if !keys.contains(key.as_str()) {
            return Err(CatalogError::Rule(format!(
                "relations.json: {table} 的卡牌 id {key} 不在当前目录中"
            )));
        }
        for (value, relevance) in row {
            if *relevance > MAX_RELEVANCE {
                return Err(CatalogError::Rule(format!(
                    "relations.json: {table}.{key}.{value} 的相关性 {relevance} 超出 0..=10"
                )));
            }
            if let Some(allowed) = &values
                && !allowed.contains(value.as_str())
            {
                return Err(CatalogError::Rule(format!(
                    "relations.json: {table}.{key} 的目标 id {value} 不在当前目录中"
                )));
            }
        }
    }
    Ok(())
}
