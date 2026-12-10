//! 卡牌协同关系表生成：自博弈统计卡牌-卡牌、卡牌-英雄共现。
//!
//! 不依赖神经权重，直接用当前卡表跑启发式整局。每局结束后读取每名玩家的最终
//! 棋盘与英雄，按最终名次加权累计共现，再用平滑提升度分档到 `0..=10`。
//! 产物是 `server/data/current/relations.json`，规则引擎只读。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use rule_engine::data::Catalog;
use rule_engine::engine::Engine;
use serde::Serialize;

/// 关系表文件格式版本；与 `rule_engine::relations::RELATIONS_SCHEMA_VERSION` 一致。
pub const RELATIONS_SCHEMA_VERSION: u32 = 1;
/// 默认对局数。
pub const DEFAULT_GAMES: usize = 5000;
/// 单张卡/英雄进入统计的最小权重。
pub const DEFAULT_MIN_SAMPLES: u64 = 20;
/// 关系另一端进入统计的最小权重。
pub const DEFAULT_MIN_PARTNER_SAMPLES: u64 = 5;
/// 相关性上限。
const MAX_RELEVANCE: u8 = 10;

/// 生成参数。
#[derive(Debug, Clone, Copy)]
pub struct RelationsConfig {
    pub games: usize,
    pub seed: u64,
    pub min_samples: u64,
    pub min_partner_samples: u64,
}

impl Default for RelationsConfig {
    fn default() -> Self {
        Self {
            games: DEFAULT_GAMES,
            seed: 0,
            min_samples: DEFAULT_MIN_SAMPLES,
            min_partner_samples: DEFAULT_MIN_PARTNER_SAMPLES,
        }
    }
}

/// 生成物；字段顺序与 `relations.json` 一致。
#[derive(Debug, Clone, Serialize)]
pub struct RelationsData {
    pub schema_version: u32,
    pub catalog_hash: String,
    pub generated: Generated,
    pub card_card: BTreeMap<String, BTreeMap<String, u8>>,
    pub card_hero: BTreeMap<String, BTreeMap<String, u8>>,
}

/// 生成口径。
#[derive(Debug, Clone, Serialize)]
pub struct Generated {
    pub games: usize,
    pub seed: u64,
    pub policy: &'static str,
    pub weight: &'static str,
}

/// 共现累计。
#[derive(Debug, Default)]
struct Counts {
    pair: BTreeMap<(String, String), u64>,
    card: BTreeMap<String, u64>,
    hero: BTreeMap<String, u64>,
    card_hero: BTreeMap<(String, String), u64>,
    total: u64,
}

/// 跑 `games` 局启发式自博弈并生成关系表。
///
/// # Errors
///
/// 单局驱动失败时返回错误；不会写出半成品。
pub fn generate(catalog: &Catalog, config: RelationsConfig) -> Result<RelationsData, String> {
    let mut engine = Engine::from_catalog(catalog.clone());
    let mut counts = Counts::default();
    for index in 0..config.games {
        let seed = config.seed.wrapping_add(index as u64);
        let playstyles = rule_engine::playstyles::draw(seed);
        let mut state = engine.initial_state(sim::seed_from_u64(seed), playstyles);
        let log = sim::play_game_with(
            &mut engine,
            &mut state,
            seed,
            usize::from(sim::PLAYER_COUNT),
            &mut sim::HeuristicPolicy,
        )
        .map_err(|err| format!("第 {index} 局（seed {seed}）失败：{err}"))?;
        accumulate(&mut counts, &state, &log.ranking);
    }
    Ok(build(counts, config, ai_core::catalog_hash(catalog)))
}

/// 写入关系表 JSON；父目录不存在时创建。
///
/// # Errors
///
/// 序列化或写文件失败时返回错误。
pub fn write(data: &RelationsData, path: &Path) -> Result<(), String> {
    let mut text =
        serde_json::to_string_pretty(data).map_err(|err| format!("序列化关系表失败：{err}"))?;
    text.push('\n');
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|err| format!("创建目录失败：{err}"))?;
    }
    fs::write(path, text).map_err(|err| format!("写入 {} 失败：{err}", path.display()))
}

