//! 卡牌价值事实：观测槽位（R3）、玩法匹配（R4）与光环核心（R2）的唯一来源。
//!
//! 纯函数，只读 `Catalog`；数值刻意简单——价值模型的作用是给策略一个稳定的
//! 先验，不是替代学习。

use std::collections::BTreeMap;

use rule_engine::data::{Card, CardType, Catalog, CategoryKind, Playstyle};

/// 单张卡的静态事实。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardFact {
    /// 已归一化到 `[-1, 1]` 的规则价值。
    pub value: f32,
    pub aura_core: bool,
    /// 是否为随从；三连进度只对随从有意义。
    pub minion: bool,
    /// 是否属于商店池；召唤物与衍生卡不参与三连。
    pub pool: bool,
    /// `play:` 归属位掩码，位序同 [`Playstyle::ALL`]。
    pub playstyles: u16,
}

impl CardFact {
    pub fn matches(&self, playstyle: usize) -> bool {
        self.playstyles & (1u16 << playstyle) != 0
    }
}

/// 目录内全部卡牌的事实表；按卡 id 索引，缺失卡返回 `None`。
#[derive(Debug, Clone, Default)]
pub struct CardFacts {
    facts: BTreeMap<String, CardFact>,
}

impl CardFacts {
    pub fn build(catalog: &Catalog) -> Self {
        let facts = catalog
            .cards
            .values()
            .map(|card| {
                (
                    card.id.clone(),
                    CardFact {
                        value: normalize_value(raw_card_value(card)),
                        aura_core: card.aura_core,
                        minion: card.card_type == CardType::Minion,
                        pool: card.in_shop_pool,
                        playstyles: playstyle_bits(card),
                    },
                )
            })
            .collect();
        Self { facts }
    }

    pub fn get(&self, card_id: &str) -> Option<&CardFact> {
        self.facts.get(card_id)
    }

    /// 缺失卡的边际价值按 0 处理；编码路径不因衍生卡/未知 id 失败。
    pub fn value(&self, card_id: &str) -> f32 {
        self.facts
            .get(card_id)
            .map(|fact| fact.value)
            .unwrap_or(0.0)
    }

    pub fn len(&self) -> usize {
        self.facts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.facts.is_empty()
    }
}

/// 规则价值原始分：身材、星级、技能数与玩法归属。
pub fn raw_card_value(card: &Card) -> f32 {
    let stats = card.attack.unwrap_or(0) as f32 + card.health.unwrap_or(0) as f32;
    let play = card
        .categories
        .iter()
        .filter(|category| category.kind == CategoryKind::Play)
        .count();
    stats * 0.5 + f32::from(card.level) * 2.0 + card.skills.len() as f32 * 1.5 + play as f32 * 0.5
}

/// `clamp(raw / 100, -1, 1)`；R20 的口径。
pub fn normalize_value(raw: f32) -> f32 {
    (raw / 100.0).clamp(-1.0, 1.0)
}

fn playstyle_bits(card: &Card) -> u16 {
    let mut bits = 0u16;
    for category in &card.categories {
        if category.kind != CategoryKind::Play {
            continue;
        }
        if let Some(playstyle) = Playstyle::from_id(&category.value) {
            let position = Playstyle::ALL
                .iter()
                .position(|candidate| *candidate == playstyle)
                .expect("from_id 只返回 ALL 内的玩法");
            bits |= 1u16 << position;
        }
    }
    bits
}
