mod common;

use std::collections::BTreeMap;

use common::{effects_of, minion, place, setup, test_catalog};
use rule_engine::combat::keyword_set;
use rule_engine::data::{Card, CardType, Catalog, Skill};
use rule_engine::effects::{Duration, EffectCtx, Op, validate_effects};
use rule_engine::keyword::{Keyword, KeywordSet};
use rule_engine::settle::{Pairing, fold_auras};
use rule_engine::state::{AuraEffect, GameState, Phase};

/// 往测试目录里插入一张 1/1 随从，带一条 `effects` 效果串。
fn add_effect_minion(catalog: &mut Catalog, id: &str, effects: &str) {
    let skill_id = catalog.insert_skill(Skill {
        id: format!("{id}-skill"),
        keyword: None,
        effects: effects_of(effects),
        cost: None,
        uses_per_turn: None,
        absorb: None,
        kind: None,
    });
    catalog.cards.insert(
        id.to_string(),
        Card {
            id: id.to_string(),
            card_type: CardType::Minion,
            in_shop_pool: true,
            enabled: true,
            aura_core: false,
            taxon: "hominidae".to_string(),
            categories: Vec::new(),
            subtype: None,
            level: 1,
            era: None,
            attack: Some(1),
            health: Some(1),
            skills: vec![skill_id],
            cost: Some(1),
        },
    );
}

/// 把引擎摆到战斗阶段，并设置 0 对 1 的固定配对。
fn combat_pairing(state: &mut GameState) {
    state.phase = Phase::Combat;
    state.first_seat = 0;
    state.last_winner = None;
    state.pairings = vec![Pairing {
        a: 0,
        b: 1,
        ghost: None,
    }];
}

#[test]
fn parses_remove_keyword_effect() {
    let effects =
        effects_of("OnPlayEffect|RemoveKeyword|friendly:single|keyword=taunt,duration=permanent");
    assert_eq!(effects[0].op, Op::RemoveKeyword);
}

#[test]
fn remove_keyword_rejects_unknown_keyword_and_layer_value() {
    // 结构化 JSON 绕过 DSL 解析期的语义校验，直接覆盖加载链路使用的 `validate_effects`。
    let unknown: Vec<rule_engine::effects::Effect> = serde_json::from_str(
        r#"[{"trigger":"on_play_effect","op":"remove_keyword","selector":{"kind":"side","side":"friendly","pick":"single","filters":[]},"params":{"keyword":{"keyword":"taun"},"duration":"permanent"}}]"#,
    )
    .expect("未知关键词应能反序列化");
    let errors = validate_effects(&unknown).expect_err("未知关键词必须拒绝");
    assert!(
        errors
            .iter()
            .any(|message| message.contains("keyword 非法")),
        "{errors:?}"
    );

    let layered: Vec<rule_engine::effects::Effect> = serde_json::from_str(
        r#"[{"trigger":"on_play_effect","op":"remove_keyword","selector":{"kind":"side","side":"friendly","pick":"single","filters":[]},"params":{"keyword":{"keyword":"armor","value":3},"duration":"permanent"}}]"#,
    )
    .expect("层数应能反序列化");
    let errors = validate_effects(&layered).expect_err("层数必须拒绝");
    assert!(
        errors.iter().any(|message| message.contains("不支持层数")),
        "{errors:?}"
    );

    // 压制按关键词整体生效：armor 不带层数合法，表示移除全部护甲。
    let whole: Vec<rule_engine::effects::Effect> = serde_json::from_str(
        r#"[{"trigger":"on_play_effect","op":"remove_keyword","selector":{"kind":"side","side":"friendly","pick":"single","filters":[]},"params":{"keyword":{"keyword":"armor"},"duration":"permanent"}}]"#,
    )
    .expect("整体移除应能反序列化");
    validate_effects(&whole).expect("armor 整体移除应合法");
}

#[test]
fn revoked_keyword_is_absent_from_keyword_set() {
    let catalog = test_catalog();
    let mut subject = minion(&catalog, 1, "knight");
    subject.revoked = vec![("taunt".to_string(), Duration::Permanent)];
    assert!(!keyword_set(&catalog, &subject).contains(Keyword::Taunt));
}

#[test]
fn revoked_suppresses_base_granted_and_aura_sources() {
    let catalog = test_catalog();
    let mut subject = minion(&catalog, 1, "knight");
    subject.granted = vec![
        ("taunt".to_string(), Duration::Aura),
        ("taunt".to_string(), Duration::Permanent),
    ];
    subject.revoked = vec![("taunt".to_string(), Duration::Combat)];
    assert!(!keyword_set(&catalog, &subject).contains(Keyword::Taunt));
}

#[test]
fn removing_taunt_blocks_later_grants() {
    let catalog = test_catalog();
    let (engine, mut state) = setup(5);
    place(&catalog, &mut state, 0, 1, "knight");
    let remove =
        effects_of("OnPlayEffect|RemoveKeyword|friendly:single|keyword=taunt,duration=permanent");
    let grant =
        effects_of("OnPlayEffect|GrantKeyword|friendly:single|keyword=taunt,duration=permanent");
    let ctx = EffectCtx {
        seat: 0,
        source: None,
        target: Some(1),
        event_target: None,
        secondary_target: None,
        golden: false,
        level_override: None,
    };
    engine.apply_op(&mut state, &remove[0], &ctx, None);
    engine.apply_op(&mut state, &grant[0], &ctx, None);
    let subject = &state.players[0].board[0];
    assert!(!keyword_set(&catalog, subject).contains(Keyword::Taunt));
}

