//! 合法动作枚举：训练掩码与服务端兜底的唯一口径。
//!
//! 只枚举**会改变状态**的动作：冻结已经冻结的槽位是空操作，虽然意图层会接受，
//! 但不进候选；解冻则整体不进候选——它与冻结是一对无成本、可逆的动作，留在候选里
//! 策略会在两个状态之间来回切换，一个回合全用在打转上。同理，有目标可选时「放弃
//! 目标」也不进候选：它和不带目标的出牌是另一对可逆动作。
//!
//! 只读：不修改状态、不消耗随机流。返回顺序固定，一次枚举内的下标就是训练侧的
//! 动作编号；服务端与训练端都从同一函数重建，避免两套编号漂移。
//!
//! 阶段门控与 [`crate::view::view`] 一致：不在招募阶段、已出局或已结束招募时为空。
//! 有待选时只返回待选相关动作——目标待选给 `ChooseTarget`（没有候选时退化为
//! `AbandonTarget`），发现/进化待选给 `ChooseDiscover`。

use crate::effects::{EVOLVE_CHOICES, EffectCtx, TargetRef, Trigger, Zone};
use crate::engine::Engine;
use crate::intent::Intent;
use crate::recruit::{
    check_buy, check_choose_discover, check_end_recruit, check_hero_power, check_minion_ability,
    check_play_card, check_reroll, check_sell, check_upgrade, frozen_differs,
};
use crate::state::{GameState, HandCard, InstanceId, PendingChoice, Phase, Seat};
use crate::view::{hand_card_targets, hero_power_targets, minion_ability_targets};

/// 枚举指定座位当前全部合法动作，顺序固定。
pub fn legal_actions(engine: &Engine, state: &GameState, seat: Seat) -> Vec<Intent> {
    let Some(player) = state.players.get(usize::from(seat)) else {
        return Vec::new();
    };
    if state.phase != Phase::Recruit || player.eliminated || player.recruit_done {
        return Vec::new();
    }

    if let Some(pending) = pending_for(state, seat) {
        return match pending {
            PendingChoice::Target {
                source, hand_card, ..
            } => {
                let mut actions: Vec<Intent> =
                    pending_target_candidates(engine, state, seat, *source, hand_card)
                        .into_iter()
                        .map(|target| Intent::ChooseTarget { target })
                        .collect();
                // 放弃目标只是客户端「点错了」的撤销。留在 AI 候选里会和「不带目标出牌」
                // 组成零成本的往返（出牌 → 放弃 → 出牌 ……），策略能在一个回合里无限
                // 重复；只有在没有任何目标可选时，它才是离开待选的唯一出路。
                if actions.is_empty() {
                    actions.push(Intent::AbandonTarget);
                }
                actions
            }
            PendingChoice::PairTarget {
                hand_card, first, ..
            } => {
                let ctx = EffectCtx {
                    seat,
                    source: None,
                    target: None,
                    event_target: None,
                    secondary_target: None,
                    golden: false,
                    level_override: hand_card.reward_level(),
                };
                let mut candidates = engine.target_candidates(
                    state,
                    &engine.effects_of_hand(hand_card, Trigger::OnPlayEffect),
                    &ctx,
                    false,
                    false,
                );
                candidates.retain(|target| target.zone == Zone::Board && target.id != *first);
                let mut actions: Vec<Intent> = candidates
                    .into_iter()
                    .map(|target| Intent::ChooseTarget { target })
                    .collect();
                if actions.is_empty() {
                    actions.push(Intent::AbandonTarget);
                }
                actions
            }
            PendingChoice::Discover { candidates, .. } => (0..candidates.len())
                .filter_map(|choice| choose_discover_intent(engine, state, seat, choice))
                .collect(),
            PendingChoice::Evolve { .. } => (0..EVOLVE_CHOICES.len())
                .filter_map(|choice| choose_discover_intent(engine, state, seat, choice))
                .collect(),
        };
    }

    let mut actions = Vec::new();

    // 买：商店槽位升序。
    for slot in 0..player.shop.len() {
        let slot = u8::try_from(slot).unwrap_or(u8::MAX);
        if check_buy(engine, state, seat, slot).is_ok() {
            actions.push(Intent::BuyMinion { slot });
        }
    }

    // 卖：棋盘升序。
    for minion in &player.board {
        if check_sell(state, seat, minion.instance_id).is_ok() {
            actions.push(Intent::SellMinion {
                minion: minion.instance_id,
            });
        }
    }

    if check_reroll(state, seat).is_ok() {
        actions.push(Intent::RerollShop);
    }
    if check_upgrade(engine, state, seat).is_ok() {
        actions.push(Intent::UpgradeEra);
    }

    // 打牌：手牌升序。随从牌给全部插入点（None 追加 + 0..len，避免重复）；
    // 效果牌按目标候选展开，需要目标却没有候选时不可打出。
    for (index, hand_card) in player.hand.iter().enumerate() {
        let hand_index = u8::try_from(index).unwrap_or(u8::MAX);
        if check_play_card(engine, state, seat, hand_index).is_err() {
            continue;
        }
        if hand_card.minion().is_some() {
            actions.push(Intent::PlayCard {
                hand_index,
                position: None,
                target: None,
            });
            for position in 0..player.board.len() {
                actions.push(Intent::PlayCard {
                    hand_index,
                    position: Some(u8::try_from(position).unwrap_or(u8::MAX)),
                    target: None,
                });
            }
        } else {
            let (requires_target, target_candidates) =
                hand_card_targets(engine, state, seat, hand_card);
            if requires_target {
                if target_candidates.is_empty() {
                    continue;
                }
                for target in target_candidates {
                    actions.push(Intent::PlayCard {
                        hand_index,
                        position: None,
                        target: Some(target),
                    });
                }
            } else {
                actions.push(Intent::PlayCard {
                    hand_index,
                    position: None,
                    target: None,
                });
            }
        }
    }

    // 站位：from 升序、to 升序；原地不动是空操作，不枚举。
    for from in 0..player.board.len() {
        for to in 0..player.board.len() {
            if from == to {
                continue;
            }
            actions.push(Intent::RearrangeBoard {
                from: u8::try_from(from).unwrap_or(u8::MAX),
                to: u8::try_from(to).unwrap_or(u8::MAX),
            });
        }
    }

    // 冻结与解冻：先全部槽位，再逐槽位。
    //
    // 只枚举会改变冻结状态的动作：已经冻结的槽位不再冻结、没有冻结槽位时不解冻。
    // 这类空操作不改变状态，留在候选里策略就会在一回合内无限重复它。
    if frozen_differs(state, seat, None, true) {
        actions.push(Intent::FreezeShop { slot: None });
    }
    for slot in 0..player.shop.len() {
        let slot = u8::try_from(slot).unwrap_or(u8::MAX);
        if frozen_differs(state, seat, Some(slot), true) {
            actions.push(Intent::FreezeShop { slot: Some(slot) });
        }
    }
    // 解冻不进候选：冻结与解冻是无成本、可逆的一对动作，留在候选里策略会在两个
    // 状态之间来回切换（贪心解码下表现为整回合都在冻结/解冻）。解冻只是客户端的
    // 撤销误点，AI 要冻结子集直接逐槽冻结即可；意图层仍然接受解冻。

    // 英雄技能：按英雄卡的技能顺序。
    if let Some(hero_id) = player.hero.as_deref()
        && let Some(hero) = engine.catalog.heroes.get(hero_id)
    {
        for skill_ref in &hero.skills {
            let skill = engine.catalog.skill(*skill_ref);
            // 被动技能没有费用，不能主动使用。
            if skill.cost.is_none() {
                continue;
            }
            let skill_id = skill.id.as_str();
            if check_hero_power(engine, state, seat, skill_id).is_err() {
                continue;
            }
            let (requires_target, target_candidates) =
                hero_power_targets(engine, state, seat, skill_id);
            if requires_target {
                if target_candidates.is_empty() {
                    continue;
                }
                for target in target_candidates {
                    actions.push(Intent::UseHeroPower {
                        skill_id: skill_id.to_string(),
                        target: Some(target),
                    });
                }
            } else {
                actions.push(Intent::UseHeroPower {
                    skill_id: skill_id.to_string(),
                    target: None,
                });
            }
        }
    }

    // 随从技能：随从升序、技能顺序。
    for minion in &player.board {
        let Some(card) = engine.catalog.cards.get(&minion.card_id) else {
            continue;
        };
        for skill_ref in &card.skills {
            let skill = engine.catalog.skill(*skill_ref);
            if skill.cost.is_none() {
                continue;
            }
            let skill_id = skill.id.as_str();
            if check_minion_ability(engine, state, seat, minion.instance_id, skill_id).is_err() {
                continue;
            }
            let (requires_target, target_candidates) =
                minion_ability_targets(engine, state, seat, minion, skill_id);
            if requires_target {
                if target_candidates.is_empty() {
                    continue;
                }
                for target in target_candidates {
                    actions.push(Intent::UseMinionAbility {
                        minion: minion.instance_id,
                        skill_id: skill_id.to_string(),
                        target: Some(target),
                    });
                }
            } else {
                actions.push(Intent::UseMinionAbility {
                    minion: minion.instance_id,
                    skill_id: skill_id.to_string(),
                    target: None,
                });
            }
        }
    }

    if check_end_recruit(state, seat).is_ok() {
        actions.push(Intent::EndRecruit);
    }

    actions
}

