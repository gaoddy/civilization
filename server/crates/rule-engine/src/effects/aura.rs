//! 光环与条件光环的重算。
//!
//! 光环是静态派生效果：每次区域变化后从零全量重算，结果只写入
//! [`GameState::auras`]，不改变随从的持久字段。战斗快照在结算层临时折叠。
//!
//! 规则口径见 `docs/current/product/rules/keywords-and-mechanics.md`
//! §3.2 与 §10。遍历顺序固定：座位升序、棋盘点顺序；不消耗随机流。

use std::collections::{BTreeMap, BTreeSet};

use crate::combat;
use crate::effects::{Compare, Effect, EffectCtx, Op, Params, Pick, Selector, Side, Trigger};
use crate::engine::Engine;
use crate::state::{
    AuraEffect, AuraSource, GameState, InstanceId, MinionInstance, PlayerState, Seat,
};

/// 某名玩家光环重算的成对结果：聚合派生值与逐来源增量。
///
/// 两个字段的目标集合一致；来源按来源卡 id 合并并升序排列，
/// 保证相同输入得到稳定顺序。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AuraBreakdown {
    /// 每个目标实例的光环聚合派生值。
    pub totals: BTreeMap<InstanceId, AuraEffect>,
    /// 每个目标实例按来源卡合并后的逐来源增量。
    pub sources: BTreeMap<InstanceId, Vec<AuraSource>>,
}

impl Engine {
    /// 全量重算所有未出局玩家的光环派生值。
    ///
    /// 来源为各玩家棋盘上的每个随从，以及该玩家英雄卡；效果只作用于来源
    /// **同一玩家**的棋盘。缺失卡牌、空棋盘与空条件都退化为无光环。
    pub fn recompute_auras(&self, state: &mut GameState) {
        let mut totals: BTreeMap<InstanceId, AuraEffect> = BTreeMap::new();
        let mut sources: BTreeMap<InstanceId, Vec<AuraSource>> = BTreeMap::new();

        let mut seats: Vec<Seat> = state
            .players
            .iter()
            .filter(|player| !player.eliminated)
            .map(|player| player.seat)
            .collect();
        seats.sort_unstable();

        for seat in seats {
            let Some(player) = state.players.iter().find(|player| player.seat == seat) else {
                continue;
            };
            let breakdown = self.player_auras(state, player);
            totals.extend(breakdown.totals);
            sources.extend(breakdown.sources);
        }

        state.auras = totals;
        state.aura_sources = sources;
    }

    /// 只重算一个座位的棋盘光环。
    ///
    /// 光环只作用于来源同一玩家的棋盘，因此本座位棋盘上的旧条目被移除并重算；
    /// 其他未出局玩家的**有效**条目原样保留。
    ///
    /// 同时清理已不在任何棋盘上的陈旧条目：本座位刚出售或移除的随从实例已不在
    /// 当前棋盘 id 集合内，若不清理会与全量重算的结果不一致。
    pub fn recompute_auras_for(&self, state: &mut GameState, seat: Seat) {
        let Some(player) = state.players.iter().find(|player| player.seat == seat) else {
            return;
        };
        let own_ids: BTreeSet<InstanceId> = player
            .board
            .iter()
            .map(|minion| minion.instance_id)
            .collect();
        let computed = if player.eliminated {
            AuraBreakdown::default()
        } else {
            self.player_auras(state, player)
        };
        debug_assert!(
            computed.totals.keys().all(|id| own_ids.contains(id)),
            "光环目标必须属于来源玩家自己的棋盘"
        );
        let live_ids: BTreeSet<InstanceId> = state
            .players
            .iter()
            .filter(|player| !player.eliminated)
            .flat_map(|player| player.board.iter().map(|minion| minion.instance_id))
            .collect();
        // 聚合条目与逐来源条目必须同口径清理，否则两者会指向不同的目标集合。
        state
            .auras
            .retain(|id, _| !own_ids.contains(id) && live_ids.contains(id));
        state
            .aura_sources
            .retain(|id, _| !own_ids.contains(id) && live_ids.contains(id));
        state.auras.extend(computed.totals);
        state.aura_sources.extend(computed.sources);
    }

