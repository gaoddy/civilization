//! 招募阶段候选枚举：与 `ai-train::Env::legal` 同口径。
//!
//! 贪心与搜索解码共用这一份枚举，避免两条路径在「效果落空」出牌上出现口径差：
//! `legal_actions` 之后由 [`ai_core::append_fizzling_effect_plays`] 补上声明需目标、
//! 但当前没有合法目标的出牌。训练环境调用同一实现，候选集合逐项一致。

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
) -> (Vec<Intent>, Vec<ActionFeatures>) {
    let mut actions: Vec<Action> = legal_actions(engine, state, seat)
        .iter()
        .filter_map(Action::from_intent)
        .collect();
    ai_core::append_fizzling_effect_plays(engine, state, seat, &mut actions);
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

    use ai_core::{CardFacts, CardIndex};
    use rule_engine::data::Catalog;
    use rule_engine::playstyles;
    use rule_engine::rng::seed_from_u64;
    use rule_engine::state::HandCard;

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
        let (intents, features) = collect(&engine, &state, 0, &[], &encoder);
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
}
