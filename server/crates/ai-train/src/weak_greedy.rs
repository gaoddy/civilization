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
/// `blocked` 里的意图会被跳过，供调用方在被引擎拒绝后重规划。
pub fn choose(
    state: &GameState,
    seat: Seat,
    engine: &Engine,
    blocked: &[Intent],
) -> Option<Intent> {
    let actions: Vec<Intent> = legal_actions(engine, state, seat)
        .into_iter()
        .filter(|intent| !blocked.contains(intent))
        .collect();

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
    use rule_engine::state::{HandCard, MinionInstance, ShopSlot};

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
            .find(|card| card.card_type == CardType::Minion && card.in_shop_pool && card.enabled)
            .expect("卡表里应有商店随从");
        MinionInstance::new(catalog, instance_id, &card.id, false)
    }

    /// 引擎实际执行的买入价：克隆状态执行一次 `BuyMinion`，取金币差。
    ///
    /// 这是 `recruit::buy_cost` 的可观测口径，测试不复制价格规则，也不拿
    /// `shop_cost` 自证。
    fn executed_price(engine: &Engine, state: &GameState, seat: Seat, slot: u8) -> u8 {
        let mut probe = state.clone();
        let before = probe.players[usize::from(seat)].gold;
        engine
            .apply(&mut probe, seat, Intent::BuyMinion { slot })
            .expect("合法买入必须可执行");
        before - probe.players[usize::from(seat)].gold
    }

    /// 从卡表找一张商店随从；`machine` 指定是否要求机械玩法。
    fn shop_minion(catalog: &Catalog, machine: bool) -> String {
        catalog
            .cards
            .values()
            .find(|card| {
                card.card_type == CardType::Minion
                    && card.in_shop_pool
                    && card.enabled
                    && card_has_playstyle(card, Playstyle::Machine) == machine
            })
            .expect("卡表里应有对应玩法商店随从")
            .id
            .clone()
    }

    /// 构造一个两槽商店：槽 0 普通随从、槽 1 机械随从，机械折扣当回合生效。
    fn discounted_shop(engine: &Engine, state: &mut GameState) {
        let plain = shop_minion(&engine.catalog, false);
        let machine = shop_minion(&engine.catalog, true);
        let mut shop = vec![None; engine.catalog.config.shop_slots];
        shop[0] = Some(ShopSlot {
            instance_id: state.next_instance_id,
            card_id: plain,
            frozen: false,
        });
        shop[1] = Some(ShopSlot {
            instance_id: state.next_instance_id + 1,
            card_id: machine,
            frozen: false,
        });
        state.next_instance_id += 2;
        state.players[0].shop = shop;
        state.players[0].gold = 10;
        state.players[0].hand.clear();
        state.players[0].achievements.machine_discount_turn = Some(state.turn);
    }

    /// 有可买时先买，且买的是引擎实际价格最低的一档；全程不站位、不升级、不重抽。
    #[test]
    fn buys_cheapest_and_never_rearranges_upgrades_or_rerolls() {
        let catalog = catalog();
        let (engine, state) = started(&catalog, 7);
        let chosen = choose(&state, 0, &engine, &[]).expect("应有可执行意图");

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

        // 前置：开局必须有可买随从，否则下面的价格断言没有意义。
        let buy_slots: Vec<u8> = legal_actions(&engine, &state, 0)
            .iter()
            .filter_map(|intent| match intent {
                Intent::BuyMinion { slot } => Some(*slot),
                _ => None,
            })
            .collect();
        assert!(!buy_slots.is_empty(), "前置：开局应有可买随从");

        let cheapest = buy_slots
            .iter()
            .map(|&slot| executed_price(&engine, &state, 0, slot))
            .min()
            .expect("至少一个可买槽位");
        let Intent::BuyMinion { slot } = chosen else {
            panic!("有可买卡时应优先购买，实际选择 {chosen:?}");
        };
        assert_eq!(
            executed_price(&engine, &state, 0, slot),
            cheapest,
            "应购买引擎实际价格最低的一档"
        );
        for &candidate in &buy_slots {
            assert_eq!(
                shop_cost(&engine, &state, 0, candidate),
                executed_price(&engine, &state, 0, candidate),
                "弱贪心价格必须与引擎可执行口径一致"
            );
        }
    }

    /// 机器轰鸣当回合：机械随从引擎价 2，应优先于普通随从的 3。
    #[test]
    fn buys_discounted_machine_minion_at_engine_price() {
        let catalog = catalog();
        let (engine, mut state) = started(&catalog, 13);
        discounted_shop(&engine, &mut state);

        let buy_slots: Vec<u8> = legal_actions(&engine, &state, 0)
            .iter()
            .filter_map(|intent| match intent {
                Intent::BuyMinion { slot } => Some(*slot),
                _ => None,
            })
            .collect();
        assert!(
            buy_slots.contains(&0) && buy_slots.contains(&1),
            "前置：两槽都应可买，实际 {buy_slots:?}"
        );

        let chosen = choose(&state, 0, &engine, &[]).expect("应有可执行意图");
        assert_eq!(
            chosen,
            Intent::BuyMinion { slot: 1 },
            "折扣机械随从（引擎价 2）应优先于普通随从（3）"
        );
        assert_eq!(executed_price(&engine, &state, 0, 1), 2, "机械折扣价为 2");
        assert_eq!(executed_price(&engine, &state, 0, 0), 3, "普通随从价为 3");
        for slot in [0, 1] {
            assert_eq!(
                shop_cost(&engine, &state, 0, slot),
                executed_price(&engine, &state, 0, slot),
                "弱贪心价格必须与引擎可执行口径一致"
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
            matches!(
                choose(&state, 0, &engine, &[]),
                Some(Intent::PlayCard { .. })
            ),
            "棋盘有空位时应打出手牌"
        );

        // 棋盘占满后没有可打的位置，退回结束回合。
        state.players[0].board = (0..engine.catalog.config.board_slots)
            .map(|offset| pool_minion(&catalog, state.next_instance_id + offset as u64))
            .collect();
        state.next_instance_id += engine.catalog.config.board_slots as u64;
        assert_eq!(choose(&state, 0, &engine, &[]), Some(Intent::EndRecruit));
    }
}
