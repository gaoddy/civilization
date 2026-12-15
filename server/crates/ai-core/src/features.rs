//! 候选动作特征：per-candidate 打分的输入，训练与推理共用。
//!
//! 候选由调用方从 `legal_actions` 逐条构造，只把合法动作送进模型；
//! 特征的实体、目标与技能都用 [`CardIndex`] 的整数编号表示，模型负责查表嵌入。

use std::collections::BTreeSet;

use rule_engine::effects::{TargetRef, Zone};
use rule_engine::engine::Engine;
use rule_engine::state::{GameState, HandCard, InstanceId, MinionInstance, PendingChoice, Seat};

use crate::action::Action;
use crate::catalog::CardIndex;
use crate::value::CardFacts;

/// 数值特征长度：16 位类别 one-hot + 8 位原特征 + 18 位效果摘要。
pub const ACTION_FEATURE_DIM: usize = 42;
/// 动作类别 one-hot 占用的前 16 位。
pub const ACTION_KIND_SLOTS: usize = 16;
/// 位置特征：`position / BOARD_POSITION_DIVISOR`。
pub const FEATURE_POSITION: usize = ACTION_KIND_SLOTS;
/// 发现/进化选项特征：`choice / (候选数 - 1)`。
pub const FEATURE_CHOICE: usize = ACTION_KIND_SLOTS + 1;
/// 位置特征的分母：最大合法插入下标。
///
/// 棋盘默认 7 槽位（`GameConfig::board_slots`），打牌与站位的合法下标是 `0..槽位`，
/// 因此最大值为 6；测试 `position_and_choice_features_reach_one_at_the_last_legal_value`
/// 钉住「最大合法下标归一化为 1.0」。
pub const BOARD_POSITION_DIVISOR: f32 = 6.0;
/// 是否有目标。
pub const FEATURE_HAS_TARGET: usize = ACTION_KIND_SLOTS + 2;
/// 目标攻击力 `/ 50`。
pub const FEATURE_TARGET_ATTACK: usize = ACTION_KIND_SLOTS + 3;
/// 目标生命 `/ 50`。
pub const FEATURE_TARGET_HEALTH: usize = ACTION_KIND_SLOTS + 4;
/// 实体攻击力 `/ 50`。
pub const FEATURE_ENTITY_ATTACK: usize = ACTION_KIND_SLOTS + 5;
/// 实体生命 `/ 50`。
pub const FEATURE_ENTITY_HEALTH: usize = ACTION_KIND_SLOTS + 6;
/// 实体是否金色。
pub const FEATURE_ENTITY_GOLDEN: usize = ACTION_KIND_SLOTS + 7;

/// 效果摘要的起始位：此后的 18 位都描述「应用该动作后本座位状态的变化」。
///
/// 原特征只说「动作是什么」，效果摘要说「做完之后盘面变了多少」：价值头只给
/// 终止回报打分时，这些差值候选能让策略头看见一步的即时收益。
pub const FEATURE_EFFECT_BASE: usize = ACTION_KIND_SLOTS + 8;
/// 棋盘攻击力总和的变化。
pub const FEATURE_EFFECT_BOARD_ATTACK: usize = FEATURE_EFFECT_BASE;
/// 棋盘生命值总和的变化。
pub const FEATURE_EFFECT_BOARD_HEALTH: usize = FEATURE_EFFECT_BASE + 1;
/// 棋盘随从数的变化。
pub const FEATURE_EFFECT_BOARD_COUNT: usize = FEATURE_EFFECT_BASE + 2;
/// 手牌数的变化。
pub const FEATURE_EFFECT_HAND: usize = FEATURE_EFFECT_BASE + 3;
/// 商店在售槽位数的变化。
pub const FEATURE_EFFECT_SHOP: usize = FEATURE_EFFECT_BASE + 4;
/// 金币的变化。
pub const FEATURE_EFFECT_GOLD: usize = FEATURE_EFFECT_BASE + 5;
/// 冻结槽位数的变化。
pub const FEATURE_EFFECT_FROZEN: usize = FEATURE_EFFECT_BASE + 6;
/// 棋盘金色随从数的变化。
pub const FEATURE_EFFECT_GOLDEN: usize = FEATURE_EFFECT_BASE + 7;
/// 棋盘随从已获关键词层数的变化。
pub const FEATURE_EFFECT_GRANTED: usize = FEATURE_EFFECT_BASE + 8;
/// 棋盘族群种数的变化。
pub const FEATURE_EFFECT_BREEDS: usize = FEATURE_EFFECT_BASE + 9;
/// 英雄技能本回合已用次数的变化。
pub const FEATURE_EFFECT_HERO_USES: usize = FEATURE_EFFECT_BASE + 10;
/// 随从主动技能本回合已用次数的变化。
pub const FEATURE_EFFECT_MINION_USES: usize = FEATURE_EFFECT_BASE + 11;
/// 时代序号的变化。
pub const FEATURE_EFFECT_ERA: usize = FEATURE_EFFECT_BASE + 12;
/// 本座位待选数量的变化。
pub const FEATURE_EFFECT_PENDING: usize = FEATURE_EFFECT_BASE + 13;
/// 本回合是否已结束招募。
pub const FEATURE_EFFECT_RECRUIT_DONE: usize = FEATURE_EFFECT_BASE + 14;
/// 生命值的变化。
pub const FEATURE_EFFECT_HP: usize = FEATURE_EFFECT_BASE + 15;
/// 棋盘价值总和的变化（按卡牌价值折算）。
pub const FEATURE_EFFECT_BOARD_VALUE: usize = FEATURE_EFFECT_BASE + 16;
/// 手牌价值总和的变化。
pub const FEATURE_EFFECT_HAND_VALUE: usize = FEATURE_EFFECT_BASE + 17;