/// 累加一局：按最终名次加权，统计最终棋盘的卡牌与英雄共现。
fn accumulate(counts: &mut Counts, state: &rule_engine::state::GameState, ranking: &[u8]) {
    for (index, seat) in ranking.iter().enumerate() {
        let weight = u64::try_from(ranking.len() - index).unwrap_or(0);
        if weight == 0 {
            continue;
        }
        counts.total = counts.total.saturating_add(weight);
        let Some(player) = state.players.get(usize::from(*seat)) else {
            continue;
        };
        let cards: BTreeSet<&str> = player
            .board
            .iter()
            .map(|minion| minion.card_id.as_str())
            .collect();
        for card in &cards {
            counts
                .card
                .entry((*card).to_string())
                .and_modify(|value| *value = value.saturating_add(weight))
                .or_insert(weight);
        }
        let cards: Vec<&str> = cards.into_iter().collect();
        for (offset, a) in cards.iter().enumerate() {
            for b in &cards[offset + 1..] {
                let key = if a < b {
                    ((*a).to_string(), (*b).to_string())
                } else {
                    ((*b).to_string(), (*a).to_string())
                };
                counts
                    .pair
                    .entry(key)
                    .and_modify(|value| *value = value.saturating_add(weight))
                    .or_insert(weight);
            }
        }
        let Some(hero) = player.hero.as_deref() else {
            continue;
        };
        counts
            .hero
            .entry(hero.to_string())
            .and_modify(|value| *value = value.saturating_add(weight))
            .or_insert(weight);
        for card in cards {
            counts
                .card_hero
                .entry((card.to_string(), hero.to_string()))
                .and_modify(|value| *value = value.saturating_add(weight))
                .or_insert(weight);
        }
    }
}

/// 由累计值生成最终分档表。
fn build(counts: Counts, config: RelationsConfig, catalog_hash: String) -> RelationsData {
    let card_card = build_card_card(&counts, config);
    let card_hero = build_card_hero(&counts, config);
    RelationsData {
        schema_version: RELATIONS_SCHEMA_VERSION,
        catalog_hash,
        generated: Generated {
            games: config.games,
            seed: config.seed,
            policy: "heuristic",
            weight: "9-rank",
        },
        card_card,
        card_hero,
    }
}

fn build_card_card(
    counts: &Counts,
    config: RelationsConfig,
) -> BTreeMap<String, BTreeMap<String, u8>> {
    let mut neighbors: BTreeMap<&str, BTreeMap<&str, u64>> = BTreeMap::new();
    for ((a, b), value) in &counts.pair {
        neighbors.entry(a).or_default().insert(b, *value);
        neighbors.entry(b).or_default().insert(a, *value);
    }
    let mut rows = BTreeMap::new();
    for (card, partners) in neighbors {
        if counts.card.get(card).copied().unwrap_or(0) < config.min_samples {
            continue;
        }
        let entries: Vec<(String, u64)> = partners
            .iter()
            .filter(|(partner, _)| {
                counts.card.get(**partner).copied().unwrap_or(0) >= config.min_partner_samples
            })
            .map(|(partner, value)| ((**partner).to_string(), *value))
            .collect();
        let scored = score(entries.iter().map(|(partner, value)| {
            (
                partner.as_str(),
                lift(
                    *value,
                    counts.card.get(card).copied().unwrap_or(0),
                    counts.card.get(partner).copied().unwrap_or(0),
                    counts.total,
                ),
            )
        }));
        if !scored.is_empty() {
            rows.insert(card.to_string(), bucket(&scored));
        }
    }
    rows
}

