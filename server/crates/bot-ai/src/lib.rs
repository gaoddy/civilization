//! 确定性 AI：只读取 `GameState` 与 `Engine`（卡牌目录、只读目标候选校验），按固定优先级给出下一条意图。
//!
//! 所有比较都使用稳定键：商店槽位下标、实例编号、目录顺序（`BTreeMap` 的卡牌 id 顺序）。
//! 输出只依赖输入状态，不读时钟与环境变量，不使用浮点。

use std::collections::BTreeMap;

use ai_core::{Action, History};
use rule_engine::combat::{effective_attack, effective_health};
use rule_engine::data::{Card, CardType, Catalog, CategoryKind, Playstyle, Skill};
use rule_engine::effects::{
    Duration, Effect, EffectCtx, Op, Params, Pick, Selector, Side, TargetRef, Trigger, Zone,
};
use rule_engine::engine::Engine;
use rule_engine::intent::{Intent, Reject, RejectCode};
use rule_engine::state::{GameState, MinionInstance, PendingChoice, Phase, PlayerState, Seat};

mod candidates;
pub mod neural;
pub mod search;

/// AI 决策的单局上下文；启发式不需要，默认忽略。
pub struct DecisionContext<'a> {
    /// 本人座位亲眼见过的对手棋盘，槽位按对手座位索引。
    pub history: &'a History,
    /// 本回合站位防护状态；`None` 表示不做站位过滤（保持旧口径）。
    /// 由驱动循环（房间服务 / 评测）按座位维护，动作成功执行后更新。
    pub rearrange: Option<&'a ai_core::rearrange::RearrangeGuard>,
}

/// 策略抽象：房间服务按同一接口切换启发式与神经策略。
pub trait Policy {
    /// 给出该座位下一条意图；无法决策时返回 `None`，由调用方回退启发式。
    fn plan(
        &self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        blocked: &[Intent],
    ) -> Option<Intent>;

    /// 带单局上下文的决策；默认忽略上下文，只有神经策略读取。
    fn plan_with_context(
        &self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        blocked: &[Intent],
        _context: &DecisionContext<'_>,
    ) -> Option<Intent> {
        self.plan(state, seat, engine, blocked)
    }

    /// 选英雄阶段：从本人候选里挑一个；`None` 表示不参与，调用方沿用候选顺序。
    ///
    /// 默认不参与：启发式策略在离线评测里同样回落到第一个候选，两边口径一致。
    fn pick_hero(
        &self,
        _state: &GameState,
        _seat: Seat,
        _engine: &Engine,
        _candidates: &[String],
    ) -> Option<String> {
        None
    }
}

/// 现有启发式策略的 trait 包装。
pub struct HeuristicPolicy;

impl Policy for HeuristicPolicy {
    fn plan(
        &self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        blocked: &[Intent],
    ) -> Option<Intent> {
        crate::plan(state, seat, engine, blocked)
    }
}

/// 手动刷新商店的固定金币价格（与引擎 `recruit::REROLL_COST` 一致）。
const REROLL_PRICE: u8 = rule_engine::recruit::REROLL_COST;

/// 单座位在单个回合内最多重规划次数：防止引擎给出与 AI 计划不一致的拒绝后原地打转。
pub const MAX_REPLANS_PER_SEAT_TURN: usize = 64;

/// 选择下一条意图；座位已出局时返回 `None`。
///
/// 优先级：待选 → 英雄技能 → 打出手牌随从（腾出手牌空位） → 购买 → 升时代 → 刷新 → `EndRecruit`。
/// 英雄技能在可支付且次数未用尽时使用，任何待选先消费；买入一律入手牌，
/// 因此先把手牌里的随从打上棋盘，避免手牌积压后买不了牌。
/// 1. 消费待选（发现 / 进化），否则无法结束招募；
/// 2. 英雄技能：可支付、本回合次数未用尽且有可收益目标时使用（见 [`hero_power_use`]）；
/// 3. 填满棋盘：手牌有随从且棋盘有空位时打出；棋盘与手牌都满时卖出本回合最弱的随从，
///    腾出棋盘空位让手牌能继续打出；
/// 4. 购买：买得起的最贵卡（金币 → 卡牌等级 → 槽位下标小的优先），手牌满则不买；
/// 5. 升时代：金币够付当前时代的 `era_costs` 时升级；
/// 6. 刷新：商店没有买得起的随从时刷新一次（每回合最多触发一次：刷新后商店仍买不起时，
///    剩余金币已不足以再付一次刷新费，AI 转向升时代或结束）；
/// 7. 打出效果牌：手牌中的效果牌先试无目标，被拒后改试己方最左随从。效果牌不花金币，
///    放在会花钱的动作之后，避免「无合法目标」的牌在每次购买成功后被反复重试；
/// 8. `EndRecruit`。
pub fn choose(state: &GameState, seat: Seat, engine: &Engine) -> Option<Intent> {
    plan(state, seat, engine, &[])
}

/// 与 [`choose`] 相同的优先级；`blocked` 中的意图被跳过（本轮曾被引擎拒绝、状态未变）。
///
/// 跳过只会改变选中哪一步，不会改变比较规则，因此结果仍是确定的。
pub fn plan(state: &GameState, seat: Seat, engine: &Engine, blocked: &[Intent]) -> Option<Intent> {
    let player = state.players.get(usize::from(seat))?;
    if player.eliminated {
        return None;
    }
    // 英雄阶段：turn=0 且没有英雄时，启发式不参与选英雄，提前返回。
    if state.turn == 0 && player.hero.is_none() {
        return None;
    }
    let catalog = &engine.catalog;

    // 判断是否优先升级：盘面弱且金币足够升级后还剩余
    let should_prioritize_upgrade = should_upgrade_before_buy(player, catalog, state.turn);

    // 判断是否卖弱牌换金升级：盘面有弱随从且卖后金币够升级
    let should_sell_for_upgrade = should_sell_minion_for_upgrade(player, catalog, state.turn);

    // 判断是否卖低星换高星：满盘 + 手里有更高星随从
    let should_sell_for_better = should_sell_for_upgrade_minion(player, catalog);

    // 判断是否流派转型：主导流派过半、盘面已满且有同流派替补
    let should_sell_off_style = should_sell_off_playstyle(player, catalog);

    let candidates = if should_sell_for_upgrade {
        // 卖弱牌攒钱升级路径
        [
            choose_pending(state, player, catalog, blocked),
            choose_hero_power(state, player, engine),
            choose_sell_weakest(player, catalog),
            can_upgrade(player, catalog, state.turn).then_some(Intent::UpgradeEra),
            choose_fill_board(player, catalog),
            choose_buy(player, catalog),
            choose_reroll(player, catalog),
            choose_play_effect(player, catalog, blocked),
        ]
    } else if should_sell_for_better {
        // 满盘换高星路径
        [
            choose_pending(state, player, catalog, blocked),
            choose_hero_power(state, player, engine),
            choose_sell_lowest_tier(player, catalog),
            choose_fill_board(player, catalog),
            choose_buy(player, catalog),
            can_upgrade(player, catalog, state.turn).then_some(Intent::UpgradeEra),
            choose_reroll(player, catalog),
            choose_play_effect(player, catalog, blocked),
        ]
    } else if should_sell_off_style {
        // 流派转型路径：卖非主流派系随从
        [
            choose_pending(state, player, catalog, blocked),
            choose_hero_power(state, player, engine),
            choose_sell_off_playstyle(player, catalog),
            choose_fill_board(player, catalog),
            choose_buy(player, catalog),
            can_upgrade(player, catalog, state.turn).then_some(Intent::UpgradeEra),
            choose_reroll(player, catalog),
            choose_play_effect(player, catalog, blocked),
        ]
    } else if should_prioritize_upgrade {
        // 优先升级路径
        [
            choose_pending(state, player, catalog, blocked),
            choose_hero_power(state, player, engine),
            can_upgrade(player, catalog, state.turn).then_some(Intent::UpgradeEra),
            choose_fill_board(player, catalog),
            choose_buy(player, catalog),
            choose_reroll(player, catalog),
            choose_play_effect(player, catalog, blocked),
            None, // 占位保持数组长度一致
        ]
    } else {
        // 原买牌优先路径
        [
            choose_pending(state, player, catalog, blocked),
            choose_hero_power(state, player, engine),
            choose_fill_board(player, catalog),
            choose_buy(player, catalog),
            can_upgrade(player, catalog, state.turn).then_some(Intent::UpgradeEra),
            choose_reroll(player, catalog),
            choose_play_effect(player, catalog, blocked),
            None, // 占位保持数组长度一致
        ]
    };

    for intent in candidates.into_iter().flatten() {
        if !blocked.contains(&intent) {
            return Some(intent);
        }
    }
    Some(Intent::EndRecruit)
}