/// 效果摘要各分量的归一化分母；差值除以分母后夹到 `[-1, 1]`。
pub const BOARD_STAT_DIVISOR: f32 = 50.0;
pub const BOARD_COUNT_DIVISOR: f32 = 7.0;
pub const HAND_COUNT_DIVISOR: f32 = 10.0;
pub const SHOP_COUNT_DIVISOR: f32 = 7.0;
pub const GOLD_DIVISOR: f32 = 10.0;
pub const FROZEN_COUNT_DIVISOR: f32 = 7.0;
pub const GOLDEN_COUNT_DIVISOR: f32 = 7.0;
pub const GRANTED_COUNT_DIVISOR: f32 = 10.0;
pub const BREED_COUNT_DIVISOR: f32 = 5.0;
pub const USES_DIVISOR: f32 = 15.0;
pub const ERA_DIVISOR: f32 = 6.0;
pub const PENDING_COUNT_DIVISOR: f32 = 8.0;
pub const HP_DIVISOR: f32 = 100.0;

/// 这批候选是否整批都是选英雄。
///
/// 选英雄是独立头（设计 D2）：整批都是 `PickHero` 时，训练与推理都必须走
/// `hero_head.*` 的参数，其余情况走通用候选头。
pub fn is_hero_choice_batch(features: &[ActionFeatures]) -> bool {
    !features.is_empty()
        && features
            .iter()
            .all(|feature| feature.kind == Action::PICK_HERO_KIND)
}

/// 一条候选动作的特征。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActionFeatures {
    /// 动作类别；取值见 [`Action::kind_index`]。
    pub kind: u8,
    /// 实体卡索引；无实体为 `-1`。
    pub card: i32,
    /// 目标卡索引；无目标为 `-1`。
    pub target_card: i32,
    /// 技能索引；无技能为 `-1`。
    pub skill: i32,
    /// 英雄索引（选英雄或本人当前英雄）；未知为 `-1`。
    pub hero: i32,
    /// 数值特征，布局见本模块常量。
    pub values: [f32; ACTION_FEATURE_DIM],
}

impl ActionFeatures {
    /// 只按动作本身构造特征；实体、目标与技能需要状态才能解析，留空。
    pub fn of(action: &Action) -> Self {
        let mut features = Self {
            kind: action.kind_index(),
            card: -1,
            target_card: -1,
            skill: -1,
            hero: -1,
            values: [0.0; ACTION_FEATURE_DIM],
        };
        features.values[usize::from(action.kind_index())] = 1.0;
        match action {
            Action::PlayCard {
                position: Some(position),
                ..
            } => {
                features.values[FEATURE_POSITION] = f32::from(*position) / BOARD_POSITION_DIVISOR;
            }
            Action::Rearrange { to, .. } => {
                features.values[FEATURE_POSITION] = f32::from(*to) / BOARD_POSITION_DIVISOR;
            }
            // 发现/进化的候选数由待选决定（发现 3 个、进化 4 个），分母要按实际
            // 候选数算，只能在拿到状态的 `from_action` 里填。
            _ => {}
        }
        features
    }

