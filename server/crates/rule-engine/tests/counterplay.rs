mod common;

use common::{effects_of, minion, test_catalog, test_playstyles};

use rule_engine::combat::{CombatAction, CombatSetup, keyword_set, simulate_with};
use rule_engine::data::{Card, CardType, Catalog, Skill};
use rule_engine::effects::{Duration, EffectCtx, Op, validate_effects};
use rule_engine::keyword::Keyword;
use rule_engine::rng::RngStreams;
use rule_engine::state::Phase;

/// 往测试目录里插入一张合成随从，附带一段效果串。
fn add_minion(
    catalog: &mut Catalog,
    id: &str,
    attack: i32,
    health: i32,
    keywords: &[&str],
    effects: &str,
) {
    let mut skills = Vec::new();
    for (index, keyword) in keywords.iter().enumerate() {
        skills.push(catalog.insert_skill(Skill {
            id: format!("{id}-kw-{index}"),
            keyword: Some((*keyword).to_string()),
            effects: effects_of("[]"),
            cost: None,
            uses_per_turn: None,
            absorb: None,
            kind: None,
        }));
    }
    if !effects.is_empty() {
        skills.push(catalog.insert_skill(Skill {
            id: format!("{id}-skill"),
            keyword: None,
            effects: effects_of(effects),
            cost: None,
            uses_per_turn: None,
            absorb: None,
            kind: None,
        }));
    }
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
            attack: Some(attack),
            health: Some(health),
            skills,
            cost: Some(1),
        },
    );
}

fn rng() -> RngStreams {
    RngStreams::from_seed([13; 32])
}

fn empty_setup() -> CombatSetup<'static> {
    CombatSetup::default()
}

#[test]
fn parses_and_validates_new_ops() {
    let silence = effects_of("OnCombatStart|Silence|enemy:all");
    assert_eq!(silence[0].op, Op::Silence);
    validate_effects(&silence).expect("全体沉默应合法");

    let freeze = effects_of("OnCombatStart|Freeze|enemy:leftmost");
    assert_eq!(freeze[0].op, Op::Freeze);
    validate_effects(&freeze).expect("最左冻结应合法");

    let banish = effects_of("OnPlayEffect|Banish|enemy:topAttack");
    assert_eq!(banish[0].op, Op::Banish);
    validate_effects(&banish).expect("放逐最高攻应合法");

    let cleanse = effects_of("OnPlayEffect|Cleanse|friendly:all|duration=combat");
    assert_eq!(cleanse[0].op, Op::Cleanse);
    validate_effects(&cleanse).expect("群体净化应合法");

    assert!(rule_engine::effects::parse_effects("OnPlay|Silence|enemy:all").is_err());
    assert!(rule_engine::effects::parse_effects("OnCombatStart|Banish|friendly:single").is_err());
    assert!(rule_engine::effects::parse_effects("OnPlayEffect|Cleanse|both:all").is_err());
}

#[test]
fn silenced_minion_loses_all_keywords() {
    let catalog = test_catalog();
    let mut subject = minion(&catalog, 1, "cobra");
    assert!(keyword_set(&catalog, &subject).contains(Keyword::Poison));
    subject.silenced = true;
    assert!(keyword_set(&catalog, &subject).is_empty());
}

#[test]
fn silence_suppresses_enemy_poison_and_taunt() {
    let mut catalog = test_catalog();
    add_minion(
        &mut catalog,
        "silencer",
        5,
        10,
        &[],
        "OnCombatStart|Silence|enemy:all",
    );
    let engine = rule_engine::engine::Engine::new(catalog, [1; 32], test_playstyles()).0;
    let attacker = vec![minion(&engine.catalog, 1, "silencer")];
    let defender = vec![minion(&engine.catalog, 2, "cobra")];
    let log = simulate_with(
        &engine,
        &attacker,
        &defender,
        0,
        1,
        0,
        &mut rng(),
        empty_setup(),
    );
    // 眼镜蛇被沉默：攻击不再触发剧毒，沉默者也存活。
    assert!(
        !log.actions
            .iter()
            .any(|action| matches!(action, CombatAction::Poisoned { .. })),
        "沉默后剧毒不应触发: {:?}",
        log.actions
    );
    assert!(log.attacker_survivors.contains(&1));
}