    /// 某名玩家棋盘与其英雄卡产生的全部光环派生值，聚合与逐来源成对返回。
    ///
    /// 不读取也不写入 `state.auras` / `state.aura_sources`，因此对已出局玩家的
    /// 最终阵容同样可用（幽灵战按出局者自己的光环来源折叠一次）。实例编号全局
    /// 唯一，直接合并。逐来源按来源卡 id 合并：两张同名光环卡、同一张卡的多段
    /// 光环都合并为一行；英雄光环使用英雄卡 id，缺失时为空串。
    pub fn player_auras(&self, state: &GameState, player: &PlayerState) -> AuraBreakdown {
        let mut totals = BTreeMap::new();
        let mut sources: BTreeMap<InstanceId, BTreeMap<String, (i32, i32)>> = BTreeMap::new();
        for (source, effects) in self.aura_sources(player) {
            // 金色来源的光环数值同样 ×2；英雄卡没有实例，不翻倍。
            let golden = source.is_some_and(|id| {
                player
                    .board
                    .iter()
                    .any(|minion| minion.instance_id == id && minion.golden)
            });
            let card_id = aura_card_id(player, source);
            for effect in effects {
                if !self.aura_active(state, player, effect, source) {
                    continue;
                }
                // 群聚的计数与目标无关，每段效果只算一次。
                let scale = scaling_count(self, state, player, effect, source);
                let delta = stat_delta(effect, scale, golden);
                for target in aura_targets(self, state, effect, player, source) {
                    accumulate(effect, totals.entry(target).or_default(), scale, golden);
                    let row = sources
                        .entry(target)
                        .or_default()
                        .entry(card_id.clone())
                        .or_default();
                    row.0 = row.0.saturating_add(delta.0);
                    row.1 = row.1.saturating_add(delta.1);
                }
            }
        }
        // `BTreeMap` 的第二个键已按卡 id 升序，展开后顺序稳定。
        let sources = sources
            .into_iter()
            .map(|(id, rows)| {
                let rows = rows
                    .into_iter()
                    .map(|(card_id, (attack, health))| AuraSource {
                        card_id,
                        attack,
                        health,
                    })
                    .collect();
                (id, rows)
            })
            .collect();
        AuraBreakdown { totals, sources }
    }

    /// 收集某玩家所有光环来源：棋盘点顺序的随从，然后是英雄卡。
    ///
    /// 返回的效果直接借用 `self.catalog` 中的技能定义，避免每次重算都克隆整段效果。
    fn aura_sources<'a>(
        &'a self,
        player: &'a PlayerState,
    ) -> Vec<(Option<InstanceId>, Vec<&'a Effect>)> {
        // `source == None` 表示英雄卡：光环技能只从英雄池取，避免与同名随从串用。
        let board_sources = player.board.iter().map(|minion| {
            (
                Some(minion.instance_id),
                self.catalog
                    .cards
                    .get(&minion.card_id)
                    .map(|card| &card.skills),
            )
        });
        let hero_source = player
            .hero
            .as_ref()
            .map(|hero| (None, self.catalog.heroes.get(hero).map(|hero| &hero.skills)));

        let mut result = Vec::new();
        for (source, skills) in board_sources.chain(hero_source) {
            let Some(skills) = skills else {
                continue;
            };
            let mut effects = Vec::new();
            for skill_id in skills {
                let skill = self.catalog.skill(*skill_id);
                effects.extend(skill.effects.iter().filter(|effect| {
                    matches!(effect.trigger, Trigger::Aura | Trigger::ConditionalAura)
                }));
            }
            if !effects.is_empty() {
                result.push((source, effects));
            }
        }
        result
    }

    /// 光环是否处于激活状态：`Aura` 恒生效；`ConditionalAura` 只在条件成立时生效。
    fn aura_active(
        &self,
        state: &GameState,
        player: &PlayerState,
        effect: &Effect,
        source: Option<InstanceId>,
    ) -> bool {
        match effect.trigger {
            Trigger::Aura => true,
            Trigger::ConditionalAura => effect.params.condition().is_some_and(|condition| {
                self.condition_holds_on_board(state, player, condition, source)
            }),
            _ => false,
        }
    }

    /// 条件只统计来源自己玩家的棋盘；招募阶段的口径下敌方阵营恒为空。
    fn condition_holds_on_board(
        &self,
        state: &GameState,
        player: &PlayerState,
        condition: &crate::effects::Condition,
        source: Option<InstanceId>,
    ) -> bool {
        if matches!(condition.side, Side::Enemy) {
            return compare_count(0, condition.compare, condition.count);
        }
        let ctx = aura_ctx(player.seat, source);
        let count = player
            .board
            .iter()
            .filter(|minion| {
                self.filter_matches(state, &condition.filter, minion.instance_id, &ctx)
            })
            .count();
        compare_count(count as i32, condition.compare, condition.count)
    }
}

fn compare_count(count: i32, compare: Compare, expected: i32) -> bool {
    match compare {
        Compare::Ge => count >= expected,
        Compare::Le => count <= expected,
        Compare::Eq => count == expected,
        Compare::Gt => count > expected,
        Compare::Lt => count < expected,
    }
}

