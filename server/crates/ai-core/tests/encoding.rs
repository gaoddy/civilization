use std::collections::BTreeMap;

use ai_core::{
    Action, BOARD_SLOTS, CardFacts, CardIndex, DISCOVER_SLOTS, Encoder, History, OBS_DIM,
    Observation, SEATS, SHOP_SLOTS, Slot,
};
use rule_engine::data::Catalog;
use rule_engine::engine::Engine;
use rule_engine::legal::legal_actions;
use rule_engine::playstyles;
use rule_engine::state::GameState;
use rule_engine::view::view;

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

/// 开局并进入第一回合招募的固定夹具。
fn started() -> (Engine, GameState, Catalog) {
    let catalog = catalog();
    let (engine, mut state) = Engine::new(catalog.clone(), [7; 32], playstyles::draw(7));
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

fn fnv(values: &[f32]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for value in values {
        hash ^= u64::from(value.to_bits());
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[test]
fn card_index_is_stable_and_complete() {
    let catalog = catalog();
    let index = CardIndex::build(&catalog);
    assert!(index.card("bisheng") >= 0);
    assert_eq!(index.card("bisheng"), index.card("bisheng"));
    assert_eq!(index.card("not-a-card"), -1);
    assert_eq!(index.card_count(), catalog.cards.len());
    assert_eq!(index.hero_count(), catalog.heroes.len());
    assert!(index.hero(catalog.heroes.values().next().expect("英雄").id.as_str()) >= 0);
}

#[test]
fn encoder_keeps_card_facts() {
    let catalog = catalog();
    let encoder = Encoder::new(
        CardIndex::build(&catalog),
        ai_core::CardFacts::build(&catalog),
    );
    assert_eq!(encoder.facts().len(), catalog.cards.len());
}

#[test]
fn observation_uses_only_public_information() {
    let (engine, state, catalog) = started();
    let seat_view = view(&engine, &state, 0).expect("视图");
    let obs = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog))
        .encode(&seat_view, &History::new());

    assert_eq!(obs.shop.len(), SHOP_SLOTS);
    assert_eq!(obs.players.len(), SEATS);
    assert_eq!(obs.board.len(), BOARD_SLOTS);
    // 没记录过对手棋盘时，所有历史槽位都是 -1。
    assert!(
        obs.players
            .iter()
            .all(|player| player.last_board.iter().all(|card| *card == -1))
    );
    assert_eq!(obs.hero, obs.players[0].hero);
    assert_eq!(obs.players.iter().filter(|p| p.alive > 0.0).count(), 8);
}

#[test]
fn history_only_fills_the_recorded_opponent() {
    let (engine, state, catalog) = started();
    let index = CardIndex::build(&catalog);
    let bisheng = index.card("bisheng");
    let mut history = History::new();
    history.record(3, &[bisheng, -1, -1, -1, -1, -1, -1]);

    let obs = Encoder::new(index, CardFacts::build(&catalog))
        .encode(&view(&engine, &state, 0).expect("视图"), &history);
    assert_eq!(obs.players[3].last_board[0], bisheng);
    assert!(
        obs.players[2].last_board.iter().all(|card| *card == -1),
        "没交手过的座位不应出现棋盘"
    );
}

#[test]
fn every_legal_action_round_trips() {
    let (engine, state, _) = started();
    let actions = legal_actions(&engine, &state, 0);
    assert!(!actions.is_empty());
    for intent in actions {
        let action = Action::from_intent(&intent).expect("意图应能转成动作");
        assert_eq!(action.to_intent(), Some(intent));
    }
}

#[test]
fn observation_layout_is_stable() {
    let (engine, state, catalog) = started();
    let obs = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog))
        .encode(&view(&engine, &state, 0).expect("视图"), &History::new());
    let values = obs.to_vec();
    assert_eq!(values.len(), OBS_DIM);
    assert_eq!(ai_core::OBS_DIM, 567);
    assert_eq!(ai_core::SCHEMA_VERSION, 7);
    assert_eq!(values[0], 0.0);
    assert_eq!(values[1], 1.0 / 20.0);
    assert_eq!(values[2], 1.0);
    // 金样本：字段顺序或归一化常数一改，这里必然失败。
    // 对手压力两维插在 header 之后，全向量后移两格，哈希随任务 6 更新。
    // 新增卡牌改变 CardIndex 排序后，编码里的卡牌索引随之改变，金标准同步。
    // 卡牌 id 去拼音同样改变 CardIndex 排序，金标准随迁移更新。
    // 具名卡内容重做改变卡牌事实与索引顺序，金标准随内容基线更新。
    // 嘲讽缺口补齐新增 3 张卡，卡牌事实与索引顺序再次改变，金标准同步。
    // 升时代费用改为回合递减后，升级费用观测值改变，金标准同步。
    // 进击机制新增 9 个技能，卡牌事实与索引顺序改变，金标准同步。
    // 瘟疫链式传播替换 4 张卡的技能，技能索引顺序改变，金标准同步。
    // 吸收关键词把关键词位图从 16 位扩到 17 位，布局与金标准同步。
    // 量子链新增 1 张效果牌与 1 个技能，卡牌与技能索引顺序改变，金标准同步。
    assert_eq!(fnv(&values), 0x64f4_dd34_808a_eaa8);
}

