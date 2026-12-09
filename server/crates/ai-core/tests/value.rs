use ai_core::value::{CardFacts, normalize_value, raw_card_value};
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

#[test]
fn value_is_normalised_and_clamped() {
    assert_eq!(normalize_value(0.0), 0.0);
    assert_eq!(normalize_value(100.0), 1.0);
    assert_eq!(normalize_value(-250.0), -1.0);
}

#[test]
fn card_facts_cover_every_card_and_are_finite() {
    let catalog = catalog();
    let facts = CardFacts::build(&catalog);
    for card in catalog.cards.values() {
        let fact = facts.get(&card.id).expect("每张卡都有事实");
        assert!(
            fact.value.is_finite() && fact.value.abs() <= 1.0,
            "{}",
            card.id
        );
        assert_eq!(
            fact.value,
            normalize_value(raw_card_value(card)),
            "{}",
            card.id
        );
    }
}

#[test]
fn aura_cards_are_flagged() {
    let catalog = catalog();
    let facts = CardFacts::build(&catalog);
    let flagged = catalog.cards.values().filter(|c| c.aura_core).count();
    assert_eq!(flagged, 70);
    assert!(facts.get("eel").expect("鳗鱼").aura_core);
    assert!(!facts.get("bisheng").expect("毕昇").aura_core);
}

#[test]
fn playstyle_bits_follow_card_categories() {
    let catalog = catalog();
    let facts = CardFacts::build(&catalog);
    let mammal = catalog
        .cards
        .values()
        .find(|c| {
            c.categories
                .iter()
                .any(|x| x.kind == rule_engine::data::CategoryKind::Play && x.value == "mammal")
        })
        .expect("有哺乳卡");
    let fact = facts.get(&mammal.id).expect("事实");
    assert_ne!(fact.playstyles & 1, 0);
}