/// 把一段光环效果解析为来源玩家棋盘上的目标集合。
fn aura_targets(
    engine: &Engine,
    state: &GameState,
    effect: &Effect,
    player: &PlayerState,
    source: Option<InstanceId>,
) -> Vec<InstanceId> {
    let ctx = aura_ctx(player.seat, source);
    match &effect.selector {
        Selector::SelfCard => source
            .filter(|id| player.board.iter().any(|minion| minion.instance_id == *id))
            .map(|id| vec![id])
            .unwrap_or_default(),
        Selector::Target { .. } => Vec::new(),
        Selector::Side {
            side,
            pick,
            filters,
        } => {
            // 光环只作用于来源自己的棋盘：敌方阵营没有合法目标。
            if matches!(side, Side::Enemy) {
                return Vec::new();
            }
            let pool: Vec<InstanceId> = player
                .board
                .iter()
                .filter(|minion| {
                    filters.iter().all(|filter| {
                        engine.filter_matches(state, filter, minion.instance_id, &ctx)
                    })
                })
                .map(|minion| minion.instance_id)
                .collect();
            let source_index = source.and_then(|id| {
                player
                    .board
                    .iter()
                    .position(|minion| minion.instance_id == id)
            });
            pick_targets(engine, state, &player.board, pool, *pick, source_index)
        }
    }
}

/// 群聚的计数：来源玩家棋盘上满足本段筛选、且不是来源自身的随从数量。
///
/// 没有 `perAttack` / `perHealth` 时为 0；英雄卡不是棋盘随从，天然不计数。
/// `maxCount` 缺省 6，负数按 0 处理。
fn scaling_count(
    engine: &Engine,
    state: &GameState,
    player: &PlayerState,
    effect: &Effect,
    source: Option<InstanceId>,
) -> i32 {
    let Params::ModifyStats(params) = &effect.params else {
        return 0;
    };
    if params.per_attack.is_none() && params.per_health.is_none() {
        return 0;
    }
    let Selector::Side { filters, .. } = &effect.selector else {
        return 0;
    };
    let ctx = aura_ctx(player.seat, source);
    let count = player
        .board
        .iter()
        .filter(|minion| {
            Some(minion.instance_id) != source
                && filters
                    .iter()
                    .all(|filter| engine.filter_matches(state, filter, minion.instance_id, &ctx))
        })
        .count();
    let max_count = params.max_count.unwrap_or(6).max(0) as usize;
    count.min(max_count) as i32
}

/// 选取语义与 `exec::apply_pick` 对齐。
///
/// `TopAttack` 取攻击力最高者（并列时按棋盘顺序取前者）；没有显式目标的
/// `Single`、以及需要随机流的 `Random` 在光环求值中不产生目标（光环不消耗随机流）。
fn pick_targets(
    engine: &Engine,
    state: &GameState,
    board: &[MinionInstance],
    pool: Vec<InstanceId>,
    pick: Pick,
    source_index: Option<usize>,
) -> Vec<InstanceId> {
    match pick {
        Pick::All => pool,
        Pick::Single | Pick::Random => Vec::new(),
        Pick::Leftmost => pool.first().copied().into_iter().collect(),
        Pick::LeftmostAdjacent => pool.iter().take(2).copied().collect(),
        Pick::TopAttack => {
            let mut best: Option<(InstanceId, i32)> = None;
            for id in pool {
                let Some(attack) = board_attack(engine, state, id) else {
                    continue;
                };
                if best.is_none_or(|(_, current)| attack > current) {
                    best = Some((id, attack));
                }
            }
            best.map(|(id, _)| vec![id]).unwrap_or_default()
        }
        Pick::TopHealth => {
            let mut best: Option<(InstanceId, i32)> = None;
            for id in pool {
                let Some(health) = board_health(engine, state, id) else {
                    continue;
                };
                if best.is_none_or(|(_, current)| health > current) {
                    best = Some((id, health));
                }
            }
            best.map(|(id, _)| vec![id]).unwrap_or_default()
        }
        // 相邻只作用于来源左右两侧的存活随从；英雄卡没有来源实例，返回空。
        // 邻居仍需满足选择器筛选（`pool` 已过滤），携带者自身不在候选内。
        Pick::Adjacent => {
            let Some(index) = source_index else {
                return Vec::new();
            };
            let mut targets = Vec::with_capacity(2);
            for position in [index.checked_sub(1), index.checked_add(1)]
                .into_iter()
                .flatten()
            {
                let Some(neighbor) = board.get(position) else {
                    continue;
                };
                if combat::effective_health(&engine.catalog, neighbor) > 0
                    && pool.contains(&neighbor.instance_id)
                {
                    targets.push(neighbor.instance_id);
                }
            }
            targets
        }
        // 最低攻击与 `apply_pick` 同口径：攻击力最低，并列取棋盘最左侧。
        Pick::LowestAttack => {
            let mut best: Option<(InstanceId, i32)> = None;
            for id in pool {
                let Some(attack) = board_attack(engine, state, id) else {
                    continue;
                };
                if best.is_none_or(|(_, current)| attack < current) {
                    best = Some((id, attack));
                }
            }
            best.map(|(id, _)| vec![id]).unwrap_or_default()
        }
        // 同攻关键词差异只服务战斗开始时的贝尔裁决，光环求值不使用。
        Pick::TiedAttackKeywordDiff => Vec::new(),
        // 链式传播只发生在战斗内，光环求值不使用。
        Pick::Chain => Vec::new(),
    }
}