#[test]
fn opponent_pressure_is_capped_and_relative_to_self() {
    let (engine, state, catalog) = started();
    let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));
    let mut view = view(&engine, &state, 0).expect("视图");
    for summary in &mut view.players {
        if summary.seat == 0 {
            summary.era = 2;
            summary.board_count = 1;
        } else {
            summary.era = 6;
            summary.board_count = 7;
            summary.alive = true;
        }
    }
    let obs = encoder.encode(&view, &History::new());
    assert_eq!(obs.opponent_era_pressure, 4.0 / 6.0);
    assert_eq!(obs.opponent_board_pressure, 6.0 / 7.0);
}

#[test]
fn opponent_pressure_is_clamped() {
    let (engine, state, catalog) = started();
    let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));
    let mut view = view(&engine, &state, 0).expect("视图");

    // 合法数据下界：本人 era 7 / board 7，对手 era 1 / board 0 ⇒ 两维 -1。
    for summary in &mut view.players {
        if summary.seat == 0 {
            summary.era = 7;
            summary.board_count = 7;
        } else {
            summary.era = 1;
            summary.board_count = 0;
            summary.alive = true;
        }
    }
    let obs = encoder.encode(&view, &History::new());
    assert_eq!(obs.opponent_era_pressure, -1.0);
    assert_eq!(obs.opponent_board_pressure, -1.0);

    // 合法数据上界：本人 era 1 / board 0，对手 era 7 / board 7 ⇒ 两维 +1。
    for summary in &mut view.players {
        if summary.seat == 0 {
            summary.era = 1;
            summary.board_count = 0;
        } else {
            summary.era = 7;
            summary.board_count = 7;
            summary.alive = true;
        }
    }
    let obs = encoder.encode(&view, &History::new());
    assert_eq!(obs.opponent_era_pressure, 1.0);
    assert_eq!(obs.opponent_board_pressure, 1.0);
}

/// 观测输入必须同尺度：卡/英雄/技能索引与玩法掩码此前按原始整数写出，
/// 掩码可达 8191、卡索引可达 431，主干第一层直接被几千量级的输入打爆
/// （实测初始类别 logit 跨 ±18，策略一开局就退化成单一动作类别）。
#[test]
#[allow(
    clippy::field_reassign_with_default,
    reason = "逐字段制造极端观测，先取默认再覆盖最直观"
)]
fn observation_inputs_stay_within_unit_range() {
    let mut obs = Observation::default();
    obs.hero = 31;
    obs.playstyles = u16::MAX;
    obs.shop[0] = Slot {
        card: 431,
        valid: 1.0,
        ..Slot::default()
    };
    obs.players[1].hero = 31;
    obs.players[1].last_board = [431; BOARD_SLOTS];
    obs.hero_powers[0].skill = 261;
    obs.board_abilities[0].skill = 261;
    obs.discover = [431; DISCOVER_SLOTS];

    let values = obs.to_vec();
    let (max_index, max) =
        values
            .iter()
            .copied()
            .enumerate()
            .fold((0usize, f32::MIN), |best, (index, value)| {
                if value > best.1 { (index, value) } else { best }
            });
    assert!(
        max <= 1.0,
        "观测最大输入应为 1，实际 {max}（下标 {max_index}）"
    );
    let min = values.iter().copied().fold(f32::MAX, f32::min);
    assert!(min >= -1.0, "观测最小输入应为 -1（缺失哨兵），实际 {min}");
}