/// 按启发式意图在候选动作里选一个；意图映射不进候选时加入 `blocked` 重新规划。
///
/// `plan` 是规划函数（[`plan`] 或 `ai_train` 里 `weak_greedy::choose` 这类同签名函数）。
/// 连续失败超过 [`MAX_REPLANS_PER_SEAT_TURN`] 次返回 `None`，调用方决定是否结束回合。
pub fn choose_on_candidates<F>(mut plan: F, candidates: &[Action]) -> Option<(usize, Intent)>
where
    F: FnMut(&[Intent]) -> Option<Intent>,
{
    let mut blocked: Vec<Intent> = Vec::new();
    for _ in 0..=MAX_REPLANS_PER_SEAT_TURN {
        let intent = plan(&blocked)?;
        if let Some(action) = Action::from_intent(&intent)
            && let Some(index) = candidates.iter().position(|candidate| *candidate == action)
        {
            return Some((index, intent));
        }
        blocked.push(intent);
    }
    None
}

/// 执行 AI 的一条意图；返回 `Ok(None)` 表示无可执行意图，`Err` 为拒绝（状态不变）。
pub fn play_step(
    engine: &mut Engine,
    state: &mut GameState,
    seat: Seat,
) -> Result<Option<Intent>, Reject> {
    let Some(intent) = choose(state, seat, engine) else {
        return Ok(None);
    };
    engine.apply(state, seat, intent.clone())?;
    Ok(Some(intent))
}

/// 购买价格：随从固定 3 金币，效果牌取 `cost`。
pub fn buy_cost(card: &Card) -> u8 {
    match card.card_type {
        CardType::Minion => 3,
        CardType::Effect => card.cost.unwrap_or(3),
    }
}

fn choose_pending(
    state: &GameState,
    player: &PlayerState,
    catalog: &Catalog,
    blocked: &[Intent],
) -> Option<Intent> {
    let pending = state
        .pending
        .iter()
        .find(|pending| pending_seat(pending) == player.seat)?;
    match pending {
        PendingChoice::Discover { candidates, .. } => Some(Intent::ChooseDiscover {
            choice: discover_choice(player, candidates, catalog),
        }),
        // 进化选项：0 = +2/+2，确定性取首项。
        PendingChoice::Evolve { .. } => Some(Intent::ChooseDiscover { choice: 0 }),
        // 目标待选：按「棋盘 → 手牌 → 商店」顺序取第一个未被拒过的目标。战吼的目标池
        // 可以按玩法、种族或区域收窄；若只提议棋盘最左随从，被拒后待选无法消费，
        // 其余招募意图又都会因待选存在被引擎拒绝（`InvalidStage`），整局模拟中断。
        PendingChoice::Target { .. } => own_targets(player)
            .into_iter()
            .map(|target| Intent::ChooseTarget { target })
            .find(|intent| !blocked.contains(intent)),
        // 成对目标只从本座位棋盘里选，并排除已经选定的第一个目标；
        // 没有第二个合法目标时放弃，避免待选一直占住意图队列。
        PendingChoice::PairTarget { first, .. } => own_targets(player)
            .into_iter()
            .filter(|target| target.zone == Zone::Board && target.id != *first)
            .map(|target| Intent::ChooseTarget { target })
            .find(|intent| !blocked.contains(intent))
            .or(Some(Intent::AbandonTarget)),
    }
}

/// 本座位三个区域的实例编号，按「棋盘 → 手牌 → 商店」排列。
fn own_targets(player: &PlayerState) -> Vec<TargetRef> {
    let mut targets: Vec<TargetRef> = player
        .board
        .iter()
        .map(|minion| TargetRef {
            zone: Zone::Board,
            id: minion.instance_id,
        })
        .collect();
    targets.extend(player.hand.iter().map(|card| TargetRef {
        zone: Zone::Hand,
        id: card.instance_id(),
    }));
    targets.extend(player.shop.iter().flatten().map(|slot| TargetRef {
        zone: Zone::Shop,
        id: slot.instance_id,
    }));
    targets
}

/// 发现选项：优先能凑成三连的候选（手牌 + 棋盘已有 2 张）；其次高价值单卡
/// （6级传说）优于低价值三连（1-2级）；再考虑流派匹配；最后按卡牌等级高者。
pub fn discover_choice(player: &PlayerState, candidates: &[String], catalog: &Catalog) -> u8 {
    let copies = |card_id: &str| {
        player
            .hand
            .iter()
            .filter(|card| card.card_id() == card_id)
            .count()
            + player
                .board
                .iter()
                .filter(|minion| minion.card_id == card_id)
                .count()
    };

    // 计算主导玩法
    let dominant = dominant_playstyle(player.board.iter().map(|m| m.card_id.as_str()), catalog);

    let key = |card_id: &str| {
        let card = catalog.cards.get(card_id);
        let level = card.map_or(0, |c| c.level);
        let count = copies(card_id);
        let can_triple = count >= 2;

        // 高价值传说单卡（6级）优于低价值三连（1-2级）
        let high_value_single = !can_triple && level >= 6;
        let low_value_triple = can_triple && level <= 2;

        // 流派匹配：符合主导玩法加分
        let matches_playstyle = if dominant == Playstyle::Neutral {
            false
        } else {
            card.is_some_and(|c| {
                c.categories.iter().any(|cat| {
                    cat.kind == CategoryKind::Play
                        && Playstyle::from_id(&cat.value) == Some(dominant)
                })
            })
        };

        // 优先级：高价值传说 > 能三连 > 流派匹配 > 等级
        (
            high_value_single,
            can_triple && !low_value_triple,
            matches_playstyle,
            level,
        )
    };

    let mut best: Option<(usize, &str)> = None;
    for (index, card_id) in candidates.iter().enumerate() {
        let better = match best {
            None => true,
            Some((_, best_id)) => key(card_id) > key(best_id),
        };
        if better {
            best = Some((index, card_id.as_str()));
        }
    }
    best.map_or(0, |(index, _)| u8::try_from(index).unwrap_or(0))
}

fn pending_seat(pending: &PendingChoice) -> Seat {
    match pending {
        PendingChoice::Discover { seat, .. }
        | PendingChoice::Evolve { seat, .. }
        | PendingChoice::Target { seat, .. }
        | PendingChoice::PairTarget { seat, .. } => *seat,
    }
}

fn choose_hero_power(state: &GameState, player: &PlayerState, engine: &Engine) -> Option<Intent> {
    let hero_id = player.hero.as_deref()?;
    let hero = engine.catalog.heroes.get(hero_id)?;
    for skill_id in &hero.skills {
        let skill = engine.catalog.skill(*skill_id);
        let Some(cost) = skill.cost else {
            continue;
        };
        let limit = skill.uses_per_turn.unwrap_or(1);
        let used = player.hero_uses.get(&skill.id).copied().unwrap_or(0);
        if used >= limit || player.gold < cost {
            continue;
        }

        // 延迟使用判断：buff型技能等盘面更大时收益更高
        if should_delay_hero_power(player, skill) {
            continue;
        }

        let Some(target) = hero_power_use(state, player, engine, skill) else {
            continue;
        };
        return Some(Intent::UseHeroPower {
            skill_id: skill.id.clone(),
            target,
        });
    }
    None
}

/// 判断是否应该延迟使用英雄技能。
///
/// buff型技能（成长、加攻血、授予关键词）在盘面小时收益低，等盘面更大时使用更好。
fn should_delay_hero_power(player: &PlayerState, skill: &Skill) -> bool {
    use rule_engine::effects::Op;

    let has_buff_effect = skill
        .effects
        .iter()
        .any(|effect| matches!(effect.op, Op::Growth | Op::ModifyStats | Op::GrantKeyword));

    if !has_buff_effect {
        return false; // 非buff技能不延迟
    }

    let board_size = player.board.len();
    let cost = skill.cost.unwrap_or(0);

    // 盘面为空 + 还有金币买牌 → 延迟使用 buff 技能，等买随从后再用
    if board_size == 0 && player.gold >= cost + 3 {
        return true;
    }

    false
}

