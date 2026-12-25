//! 招募阶段候选枚举：与 `ai-train::Env::legal` 同口径。
//!
//! 贪心与搜索解码共用这一份枚举，避免两条路径在「效果落空」出牌上出现口径差：
//! `legal_actions` 之后由 [`ai_core::append_fizzling_effect_plays`] 补上声明需目标、
//! 但当前没有合法目标的出牌。训练环境调用同一实现，候选集合逐项一致。

use ai_core::rearrange::RearrangeGuard;
use ai_core::{Action, ActionFeatures, Encoder};
use rule_engine::engine::Engine;
use rule_engine::intent::Intent;
use rule_engine::legal::legal_actions;
use rule_engine::state::{GameState, Seat};

/// 当前座位的候选意图与候选特征；顺序一一对应，已剔除被屏蔽的意图。
pub(crate) fn collect(
    engine: &Engine,
    state: &GameState,
    seat: Seat,
    blocked: &[Intent],
    encoder: &Encoder,
    rearrange: Option<&RearrangeGuard>,
) -> (Vec<Intent>, Vec<ActionFeatures>) {
    let mut actions: Vec<Action> = legal_actions(engine, state, seat)
        .iter()
        .filter_map(Action::from_intent)
        .collect();
    ai_core::append_fizzling_effect_plays(engine, state, seat, &mut actions);
    if let Some(guard) = rearrange {
        let board = &state.players[usize::from(seat)].board;
        actions = guard.filter(actions, board);
    }
    let mut intents = Vec::with_capacity(actions.len());
    let mut features = Vec::with_capacity(actions.len());
    for action in actions {
        let Some(intent) = action.to_intent() else {
            continue;
        };
        if blocked.contains(&intent) {
            continue;
        }
        intents.push(intent);
        features.push(ActionFeatures::from_action(
            &action,
            state,
            seat,
            encoder.index(),
            engine,
            encoder.facts(),
        ));
    }
    (intents, features)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use ai_core::rearrange::{RearrangeGuard, board_key, resulting_key};
    use ai_core::{CardFacts, CardIndex, MAX_REARRANGE_PER_TURN};
    use rule_engine::data::Catalog;
    use rule_engine::playstyles;
    use rule_engine::rng::seed_from_u64;
    use rule_engine::state::{HandCard, InstanceId, MinionInstance};

    use super::*;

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

    /// 线上候选与训练环境同口径：声明需目标、运行期没有合法目标的效果牌，
    /// 也要作为「效果落空」出牌进入候选。
    #[test]
    fn collect_includes_fizzling_effect_card_without_target() {
        let catalog = catalog();
        let engine = Engine::from_catalog(catalog.clone());
        let mut state = engine.initial_state(seed_from_u64(7), playstyles::draw(7));
        let heroes: BTreeMap<Seat, String> = catalog
            .heroes
            .keys()
            .take(8)
            .enumerate()
            .map(|(index, hero)| (index as Seat, hero.clone()))
            .collect();
        engine.start_game(&mut state, &heroes).expect("开局");
        for player in &mut state.players {
            player.board.clear();
            player.shop.clear();
            player.hand.clear();
        }
        state.pending.clear();
        state.players[0]
            .hand
            .push(HandCard::effect(9001, "incubation-period"));

        let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));
        let (intents, features) = collect(&engine, &state, 0, &[], &encoder, None);
        assert_eq!(intents.len(), features.len(), "意图与特征一一对应");
        assert!(
            intents.contains(&Intent::PlayCard {
                hand_index: 0,
                position: None,
                target: None,
            }),
            "候选应包含引擎接受的落空出牌：{intents:?}"
        );
    }

    /// 线上解码与训练/评测同口径：接入 `RearrangeGuard` 后，候选里不出现原地
    /// 站位、同批重复结果棋盘与已访问站位；用尽回合预算后不再给出站位候选。
    #[test]
    fn collect_filters_rearrange_with_guard() {
        let catalog = catalog();
        let engine = Engine::from_catalog(catalog.clone());
        let mut state = engine.initial_state(seed_from_u64(7), playstyles::draw(7));
        let heroes: BTreeMap<Seat, String> = catalog
            .heroes
            .keys()
            .take(8)
            .enumerate()
            .map(|(index, hero)| (index as Seat, hero.clone()))
            .collect();
        engine.start_game(&mut state, &heroes).expect("开局");
        for player in &mut state.players {
            player.board.clear();
            player.shop.clear();
            player.hand.clear();
        }
        state.pending.clear();
        let card_ids: Vec<String> = catalog.cards.keys().take(3).cloned().collect();
        state.players[0].board = card_ids
            .iter()
            .enumerate()
            .map(|(index, card)| {
                MinionInstance::new(&catalog, index as InstanceId + 1, card, false)
            })
            .collect();

        let encoder = Encoder::new(CardIndex::build(&catalog), CardFacts::build(&catalog));
        let board = state.players[0].board.clone();
        let mut guard = RearrangeGuard::new(&board);
        let (intents, _) = collect(&engine, &state, 0, &[], &encoder, Some(&guard));
        assert!(!intents.contains(&Intent::RearrangeBoard { from: 0, to: 0 }));
        let mut keys = std::collections::BTreeSet::new();
        for intent in &intents {
            if let Intent::RearrangeBoard { from, to } = intent {
                let key = resulting_key(&board, usize::from(*from), usize::from(*to));
                assert_ne!(key, board_key(&board), "不应保留无进展站位");
                assert!(keys.insert(key), "同批结果棋盘应去重");
            }
        }
        assert!(!keys.is_empty(), "三张不同随从应有可去的站位");

        for _ in 0..MAX_REARRANGE_PER_TURN {
            guard.record_key(board_key(&board));
        }
        let (intents, _) = collect(&engine, &state, 0, &[], &encoder, Some(&guard));
        assert!(
            intents
                .iter()
                .all(|intent| !matches!(intent, Intent::RearrangeBoard { .. })),
            "预算用尽后不应再有站位候选：{intents:?}"
        );
    }
}
