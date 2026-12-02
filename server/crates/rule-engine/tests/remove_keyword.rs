mod common;

use common::{effects_of, minion, place, setup, test_catalog};
use rule_engine::combat::keyword_set;
use rule_engine::effects::{Duration, EffectCtx, Op};
use rule_engine::keyword::Keyword;
use rule_engine::state::Phase;

#[test]
fn parses_remove_keyword_effect() {
    let effects =
        effects_of("OnPlayEffect|RemoveKeyword|friendly:single|keyword=taunt,duration=permanent");
    assert_eq!(effects[0].op, Op::RemoveKeyword);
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
