//! 科学家特性：回合开始时按自身玩法获得一张进池效果牌。
//!
//! 触发顺序与既有回合开始效果一致：英雄优先，棋盘随从按站位从左到右；
//! 金色随从触发两次。每次独立抽取玩法与效果牌，随机走 `Stream::Effects`。
//! 手牌已满时照常抽取，但牌不入手牌，改为产生 [`GameEvent::CardBurned`]。

use crate::data::{CardType, CategoryKind, Playstyle, card_has_playstyle};
use crate::engine::Engine;
use crate::events::GameEvent;
use crate::rng::Stream;
use crate::state::{GameState, HandCard, Seat};

impl Engine {
    /// 结算一个座位在本回合的科学家特性。
    pub(crate) fn grant_scientist_effect_cards(
        &self,
        state: &mut GameState,
        seat: Seat,
    ) -> Vec<GameEvent> {
        let Some(player) = state.players.get(usize::from(seat)) else {
            return Vec::new();
        };
        if player.eliminated {
            return Vec::new();
        }

        let mut triggers: Vec<(String, u8)> = Vec::new();
        if let Some(hero) = player.hero.as_deref()
            && self.catalog.scientists.contains(hero)
        {
            triggers.push((hero.to_string(), 1));
        }
        for minion in &player.board {
            if self.catalog.scientists.contains(&minion.card_id) {
                triggers.push((minion.card_id.clone(), if minion.golden { 2 } else { 1 }));
            }
        }

        let mut events = Vec::new();
        for (card_id, times) in triggers {
            for _ in 0..times {
                if let Some(burned) = self.grant_scientist_card(state, seat, &card_id) {
                    events.push(burned);
                }
            }
        }
        events
    }

    /// 抽取并发放一张效果牌；手牌已满时返回爆牌事件。
    ///
    /// 玩法与效果牌都从本局启用的范围里抽取；源卡所有玩法都未启用、
    /// 或该玩法没有进池效果牌时跳过，不消耗额外随机流。
    fn grant_scientist_card(
        &self,
        state: &mut GameState,
        seat: Seat,
        source_card_id: &str,
    ) -> Option<GameEvent> {
        let card = self.catalog.cards.get(source_card_id)?;
        let plays: Vec<Playstyle> = card
            .categories
            .iter()
            .filter(|category| category.kind == CategoryKind::Play)
            .filter_map(|category| Playstyle::from_id(&category.value))
            .filter(|playstyle| state.enabled_playstyles.contains(playstyle))
            .collect();
        if plays.is_empty() {
            return None;
        }
        let play = plays[state.rng.below(Stream::Effects, plays.len() as u64) as usize];

        let candidates: Vec<&str> = self
            .catalog
            .cards
            .values()
            .filter(|card| {
                card.card_type == CardType::Effect
                    && card.in_shop_pool
                    && card.enabled
                    && card_has_playstyle(card, play)
            })
            .map(|card| card.id.as_str())
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let card_id =
            candidates[state.rng.below(Stream::Effects, candidates.len() as u64) as usize];

        let hand_slots = self.catalog.config.hand_slots;
        let player = &mut state.players[usize::from(seat)];
        if player.hand.len() >= hand_slots {
            return Some(GameEvent::CardBurned {
                seat,
                card_id: card_id.to_string(),
            });
        }
        let instance_id = state.next_instance_id;
        state.next_instance_id = instance_id.saturating_add(1);
        player.hand.push(HandCard::effect(instance_id, card_id));
        None
    }
}