/// 该座位在队列中最靠前的待选。
fn pending_for(state: &GameState, seat: Seat) -> Option<&PendingChoice> {
    state.pending.iter().find(|pending| match pending {
        PendingChoice::Discover {
            seat: pending_seat, ..
        }
        | PendingChoice::Evolve {
            seat: pending_seat, ..
        }
        | PendingChoice::Target {
            seat: pending_seat, ..
        }
        | PendingChoice::PairTarget {
            seat: pending_seat, ..
        } => *pending_seat == seat,
    })
}

/// 发现/进化的单个选项；预检拒绝时返回 `None`（典型是手牌已满，选了也放不进去）。
fn choose_discover_intent(
    engine: &Engine,
    state: &GameState,
    seat: Seat,
    choice: usize,
) -> Option<Intent> {
    let choice = u8::try_from(choice).ok()?;
    check_choose_discover(engine, state, seat, choice)
        .ok()
        .map(|()| Intent::ChooseDiscover { choice })
}

/// 目标待选的合法候选，与 `choose_target` 的结算预检同源。
fn pending_target_candidates(
    engine: &Engine,
    state: &GameState,
    seat: Seat,
    source: InstanceId,
    hand_card: &HandCard,
) -> Vec<TargetRef> {
    let ctx = EffectCtx {
        seat,
        source: Some(source),
        target: None,
        event_target: None,
        secondary_target: None,
        golden: hand_card.golden(),
        level_override: None,
    };
    engine.target_candidates(
        state,
        &engine.effects_of(hand_card.card_id(), Trigger::OnPlay),
        &ctx,
        false,
        false,
    )
}
