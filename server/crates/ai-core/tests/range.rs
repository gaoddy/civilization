//! R20：全卡观测范围断言。
//!
//! 把卡表里的每一张卡轮流放进手牌、商店与棋盘槽位，编码整条观测向量，
//! 断言每个特征有限且 `|值| <= 4`。这是纯测试：不改 `ai-core` 实现，
//! 越界即视为实现缺陷上报，不放宽阈值。

use std::collections::BTreeMap;

use ai_core::{CardFacts, CardIndex, Encoder, History, OBS_DIM};
use rule_engine::data::{CardType, Catalog};
use rule_engine::engine::Engine;
use rule_engine::playstyles;
use rule_engine::state::GameState;
use rule_engine::view::view;
use rule_engine::view::{BoardMinionView, HandCardView, MinionStatsView, SelfView};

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

/// 与 `encoding.rs` 相同的开局夹具：8 个座位各取一个英雄，进入第一回合招募。
fn started() -> (Engine, GameState, Catalog) {
    let catalog = catalog();
    let (engine, mut state) = Engine::new(catalog.clone(), [11; 32], playstyles::draw(11));
    let heroes: BTreeMap<u8, String> = catalog
        .heroes
        .values()
        .take(8)
        .enumerate()
        .map(|(index, hero)| (index as u8, hero.id.clone()))
        .collect();
    engine.start_game(&mut state, &heroes).expect("开局");
    (engine, state, catalog)
}

/// 开局的手牌与棋盘为空；补一个占位槽，循环里再换成被测卡。
fn ensure_scan_slots(self_view: &mut SelfView) {
    if self_view.hand.is_empty() {
        self_view.hand.push(HandCardView {
            index: 0,
            instance_id: 1,
            card_id: String::new(),
            golden: false,
            attack: Some(1),
            health: Some(1),
            reward_level: None,
            requires_target: false,
            target_candidates: Vec::new(),
        });
    }
    if self_view.board.is_empty() {
        self_view.board.push(BoardMinionView {
            index: 0,
            minion_id: 1,
            card_id: String::new(),
            golden: false,
            attack: 1,
            health: 1,
            stats: MinionStatsView::default(),
            keywords: Vec::new(),
            stealth: false,
            abilities: Vec::new(),
        });
    }
    assert!(
        !self_view.shop.is_empty(),
        "开局商店应有槽位，否则无法覆盖商店区"
    );
}

#[test]
fn every_encoded_feature_is_finite_and_bounded() {
    let (engine, state, catalog) = started();
    let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));
    let mut seat_view = view(&engine, &state, 0).expect("视图");
    ensure_scan_slots(&mut seat_view.self_view);

    let mut checked = 0usize;
    for card in catalog.cards.values() {
        let minion = card.card_type == CardType::Minion;
        // 商店与手牌放置同一张卡，棋盘区也放一张；三区同名会把份数吃满，
        // 正好覆盖 `copies` / `triple_ready` 的上界。
        seat_view.self_view.shop[0].card_id = Some(card.id.clone());
        seat_view.self_view.hand[0].card_id = card.id.clone();
        // 效果牌的攻防为 None，按视图口径写 0；随从取卡面真实攻防。
        seat_view.self_view.hand[0].attack = minion.then_some(card.attack.unwrap_or(0));
        seat_view.self_view.hand[0].health = minion.then_some(card.health.unwrap_or(0));
        seat_view.self_view.board[0].card_id = card.id.clone();
        seat_view.self_view.board[0].attack = card.attack.unwrap_or(0);
        seat_view.self_view.board[0].health = card.health.unwrap_or(0);

        let values = encoder.encode(&seat_view, &History::new()).to_vec();
        assert_eq!(values.len(), OBS_DIM, "{} 的观测维度不符", card.id);
        for (index, value) in values.iter().enumerate() {
            assert!(
                value.is_finite(),
                "{} 第 {index} 维非有限：{value}",
                card.id
            );
            assert!(value.abs() <= 4.0, "{} 第 {index} 维越界：{value}", card.id);
        }
        checked += 1;
    }

    assert_eq!(checked, catalog.cards.len(), "应覆盖卡表全部卡牌");
    assert_eq!(catalog.cards.len(), 633, "v0.1 卡表规模为 633");
}