    /// 结合状态解析实体、目标与技能编号，并模拟应用后写出效果摘要。
    ///
    /// 效果摘要需要一份克隆的状态：每个候选多一次 `GameState` 克隆与一次结算。
    /// 训练与评测里这是主要开销，只在候选特征上花，不进入引擎热路径。
    pub fn from_action(
        action: &Action,
        state: &GameState,
        seat: Seat,
        index: &CardIndex,
        engine: &Engine,
        facts: &CardFacts,
    ) -> Self {
        let mut features = Self::of(action);
        match action {
            Action::Buy { slot } => {
                if let Some(shop_slot) = shop_slot(state, seat, *slot) {
                    features.card = index.card(&shop_slot.card_id);
                }
            }
            Action::Sell { minion } => {
                if let Some(minion) = board_minion(state, seat, *minion) {
                    features.card = index.card(&minion.card_id);
                    fill_entity(&mut features, Some(minion));
                }
            }
            Action::PlayCard { hand, target, .. } => {
                if let Some(hand_card) = hand_card(state, seat, *hand) {
                    features.card = index.card(hand_card.card_id());
                    fill_entity(&mut features, hand_card.minion());
                }
                if let Some(target) = target {
                    fill_target(&mut features, state, seat, *target, index);
                }
            }
            Action::Rearrange { from, .. } => {
                if let Some(minion) = board_at(state, seat, *from) {
                    features.card = index.card(&minion.card_id);
                    fill_entity(&mut features, Some(minion));
                }
            }
            Action::Freeze { slot: Some(slot) } | Action::Unfreeze { slot: Some(slot) } => {
                if let Some(shop_slot) = shop_slot(state, seat, *slot) {
                    features.card = index.card(&shop_slot.card_id);
                }
            }
            Action::HeroPower { skill, target } => {
                features.skill = index.skill(skill);
                if let Some(target) = target {
                    fill_target(&mut features, state, seat, *target, index);
                }
            }
            Action::MinionAbility {
                minion,
                skill,
                target,
            } => {
                features.skill = index.skill(skill);
                if let Some(minion) = board_minion(state, seat, *minion) {
                    features.card = index.card(&minion.card_id);
                    fill_entity(&mut features, Some(minion));
                }
                if let Some(target) = target {
                    fill_target(&mut features, state, seat, *target, index);
                }
            }
            Action::ChooseTarget { target } => {
                fill_target(&mut features, state, seat, *target, index);
            }
            Action::PickHero { hero } => {
                features.hero = index.hero(hero);
                features.card = -1;
            }
            Action::ChooseDiscover { choice } => {
                if let Some(candidate) = discover_candidates(state, seat) {
                    if let Some(card_id) = candidate.get(usize::from(*choice)) {
                        features.card = index.card(card_id);
                    }
                    let divisor = candidate.len().saturating_sub(1).max(1) as f32;
                    features.values[FEATURE_CHOICE] = f32::from(*choice) / divisor;
                }
            }
            Action::Freeze { slot: None } | Action::Unfreeze { slot: None } => {}
            Action::Reroll | Action::Upgrade | Action::End | Action::AbandonTarget => {}
        }
        fill_effects(&mut features, action, state, seat, engine, facts);
        features
    }
}

/// 本座位在某状态下的效果摘要原始值；差值才是特征。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct EffectStats {
    board_attack: i32,
    board_health: i32,
    board: i32,
    hand: i32,
    shop: i32,
    gold: i32,
    frozen: i32,
    golden: i32,
    granted: i32,
    breeds: i32,
    hero_uses: i32,
    minion_uses: i32,
    era: i32,
    pending: i32,
    recruit_done: i32,
    hp: i32,
}

