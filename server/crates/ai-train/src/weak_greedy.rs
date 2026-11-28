//! 弱贪心锚点：能买就买最便宜的、棋盘有空位就打出、否则结束回合。
//!
//! 不做站位、不升级、不重抽、不卖牌；用于给「强启发式」之外一个低门槛对照。
//! 所有选择都只在 `legal_actions` 的输出里挑，不另行枚举动作。

use rule_engine::data::{CardType, Playstyle, card_has_playstyle};
use rule_engine::engine::Engine;
use rule_engine::intent::Intent;
use rule_engine::legal::legal_actions;
use rule_engine::state::{GameState, Seat};

/// 按弱贪心规则选一个意图；没有可执行动作时返回 `None`。
///
/// 优先级：强制待选（发现/进化/目标）→ 买最便宜的商店卡 → 棋盘有空位时打出手牌
/// → 结束回合。商店买入价与引擎同口径；同价按 `legal_actions` 的槽位升序取第一个。
pub fn choose(state: &GameState, seat: Seat, engine: &Engine) -> Option<Intent> {
    let actions = legal_actions(engine, state, seat);

    // 待选是强制路径：没有买/打/结束可言，取第一条合法选项把对局推进下去。
    if let Some(first) = actions.first()
        && matches!(
            first,
            Intent::ChooseDiscover { .. } | Intent::ChooseTarget { .. } | Intent::AbandonTarget
        )
    {
        return Some(first.clone());
    }

    // 1. 买最便宜的：金币与手牌空位已经由合法动作保证，这里只比较价格。
    let cheapest = actions
        .iter()
        .enumerate()
        .filter_map(|(index, intent)| match intent {
            Intent::BuyMinion { slot } => Some((shop_cost(engine, state, seat, *slot), index)),
            _ => None,
        })
        .min_by_key(|(cost, index)| (*cost, *index));
    if let Some((_, index)) = cheapest {
        return actions.get(index).cloned();
    }

    // 2. 棋盘有空位就打出手牌；牌序即 `legal_actions` 的手牌升序。
    if board_has_space(state, seat, engine)
        && let Some(intent) = actions
            .iter()
            .find(|intent| matches!(intent, Intent::PlayCard { .. }))
    {
        return Some(intent.clone());
    }

    // 3. 否则结束回合。
    actions
        .into_iter()
        .find(|intent| matches!(intent, Intent::EndRecruit))
}

fn board_has_space(state: &GameState, seat: Seat, engine: &Engine) -> bool {
    state
        .players
        .get(usize::from(seat))
        .is_some_and(|player| player.board.len() < engine.catalog.config.board_slots)
}

/// 商店槽位的实际买入价，与 `recruit::buy_cost` 同口径：
/// 随从固定 3 金币（机器轰鸣触发当回合 2），效果牌取卡面费用。
///
/// 价格规则与 `recruit::buy_cost` 同源、逐分支复制；引擎调价时这里必须同步，
/// 否则弱贪心会按旧价挑「最便宜」。
fn shop_cost(engine: &Engine, state: &GameState, seat: Seat, slot: u8) -> u8 {
    let Some(player) = state.players.get(usize::from(seat)) else {
        return u8::MAX;
    };
    let Some(Some(shop_slot)) = player.shop.get(usize::from(slot)) else {
        return u8::MAX;
    };
    let Some(card) = engine.catalog.cards.get(&shop_slot.card_id) else {
        return u8::MAX;
    };
    match card.card_type {
        CardType::Minion => {
            let discounted = card_has_playstyle(card, Playstyle::Machine)
                && player.achievements.machine_discount_turn == Some(state.turn);
            if discounted { 2 } else { 3 }
        }
        CardType::Effect => card.cost.unwrap_or(3),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use rule_engine::data::Catalog;
    use rule_engine::playstyles;
    use rule_engine::state::{HandCard, MinionInstance};

    use super::*;

    fn catalog() -> Catalog {
        Catalog::from_json(
            include_str!("../../../data/v0.1/cards.json"),
            include_str!("../../../data/v0.1/heroes.json"),
            include_str!("../../../data/v0.1/skills.json"),
            include_str!("../../../data/v0.1/config.json"),
            include_str!("../../../data/v0.1/taxonomy.json"),
        )
        .expect("卡表")
    }

    /// 真实开局：8 个座位选完英雄，进入第 1 回合招募，商店与金币已发放。
    fn started(catalog: &Catalog, seed: u64) -> (Engine, GameState) {
        let engine = Engine::from_catalog(catalog.clone());
        let mut state = engine.initial_state([seed as u8; 32], playstyles::draw(seed));
        let heroes: BTreeMap<Seat, String> = catalog
            .heroes
            .keys()
            .take(8)
            .enumerate()
            .map(|(seat, hero)| (seat as Seat, hero.clone()))
            .collect();
        engine.start_game(&mut state, &heroes).expect("开局");
        (engine, state)
    }

    fn pool_minion(catalog: &Catalog, instance_id: u64) -> MinionInstance {
        let card = catalog
            .cards
            .values()
            .find(|card| card.card_type == CardType::Minion && card.in_shop_pool)
            .expect("卡表里应有商店随从");
        MinionInstance::new(catalog, instance_id, &card.id, false)
    }

    /// 有可买时先买，且买的是最低价档；全程不站位、不升级、不重抽。
    #[test]
    fn buys_cheapest_and_never_rearranges_upgrades_or_rerolls() {
        let catalog = catalog();
        let (engine, state) = started(&catalog, 7);
        let chosen = choose(&state, 0, &engine).expect("应有可执行意图");

        assert!(
            !matches!(
                chosen,
                Intent::RearrangeBoard { .. }
                    | Intent::UpgradeEra
                    | Intent::RerollShop
                    | Intent::FreezeShop { .. }
                    | Intent::SellMinion { .. }
            ),
            "弱贪心不应站位/升级/重抽/卖牌：{chosen:?}"
        );

        let cheapest = legal_actions(&engine, &state, 0)
            .iter()
            .filter_map(|intent| match intent {
                Intent::BuyMinion { slot } => Some(shop_cost(&engine, &state, 0, *slot)),
                _ => None,
            })
            .min();
        if let Some(cheapest) = cheapest {
            let Intent::BuyMinion { slot } = chosen else {
                panic!("有可买卡时应优先购买，实际选择 {chosen:?}");
            };
            assert_eq!(
                shop_cost(&engine, &state, 0, slot),
                cheapest,
                "应购买价格最低的一档"
            );
        }
    }

    /// 买不到但棋盘有空位时打出手牌；棋盘满后结束回合。
    #[test]
    fn plays_hand_cards_when_board_has_space_then_ends() {
        let catalog = catalog();
        let (engine, mut state) = started(&catalog, 11);
        let minion = pool_minion(&catalog, state.next_instance_id);
        state.next_instance_id += 1;
        // 清空商店与金币，模拟「买不到也买不起」。
        state.players[0].shop = vec![None; engine.catalog.config.shop_slots];
        state.players[0].gold = 0;
        state.players[0].hand.push(HandCard::Minion(minion));

        assert!(
            matches!(choose(&state, 0, &engine), Some(Intent::PlayCard { .. })),
            "棋盘有空位时应打出手牌"
        );

        // 棋盘占满后没有可打的位置，退回结束回合。
        state.players[0].board = (0..engine.catalog.config.board_slots)
            .map(|offset| pool_minion(&catalog, state.next_instance_id + offset as u64))
            .collect();
        state.next_instance_id += engine.catalog.config.board_slots as u64;
        assert_eq!(choose(&state, 0, &engine), Some(Intent::EndRecruit));
    }
}