fn build_card_hero(
    counts: &Counts,
    config: RelationsConfig,
) -> BTreeMap<String, BTreeMap<String, u8>> {
    let mut by_hero: BTreeMap<&str, Vec<(&str, u64)>> = BTreeMap::new();
    for ((card, hero), value) in &counts.card_hero {
        by_hero.entry(hero).or_default().push((card, *value));
    }
    let mut rows: BTreeMap<String, BTreeMap<String, u8>> = BTreeMap::new();
    for (hero, cards) in by_hero {
        if counts.hero.get(hero).copied().unwrap_or(0) < config.min_samples {
            continue;
        }
        let entries: Vec<(String, u64)> = cards
            .into_iter()
            .filter(|(card, _)| {
                counts.card.get(*card).copied().unwrap_or(0) >= config.min_partner_samples
            })
            .map(|(card, value)| (card.to_string(), value))
            .collect();
        let scored = score(entries.iter().map(|(card, value)| {
            (
                card.as_str(),
                lift(
                    *value,
                    counts.card.get(card).copied().unwrap_or(0),
                    counts.hero.get(hero).copied().unwrap_or(0),
                    counts.total,
                ),
            )
        }));
        if scored.is_empty() {
            continue;
        }
        let buckets = bucket(&scored);
        for (card, relevance) in buckets {
            rows.entry(card)
                .or_default()
                .insert(hero.to_string(), relevance);
        }
    }
    rows
}

/// 只保留正相关，按提升度降序、id 升序稳定排序。
fn score<'a>(entries: impl Iterator<Item = (&'a str, f64)>) -> Vec<(&'a str, f64)> {
    let mut scored: Vec<(&str, f64)> = entries.filter(|(_, value)| *value > 1.0).collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    scored
}

/// 行内分档：前 10% 为 10，最低为 1。
fn bucket(scored: &[(&str, f64)]) -> BTreeMap<String, u8> {
    let length = scored.len();
    scored
        .iter()
        .enumerate()
        .map(|(rank, (id, _))| {
            let value = usize::from(MAX_RELEVANCE)
                .saturating_sub(rank * usize::from(MAX_RELEVANCE) / length)
                .max(1);
            ((*id).to_string(), value as u8)
        })
        .collect()
}

/// 平滑提升度：`(共现 + 1) * 总权重 / ((a + 1) * (b + 1))`。
fn lift(count: u64, a: u64, b: u64, total: u64) -> f64 {
    let count = count as f64 + 1.0;
    let a = a as f64 + 1.0;
    let b = b as f64 + 1.0;
    let total = total as f64 + 1.0;
    count * total / (a * b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARDS_JSON: &str = include_str!("../../../data/current/cards.json");
    const HEROES_JSON: &str = include_str!("../../../data/current/heroes.json");
    const SKILLS_JSON: &str = include_str!("../../../data/current/skills.json");
    const CONFIG_JSON: &str = include_str!("../../../data/current/config.json");
    const TAXONOMY_JSON: &str = include_str!("../../../data/current/taxonomy.json");

    fn catalog() -> Catalog {
        Catalog::from_json(
            CARDS_JSON,
            HEROES_JSON,
            SKILLS_JSON,
            CONFIG_JSON,
            TAXONOMY_JSON,
        )
        .expect("卡表")
    }

    #[test]
    fn lift_rewards_over_representation() {
        // 共现 9 次、各出现 10 次、总量 100：独立期望 1 次，提升度应明显大于 1。
        assert!(lift(9, 10, 10, 100) > 1.0);
        assert!(lift(1, 10, 10, 100) < lift(9, 10, 10, 100));
    }

    #[test]
    fn bucket_puts_top_tenth_at_ten() {
        let ids = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
        let scored: Vec<(&str, f64)> = ids
            .iter()
            .enumerate()
            .map(|(index, id)| (*id, 10.0 - index as f64))
            .collect();
        let buckets = bucket(&scored);
        assert_eq!(buckets["a"], 10, "第一名应为最高档 10");
        assert_eq!(buckets["j"], 1, "最后一名应为最低档 1");
    }

    #[test]
    fn one_game_produces_relations_without_smoothing_gate() {
        let data = generate(
            &catalog(),
            RelationsConfig {
                games: 1,
                seed: 0,
                min_samples: 1,
                min_partner_samples: 1,
            },
        )
        .expect("一局应能生成关系表");
        assert_eq!(data.schema_version, RELATIONS_SCHEMA_VERSION);
        assert!(!data.catalog_hash.is_empty());
        assert!(
            !data.card_card.is_empty() || !data.card_hero.is_empty(),
            "至少应有一条关系"
        );
    }
}