/// 模拟应用一条动作，把本座位的状态差值写进效果摘要。
///
/// 结束回合与选英雄不产生摘要：前者没有可比较的后状态，后者发生在招募之外。
fn fill_effects(
    features: &mut ActionFeatures,
    action: &Action,
    state: &GameState,
    seat: Seat,
    engine: &Engine,
    facts: &CardFacts,
) {
    if matches!(
        action,
        Action::End | Action::PickHero { .. } | Action::AbandonTarget
    ) {
        return;
    }
    let Some(intent) = action.to_intent() else {
        return;
    };
    let Some(before) = effect_stats(state, seat) else {
        return;
    };
    let mut next = state.clone();
    if engine.apply(&mut next, seat, intent).is_err() {
        return;
    }
    let Some(after) = effect_stats(&next, seat) else {
        return;
    };
    write_effects(features, &before, &after);
    let board_delta = board_value_sum(&next, seat, facts) - board_value_sum(state, seat, facts);
    features.values[FEATURE_EFFECT_BOARD_VALUE] = board_delta.clamp(-1.0, 1.0);
    let hand_delta = hand_value_sum(&next, seat, facts) - hand_value_sum(state, seat, facts);
    features.values[FEATURE_EFFECT_HAND_VALUE] = hand_delta.clamp(-1.0, 1.0);
}

fn board_value_sum(state: &GameState, seat: Seat, facts: &CardFacts) -> f32 {
    state
        .players
        .get(usize::from(seat))
        .map(|player| {
            player
                .board
                .iter()
                .map(|minion| facts.value(&minion.card_id))
                .sum()
        })
        .unwrap_or(0.0)
}

fn hand_value_sum(state: &GameState, seat: Seat, facts: &CardFacts) -> f32 {
    state
        .players
        .get(usize::from(seat))
        .map(|player| {
            player
                .hand
                .iter()
                .map(|card| facts.value(card.card_id()))
                .sum()
        })
        .unwrap_or(0.0)
}

fn effect_stats(state: &GameState, seat: Seat) -> Option<EffectStats> {
    let player = state.players.get(usize::from(seat))?;
    let mut stats = EffectStats {
        board: player.board.len() as i32,
        hand: player.hand.len() as i32,
        shop: player.shop.iter().filter(|slot| slot.is_some()).count() as i32,
        gold: i32::from(player.gold),
        frozen: player
            .shop
            .iter()
            .filter(|slot| slot.as_ref().is_some_and(|slot| slot.frozen))
            .count() as i32,
        hero_uses: player.hero_uses.values().map(|uses| i32::from(*uses)).sum(),
        minion_uses: player
            .minion_uses
            .values()
            .map(|uses| i32::from(*uses))
            .sum(),
        era: player.era as i32,
        recruit_done: i32::from(player.recruit_done),
        hp: player.hp,
        ..EffectStats::default()
    };
    let mut breeds = BTreeSet::new();
    for minion in &player.board {
        stats.board_attack += minion.attack();
        stats.board_health += minion.health();
        if minion.golden {
            stats.golden += 1;
        }
        stats.granted += minion.granted.len() as i32;
        if minion.breed >= 0 {
            breeds.insert(minion.breed);
        }
    }
    stats.breeds = breeds.len() as i32;
    stats.pending = state
        .pending
        .iter()
        .filter(|pending| pending_seat(pending) == Some(seat))
        .count() as i32;
    Some(stats)
}

fn write_effects(features: &mut ActionFeatures, before: &EffectStats, after: &EffectStats) {
    let mut put = |slot: usize, delta: i32, divisor: f32| {
        features.values[slot] = (delta as f32 / divisor).clamp(-1.0, 1.0);
    };
    put(
        FEATURE_EFFECT_BOARD_ATTACK,
        after.board_attack - before.board_attack,
        BOARD_STAT_DIVISOR,
    );
    put(
        FEATURE_EFFECT_BOARD_HEALTH,
        after.board_health - before.board_health,
        BOARD_STAT_DIVISOR,
    );
    put(
        FEATURE_EFFECT_BOARD_COUNT,
        after.board - before.board,
        BOARD_COUNT_DIVISOR,
    );
    put(
        FEATURE_EFFECT_HAND,
        after.hand - before.hand,
        HAND_COUNT_DIVISOR,
    );
    put(
        FEATURE_EFFECT_SHOP,
        after.shop - before.shop,
        SHOP_COUNT_DIVISOR,
    );
    put(FEATURE_EFFECT_GOLD, after.gold - before.gold, GOLD_DIVISOR);
    put(
        FEATURE_EFFECT_FROZEN,
        after.frozen - before.frozen,
        FROZEN_COUNT_DIVISOR,
    );
    put(
        FEATURE_EFFECT_GOLDEN,
        after.golden - before.golden,
        GOLDEN_COUNT_DIVISOR,
    );
    put(
        FEATURE_EFFECT_GRANTED,
        after.granted - before.granted,
        GRANTED_COUNT_DIVISOR,
    );
    put(
        FEATURE_EFFECT_BREEDS,
        after.breeds - before.breeds,
        BREED_COUNT_DIVISOR,
    );
    put(
        FEATURE_EFFECT_HERO_USES,
        after.hero_uses - before.hero_uses,
        USES_DIVISOR,
    );
    put(
        FEATURE_EFFECT_MINION_USES,
        after.minion_uses - before.minion_uses,
        USES_DIVISOR,
    );
    put(FEATURE_EFFECT_ERA, after.era - before.era, ERA_DIVISOR);
    put(
        FEATURE_EFFECT_PENDING,
        after.pending - before.pending,
        PENDING_COUNT_DIVISOR,
    );
    put(
        FEATURE_EFFECT_RECRUIT_DONE,
        after.recruit_done - before.recruit_done,
        1.0,
    );
    put(FEATURE_EFFECT_HP, after.hp - before.hp, HP_DIVISOR);
}