/// 玩法掩码按位 one-hot 写出，不是一个把位权当数值的整数。
#[test]
#[allow(
    clippy::field_reassign_with_default,
    reason = "与上一条同因，逐字段制造极端观测"
)]
fn playstyles_are_encoded_as_bits() {
    use ai_core::observe::{PLAYSTYLE_BASE, PLAYSTYLE_BITS};

    let mut obs = Observation::default();
    obs.playstyles = 0b1_0000_0000_0101;
    let values = obs.to_vec();
    let bits = &values[PLAYSTYLE_BASE..PLAYSTYLE_BASE + PLAYSTYLE_BITS];
    assert_eq!(bits.len(), PLAYSTYLE_BITS);
    assert!(
        bits.iter().all(|bit| *bit == 0.0 || *bit == 1.0),
        "玩法位必须是 0/1：{bits:?}"
    );
    assert_eq!(bits.iter().filter(|bit| **bit == 1.0).count(), 3);
}

/// 观测只能来自公开信息：改动其它座位的手牌与金币后，同一个座位的观测必须不变。
#[test]
fn observation_ignores_hidden_state_of_other_seats() {
    use rule_engine::state::{HandCard, MinionInstance};

    let (engine, state, catalog) = started();
    let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));
    let history = History::new();
    let before = encoder.encode(&view(&engine, &state, 0).expect("视图"), &history);

    let mut mutated = state.clone();
    let other = usize::from(3u8);
    let card = catalog
        .cards
        .values()
        .find(|card| card.in_shop_pool && card.enabled)
        .expect("卡表应有可购买卡")
        .id
        .clone();
    mutated.players[other]
        .hand
        .push(HandCard::Minion(MinionInstance::new(
            &catalog, 90_001, &card, false,
        )));
    mutated.players[other].gold = 99;
    let after = encoder.encode(&view(&engine, &mutated, 0).expect("视图"), &history);

    assert_eq!(before, after, "座位 0 的观测不应看到座位 3 的隐藏状态");
}

/// 手工拼一个覆盖新增字段的视图，只测编码，不依赖对局推进。
fn view_stub(catalog: &Catalog) -> rule_engine::view::SeatView {
    use rule_engine::view::{
        Affordances, BoardMinionView, HeroPowerView, MinionAbilityView, MinionStatsView,
        PendingChoiceView, SeatView, SelfView, ShopAffordanceView, ShopSlotView,
    };
    let card = catalog.cards.values().next().expect("卡表").id.clone();
    let skill = catalog.skills().first().expect("技能").id.clone();
    let hero = catalog.heroes.values().next().expect("英雄").id.clone();
    SeatView {
        phase: rule_engine::state::Phase::Recruit,
        turn: 1,
        seat: 0,
        opponent_seat: Some(5),
        self_view: SelfView {
            hp: 30,
            era: 2,
            gold: 5,
            gold_cap: 5,
            hero_card_id: Some(hero),
            hero_powers: vec![HeroPowerView {
                skill_id: skill.clone(),
                uses_left: 2,
                requires_target: false,
                target_candidates: Vec::new(),
                can_use: true,
                disabled_reason: None,
                voyage_remaining: None,
                voyage_pending: 0,
            }],
            shop: vec![
                ShopSlotView {
                    index: 0,
                    instance_id: Some(1),
                    card_id: Some(card.clone()),
                    frozen: false,
                },
                ShopSlotView {
                    index: 1,
                    instance_id: Some(2),
                    card_id: Some(card.clone()),
                    frozen: false,
                },
            ],
            hand: Vec::new(),
            board: vec![BoardMinionView {
                index: 0,
                minion_id: 7,
                card_id: card.clone(),
                golden: false,
                attack: 2,
                health: 3,
                stats: MinionStatsView::default(),
                keywords: vec![
                    "taunt".to_string(),
                    "breed 2".to_string(),
                    "armor 3".to_string(),
                ],
                stealth: false,
                abilities: vec![MinionAbilityView {
                    skill_id: skill,
                    cost: 1,
                    uses_left: 1,
                    requires_target: false,
                    target_candidates: Vec::new(),
                    can_use: false,
                    disabled_reason: None,
                }],
            }],
            reroll_cost: 1,
            upgrade_cost: None,
            recruited: false,
            pending_choices: vec![PendingChoiceView::Discover {
                candidates: vec![card.clone(), card],
            }],
            affordances: Affordances {
                shop_slots: vec![
                    ShopAffordanceView {
                        index: 0,
                        buyable: true,
                        disabled_reason: None,
                    },
                    ShopAffordanceView {
                        index: 1,
                        buyable: false,
                        disabled_reason: None,
                    },
                ],
                hand_cards: Vec::new(),
                board_minions: Vec::new(),
                can_reroll: true,
                can_unfreeze: false,
                can_upgrade_era: false,
                upgrade_disabled_reason: None,
                can_end_recruit: true,
            },
        },
        players: Vec::new(),
        enabled_playstyles: Vec::new(),
    }
}