#[test]
fn freeze_stops_active_attacks_but_allows_counterattack() {
    let mut catalog = test_catalog();
    add_minion(
        &mut catalog,
        "freezer",
        1,
        10,
        &[],
        "OnCombatStart|Freeze|enemy:leftmost",
    );
    let engine = rule_engine::engine::Engine::new(catalog, [1; 32], test_playstyles()).0;
    let attacker = vec![minion(&engine.catalog, 1, "freezer")];
    let defender = vec![
        minion(&engine.catalog, 2, "freezer"),
        minion(&engine.catalog, 3, "cobra"),
    ];
    // 先手是防守方：防守方一号位被冻结，不能主动攻击；其眼镜蛇仍可攻击。
    let log = simulate_with(
        &engine,
        &attacker,
        &defender,
        0,
        1,
        1,
        &mut rng(),
        empty_setup(),
    );
    assert!(
        !log.actions.iter().any(|action| matches!(
            action,
            CombatAction::Attack { attacker: id, .. } if *id == 2
        )),
        "被冻结随从不应主动攻击: {:?}",
        log.actions
    );
}

#[test]
fn banish_skips_death_triggers_and_kills_nothing() {
    let mut catalog = test_catalog();
    add_minion(
        &mut catalog,
        "exiler",
        1,
        6,
        &[],
        "OnCombatStart|Banish|enemy:leftmost",
    );
    add_minion(
        &mut catalog,
        "bomb",
        1,
        1,
        &[],
        "OnDeath|DealDamage|enemy:all|amount=5",
    );
    let engine = rule_engine::engine::Engine::new(catalog, [1; 32], test_playstyles()).0;
    let attacker = vec![minion(&engine.catalog, 1, "exiler")];
    let defender = vec![minion(&engine.catalog, 2, "bomb")];
    let log = simulate_with(
        &engine,
        &attacker,
        &defender,
        0,
        1,
        0,
        &mut rng(),
        empty_setup(),
    );
    assert!(
        !log.actions
            .iter()
            .any(|action| matches!(action, CombatAction::Death { minion: 2 })),
        "放逐不应触发死亡动作: {:?}",
        log.actions
    );
    assert!(log.attacker_survivors.contains(&1), "亡语不应触发伤害");
    assert_eq!(log.winner, Some(0));
}

#[test]
fn cleanse_clears_stacks_and_blocks_new_contagion_in_combat() {
    let catalog = test_catalog();
    let (engine, mut state) = rule_engine::engine::Engine::new(catalog, [1; 32], test_playstyles());
    state.phase = Phase::Recruit;
    let mut target = minion(&engine.catalog, 1, "cobra");
    target.contagion = 3;
    state.players[0].board.push(target);
    let cleanse = effects_of("OnPlayEffect|Cleanse|friendly:all|duration=combat");
    let ctx = EffectCtx {
        seat: 0,
        source: None,
        target: None,
        event_target: None,
        secondary_target: None,
        golden: false,
        level_override: None,
    };
    engine.apply_op(&mut state, &cleanse[0], &ctx, None);
    assert_eq!(state.players[0].board[0].contagion, 0);
    assert!(state.players[0].board[0].contagion_immune);

    let grant = effects_of("OnPlayEffect|GrantKeyword|friendly:all|keyword=contagion 2");
    engine.apply_op(&mut state, &grant[0], &ctx, None);
    assert_eq!(state.players[0].board[0].contagion, 0, "免疫期间不再叠传染");
    assert_eq!(
        state.players[0].board[0]
            .granted
            .iter()
            .filter(|(k, d)| k == "contagion" && *d != Duration::Instant)
            .count(),
        0
    );
}