/// 英雄技能的使用与目标；返回 `None` 表示本回合不应使用该技能（没有能收益的目标）。
///
/// 只检查技能的 `OnActivate` 效果：
///
/// - 不需要目标的效果（`friendly:all`、`self`、群聚等）直接使用；但选择器只在敌方或
///   空棋盘上生效时跳过，避免在招募期空放。
/// - 需要单一目标时，用引擎的 `target_candidates` 按选择器筛选与组合条件求出合法目标，
///   再按效果挑选：成长取成长层数最少者；永久关键词取尚未拥有该关键词者；其余取最强。
///
/// `duration=combat` 的授予不写入 `MinionInstance::granted`，不能作为「是否已拥有」的
/// 判据，但仍是有效目标来源。
fn hero_power_use(
    state: &GameState,
    player: &PlayerState,
    engine: &Engine,
    skill: &Skill,
) -> Option<Option<TargetRef>> {
    let effects: Vec<Effect> = skill
        .effects
        .iter()
        .filter(|effect| effect.trigger == Trigger::OnActivate)
        .cloned()
        .collect();
    if effects.is_empty() {
        return None;
    }
    if !effects.iter().any(effect_requires_target) {
        return effects
            .iter()
            .any(|effect| effect_has_benefit(state, player, effect))
            .then_some(None);
    }
    let ctx = EffectCtx {
        seat: player.seat,
        source: None,
        target: None,
        event_target: None,
        secondary_target: None,
        golden: false,
        level_override: None,
    };
    let candidates = engine.target_candidates(state, &effects, &ctx, false, true);
    if candidates.is_empty() {
        return None;
    }
    let effect = effects
        .iter()
        .find(|effect| effect_requires_target(effect))?;
    choose_hero_power_target(effect, &candidates, player, &engine.catalog).map(Some)
}

fn effect_requires_target(effect: &Effect) -> bool {
    matches!(
        effect.selector,
        Selector::Target { .. }
            | Selector::Side {
                pick: Pick::Single,
                ..
            }
    )
}

/// 不需要目标的效果是否有实际作用：发现与商店类效果总是有收益；光环类效果要求
/// 目标阵营在当前阶段有随从（招募期敌方为空）。
fn effect_has_benefit(state: &GameState, player: &PlayerState, effect: &Effect) -> bool {
    if effect.op == Op::Discover
        || matches!(
            effect.op,
            Op::RefreshShop | Op::AddShopSlot | Op::GainMinion
        )
    {
        return true;
    }
    match &effect.selector {
        Selector::SelfCard => false,
        Selector::Target { .. } => true,
        Selector::Side { side, .. } => match side {
            Side::Enemy => {
                state.phase != Phase::Recruit
                    && state.players.iter().any(|other| {
                        other.seat != player.seat && !other.eliminated && !other.board.is_empty()
                    })
            }
            Side::Friendly | Side::Both => !player.board.is_empty(),
        },
    }
}

fn choose_hero_power_target(
    effect: &Effect,
    candidates: &[TargetRef],
    player: &PlayerState,
    catalog: &Catalog,
) -> Option<TargetRef> {
    if effect.op == Op::Growth {
        return candidates
            .iter()
            .copied()
            .filter(|target| target.zone == Zone::Board)
            .filter_map(|target| {
                board_minion(player, target.id)
                    .map(|minion| (minion.stats.attack.growth, target.id, target))
            })
            .min_by_key(|(growth, id, _)| (*growth, *id))
            .map(|(_, _, target)| target)
            .or_else(|| candidates.first().copied());
    }
    if effect.op == Op::GrantKeyword
        && let Params::GrantKeyword(params) = &effect.params
        && params.duration == Some(Duration::Permanent)
    {
        return candidates
            .iter()
            .copied()
            .filter(|target| target.zone == Zone::Board)
            .filter(|target| {
                board_minion(player, target.id).is_some_and(|minion| {
                    !rule_engine::combat::keyword_set(catalog, minion)
                        .contains_name(&params.keyword.keyword)
                })
            })
            .min_by_key(|target| target.id);
    }
    candidates.iter().copied().max_by_key(|target| {
        (
            hero_power_target_strength(player, catalog, *target),
            std::cmp::Reverse(target.id),
        )
    })
}

fn board_minion(player: &PlayerState, id: u64) -> Option<&MinionInstance> {
    player.board.iter().find(|minion| minion.instance_id == id)
}

fn hero_power_target_strength(player: &PlayerState, catalog: &Catalog, target: TargetRef) -> i32 {
    match target.zone {
        Zone::Board => board_minion(player, target.id)
            .map(|minion| strength(catalog, minion))
            .unwrap_or(i32::MIN),
        Zone::Hand => player
            .hand
            .iter()
            .filter_map(|card| card.minion())
            .find(|minion| minion.instance_id == target.id)
            .map(|minion| strength(catalog, minion))
            .unwrap_or(i32::MIN),
        Zone::Shop => player
            .shop
            .iter()
            .flatten()
            .find(|slot| slot.instance_id == target.id)
            .and_then(|slot| catalog.cards.get(&slot.card_id))
            .map(|card| {
                card.attack
                    .unwrap_or(0)
                    .saturating_add(card.health.unwrap_or(0))
            })
            .unwrap_or(i32::MIN),
    }
}

/// 购买候选的排序键：价格 → 卡牌等级 → 槽位下标小者优先。
type CandidateKey = (u8, u8, std::cmp::Reverse<u8>);

/// 定向效果牌是否适合当前阵容：没有主导玩法时始终可买；有主导玩法时，
/// 任一条 `play:` 等于主导玩法才可买；没有 `play:` 的效果牌按可买处理
/// （加载期已拒绝，这里防御性兜底）。
fn effect_matches_playstyle(card: &Card, dominant: Playstyle) -> bool {
    if card.card_type != CardType::Effect || dominant == Playstyle::Neutral {
        return true;
    }
    let mut any = false;
    for category in &card.categories {
        if category.kind != CategoryKind::Play {
            continue;
        }
        any = true;
        if Playstyle::from_id(&category.value) == Some(dominant) {
            return true;
        }
    }
    !any
}

/// 商店中买得起且能放入手牌的候选里按降序键排列后的第一个槽位：
/// 金币 → 卡牌等级 → 槽位下标小的优先。买入一律入手牌，因此只看手牌是否有空位。
fn best_affordable(player: &PlayerState, catalog: &Catalog, gold: u8) -> Option<u8> {
    if player.hand.len() >= catalog.config.hand_slots {
        return None;
    }
    let dominant = dominant_playstyle(
        player.board.iter().map(|minion| minion.card_id.as_str()),
        catalog,
    );
    let mut best: Option<(CandidateKey, u8)> = None;
    for (slot_index, slot) in player.shop.iter().enumerate() {
        let Some(slot) = slot else { continue };
        let Some(card) = catalog.cards.get(&slot.card_id) else {
            continue;
        };
        if !effect_matches_playstyle(card, dominant) {
            continue;
        }
        let cost = buy_cost(card);
        if gold < cost {
            continue;
        }
        let Ok(slot_u8) = u8::try_from(slot_index) else {
            continue;
        };
        let key = (cost, card.level, std::cmp::Reverse(slot_u8));
        if best.is_none_or(|(current, _)| key > current) {
            best = Some((key, slot_u8));
        }
    }
    best.map(|(_, slot)| slot)
}

fn choose_buy(player: &PlayerState, catalog: &Catalog) -> Option<Intent> {
    best_affordable(player, catalog, player.gold).map(|slot| Intent::BuyMinion { slot })
}

/// 棋盘有空位时把手牌里的随从打上棋盘；手牌已满导致买不了牌时，
/// 卖出本回合最弱的随从腾出棋盘空位，让手牌能继续打出。
fn choose_play_effect(
    player: &PlayerState,
    catalog: &Catalog,
    blocked: &[Intent],
) -> Option<Intent> {
    for (index, hand) in player.hand.iter().enumerate() {
        let Some(card) = catalog.cards.get(hand.card_id()) else {
            continue;
        };
        if card.card_type != CardType::Effect {
            continue;
        }
        let hand_index = u8::try_from(index).ok()?;
        let plain = Intent::PlayCard {
            hand_index,
            position: None,
            target: None,
        };
        if !blocked.contains(&plain) {
            return Some(plain);
        }
        // 效果牌需要目标时，选择价值最高的目标
        let best_target = choose_effect_best_target(player, card, catalog, blocked, hand_index)?;
        return Some(Intent::PlayCard {
            hand_index,
            position: None,
            target: Some(best_target),
        });
    }
    None
}