#[test]
fn hash_changes_when_revoked_differs() {
    let (_, mut state) = setup(6);
    let before = rule_engine::hash::state_hash(&state);
    state.phase = Phase::Recruit;
    state.players[0]
        .board
        .push(minion(&test_catalog(), 1, "knight"));
    state.players[0].board[0].revoked = vec![("taunt".into(), Duration::Permanent)];
    assert_ne!(before, rule_engine::hash::state_hash(&state));
}

#[test]
fn combat_removal_persists_to_persistent_board() {
    let (mut engine, mut state) = setup(11);
    add_effect_minion(
        &mut engine.catalog,
        "referee",
        "OnCombatStart|RemoveKeyword|friendly:single|keyword=taunt,duration=permanent",
    );
    add_effect_minion(&mut engine.catalog, "punching-bag", "[]");
    state.players[0].board = vec![
        minion(&engine.catalog, 1, "knight"),
        minion(&engine.catalog, 2, "referee"),
    ];
    state.players[1].board = vec![minion(&engine.catalog, 20, "punching-bag")];
    combat_pairing(&mut state);

    engine.resolve_combat(&mut state).expect("战斗结算应成功");

    let knight = state.players[0]
        .board
        .iter()
        .find(|minion| minion.instance_id == 1)
        .expect("骑士应仍在持久棋盘");
    assert!(
        knight
            .revoked
            .contains(&("taunt".to_string(), Duration::Permanent)),
        "永久压制应写回持久棋盘"
    );
    assert!(!keyword_set(&engine.catalog, knight).contains(Keyword::Taunt));
}

#[test]
fn combat_duration_removal_clears_before_settle() {
    let (mut engine, mut state) = setup(12);
    add_effect_minion(
        &mut engine.catalog,
        "referee",
        "OnCombatStart|RemoveKeyword|friendly:single|keyword=taunt,duration=combat",
    );
    add_effect_minion(&mut engine.catalog, "punching-bag", "[]");
    state.players[0].board = vec![
        minion(&engine.catalog, 1, "knight"),
        minion(&engine.catalog, 2, "referee"),
    ];
    state.players[1].board = vec![minion(&engine.catalog, 20, "punching-bag")];
    combat_pairing(&mut state);

    engine.resolve_combat(&mut state).expect("战斗结算应成功");
    engine.resolve_settle(&mut state).expect("结算应成功");

    let knight = state.players[0]
        .board
        .iter()
        .find(|minion| minion.instance_id == 1)
        .expect("骑士应仍在持久棋盘");
    assert!(knight.revoked.is_empty(), "战斗时长压制不应写回");
    assert!(keyword_set(&engine.catalog, knight).contains(Keyword::Taunt));
}

#[test]
fn recruit_permanent_removal_persists_through_settle() {
    let catalog = test_catalog();
    let (engine, mut state) = setup(14);
    place(&catalog, &mut state, 0, 1, "knight");
    let remove =
        effects_of("OnPlayEffect|RemoveKeyword|friendly:single|keyword=taunt,duration=permanent");
    let ctx = EffectCtx {
        seat: 0,
        source: None,
        target: Some(1),
        event_target: None,
        secondary_target: None,
        golden: false,
        level_override: None,
    };
    engine.apply_op(&mut state, &remove[0], &ctx, None);

    state.phase = Phase::Settle;
    engine.resolve_settle(&mut state).expect("结算应成功");

    let knight = &state.players[0].board[0];
    assert!(
        knight
            .revoked
            .contains(&("taunt".to_string(), Duration::Permanent)),
        "招募期永久压制应跨结算保留"
    );
    assert!(!keyword_set(&catalog, knight).contains(Keyword::Taunt));
}

#[test]
fn recruit_combat_duration_removal_clears_at_settle() {
    let catalog = test_catalog();
    let (engine, mut state) = setup(13);
    place(&catalog, &mut state, 0, 1, "knight");
    let remove =
        effects_of("OnPlayEffect|RemoveKeyword|friendly:single|keyword=taunt,duration=combat");
    let ctx = EffectCtx {
        seat: 0,
        source: None,
        target: Some(1),
        event_target: None,
        secondary_target: None,
        golden: false,
        level_override: None,
    };
    engine.apply_op(&mut state, &remove[0], &ctx, None);
    assert!(!keyword_set(&catalog, &state.players[0].board[0]).contains(Keyword::Taunt));

    state.phase = Phase::Settle;
    engine.resolve_settle(&mut state).expect("结算应成功");

    let knight = &state.players[0].board[0];
    assert!(knight.revoked.is_empty(), "战斗时长压制应在结算前清除");
    assert!(keyword_set(&catalog, knight).contains(Keyword::Taunt));
}

#[test]
fn aura_fold_skips_revoked_keyword() {
    let catalog = test_catalog();
    let mut knight = minion(&catalog, 1, "knight");
    let base_taunt = keyword_set(&catalog, &knight).contains(Keyword::Taunt);
    knight.revoked = vec![("taunt".to_string(), Duration::Permanent)];

    let mut auras = BTreeMap::new();
    auras.insert(
        1,
        AuraEffect {
            attack: 0,
            health: 0,
            keywords: KeywordSet::from_names(["taunt"]),
            floor_one: true,
        },
    );
    let folded = fold_auras(&catalog, &auras, &BTreeMap::new(), &[knight]);

    assert!(base_taunt, "骑士自带嘲讽，构造前提成立");
    assert!(
        !folded[0]
            .granted
            .iter()
            .any(|(keyword, _)| keyword == "taunt"),
        "光环不应给被压制的关键词补授予"
    );
    assert!(!keyword_set(&catalog, &folded[0]).contains(Keyword::Taunt));
}