#[test]
fn encoder_reads_public_shop_keyword_and_skill_state() {
    let catalog = catalog();
    let index = CardIndex::build(&catalog);
    let obs = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog))
        .encode(&view_stub(&catalog), &History::new());

    // 可购买性来自引擎 affordance，不是金币自行推算。
    assert_eq!(obs.shop_buyable[0], 1.0);
    assert_eq!(obs.shop_buyable[1], 0.0);

    // 关键词基名置位；breed / armor 的层数单独入向量。
    let taunt = rule_engine::keyword::Keyword::Taunt.index();
    let breed = rule_engine::keyword::Keyword::Breed.index();
    assert_eq!(obs.board_keywords[0][taunt], 1.0);
    assert_eq!(obs.board_keywords[0][breed], 1.0);
    assert_eq!(obs.board_keyword_layers[0][0], 2.0 / 3.0);
    assert_eq!(obs.board_keyword_layers[0][2], 1.0);

    // 英雄与随从主动技能的剩余次数、可用性。
    let skill = catalog.skills().first().expect("技能").id.clone();
    assert_eq!(obs.hero_powers[0].skill, index.skill(&skill));
    assert_eq!(obs.hero_power_count, 1);
    assert_eq!(obs.hero_powers[0].uses, 1.0);
    assert_eq!(obs.hero_powers[0].can_use, 1.0);
    assert_eq!(obs.board_abilities[0].has, 1.0);
    assert_eq!(obs.board_abilities[0].skill, index.skill(&skill));
    assert_eq!(obs.board_abilities[0].uses, 0.5);
    assert_eq!(obs.board_abilities[0].can_use, 0.0);

    // 发现候选与本回合对手座位。
    let card = catalog.cards.values().next().expect("卡表").id.clone();
    assert_eq!(obs.discover[0], index.card(&card));
    assert_eq!(obs.discover[1], index.card(&card));
    assert_eq!(obs.discover[2], -1);
    assert_eq!(obs.discover_count, 2);
    assert_eq!(obs.opponent_seat, 5);

    // 新增段的顺序与位置固定：header 之后是对手压力两维，379 起商店可买，558 起对手座位。
    let values = obs.to_vec();
    assert_eq!(values[379], 1.0);
    assert_eq!(values[384], 0.0);
    assert_eq!(values[565], 1.0);
    assert_eq!(values[566], 5.0 / 7.0);
}

/// 手工拼一张手牌视图；只测编码，不依赖对局推进。
fn hand_card(index: u8, instance_id: u64, card_id: &str) -> rule_engine::view::HandCardView {
    use rule_engine::view::HandCardView;
    HandCardView {
        index,
        instance_id,
        card_id: card_id.to_string(),
        golden: false,
        attack: Some(1),
        health: Some(1),
        reward_level: None,
        requires_target: false,
        target_candidates: Vec::new(),
        duality_skill: None,
    }
}

fn first_minion(catalog: &Catalog) -> String {
    use rule_engine::data::CardType;
    catalog
        .cards
        .values()
        .find(|card| card.card_type == CardType::Minion && card.in_shop_pool && card.enabled)
        .expect("卡表应有商店池随从")
        .id
        .clone()
}

fn first_token(catalog: &Catalog) -> String {
    use rule_engine::data::CardType;
    catalog
        .cards
        .values()
        .find(|card| card.card_type == CardType::Minion && !card.in_shop_pool)
        .expect("卡表应有召唤物")
        .id
        .clone()
}