/// 为效果牌选择价值最高的目标。
///
/// 优先级：光环核心 > 高星随从 > 高攻随从 > 其他
fn choose_effect_best_target(
    player: &PlayerState,
    _card: &Card,
    catalog: &Catalog,
    blocked: &[Intent],
    hand_index: u8,
) -> Option<TargetRef> {
    // 按价值排序所有可能的目标
    let mut candidates: Vec<(u32, TargetRef)> = own_targets(player)
        .into_iter()
        .filter(|target| {
            let intent = Intent::PlayCard {
                hand_index,
                position: None,
                target: Some(*target),
            };
            !blocked.contains(&intent)
        })
        .map(|target| {
            let value = target_value(player, &target, catalog);
            (value, target)
        })
        .collect();

    if candidates.is_empty() {
        return None;
    }

    // 按价值降序排序，选最高价值目标
    candidates.sort_by_key(|(value, _)| std::cmp::Reverse(*value));
    Some(candidates[0].1)
}

/// 计算目标的价值分数：光环核心 > 高星 > 高攻。
fn target_value(player: &PlayerState, target: &TargetRef, catalog: &Catalog) -> u32 {
    if target.zone != Zone::Board {
        return 0; // 手牌和商店的目标价值最低
    }

    let Some(minion) = player.board.iter().find(|m| m.instance_id == target.id) else {
        return 0;
    };

    let Some(card) = catalog.cards.get(&minion.card_id) else {
        return 0;
    };

    let mut score = 0u32;

    // 光环核心 +1000
    if card.aura_core {
        score += 1000;
    }

    // 等级 × 100
    score += u32::from(card.level) * 100;

    // 攻击力 × 10
    score += u32::try_from(minion.stats.attack.current).unwrap_or(0) * 10;

    // 生命值
    score += u32::try_from(minion.stats.health.current).unwrap_or(0);

    score
}

fn choose_fill_board(player: &PlayerState, catalog: &Catalog) -> Option<Intent> {
    // 三连奖励牌先于普通随从打出：它是零费发现，保证奖励路径被覆盖。
    if let Some(index) = player
        .hand
        .iter()
        .position(|card| card.reward_level().is_some())
    {
        return u8::try_from(index).ok().map(|hand_index| Intent::PlayCard {
            hand_index,
            position: None,
            target: None,
        });
    }
    // 按出牌优先级排序手牌中的随从
    let mut minions_in_hand: Vec<(usize, &str)> = player
        .hand
        .iter()
        .enumerate()
        .filter_map(|(index, card)| {
            let card_id = card.card_id();
            catalog.cards.get(card_id).and_then(|c| {
                if c.card_type == CardType::Minion {
                    Some((index, card_id))
                } else {
                    None
                }
            })
        })
        .collect();

    if minions_in_hand.is_empty() {
        return None;
    }

    // 按优先级排序：光环核心 > 召唤类 > 战吼buff > 普通随从
    minions_in_hand.sort_by_key(|(_, card_id)| card_play_priority(card_id, catalog, player));

    let (index, card_id) = minions_in_hand[0];

    if player.board.len() < catalog.config.board_slots {
        let hand_index = u8::try_from(index).ok()?;
        // 智能站位：根据随从特性选择插入位置
        let position = choose_position(card_id, player, catalog);
        return Some(Intent::PlayCard {
            hand_index,
            position,
            target: None,
        });
    }
    if player.hand.len() < catalog.config.hand_slots {
        return None;
    }
    let (instance_id, golden) = weakest_minion(player, catalog)?;
    let gold_after = player.gold.saturating_add(if golden { 3 } else { 1 });
    best_affordable(player, catalog, gold_after)?;
    Some(Intent::SellMinion {
        minion: instance_id,
    })
}

/// 棋盘上最弱的随从：(实例编号, 是否金色)。先按强度升序，同强度取实例编号小者。
fn weakest_minion(player: &PlayerState, catalog: &Catalog) -> Option<(u64, bool)> {
    player
        .board
        .iter()
        .min_by_key(|minion| (strength(catalog, minion), minion.instance_id))
        .map(|minion| (minion.instance_id, minion.golden))
}

/// 随从综合强度：有效攻击 + 有效生命（金色按 2 倍计入），只用于比较。
pub fn strength(catalog: &Catalog, minion: &MinionInstance) -> i32 {
    let total = effective_attack(catalog, minion).saturating_add(effective_health(catalog, minion));
    if minion.golden {
        total.saturating_mul(2)
    } else {
        total
    }
}

fn can_upgrade(player: &PlayerState, catalog: &Catalog, turn: u8) -> bool {
    let Some(cost) = rule_engine::recruit::upgrade_cost(&catalog.config, player, turn) else {
        return false;
    };
    u16::from(player.gold) >= cost
}

/// 判断是否应优先升级而非买牌：
/// 1. 弱势升级：盘面弱 + 金币够升级后还剩3+
/// 2. 强势升级：盘面强 + 金币非常充裕（升级后还剩6+）
fn should_upgrade_before_buy(player: &PlayerState, catalog: &Catalog, turn: u8) -> bool {
    // 前3回合不优先升级，让启发式先建立棋盘
    if turn <= 3 {
        return false;
    }

    let Some(upgrade_cost) = rule_engine::recruit::upgrade_cost(&catalog.config, player, turn)
    else {
        return false;
    };

    let board_size = player.board.len();
    let total_strength: i32 = player.board.iter().map(|m| strength(catalog, m)).sum();
    let avg_strength = if board_size > 0 {
        total_strength / board_size as i32
    } else {
        0
    };

    // 场景1：弱势升级 - 盘面弱且金币够升级后还剩3+
    let is_weak = board_size == 0 || board_size < 4 || avg_strength < 40;
    let gold_after_weak_upgrade = u16::from(player.gold).saturating_sub(upgrade_cost);
    if is_weak && gold_after_weak_upgrade >= 3 {
        return true;
    }

    // 场景2：强势升级 - 盘面强（≥5随从 且 平均强度≥50）+ 金币非常充裕（升级后还剩6+）
    let is_strong = board_size >= 5 && avg_strength >= 50;
    let gold_after_strong_upgrade = u16::from(player.gold).saturating_sub(upgrade_cost);
    if is_strong && gold_after_strong_upgrade >= 6 {
        return true;
    }

    false
}

/// 判断是否卖弱牌攒钱升级：盘面有3+随从、最弱随从强度<30、卖后金币够升级。
fn should_sell_minion_for_upgrade(player: &PlayerState, catalog: &Catalog, turn: u8) -> bool {
    // 盘面少于3个随从不卖
    if player.board.len() < 3 {
        return false;
    }

    let Some(upgrade_cost) = rule_engine::recruit::upgrade_cost(&catalog.config, player, turn)
    else {
        return false;
    };

    // 已经够钱升级就不卖
    if u16::from(player.gold) >= upgrade_cost {
        return false;
    }

    // 找最弱随从
    let Some(weakest) = player.board.iter().min_by_key(|m| strength(catalog, m)) else {
        return false;
    };

    // 最弱随从太强（>=30）不值得卖
    if strength(catalog, weakest) >= 30 {
        return false;
    }

    // 卖后金币能否升级
    let sell_gold: u8 = if weakest.golden { 3 } else { 1 };
    let gold_after = u16::from(player.gold) + u16::from(sell_gold);
    gold_after >= upgrade_cost
}

/// 卖出最弱的随从换金币。
fn choose_sell_weakest(player: &PlayerState, catalog: &Catalog) -> Option<Intent> {
    let (instance_id, _golden) = weakest_minion(player, catalog)?;
    Some(Intent::SellMinion {
        minion: instance_id,
    })
}

