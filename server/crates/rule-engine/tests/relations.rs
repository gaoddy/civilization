//! 商店刷新协同关系策略：真实开局刷新下的星级与选卡行为。

mod common;

use std::collections::BTreeSet;

use common::{heroes, place, test_catalog, test_playstyles};
use rule_engine::data::{CardType, Playstyle, card_in_pool};
use rule_engine::engine::Engine;
use rule_engine::relations::MAX_RELEVANCE;

fn eligible_cards(level: u8) -> Vec<String> {
    let enabled: BTreeSet<Playstyle> = test_playstyles().into_iter().collect();
    let catalog = test_catalog();
    catalog
        .cards
        .values()
        .filter(|card| {
            card.card_type == CardType::Minion
                && card.level == level
                && card.in_shop_pool
                && card_in_pool(card, &enabled)
        })
        .map(|card| card.id.clone())
        .collect()
}

fn relations_json(card: &str, partner: &str) -> String {
    format!(
        r#"{{"schema_version":1,"catalog_hash":"test","card_card":{{"{card}":{{"{partner}":{MAX_RELEVANCE}}}}}}}"#
    )
}

/// 开局刷新商店：座位 0 棋盘放一张卡 A，关系表指向同星级 B。
/// 所有随从槽位都应取 B；效果牌按原比例出现，不受关系筛选影响。
#[test]
fn shop_roll_prefers_top_relevance_card() {
    let star_one = eligible_cards(1);
    let (a, b) = (star_one[0].clone(), star_one[1].clone());
    let mut catalog = test_catalog();
    catalog
        .set_relations(&relations_json(&a, &b))
        .expect("关系表应加载成功");

    let (engine, mut state) = Engine::new(catalog, [7; 32], test_playstyles());
    place(&engine.catalog, &mut state, 0, 1, &a);
    engine
        .start_game(&mut state, &heroes())
        .expect("开局应成功");

    let shop = &state.players[0].shop;
    assert_eq!(shop.len(), 6, "基础商店槽位数不变");
    let slots: Vec<&str> = shop
        .iter()
        .flatten()
        .map(|slot| slot.card_id.as_str())
        .collect();
    let minions: Vec<&str> = slots
        .iter()
        .copied()
        .filter(|id| {
            engine
                .catalog
                .cards
                .get(*id)
                .is_some_and(|card| card.card_type == CardType::Minion)
        })
        .collect();
    assert!(!minions.is_empty(), "商店应至少有一个随从槽位");
    assert!(
        minions.iter().all(|id| *id == b),
        "所有随从槽位都应取相关性 10 的卡 B，实际：{minions:?}"
    );
    assert!(slots.contains(&b.as_str()), "商店应出现相关性 10 的卡 B");
}

#[test]
fn relation_table_rejects_unknown_and_out_of_range() {
    let mut catalog = test_catalog();
    let error = catalog
        .set_relations(
            r#"{"schema_version":1,"catalog_hash":"test","card_card":{"no-such-card":{"ant":10}}}"#,
        )
        .expect_err("未知卡牌 id 必须拒绝");
    assert!(error.to_string().contains("no-such-card"), "{error}");

    let card = catalog.cards.keys().next().expect("至少一张卡").clone();
    let error = catalog
        .set_relations(&format!(
            r#"{{"schema_version":1,"catalog_hash":"test","card_card":{{"{card}":{{"{card}":11}}}}}}"#
        ))
        .expect_err("相关性越界必须拒绝");
    assert!(error.to_string().contains("11"), "{error}");
}

/// 相关性 10 的目标是 2 星卡，而玩家处于只会刷出 1 星的史前时代：
/// 策略不得突破星级限制，商店里不出现该 2 星卡。
#[test]
fn shop_roll_does_not_cross_star_levels() {
    let star_one = eligible_cards(1);
    let star_two = eligible_cards(2);
    let a = star_one[0].clone();
    let top = star_two[0].clone();
    let mut catalog = test_catalog();
    catalog
        .set_relations(&relations_json(&a, &top))
        .expect("关系表应加载成功");

    let (engine, mut state) = Engine::new(catalog, [7; 32], test_playstyles());
    place(&engine.catalog, &mut state, 0, 1, &a);
    engine
        .start_game(&mut state, &heroes())
        .expect("开局应成功");

    let shop = &state.players[0].shop;
    assert!(
        shop.iter().flatten().all(|slot| slot.card_id != top),
        "史前时代不应刷出 2 星卡 {top}"
    );
    assert!(
        shop.iter().flatten().all(|slot| {
            engine
                .catalog
                .cards
                .get(&slot.card_id)
                .is_some_and(|card| card.level == 1)
        }),
        "史前时代槽位应全部为 1 星"
    );
}