fn golden_hand_card(index: u8, instance_id: u64, card_id: &str) -> rule_engine::view::HandCardView {
    let mut card = hand_card(index, instance_id, card_id);
    card.golden = true;
    card
}

fn shop_slot(index: u8, instance_id: u64, card_id: &str) -> rule_engine::view::ShopSlotView {
    use rule_engine::view::ShopSlotView;
    ShopSlotView {
        index,
        instance_id: Some(instance_id),
        card_id: Some(card_id.to_string()),
        frozen: false,
    }
}

#[test]
fn duplicate_cards_report_copies_and_triple_progress() {
    let catalog = catalog();
    let minion = first_minion(&catalog);
    let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));
    let mut view = view_stub(&catalog);
    view.self_view.shop.clear();
    view.self_view.hand = vec![hand_card(0, 101, &minion), hand_card(1, 102, &minion)];
    view.self_view.board[0].card_id = minion;
    view.self_view.board[0].golden = true;

    let obs = encoder.encode(&view, &History::new());
    assert_eq!(obs.hand[0].copies, 2.0 / 3.0);
    assert_eq!(obs.hand[0].triple_ready, 1.0);
    assert_eq!(obs.board[0].copies, 2.0 / 3.0);
    assert_eq!(obs.board[0].triple_ready, 0.0, "金色随从不再是三连组件");
}

#[test]
fn shop_duplicates_count_toward_copies_and_triple() {
    let catalog = catalog();
    let minion = first_minion(&catalog);
    let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));
    let mut view = view_stub(&catalog);
    view.self_view.shop = vec![shop_slot(0, 201, &minion), shop_slot(1, 202, &minion)];
    view.self_view.hand = vec![hand_card(0, 203, &minion)];
    view.self_view.board.clear();

    let obs = encoder.encode(&view, &History::new());
    // 两份商店 + 一份手牌：三区同名计数。
    assert_eq!(obs.shop[0].copies, 2.0 / 3.0);
    assert_eq!(obs.shop[1].copies, 2.0 / 3.0);
    assert_eq!(obs.hand[0].copies, 2.0 / 3.0);
    assert_eq!(obs.shop[0].triple_ready, 1.0);
    assert_eq!(obs.shop[1].triple_ready, 1.0);
    assert_eq!(obs.hand[0].triple_ready, 1.0);
}

#[test]
fn golden_and_token_copies_are_not_triple_ready() {
    let catalog = catalog();
    let minion = first_minion(&catalog);
    let token = first_token(&catalog);
    let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));

    // 1 普通 + 1 金色同名：份数照算，可参与三连的副本只有 1。
    let mut view = view_stub(&catalog);
    view.self_view.shop.clear();
    view.self_view.board.clear();
    view.self_view.hand = vec![
        hand_card(0, 301, &minion),
        golden_hand_card(1, 302, &minion),
    ];
    let obs = encoder.encode(&view, &History::new());
    assert_eq!(obs.hand[0].copies, 1.0 / 3.0);
    assert_eq!(obs.hand[0].triple_ready, 0.0, "金色副本不计入三连");
    assert_eq!(obs.hand[1].triple_ready, 0.0);

    // 两张同名召唤物（非商店池）：同样计入三连组件（R-SYS-RULE-063）。
    let mut view = view_stub(&catalog);
    view.self_view.shop.clear();
    view.self_view.board.clear();
    view.self_view.hand = vec![hand_card(0, 401, &token), hand_card(1, 402, &token)];
    let obs = encoder.encode(&view, &History::new());
    assert_eq!(obs.hand[0].copies, 1.0 / 3.0);
    assert_eq!(obs.hand[0].triple_ready, 1.0, "召唤物同样参与三连");
    assert_eq!(obs.hand[1].triple_ready, 1.0);
}

#[test]
fn copies_saturate_at_one() {
    let catalog = catalog();
    let minion = first_minion(&catalog);
    let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));
    let mut view = view_stub(&catalog);
    view.self_view.shop.clear();
    view.self_view.board.clear();
    view.self_view.hand = (0..4)
        .map(|index| hand_card(index, u64::from(index) + 500, &minion))
        .collect();

    let obs = encoder.encode(&view, &History::new());
    // 四份同卡：其他份数 3 / 3 截断为 1.0。
    assert_eq!(obs.hand[0].copies, 1.0);
    assert_eq!(obs.hand[0].triple_ready, 1.0);
}