/// 判断是否应该卖低星随从换高星：满盘 + 手里有高星 + 盘上有低星。
fn should_sell_for_upgrade_minion(player: &PlayerState, catalog: &Catalog) -> bool {
    if player.board.len() < catalog.config.board_slots {
        return false; // 盘没满
    }

    // 手牌中最高等级的随从
    let Some(max_hand_level) = player
        .hand
        .iter()
        .filter_map(|card| catalog.cards.get(card.card_id()))
        .filter(|card| card.card_type == CardType::Minion)
        .map(|card| card.level)
        .max()
    else {
        return false;
    };

    // 盘上最低等级的随从
    let Some(min_board_level) = player
        .board
        .iter()
        .filter_map(|minion| catalog.cards.get(&minion.card_id))
        .map(|card| card.level)
        .min()
    else {
        return false;
    };

    // 手牌比盘上高至少2级 → 值得卖低星换高星
    max_hand_level >= min_board_level + 2
}

/// 判断是否应该卖非主流派系随从。
///
/// 仅当主导流派随从达到盘面一半以上、盘面已满、且存在同流派替补
/// （手牌里的同流派随从，或商店中金币买得起的同流派随从）时才成立；
/// 否则会变成卖一张补一张的循环。
fn should_sell_off_playstyle(player: &PlayerState, catalog: &Catalog) -> bool {
    off_playstyle_sell_target(player, catalog).is_some()
}

/// 卖出非主流派系的最弱随从。
fn choose_sell_off_playstyle(player: &PlayerState, catalog: &Catalog) -> Option<Intent> {
    off_playstyle_sell_target(player, catalog).map(|minion| Intent::SellMinion {
        minion: minion.instance_id,
    })
}

/// 流派转型的卖出目标：盘上最弱的非主导流派随从。
///
/// 只有满足转型门槛才返回：盘面已满、主导流派占比过半、存在同流派替补。
fn off_playstyle_sell_target<'a>(
    player: &'a PlayerState,
    catalog: &Catalog,
) -> Option<&'a MinionInstance> {
    if player.board.len() < catalog.config.board_slots {
        return None; // 盘面未满，先补盘
    }

    let dominant = dominant_playstyle(
        player.board.iter().map(|minion| minion.card_id.as_str()),
        catalog,
    );

    if dominant == Playstyle::Neutral {
        return None; // 没有明确主流派系
    }

    let is_dominant = |card_id: &str| {
        catalog.cards.get(card_id).is_some_and(|card| {
            card.card_type == CardType::Minion
                && card.categories.iter().any(|category| {
                    category.kind == CategoryKind::Play
                        && Playstyle::from_id(&category.value) == Some(dominant)
                })
        })
    };

    let matching = player
        .board
        .iter()
        .filter(|minion| is_dominant(&minion.card_id))
        .count();
    if matching * 2 < player.board.len() {
        return None; // 主导流派未过半，转型为时过早
    }

    let hand_replacement = player.hand.iter().any(|hand| is_dominant(hand.card_id()));
    let shop_replacement = player.shop.iter().flatten().any(|slot| {
        is_dominant(&slot.card_id)
            && catalog
                .cards
                .get(&slot.card_id)
                .is_some_and(|card| player.gold >= buy_cost(card))
    });
    if !hand_replacement && !shop_replacement {
        return None; // 没有同流派替补，卖一张只会让盘面变弱
    }

    player
        .board
        .iter()
        .filter(|minion| {
            catalog.cards.get(&minion.card_id).is_some_and(|card| {
                !is_dominant(&minion.card_id) && !card.categories.is_empty() // 有玩法标签但不匹配
            })
        })
        .min_by_key(|minion| strength(catalog, minion))
}

/// 卖出最低级的随从（满盘换高星用）。
fn choose_sell_lowest_tier(player: &PlayerState, catalog: &Catalog) -> Option<Intent> {
    let lowest = player.board.iter().min_by_key(|minion| {
        let level = catalog.cards.get(&minion.card_id).map_or(99, |c| c.level);
        (level, strength(catalog, minion))
    })?;

    Some(Intent::SellMinion {
        minion: lowest.instance_id,
    })
}

/// 智能站位：根据随从特性选择插入位置。
///
/// 策略：
/// 1. 嘲讽随从放最左（优先吸收伤害）
/// 2. 光环核心随从放中间（最大化光环覆盖）
/// 3. 高攻低血随从放中后（避免过早死亡）
/// 4. 其他随从追加到最右（默认）
fn choose_position(card_id: &str, player: &PlayerState, catalog: &Catalog) -> Option<u8> {
    let card = catalog.cards.get(card_id)?;

    let board_size = player.board.len();
    if board_size == 0 {
        return None; // 空棋盘追加到位置0
    }

    // 判断是否有嘲讽关键词
    let has_taunt = card.skills.iter().any(|&skill_id| {
        catalog
            .skill(skill_id)
            .keyword
            .as_deref()
            .is_some_and(|kw| kw == "taunt")
    });

    // 嘲讽随从放最左
    if has_taunt {
        return Some(0);
    }

    // 光环核心随从放中间
    if card.aura_core && board_size >= 2 {
        let mid = (board_size / 2) as u8;
        return Some(mid);
    }

    // 高攻低血随从（攻击 > 生命*1.5）放中后位置
    if let (Some(attack), Some(health)) = (card.attack, card.health)
        && attack > 0
        && health > 0
        && attack > health * 3 / 2
        && board_size >= 3
    {
        // 放在棋盘2/3位置
        let pos = (board_size * 2 / 3) as u8;
        return Some(pos);
    }

    // 其他随从追加到最右
    None
}

/// 出牌优先级：数值越小越优先。
///
/// 光环核心先出 → 普通随从后出享受加成；召唤类第二避免卡手；
/// 战吼buff在有目标后打出。
fn card_play_priority(card_id: &str, catalog: &Catalog, player: &PlayerState) -> u8 {
    let Some(card) = catalog.cards.get(card_id) else {
        return 50;
    };

    // 光环核心最优先（先铺光环，给后续随从加成）
    if card.aura_core {
        return 10;
    }

    // 召唤类第二（避免占满手牌位置）
    if has_summon_battlecry(card, catalog) {
        return 20;
    }

    // 战吼buff：无目标时最后打，有目标时第三优先
    if has_buff_battlecry(card, catalog) {
        if player.board.is_empty() {
            return 99; // 无目标，最后打
        }
        return 30; // 有目标，第三优先
    }

    // 普通随从（在光环后出，享受加成）
    40
}

/// 判断卡牌是否有召唤战吼。
fn has_summon_battlecry(card: &Card, catalog: &Catalog) -> bool {
    use rule_engine::effects::Op;
    card.skills.iter().any(|&skill_id| {
        let skill = catalog.skill(skill_id);
        skill
            .effects
            .iter()
            .any(|effect| matches!(effect.op, Op::Summon | Op::Copy))
    })
}

/// 判断卡牌是否有buff战吼。
fn has_buff_battlecry(card: &Card, catalog: &Catalog) -> bool {
    use rule_engine::effects::Op;
    card.skills.iter().any(|&skill_id| {
        let skill = catalog.skill(skill_id);
        skill
            .effects
            .iter()
            .any(|effect| matches!(effect.op, Op::Growth | Op::ModifyStats | Op::GrantKeyword))
    })
}