fn board_attack(engine: &Engine, state: &GameState, id: InstanceId) -> Option<i32> {
    state
        .players
        .iter()
        .flat_map(|player| player.board.iter())
        .find(|minion| minion.instance_id == id)
        .map(|minion| combat::effective_attack(&engine.catalog, minion))
}

fn board_health(engine: &Engine, state: &GameState, id: InstanceId) -> Option<i32> {
    state
        .players
        .iter()
        .flat_map(|player| player.board.iter())
        .find(|minion| minion.instance_id == id)
        .map(|minion| combat::effective_health(&engine.catalog, minion))
}

fn aura_ctx(seat: Seat, source: Option<InstanceId>) -> EffectCtx {
    EffectCtx {
        seat,
        source,
        target: None,
        event_target: None,
        secondary_target: None,
        golden: false,
        level_override: None,
    }
}

/// 光环来源卡 id：棋盘随从取自身卡 id，英雄取英雄卡 id；缺失时为空串。
fn aura_card_id(player: &PlayerState, source: Option<InstanceId>) -> String {
    match source {
        Some(id) => player
            .board
            .iter()
            .find(|minion| minion.instance_id == id)
            .map(|minion| minion.card_id.clone())
            .unwrap_or_default(),
        None => player.hero.clone().unwrap_or_default(),
    }
}

/// 一段光环效果对攻防的增量；只有 `ModifyStats` 产生数值，关键词贡献为 0。
///
/// 与 [`accumulate`] 共用同一套计算（含金色 ×2），保证逐来源之和恒等于聚合层。
fn stat_delta(effect: &Effect, scale: i32, golden: bool) -> (i32, i32) {
    let Op::ModifyStats = effect.op else {
        return (0, 0);
    };
    let Params::ModifyStats(params) = &effect.params else {
        return (0, 0);
    };
    let multiplier = if golden { 2 } else { 1 };
    (
        params
            .attack
            .unwrap_or(0)
            .saturating_add(params.per_attack.unwrap_or(0).saturating_mul(scale))
            .saturating_mul(multiplier),
        params
            .health
            .unwrap_or(0)
            .saturating_add(params.per_health.unwrap_or(0).saturating_mul(scale))
            .saturating_mul(multiplier),
    )
}

/// 把一段光环效果累加到目标派生值上；关键词幂等，数值相加。
///
/// `scale` 是群聚计数：基础 `attack`/`health` 之外，每个被计入的「其他同玩法
/// 友方随从」再加一次 `perAttack`/`perHealth`。`golden` 为真时整段数值产出
/// ×2，`scale` 与条件不变。
fn accumulate(effect: &Effect, target: &mut AuraEffect, scale: i32, golden: bool) {
    let multiplier = if golden { 2 } else { 1 };
    match effect.op {
        Op::ModifyStats => match &effect.params {
            Params::ModifyStats(params) => {
                let contribution = params
                    .attack
                    .unwrap_or(0)
                    .saturating_add(params.per_attack.unwrap_or(0).saturating_mul(scale));
                target.attack = target
                    .attack
                    .saturating_add(contribution.saturating_mul(multiplier));
                let contribution = params
                    .health
                    .unwrap_or(0)
                    .saturating_add(params.per_health.unwrap_or(0).saturating_mul(scale));
                target.health = target
                    .health
                    .saturating_add(contribution.saturating_mul(multiplier));
            }
            _ => return,
        },
        Op::GrantKeyword => {
            let Params::GrantKeyword(params) = &effect.params else {
                return;
            };
            let keyword = &params.keyword;
            // 与 `exec.rs` 的 GrantKeyword 分支一致：`armor N` 的层数写进
            // 关键词位图，多个光环来源的减伤自动累加。
            let name = keyword.keyword.as_str();
            let layer = keyword.value.or(params.value);
            match (name, layer) {
                (combat::ARMOR, Some(count)) => {
                    target.keywords.insert(&format!(
                        "{} {}",
                        combat::ARMOR,
                        count.saturating_mul(multiplier)
                    ));
                }
                _ => {
                    target.keywords.insert(name);
                }
            }
        }
        // 解析层已限制光环只能使用上述两个原语；其余按无效果处理。
        _ => return,
    }
    target.floor_one = true;
}
