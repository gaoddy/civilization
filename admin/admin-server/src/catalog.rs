//! 当前卡表指纹：与 `ai_core::catalog_hash` 同口径的 FNV-1a 哈希。
//!
//! 训练产物目录按卡表指纹分层，旧卡表的数据与新卡表互不通用。这里内嵌
//! 仓库当前卡表源文件计算指纹，避免 admin-server 依赖 `ai-core`。

use std::sync::OnceLock;

use serde_json::Value;

const CARDS_JSON: &str = include_str!("../../../server/data/current/cards.json");
const HEROES_JSON: &str = include_str!("../../../server/data/current/heroes.json");
const SKILLS_JSON: &str = include_str!("../../../server/data/current/skills.json");

/// 当前卡表指纹（16 位十六进制）。
pub fn current_catalog_hash() -> String {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(compute_catalog_hash).clone()
}

/// 当前启用集合指纹（16 位十六进制），与 `ai_core::enabled_catalog_hash` 同口径：
/// 只哈希启用的卡牌、英雄与被它们引用的技能 id。
pub fn current_enabled_catalog_hash() -> String {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(compute_enabled_catalog_hash).clone()
}

fn compute_enabled_catalog_hash() -> String {
    let cards = parse_entries(CARDS_JSON);
    let heroes = parse_entries(HEROES_JSON);
    let enabled_cards: Vec<&Value> = cards
        .iter()
        .filter(|item| item.get("enabled").and_then(Value::as_bool) == Some(true))
        .collect();
    let enabled_heroes: Vec<&Value> = heroes
        .iter()
        .filter(|item| item.get("enabled").and_then(Value::as_bool) == Some(true))
        .collect();
    let mut card_ids: Vec<String> = enabled_cards.iter().map(|item| id_of(item)).collect();
    card_ids.sort();
    let mut hero_ids: Vec<String> = enabled_heroes.iter().map(|item| id_of(item)).collect();
    hero_ids.sort();
    let mut skills: Vec<String> = enabled_cards
        .iter()
        .chain(enabled_heroes.iter())
        .flat_map(|item| {
            item.get("skills")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|value| value.as_str().map(str::to_string))
        .collect();
    skills.sort();
    skills.dedup();

    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut feed = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    };
    for id in &card_ids {
        feed(id.as_bytes());
    }
    for id in &hero_ids {
        feed(id.as_bytes());
    }
    for id in &skills {
        feed(id.as_bytes());
    }
    format!("{hash:016x}")
}

fn parse_entries(data: &str) -> Vec<Value> {
    serde_json::from_str::<Value>(data)
        .ok()
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default()
}

fn id_of(item: &Value) -> String {
    item.get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn compute_catalog_hash() -> String {
    let mut cards: Vec<String> = parse_ids(CARDS_JSON);
    cards.sort();
    cards.dedup();
    let mut heroes: Vec<String> = parse_ids(HEROES_JSON);
    heroes.sort();
    heroes.dedup();
    let skills = parse_ids(SKILLS_JSON);

    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut feed = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    };
    for id in &cards {
        feed(id.as_bytes());
    }
    for id in &heroes {
        feed(id.as_bytes());
    }
    for id in &skills {
        feed(id.as_bytes());
    }
    format!("{hash:016x}")
}

fn parse_ids(data: &str) -> Vec<String> {
    serde_json::from_str::<serde_json::Value>(data)
        .ok()
        .and_then(|value| value.as_array().cloned())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("id").and_then(serde_json::Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// 是否为合法的卡表指纹目录名。
pub fn is_catalog_hash(name: &str) -> bool {
    name.len() == 16 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_hash_is_16_hex_chars() {
        let hash = current_catalog_hash();
        assert!(is_catalog_hash(&hash), "{hash}");
        assert!(!is_catalog_hash("develop"));
        assert!(!is_catalog_hash("0123456789abcde"));
    }
}