/// 商店没有任何买得起的随从时提议刷新；价格为每次刷新 1 金币。
///
/// 刷新后商店若仍然买不起，商店里的随从价格都高于剩余金币，AI 会转向升时代或结束，
/// 因此每回合最多连续刷新一次；引擎拒绝时驱动方会跳过该意图重新规划。
fn choose_reroll(player: &PlayerState, catalog: &Catalog) -> Option<Intent> {
    let price = REROLL_PRICE;

    // 金币不够刷新价格，不刷
    if player.gold < price {
        return None;
    }

    // 1. 买不起任何卡 → 刷新
    let any_affordable = player.shop.iter().flatten().any(|slot| {
        catalog
            .cards
            .get(&slot.card_id)
            .is_some_and(|card| card.card_type == CardType::Minion && buy_cost(card) <= player.gold)
    });
    if !any_affordable {
        return Some(Intent::RerollShop);
    }

    // 2. 商店质量低（全是1-2级卡 + 时代>=3 + 有余钱） → 主动刷新
    if player.era as u8 >= 3 && player.gold >= price + 6 {
        let all_low_tier = player.shop.iter().flatten().all(|slot| {
            catalog
                .cards
                .get(&slot.card_id)
                .is_none_or(|card| card.level <= 2)
        });
        if all_low_tier {
            return Some(Intent::RerollShop);
        }
    }

    // 3. 三连追逐：手牌或棋盘有2张同名卡 + 商店没有第3张 + 有余钱 → 刷新
    if player.gold >= price + 3 {
        let cards_in_possession: Vec<&str> = player
            .hand
            .iter()
            .map(|c| c.card_id())
            .chain(player.board.iter().map(|m| m.card_id.as_str()))
            .collect();

        for card_id in &cards_in_possession {
            let count = cards_in_possession
                .iter()
                .filter(|&&c| c == *card_id)
                .count();
            if count == 2 {
                // 有2张同名卡，检查商店是否有第3张
                let in_shop = player
                    .shop
                    .iter()
                    .flatten()
                    .any(|slot| slot.card_id == *card_id);
                if !in_shop {
                    return Some(Intent::RerollShop);
                }
            }
        }
    }

    // 4. 流派不匹配：商店没有主流派系的卡 + 有余钱 → 刷新
    let dominant = dominant_playstyle(player.board.iter().map(|m| m.card_id.as_str()), catalog);
    if dominant != Playstyle::Neutral && player.gold >= price + 3 {
        let has_matching = player.shop.iter().flatten().any(|slot| {
            catalog.cards.get(&slot.card_id).is_some_and(|card| {
                card.categories.iter().any(|cat| {
                    cat.kind == CategoryKind::Play
                        && Playstyle::from_id(&cat.value) == Some(dominant)
                })
            })
        });
        if !has_matching {
            return Some(Intent::RerollShop);
        }
    }

    None
}

/// 拒绝是否属于「AI 计划与引擎判定不一致」（价格、空间、次数、目标）：驱动方据此丢弃
/// 当前意图、换下一条候选重新规划，而不是判定模拟失败。阶段错误不属于此类，驱动方会直接
/// 报错退出——出现阶段错误说明驱动顺序与引擎约定不一致。
pub fn planning_reject(code: RejectCode) -> bool {
    matches!(
        code,
        RejectCode::NotEnoughGold
            | RejectCode::ShopSlotEmpty
            | RejectCode::NoSpace
            | RejectCode::NoSuchMinion
            | RejectCode::AlreadyMaxEra
            | RejectCode::CardNotInHand
            | RejectCode::HeroPowerLimit
            | RejectCode::NotActiveSkill
            | RejectCode::NoValidTarget
            | RejectCode::TargetNotAllowed
            | RejectCode::InvalidChoice
    )
}

/// 玩法判定：统计阵容随从的全部 `play:` 归属，每张卡按每条 `play:` 各计 1 次，
/// 取数量最多的玩法；并列时按玩法声明顺序（`Playstyle` 的 `Ord`）取靠前者。
/// 没有 `play:` 的卡跳过；没有可统计归属时返回 `Neutral`。
pub fn dominant_playstyle<'a>(
    board: impl IntoIterator<Item = &'a str>,
    catalog: &Catalog,
) -> Playstyle {
    let mut counts: BTreeMap<Playstyle, usize> = BTreeMap::new();
    for card_id in board {
        let Some(card) = catalog.cards.get(card_id) else {
            continue;
        };
        for category in &card.categories {
            if category.kind != CategoryKind::Play {
                continue;
            }
            if let Some(playstyle) = Playstyle::from_id(&category.value) {
                *counts.entry(playstyle).or_insert(0) += 1;
            }
        }
    }
    let mut best: Option<(Playstyle, usize)> = None;
    for (&playstyle, &count) in &counts {
        let better = match best {
            None => true,
            Some((current_playstyle, current_count)) => {
                if count != current_count {
                    count > current_count
                } else {
                    playstyle < current_playstyle
                }
            }
        };
        if better {
            best = Some((playstyle, count));
        }
    }
    best.map_or(Playstyle::Neutral, |(playstyle, _)| playstyle)
}