#[test]
fn aura_core_marks_aura_cards() {
    let catalog = catalog();
    let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));
    let mut view = view_stub(&catalog);
    view.self_view.shop.clear();
    view.self_view.board.clear();
    view.self_view.hand = vec![hand_card(0, 1, "eel")];

    let obs = encoder.encode(&view, &History::new());
    assert_eq!(obs.hand[0].aura_core, 1.0);
}

#[test]
fn slot_value_comes_from_card_facts() {
    let catalog = catalog();
    let facts = CardFacts::build(&catalog);
    let encoder = Encoder::new(CardIndex::build(&catalog), facts.clone());
    let mut view = view_stub(&catalog);
    view.self_view.shop.clear();
    view.self_view.board.clear();
    view.self_view.hand = vec![hand_card(0, 1, "eel")];

    let obs = encoder.encode(&view, &History::new());
    assert_eq!(obs.hand[0].value, facts.get("eel").expect("鳗鱼").value);
}

#[test]
fn playstyle_match_follows_dominant_board_playstyle() {
    let catalog = catalog();
    let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));
    let mut view = view_stub(&catalog);
    view.self_view.hand.clear();
    // 两张哺乳、一张鱼：主导玩法为哺乳，按枚举序不会落到并列分支。
    view.self_view.board[0].card_id = "mammoth".to_string();
    let mut second = view.self_view.board[0].clone();
    second.index = 1;
    second.minion_id = 8;
    let mut fish = view.self_view.board[0].clone();
    fish.index = 2;
    fish.minion_id = 9;
    fish.card_id = "carp".to_string();
    view.self_view.board = vec![view.self_view.board[0].clone(), second, fish];

    let obs = encoder.encode(&view, &History::new());
    // 哺乳主导时，哺乳卡为 1、鱼卡为 0。
    assert_eq!(obs.board[0].playstyle_match, 1.0);
    assert_eq!(obs.board[1].playstyle_match, 1.0);
    assert_eq!(obs.board[2].playstyle_match, 0.0);
}

#[test]
fn no_board_cards_means_no_playstyle_match() {
    let catalog = catalog();
    let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));
    let mut view = view_stub(&catalog);
    for slot in &mut view.self_view.board {
        slot.card_id.clear();
    }
    view.self_view.hand.clear();

    let obs = encoder.encode(&view, &History::new());
    assert!(obs.board.iter().all(|slot| slot.playstyle_match == 0.0));
    assert!(obs.hand.iter().all(|slot| slot.playstyle_match == 0.0));
}

#[test]
fn empty_slots_have_zero_extended_features() {
    let catalog = catalog();
    let minion = first_minion(&catalog);
    let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));
    let mut view = view_stub(&catalog);
    view.self_view.shop.clear();
    view.self_view.board.clear();
    view.self_view.hand = (0..4)
        .map(|index| hand_card(index, u64::from(index) + 10, &minion))
        .collect();
    view.self_view.hand[3].card_id.clear();

    let obs = encoder.encode(&view, &History::new());
    assert_eq!(obs.hand[3].valid, 0.0);
    assert_eq!(obs.hand[3].copies, 0.0);
    assert_eq!(obs.hand[3].triple_ready, 0.0);
    assert_eq!(obs.hand[3].aura_core, 0.0);
}

#[test]
fn target_pending_carries_only_the_candidate_count() {
    use rule_engine::effects::{TargetRef, Zone};
    use rule_engine::view::PendingChoiceView;

    let catalog = catalog();
    let mut view = view_stub(&catalog);
    view.self_view.pending_choices = vec![PendingChoiceView::Target {
        source_minion_id: 7,
        candidates: vec![
            TargetRef {
                zone: Zone::Board,
                id: 7,
            },
            TargetRef {
                zone: Zone::Board,
                id: 8,
            },
        ],
    }];
    let obs = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog))
        .encode(&view, &History::new());
    assert_eq!(obs.discover_count, 0);
    assert_eq!(obs.discover, [-1, -1, -1]);
    assert_eq!(obs.target_candidates, 2);
    assert_eq!(obs.to_vec()[564], 2.0 / 23.0);
}
