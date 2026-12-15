//! 当前卡表指纹：与 `ai_core::catalog_hash` 同口径的 FNV-1a 哈希。
//!
//! 训练产物目录按卡表指纹分层，旧卡表的数据与新卡表互不通用。这里内嵌
//! 仓库当前卡表源文件计算指纹，避免 admin-server 依赖 `ai-core`。

use std::sync::OnceLock;

const CARDS_JSON: &str = include_str!("../../../server/data/current/cards.json");
const HEROES_JSON: &str = include_str!("../../../server/data/current/heroes.json");
const SKILLS_JSON: &str = include_str!("../../../server/data/current/skills.json");

/// 当前卡表指纹（16 位十六进制）。
pub fn current_catalog_hash() -> String {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(compute_catalog_hash).clone()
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