/// 该座位是否还有未消费的发现 / 进化 / 目标待选。
pub fn has_pending_choice(state: &GameState, seat: Seat) -> bool {
    state.pending.iter().any(|pending| match pending {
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

#[cfg(test)]
mod tests {
    use super::*;
    use rule_engine::state::{HandCard, PendingChoice, Phase};

    /// 仓库内已提交的 v0.1 数据（编译期嵌入，不依赖当前目录）。
    #[cfg(test)]
    fn embedded_catalog() -> Result<rule_engine::data::Catalog, rule_engine::error::EngineError> {
        rule_engine::data::Catalog::from_json(
            include_str!("../../../data/current/cards.json"),
            include_str!("../../../data/current/heroes.json"),
            include_str!("../../../data/current/skills.json"),
            include_str!("../../../data/current/config.json"),
            include_str!("../../../data/current/taxonomy.json"),
        )
        .map_err(|err| rule_engine::error::EngineError(format!("加载卡牌目录失败: {err}")))
    }

    /// 棋盘目标。
    fn board_target(id: u64) -> TargetRef {
        TargetRef {
            zone: Zone::Board,
            id,
        }
    }

    /// 座位 0 的棋盘按给定卡牌 id 从左到右摆放，并挂一条目标待选。
    fn state_with_target(cards: &[&str]) -> (Engine, GameState) {
        let (engine, mut state) = Engine::new(
            embedded_catalog().expect("内置卡表应能加载"),
            [7; 32],
            rule_engine::playstyles::draw(7),
        );
        state.phase = Phase::Recruit;
        state.turn = 1;
        let player = state.players.first_mut().expect("8 个座位");
        player.board = cards
            .iter()
            .enumerate()
            .map(|(index, card_id)| {
                MinionInstance::new(&engine.catalog, index as u64 + 1, card_id, false)
            })
            .collect();
        state.pending.push_back(PendingChoice::Target {
            seat: 0,
            source: 1,
            hand_card: HandCard::Minion(MinionInstance::new(
                &engine.catalog,
                1,
                "clownfish",
                false,
            )),
            hand_index: 0,
            fire_ally_evolve: false,
        });
        (engine, state)
    }

    /// 指定英雄与棋盘卡牌的招募态座位，金币由调用方给足。
    fn hero_state(hero_id: &str, cards: &[&str], gold: u8) -> (Engine, GameState) {
        let (engine, mut state) = Engine::new(
            embedded_catalog().expect("内置卡表应能加载"),
            [7; 32],
            rule_engine::playstyles::draw(7),
        );
        state.phase = Phase::Recruit;
        state.turn = 1;
        let player = state.players.first_mut().expect("8 个座位");
        player.hero = Some(hero_id.to_string());
        player.gold = gold;
        player.board = cards
            .iter()
            .enumerate()
            .map(|(index, card_id)| {
                MinionInstance::new(&engine.catalog, index as u64 + 1, card_id, false)
            })
            .collect();
        (engine, state)
    }

    /// 无英雄、指定时代的招募态座位：排除英雄技能与升级分支，只考验流派转型卖出。
    fn recruit_state(cards: &[&str], gold: u8, era: rule_engine::data::Era) -> (Engine, GameState) {
        let (engine, mut state) = hero_state("einstein", cards, gold);
        let player = state.players.first_mut().expect("8 个座位");
        player.hero = None;
        player.era = era;
        (engine, state)
    }

    /// 商店单槽位。
    fn shop_slot(instance_id: u64, card_id: &str) -> rule_engine::state::ShopSlot {
        rule_engine::state::ShopSlot {
            instance_id,
            card_id: card_id.into(),
            frozen: false,
        }
    }

    #[test]
    fn hero_power_uses_all_target_skill_without_target() {
        // 质能方程只作用于全体友方，不需要选目标；旧 AI 因无法识别 All 选择器而跳过。
        let (engine, state) = hero_state("einstein", &["shaman"], 10);
        assert_eq!(
            choose_hero_power(&state, &state.players[0], &engine),
            Some(Intent::UseHeroPower {
                skill_id: "mass-energy-equivalence".to_string(),
                target: None,
            })
        );
    }

    #[test]
    fn hero_power_targets_matching_filtered_minion() {
        // 本草纲目只作用于友方植物；目标必须在筛选后的候选内，不能固定取最左。
        let (engine, state) = hero_state("lisshi", &["shaman", "pea"], 10);
        assert_eq!(
            choose_hero_power(&state, &state.players[0], &engine),
            Some(Intent::UseHeroPower {
                skill_id: "materia-medica".to_string(),
                target: Some(board_target(2)),
            })
        );
    }

    #[test]
    fn hero_power_skips_filtered_skill_without_candidate() {
        // 李时珍新增了第二技能（本草良方，任意友方目标）；这里只保留带筛选的
        // 本草纲目，继续验证「无候选时跳过」的行为。
        let (mut engine, state) = hero_state("lisshi", &["shaman"], 10);
        let materia = engine
            .catalog
            .skill_id("materia-medica")
            .expect("本草纲目应存在");
        engine
            .catalog
            .heroes
            .get_mut("lisshi")
            .expect("李时珍应存在")
            .skills = vec![materia];
        assert_eq!(choose_hero_power(&state, &state.players[0], &engine), None);
    }

    #[test]
    fn hero_power_uses_combat_keyword_skill() {
        // 光速出击只持续到本场战斗结束，不能靠「永久授予」判据识别；仍应选一个目标。
        let (engine, state) = hero_state("einstein", &["shaman"], 10);
        let skill = engine
            .catalog
            .skill_by_name("light-speed-strike")
            .expect("技能应存在");
        assert_eq!(
            hero_power_use(&state, &state.players[0], &engine, skill),
            Some(Some(board_target(1)))
        );
    }

    #[test]
    fn pending_target_defaults_to_leftmost_minion() {
        let (engine, state) = state_with_target(&["shaman", "clownfish"]);
        assert_eq!(
            choose(&state, 0, &engine),
            Some(Intent::ChooseTarget {
                target: board_target(1),
            })
        );
    }

    #[test]
    fn pending_target_skips_blocked_minions() {
        // 筛选型战吼的目标池可能不含最左侧随从；被拒后必须沿棋盘后移，
        // 否则待选无法消费，其余意图都会因待选存在而被引擎拒绝。
        let (engine, state) = state_with_target(&["shaman", "clownfish"]);
        assert_eq!(
            plan(
                &state,
                0,
                &engine,
                &[Intent::ChooseTarget {
                    target: board_target(1),
                }]
            ),
            Some(Intent::ChooseTarget {
                target: board_target(2),
            })
        );
    }

    #[test]
    fn plays_effect_card_from_hand() {
        let catalog = embedded_catalog().expect("内置卡表应能加载");
        let (_, mut state) =
            Engine::new(catalog.clone(), [7; 32], rule_engine::playstyles::draw(7));
        state.phase = Phase::Recruit;
        state.turn = 1;
        state.players[0].board = vec![MinionInstance::new(&catalog, 1, "shaman", false)];
        state.players[0].hand = vec![rule_engine::state::HandCard::effect(20, "olympic-festival")];
        assert_eq!(
            choose_play_effect(&state.players[0], &catalog, &[]),
            Some(Intent::PlayCard {
                hand_index: 0,
                position: None,
                target: None
            })
        );
    }

    #[test]
    fn effect_play_falls_back_to_leftmost_target() {
        let catalog = embedded_catalog().expect("内置卡表应能加载");
        let (_, mut state) =
            Engine::new(catalog.clone(), [7; 32], rule_engine::playstyles::draw(7));
        state.phase = Phase::Recruit;
        state.turn = 1;
        state.players[0].board = vec![MinionInstance::new(&catalog, 1, "shaman", false)];
        state.players[0].hand = vec![rule_engine::state::HandCard::effect(20, "faraday-cage")];
        let plain = Intent::PlayCard {
            hand_index: 0,
            position: None,
            target: None,
        };
        assert_eq!(
            choose_play_effect(&state.players[0], &catalog, &[plain]),
            Some(Intent::PlayCard {
                hand_index: 0,
                position: None,
                target: Some(board_target(1))
            })
        );
    }

    #[test]
    fn effect_play_tries_every_friendly_target() {
        // 带玩法筛选的定向效果牌（洋流只作用于友方鱼纲）在棋盘第一个随从不合法时
        // 必须继续尝试后面的随从；只试最左会让这张牌永远打不出、长期占用一手牌。
        let catalog = embedded_catalog().expect("内置卡表应能加载");
        let (_, mut state) =
            Engine::new(catalog.clone(), [7; 32], rule_engine::playstyles::draw(7));
        state.phase = Phase::Recruit;
        state.turn = 1;
        state.players[0].board = vec![
            MinionInstance::new(&catalog, 1, "shaman", false),
            MinionInstance::new(&catalog, 2, "clownfish", false),
        ];
        state.players[0].hand = vec![rule_engine::state::HandCard::effect(20, "ocean-current")];
        let plain = Intent::PlayCard {
            hand_index: 0,
            position: None,
            target: None,
        };
        let leftmost = Intent::PlayCard {
            hand_index: 0,
            position: None,
            target: Some(board_target(1)),
        };
        assert_eq!(
            choose_play_effect(&state.players[0], &catalog, &[plain, leftmost]),
            Some(Intent::PlayCard {
                hand_index: 0,
                position: None,
                target: Some(board_target(2))
            })
        );
    }

    #[test]
    fn dominant_playstyle_counts_every_play_category() {
        let catalog = embedded_catalog().expect("内置卡表应能加载");
        // agi 同时带 play:mammal 与 play:machine，各计 1 次；并列时取声明顺序靠前者。
        assert_eq!(dominant_playstyle(["agi"], &catalog), Playstyle::Mammal);
        // agi 的 machine 与 nanobot 的 machine 合计 2 次，压过 mammal 的 1 次。
        assert_eq!(
            dominant_playstyle(["agi", "nanobot"], &catalog),
            Playstyle::Machine
        );
        // agi 的 mammal 与 shaman 的 mammal 合计 2 次。
        assert_eq!(
            dominant_playstyle(["agi", "shaman"], &catalog),
            Playstyle::Mammal
        );
        assert_eq!(
            dominant_playstyle(std::iter::empty(), &catalog),
            Playstyle::Neutral
        );
    }

    #[test]
    fn dominant_playstyle_skips_cards_without_play() {
        let mut catalog = embedded_catalog().expect("内置卡表应能加载");
        let mut card = catalog.cards.get("shaman").expect("shaman 存在").clone();
        card.id = "no-play".to_string();
        card.categories.clear();
        catalog.cards.insert(card.id.clone(), card);
        assert_eq!(
            dominant_playstyle(["no-play"], &catalog),
            Playstyle::Neutral
        );
    }

    #[test]
    fn effect_matches_playstyle_uses_any_play_category() {
        let catalog = embedded_catalog().expect("内置卡表应能加载");
        // faraday-cage 带 play:reptile 与 play:machine。
        let faraday = catalog
            .cards
            .get("faraday-cage")
            .expect("faraday-cage 存在");
        assert!(effect_matches_playstyle(faraday, Playstyle::Machine));
        assert!(effect_matches_playstyle(faraday, Playstyle::Reptile));
        assert!(!effect_matches_playstyle(faraday, Playstyle::Mammal));
        // 没有主导玩法时始终可买。
        assert!(effect_matches_playstyle(faraday, Playstyle::Neutral));

        // olympic-festival 带 play:mammal 与 play:plant。
        let aolinpike = catalog
            .cards
            .get("olympic-festival")
            .expect("olympic-festival 存在");
        assert!(effect_matches_playstyle(aolinpike, Playstyle::Mammal));
        assert!(effect_matches_playstyle(aolinpike, Playstyle::Plant));
        assert!(!effect_matches_playstyle(aolinpike, Playstyle::Machine));
    }

    #[test]
    fn effect_without_play_is_buyable_defensively() {
        let catalog = embedded_catalog().expect("内置卡表应能加载");
        let mut card = catalog
            .cards
            .get("faraday-cage")
            .expect("faraday-cage 存在")
            .clone();
        card.categories.clear();
        assert!(
            effect_matches_playstyle(&card, Playstyle::Machine),
            "没有 play: 的效果牌按可买处理"
        );
    }

    #[test]
    fn buy_accepts_effect_card_matching_any_dominant_play() {
        let catalog = embedded_catalog().expect("内置卡表应能加载");
        let (_, mut state) =
            Engine::new(catalog.clone(), [7; 32], rule_engine::playstyles::draw(7));
        state.phase = Phase::Recruit;
        state.turn = 1;
        let player = &mut state.players[0];
        player.board = vec![
            MinionInstance::new(&catalog, 1, "nanobot", false),
            MinionInstance::new(&catalog, 2, "agi", false),
        ];
        player.gold = 10;
        player.shop = vec![Some(rule_engine::state::ShopSlot {
            instance_id: 10,
            card_id: "faraday-cage".into(),
            frozen: false,
        })];
        assert_eq!(
            choose_buy(&state.players[0], &catalog),
            Some(Intent::BuyMinion { slot: 0 }),
            "机械主导时可买带 play:machine 的跨玩法效果牌"
        );

        state.players[0].board = vec![
            MinionInstance::new(&catalog, 3, "shaman", false),
            MinionInstance::new(&catalog, 4, "agi", false),
        ];
        state.players[0].shop = vec![Some(rule_engine::state::ShopSlot {
            instance_id: 11,
            card_id: "olympic-festival".into(),
            frozen: false,
        })];
        assert_eq!(
            choose_buy(&state.players[0], &catalog),
            Some(Intent::BuyMinion { slot: 0 }),
            "哺乳纲主导时可买带 play:mammal 的跨玩法效果牌"
        );

        state.players[0].shop = vec![Some(rule_engine::state::ShopSlot {
            instance_id: 12,
            card_id: "faraday-cage".into(),
            frozen: false,
        })];
        assert_eq!(
            choose_buy(&state.players[0], &catalog),
            None,
            "哺乳纲主导时不买只有爬行纲/机械归属的效果牌"
        );
    }

    #[test]
    fn buy_accepts_shop_minion_with_empty_pool() {
        // 商店里的份在抽取时已从公共池扣除，池计数为 0 不影响购买。
        let catalog = embedded_catalog().expect("内置卡表应能加载");
        let (_, mut state) =
            Engine::new(catalog.clone(), [7; 32], rule_engine::playstyles::draw(7));
        state.phase = Phase::Recruit;
        state.turn = 1;
        state.players[0].gold = 10;
        state.players[0].shop = vec![Some(rule_engine::state::ShopSlot {
            instance_id: 10,
            card_id: "shaman".into(),
            frozen: false,
        })];
        state.pool.insert("shaman".into(), 0);
        assert_eq!(
            choose_buy(&state.players[0], &catalog),
            Some(Intent::BuyMinion { slot: 0 }),
            "共享池为 0 不影响购买商店里已扣池的份"
        );
    }

    #[test]
    fn buy_skips_targeted_effect_of_other_playstyle() {
        let catalog = embedded_catalog().expect("内置卡表应能加载");
        let (_, mut state) =
            Engine::new(catalog.clone(), [7; 32], rule_engine::playstyles::draw(7));
        state.phase = Phase::Recruit;
        state.turn = 1;
        state.players[0].board = vec![MinionInstance::new(&catalog, 1, "shaman", false)];
        state.players[0].gold = 10;
        state.players[0].shop = vec![Some(rule_engine::state::ShopSlot {
            instance_id: 10,
            card_id: "ocean-current".into(),
            frozen: false,
        })];
        assert_eq!(
            choose_buy(&state.players[0], &catalog),
            None,
            "哺乳玩家不买鱼的定向牌"
        );

        state.players[0].board = vec![MinionInstance::new(&catalog, 2, "clownfish", false)];
        assert_eq!(
            choose_buy(&state.players[0], &catalog),
            Some(Intent::BuyMinion { slot: 0 }),
            "鱼纲玩家可以买鱼的定向牌"
        );
    }

    /// 流派转型卖出用到的满盘：4 哺乳 + 3 鱼，主导流派哺乳占 4/7。
    const MAMMAL_FISH_BOARD: [&str; 7] = [
        "cave-painter",
        "lab-mouse",
        "tribal-warrior",
        "archer",
        "haikouichthys",
        "carp",
        "clownfish",
    ];

    #[test]
    fn sell_off_playstyle_requires_majority_share() {
        // 哺乳 3/7（不足一半），商店有哺乳随从；主导流派未过半，不应卖掉非哺乳随从。
        let (engine, mut state) = recruit_state(
            &[
                "cave-painter",
                "lab-mouse",
                "archer",
                "haikouichthys",
                "carp",
                "gear",
                "primordial-fungus",
            ],
            3,
            rule_engine::data::Era::Prehistoric,
        );
        state.players[0].shop = vec![Some(shop_slot(100, "cave-painter"))];
        assert!(!should_sell_off_playstyle(
            &state.players[0],
            &engine.catalog
        ));
    }

    #[test]
    fn sell_off_playstyle_requires_full_board() {
        // 只有 3 个随从、盘面没满：先补盘，不应卖随从。
        let (engine, mut state) = recruit_state(
            &["cave-painter", "lab-mouse", "haikouichthys"],
            3,
            rule_engine::data::Era::Prehistoric,
        );
        state.players[0].shop = vec![Some(shop_slot(100, "cave-painter"))];
        assert!(!should_sell_off_playstyle(
            &state.players[0],
            &engine.catalog
        ));
    }

    #[test]
    fn sell_off_playstyle_requires_matching_replacement() {
        // 满盘且哺乳过半，但商店只有鱼、手里也没有哺乳替补：卖一张只会让盘面变弱。
        let (engine, mut state) =
            recruit_state(&MAMMAL_FISH_BOARD, 10, rule_engine::data::Era::Prehistoric);
        state.players[0].shop = vec![Some(shop_slot(100, "clownfish"))];
        assert!(!should_sell_off_playstyle(
            &state.players[0],
            &engine.catalog
        ));
    }

    #[test]
    fn sell_off_playstyle_sells_weakest_off_style_minion() {
        // 满盘、哺乳过半、商店有买得起的哺乳替补：卖最弱的非哺乳随从（海口中鱼，id 5）。
        // 用未来时代排除「卖牌攒钱升级」分支，只考验流派转型。
        let (engine, mut state) =
            recruit_state(&MAMMAL_FISH_BOARD, 3, rule_engine::data::Era::Future);
        state.players[0].shop = vec![Some(shop_slot(100, "cave-painter"))];
        assert!(should_sell_off_playstyle(
            &state.players[0],
            &engine.catalog
        ));
        assert_eq!(
            choose_sell_off_playstyle(&state.players[0], &engine.catalog),
            Some(Intent::SellMinion { minion: 5 })
        );
        assert_eq!(
            choose(&state, 0, &engine),
            Some(Intent::SellMinion { minion: 5 })
        );
    }

    #[test]
    fn sell_off_playstyle_stops_after_one_sale() {
        // 卖出一张后盘面不再满，同一回合不能继续卖第二张，否则会退回卖/买循环。
        let (engine, mut state) =
            recruit_state(&MAMMAL_FISH_BOARD, 3, rule_engine::data::Era::Industrial);
        state.players[0].shop = vec![Some(shop_slot(100, "cave-painter"))];
        let first = choose(&state, 0, &engine).expect("应选出一步");
        assert_eq!(first, Intent::SellMinion { minion: 5 });
        engine.apply(&mut state, 0, first).expect("卖出应被接受");
        assert!(
            !matches!(choose(&state, 0, &engine), Some(Intent::SellMinion { .. })),
            "卖出一张后不应继续卖随从"
        );
    }

    #[test]
    fn choose_on_candidates_retries_with_blocked() {
        let a = ai_core::Action::End;
        let b = ai_core::Action::Freeze { slot: Some(0) };
        let mut seen = Vec::new();
        let picked = choose_on_candidates(
            |blocked| {
                seen.push(blocked.to_vec());
                match blocked.len() {
                    0 => Some(Intent::FreezeShop { slot: Some(1) }),
                    _ => Some(Intent::FreezeShop { slot: Some(0) }),
                }
            },
            &[a, b],
        );
        assert_eq!(picked.map(|(index, _)| index), Some(1));
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[1], vec![Intent::FreezeShop { slot: Some(1) }]);
    }

    #[test]
    fn choose_on_candidates_stops_after_limit() {
        let calls = std::cell::Cell::new(0usize);
        let picked = choose_on_candidates(
            |_| {
                calls.set(calls.get() + 1);
                Some(Intent::FreezeShop { slot: Some(9) })
            },
            &[ai_core::Action::End],
        );
        assert!(picked.is_none());
        assert_eq!(calls.get(), MAX_REPLANS_PER_SEAT_TURN + 1);
    }
}