fn pending_seat(pending: &PendingChoice) -> Option<Seat> {
    match pending {
        PendingChoice::Discover { seat, .. }
        | PendingChoice::Evolve { seat, .. }
        | PendingChoice::Target { seat, .. }
        | PendingChoice::PairTarget { seat, .. } => Some(*seat),
    }
}

fn player(state: &GameState, seat: Seat) -> Option<&rule_engine::state::PlayerState> {
    state.players.get(usize::from(seat))
}

fn shop_slot(state: &GameState, seat: Seat, slot: u8) -> Option<&rule_engine::state::ShopSlot> {
    player(state, seat)?.shop.get(usize::from(slot))?.as_ref()
}

/// 本座位队首发现待选的第 `choice` 个候选卡 id。
///
/// 进化待选没有具体卡牌候选（选项是固定的进化类别），不提供卡索引。
/// 该座位当前发现/进化待选的候选表。
fn discover_candidates(state: &GameState, seat: Seat) -> Option<&[String]> {
    state.pending.iter().find_map(|pending| match pending {
        PendingChoice::Discover {
            seat: pending_seat,
            candidates,
            ..
        } if *pending_seat == seat => Some(candidates.as_slice()),
        _ => None,
    })
}

fn hand_card(state: &GameState, seat: Seat, hand: u8) -> Option<&HandCard> {
    player(state, seat)?.hand.get(usize::from(hand))
}

fn board_at(state: &GameState, seat: Seat, position: u8) -> Option<&MinionInstance> {
    player(state, seat)?.board.get(usize::from(position))
}

fn board_minion(state: &GameState, seat: Seat, id: InstanceId) -> Option<&MinionInstance> {
    player(state, seat)?
        .board
        .iter()
        .find(|minion| minion.instance_id == id)
}

fn fill_entity(features: &mut ActionFeatures, minion: Option<&MinionInstance>) {
    if let Some(minion) = minion {
        features.values[FEATURE_ENTITY_ATTACK] = minion.attack() as f32 / 50.0;
        features.values[FEATURE_ENTITY_HEALTH] = minion.health() as f32 / 50.0;
        features.values[FEATURE_ENTITY_GOLDEN] = if minion.golden { 1.0 } else { 0.0 };
    }
}

fn fill_target(
    features: &mut ActionFeatures,
    state: &GameState,
    seat: Seat,
    target: TargetRef,
    index: &CardIndex,
) {
    features.values[FEATURE_HAS_TARGET] = 1.0;
    match target.zone {
        Zone::Board => {
            if let Some(minion) = board_minion(state, seat, target.id) {
                features.target_card = index.card(&minion.card_id);
                features.values[FEATURE_TARGET_ATTACK] = minion.attack() as f32 / 50.0;
                features.values[FEATURE_TARGET_HEALTH] = minion.health() as f32 / 50.0;
            }
        }
        Zone::Hand => {
            if let Some(hand_card) = player(state, seat).and_then(|player| {
                player
                    .hand
                    .iter()
                    .find(|card| card.instance_id() == target.id)
            }) {
                features.target_card = index.card(hand_card.card_id());
            }
        }
        Zone::Shop => {
            if let Some(shop_slot) = player(state, seat).and_then(|player| {
                player
                    .shop
                    .iter()
                    .flatten()
                    .find(|slot| slot.instance_id == target.id)
            }) {
                features.target_card = index.card(&shop_slot.card_id);
            }
        }
    }
}
