//! 训练数据的英雄覆盖：从启用英雄里按局种子确定性抽取不重复的英雄分配。
//!
//! 模拟器的 [`sim::assign_heroes`] 固定取 id 升序前 8 个启用英雄，只适合确定性
//! 基线；训练数据（棋盘对、教师演示、构筑与完整对局训练）需要覆盖全部启用英雄，
//! 因此统一走这里按种子抽样。

use std::collections::BTreeMap;

use rule_engine::data::Catalog;
use rule_engine::state::Seat;

use crate::env::PLAYER_COUNT;
use crate::random_policy::RandomPolicy;

/// 目录中启用的英雄 id，按 id 升序。
pub fn enabled_heroes(catalog: &Catalog) -> Vec<String> {
    catalog
        .heroes
        .values()
        .filter(|hero| hero.enabled)
        .map(|hero| hero.id.clone())
        .collect()
}

/// 按局种子从启用英雄里抽 8 个不重复英雄，依次分配给座位 0..8。
///
/// 同一个种子结果确定；启用英雄不足 8 个时从头循环，保证每个座位都有英雄。
pub fn assign_heroes(catalog: &Catalog, seed: u64) -> Result<BTreeMap<Seat, String>, String> {
    let mut heroes = enabled_heroes(catalog);
    if heroes.is_empty() {
        return Err("目录中没有启用英雄".to_string());
    }
    let mut rng = RandomPolicy::new(seed ^ 0xA11E_5EED_7EA3_0001);
    let take = PLAYER_COUNT.min(heroes.len());
    for index in 0..take {
        let pick = index + rng.below((heroes.len() - index) as u64) as usize;
        heroes.swap(index, pick);
    }
    heroes.truncate(take);
    Ok((0..PLAYER_COUNT)
        .map(|seat| (seat as Seat, heroes[seat % heroes.len()].clone()))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rule_engine::data::Catalog;

    fn catalog() -> Catalog {
        Catalog::from_json(
            include_str!("../../../data/current/cards.json"),
            include_str!("../../../data/current/heroes.json"),
            include_str!("../../../data/current/skills.json"),
            include_str!("../../../data/current/config.json"),
            include_str!("../../../data/current/taxonomy.json"),
        )
        .expect("卡表")
    }

    /// 启用英雄列表只含启用项，且不漏掉目录中的启用英雄。
    #[test]
    fn enabled_heroes_matches_catalog_flags() {
        let catalog = catalog();
        let listed = enabled_heroes(&catalog);
        let expected: Vec<String> = catalog
            .heroes
            .values()
            .filter(|hero| hero.enabled)
            .map(|hero| hero.id.clone())
            .collect();
        assert_eq!(listed, expected);
        assert!(!listed.is_empty());
        assert!(
            listed.len() < catalog.heroes.len(),
            "夹具应有禁用英雄以验证过滤"
        );
        assert!(listed.contains(&"einstein".to_string()), "启用英雄应保留");
        assert!(!listed.contains(&"edison".to_string()), "禁用英雄应被过滤");
    }

    /// 同一局种子结果确定，且每个座位拿到的都是启用英雄。
    #[test]
    fn assign_heroes_is_deterministic_and_uses_enabled_heroes() {
        let catalog = catalog();
        let enabled: std::collections::BTreeSet<String> =
            enabled_heroes(&catalog).into_iter().collect();
        let first = assign_heroes(&catalog, 42).expect("分配英雄");
        let second = assign_heroes(&catalog, 42).expect("分配英雄");
        assert_eq!(first, second, "同种子应一致");
        assert_eq!(first.len(), PLAYER_COUNT);
        for hero in first.values() {
            assert!(enabled.contains(hero), "{hero} 不是启用英雄");
        }
        let distinct: std::collections::BTreeSet<&String> = first.values().collect();
        assert_eq!(
            distinct.len(),
            PLAYER_COUNT,
            "启用英雄充足时 8 个座位应各不相同"
        );
    }

    /// 足够多局后应覆盖目录里的全部启用英雄，而不是固定前 8 个。
    #[test]
    fn assign_heroes_covers_every_enabled_hero_across_games() {
        let catalog = catalog();
        let expected: std::collections::BTreeSet<String> =
            enabled_heroes(&catalog).into_iter().collect();
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..200u64 {
            let heroes = assign_heroes(&catalog, seed).expect("分配英雄");
            seen.extend(heroes.into_values());
        }
        assert_eq!(seen, expected, "应覆盖全部启用英雄");
    }

    /// 启用英雄不足 8 个时座位循环取用，不报错也不产生重复缺失。
    #[test]
    fn assign_heroes_cycles_when_fewer_than_seats() {
        let mut catalog = catalog();
        let keep: Vec<String> = catalog
            .heroes
            .values()
            .filter(|hero| hero.enabled)
            .map(|hero| hero.id.clone())
            .take(2)
            .collect();
        for hero in catalog.heroes.values_mut() {
            hero.enabled = keep.contains(&hero.id);
        }
        let heroes = assign_heroes(&catalog, 7).expect("分配英雄");
        assert_eq!(heroes.len(), PLAYER_COUNT);
        let distinct: std::collections::BTreeSet<&String> = heroes.values().collect();
        assert_eq!(distinct.len(), 2);
    }
}
