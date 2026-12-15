//! 观测编码：只含玩家可见信息，训练与推理共用。
//!
//! 明确不进入观测：`state.rng`、对手手牌、对手商店、共享牌池余量、未来随机数。

use std::collections::BTreeMap;

use rule_engine::data::Playstyle;
use rule_engine::keyword::{Keyword, parse_keyword};
use rule_engine::state::{Phase, Seat};
use rule_engine::view::{PendingChoiceView, SeatView};
use serde::{Deserialize, Serialize};

use crate::catalog::CardIndex;
use crate::history::History;
use crate::value::CardFacts;

pub const SHOP_SLOTS: usize = 6;
pub const HAND_SLOTS: usize = 10;
pub const BOARD_SLOTS: usize = 7;
pub const SEATS: usize = 8;
/// 每槽位特征数：卡索引、攻击、生命、金色、冻结、有效、份数、三连、光环核心、
/// 边际价值、主导玩法匹配。
pub const SLOT_FEATURES: usize = 11;
/// 份数的归一化分母：三份合一，按 `/3` 压到 `[0, 1]`。
pub const COPIES_DIVISOR: f32 = 3.0;
/// 每个座位摘要的特征数：存活、血量、时代、上阵数、英雄、名次。
pub const PLAYER_FEATURES: usize = 6;
/// 玩法位数：观测里按位 one-hot 写出，位序同 [`Playstyle::ALL`]。
pub const PLAYSTYLE_BITS: usize = Playstyle::ALL.len();
/// 玩法位在框头里的起始下标。
pub const PLAYSTYLE_BASE: usize = 4;
/// 框头特征数：座位、回合、阶段、英雄、玩法位、血量、金币、时代。
pub const HEADER_FEATURES: usize = 8 - 1 + PLAYSTYLE_BITS;
/// 卡牌索引的归一化分母：卡表 432 张，留一倍余量。
pub const CARD_INDEX_DIVISOR: f32 = 512.0;
/// 英雄索引的归一化分母：英雄 32 个，留一倍余量。
pub const HERO_INDEX_DIVISOR: f32 = 64.0;
/// 技能索引的归一化分母：技能 262 个，留一倍余量。
pub const SKILL_INDEX_DIVISOR: f32 = 512.0;
/// 商店可购买性特征数：每槽 1 位。
pub const SHOP_AFFORD_FEATURES: usize = SHOP_SLOTS;
/// 关键词基名位数，位序见 [`rule_engine::keyword::ALL`]。
pub const KEYWORD_BITS: usize = 17;
/// 关键词叠加层数特征：`breed` / `assemble` / `armor`。
pub const KEYWORD_LAYERS: usize = 3;
/// 每个棋盘槽的关键词特征数。
pub const BOARD_KEYWORD_FEATURES: usize = KEYWORD_BITS + KEYWORD_LAYERS;
/// 英雄主动技能槽数（英雄最多两个主动技能）。
pub const HERO_POWER_SLOTS: usize = 2;
/// 英雄技能特征：`(技能索引, 剩余次数, 可用)` × 槽数 + 实际数量。
pub const HERO_POWER_FEATURES: usize = HERO_POWER_SLOTS * 3 + 1;
/// 每个棋盘槽的主动技能特征：`(有, 技能索引, 剩余次数, 可用)`。
pub const ABILITY_FEATURES: usize = 4;
/// 发现候选槽数（发现固定三选一）。
pub const DISCOVER_SLOTS: usize = 3;
/// 发现特征：候选卡索引 + 数量。
pub const DISCOVER_FEATURES: usize = DISCOVER_SLOTS + 1;
/// 目标待选候选数特征。
pub const TARGET_FEATURES: usize = 1;
/// 本回合对手特征：是否有对手 + 座位。
pub const OPPONENT_SEAT_FEATURES: usize = 2;
/// 观测级对手压力特征：时代差、棋盘规模差。
pub const OPPONENT_PRESSURE_FEATURES: usize = 2;
/// 剩余次数的归一化分母：数据中 `uses_per_turn` 上限为 2。
pub const MAX_USES_PER_TURN: f32 = 2.0;
/// 目标候选数的归一化分母：棋盘 7 + 手牌 10 + 商店 6。
pub const MAX_TARGET_CANDIDATES: f32 = 23.0;
/// 关键词叠加层数的归一化分母。
pub const KEYWORD_LAYER_DIVISOR: f32 = 3.0;

/// 单个槽位（商店/手牌/棋盘）的编码。
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    /// 卡牌索引；空槽为 `-1`。
    pub card: i32,
    pub attack: f32,
    pub health: f32,
    pub golden: f32,
    pub frozen: f32,
    /// 1 表示该槽位存在。
    pub valid: f32,
    /// 同名卡在全部可见区域的其他份数 `/ 3`（不含自己），上限 1。
    pub copies: f32,
    /// 同卡总数 ≥2 且该槽自身非金色：1 表示可参与三连。
    pub triple_ready: f32,
    /// 卡牌内容标记的光环来源。
    pub aura_core: f32,
    /// 卡牌规则价值（R3），已归一化到 `[-1, 1]`；缺失卡为 0。
    pub value: f32,
    /// 1 表示该卡命中棋盘当前的主导玩法（R4）。
    pub playstyle_match: f32,
}

/// 一个座位的公开摘要。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Opponent {
    pub alive: f32,
    pub hp: f32,
    pub era: f32,
    pub board_count: f32,
    /// 英雄索引；未选英雄为 `-1`。
    pub hero: i32,
    /// 实时名次；未进入排名为 0。
    pub rank: f32,
    /// 本人亲自见到的最近棋盘；没见过为全 `-1`。
    pub last_board: [i32; BOARD_SLOTS],
}

impl Default for Opponent {
    fn default() -> Self {
        Self {
            alive: 0.0,
            hp: 0.0,
            era: 0.0,
            board_count: 0.0,
            hero: -1,
            rank: 0.0,
            last_board: [-1; BOARD_SLOTS],
        }
    }
}

/// 一个英雄主动技能的编码。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HeroPower {
    /// 技能索引；没有该槽时为 `-1`。
    pub skill: i32,
    /// 剩余次数 `/ 2`。
    pub uses: f32,
    /// 本回合是否可用。
    pub can_use: f32,
}

impl Default for HeroPower {
    fn default() -> Self {
        Self {
            skill: -1,
            uses: 0.0,
            can_use: 0.0,
        }
    }
}

/// 棋盘随从主动技能的编码。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ability {
    /// 1 表示该随从有主动技能。
    pub has: f32,
    /// 技能索引；没有技能为 `-1`。
    pub skill: i32,
    /// 剩余次数 `/ 2`。
    pub uses: f32,
    /// 本回合是否可用。
    pub can_use: f32,
}

impl Default for Ability {
    fn default() -> Self {
        Self {
            has: 0.0,
            skill: -1,
            uses: 0.0,
            can_use: 0.0,
        }
    }
}

/// 一个决策时刻的完整观测。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    pub seat: Seat,
    pub turn: u8,
    /// 阶段编码：0 Lobby、1 Recruit、2 Combat、3 Settle、4 GameOver。
    pub phase: u8,
    pub hero: i32,
    /// 本局启用的玩法位（每局最多 5 个，位序同 [`Playstyle::ALL`]）。
    pub playstyles: u16,
    pub hp: i32,
    pub gold: u8,
    pub era: u8,
    pub shop: [Slot; SHOP_SLOTS],
    pub hand: [Slot; HAND_SLOTS],
    pub board: [Slot; BOARD_SLOTS],
    /// 全部座位的公开摘要，按座位升序；本人也在其中。
    pub players: [Opponent; SEATS],
    /// 待选类型：0 无、1 发现、2 进化、3 目标。
    pub pending: u8,
    /// 商店各槽是否可购买（引擎 affordance 口径）。
    pub shop_buyable: [f32; SHOP_SLOTS],
    /// 棋盘各槽的关键词 multi-hot，位序见 `rule_engine::keyword::ALL`。
    pub board_keywords: [[f32; KEYWORD_BITS]; BOARD_SLOTS],
    /// 棋盘各槽的 `breed` / `assemble` / `armor` 层数，按 `/3` 归一。
    pub board_keyword_layers: [[f32; KEYWORD_LAYERS]; BOARD_SLOTS],
    /// 英雄主动技能。
    pub hero_powers: [HeroPower; HERO_POWER_SLOTS],
    /// 实际拥有的英雄主动技能数。
    pub hero_power_count: u8,
    /// 棋盘各槽的主动技能。
    pub board_abilities: [Ability; BOARD_SLOTS],
    /// 发现待选的候选卡索引；非发现待选为 `-1`。
    pub discover: [i32; DISCOVER_SLOTS],
    /// 发现候选数量。
    pub discover_count: u8,
    /// 目标待选的候选数量。
    pub target_candidates: u8,
    /// 本回合对手座位；未知为 `-1`。
    pub opponent_seat: i8,
    /// 存活对手中最高的时代与本人时代之差 `/ 6`，夹到 `[-1, 1]`；无存活对手为 0。
    ///
    /// 绝对时代特征仍按 `/ 7` 归一；这里是压力差，取合法时代域 `1..=7` 的最大
    /// 跨度 6，使合法输入能走满 `[-1, 1]`，不要按 `/ 7` 改回去。
    pub opponent_era_pressure: f32,
    /// 存活对手中最大的棋盘规模与本人棋盘规模之差 `/ 7`，夹到 `[-1, 1]`；
    /// 无存活对手为 0。
    pub opponent_board_pressure: f32,
}

impl Default for Observation {
    fn default() -> Self {
        Self {
            seat: 0,
            turn: 0,
            phase: 0,
            hero: -1,
            playstyles: 0,
            hp: 0,
            gold: 0,
            era: 0,
            shop: [Slot::default(); SHOP_SLOTS],
            hand: [Slot::default(); HAND_SLOTS],
            board: [Slot::default(); BOARD_SLOTS],
            players: [Opponent::default(); SEATS],
            pending: 0,
            shop_buyable: [0.0; SHOP_SLOTS],
            board_keywords: [[0.0; KEYWORD_BITS]; BOARD_SLOTS],
            board_keyword_layers: [[0.0; KEYWORD_LAYERS]; BOARD_SLOTS],
            hero_powers: [HeroPower::default(); HERO_POWER_SLOTS],
            hero_power_count: 0,
            board_abilities: [Ability::default(); BOARD_SLOTS],
            discover: [-1; DISCOVER_SLOTS],
            discover_count: 0,
            target_candidates: 0,
            opponent_seat: -1,
            opponent_era_pressure: 0.0,
            opponent_board_pressure: 0.0,
        }
    }
}

/// 观测向量的固定长度。
pub const OBS_DIM: usize = HEADER_FEATURES
    + SHOP_SLOTS * SLOT_FEATURES
    + HAND_SLOTS * SLOT_FEATURES
    + BOARD_SLOTS * SLOT_FEATURES
    + SEATS * PLAYER_FEATURES
    + SEATS * BOARD_SLOTS
    + SHOP_AFFORD_FEATURES
    + BOARD_SLOTS * BOARD_KEYWORD_FEATURES
    + HERO_POWER_FEATURES
    + BOARD_SLOTS * ABILITY_FEATURES
    + DISCOVER_FEATURES
    + TARGET_FEATURES
    + OPPONENT_SEAT_FEATURES
    + OPPONENT_PRESSURE_FEATURES;

impl Observation {
    /// 展平成固定顺序的向量；归一化常数见 [`Encoder`]。
    pub fn to_vec(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(OBS_DIM);
        out.push(f32::from(self.seat));
        out.push(f32::from(self.turn) / 20.0);
        out.push(f32::from(self.phase));
        out.push(index_feature(self.hero, HERO_INDEX_DIVISOR));
        for bit in 0..PLAYSTYLE_BITS {
            out.push(f32::from(u8::from(self.playstyles & (1 << bit) != 0)));
        }
        out.push(self.hp as f32 / 40.0);
        out.push(f32::from(self.gold) / 10.0);
        out.push(f32::from(self.era) / 7.0);
        out.push(self.opponent_era_pressure);
        out.push(self.opponent_board_pressure);

        for slot in &self.shop {
            push_slot(&mut out, slot);
        }
        for slot in &self.hand {
            push_slot(&mut out, slot);
        }
        for slot in &self.board {
            push_slot(&mut out, slot);
        }
        for player in &self.players {
            out.push(player.alive);
            out.push(player.hp / 40.0);
            out.push(player.era / 7.0);
            out.push(player.board_count / 7.0);
            out.push(index_feature(player.hero, HERO_INDEX_DIVISOR));
            out.push(player.rank / 8.0);
        }
        for player in &self.players {
            for card in &player.last_board {
                out.push(index_feature(*card, CARD_INDEX_DIVISOR));
            }
        }
        for buyable in &self.shop_buyable {
            out.push(*buyable);
        }
        for (keywords, layers) in self.board_keywords.iter().zip(&self.board_keyword_layers) {
            out.extend_from_slice(keywords);
            out.extend_from_slice(layers);
        }
        for power in &self.hero_powers {
            out.push(index_feature(power.skill, SKILL_INDEX_DIVISOR));
            out.push(power.uses);
            out.push(power.can_use);
        }
        out.push(f32::from(self.hero_power_count));
        for ability in &self.board_abilities {
            out.push(ability.has);
            out.push(index_feature(ability.skill, SKILL_INDEX_DIVISOR));
            out.push(ability.uses);
            out.push(ability.can_use);
        }
        for card in &self.discover {
            out.push(index_feature(*card, CARD_INDEX_DIVISOR));
        }
        out.push(f32::from(self.discover_count));
        out.push(f32::from(self.target_candidates) / MAX_TARGET_CANDIDATES);
        out.push(f32::from(u8::from(self.opponent_seat >= 0)));
        out.push(if self.opponent_seat >= 0 {
            f32::from(self.opponent_seat) / 7.0
        } else {
            -1.0
        });
        debug_assert_eq!(out.len(), OBS_DIM);
        out
    }
}

fn push_slot(out: &mut Vec<f32>, slot: &Slot) {
    out.push(index_feature(slot.card, CARD_INDEX_DIVISOR));
    out.push(slot.attack / 50.0);
    out.push(slot.health / 50.0);
    out.push(slot.golden);
    out.push(slot.frozen);
    out.push(slot.valid);
    out.push(slot.copies);
    out.push(slot.triple_ready);
    out.push(slot.aura_core);
    out.push(slot.value);
    out.push(slot.playstyle_match);
}

/// 槽位的扩展特征：有效位、份数、三连组件、光环核心、边际价值与主导玩法匹配。
///
/// `count` 是全部可见区域内同名卡的总份数（含该槽自身），`triple_count` 是
/// 其中可参与三连的副本数（非金色随从，含该槽自身；`in_shop_pool: false` 的
/// 召唤物同样计入，与规则引擎口径一致）。`dominant` 是
/// 棋盘当前的主导玩法下标；为空时所有槽位的玩法匹配位都写 0。空卡返回全零；
/// 未知卡 `valid = 1`、其余扩展为 0。棋盘编码与在线观测共用，避免口径漂移。
pub fn slot_extended(
    card_id: &str,
    golden: bool,
    count: u32,
    triple_count: u32,
    dominant: Option<usize>,
    facts: &CardFacts,
) -> Slot {
    if card_id.is_empty() {
        return Slot::default();
    }
    let Some(fact) = facts.get(card_id) else {
        return Slot {
            valid: 1.0,
            ..Slot::default()
        };
    };
    let others = count.saturating_sub(1);
    Slot {
        valid: 1.0,
        copies: (others as f32 / COPIES_DIVISOR).min(1.0),
        triple_ready: f32::from(u8::from(fact.minion && !golden && triple_count >= 2)),
        aura_core: f32::from(u8::from(fact.aura_core)),
        value: fact.value,
        playstyle_match: f32::from(u8::from(
            dominant.is_some_and(|position| fact.matches(position)),
        )),
        ..Slot::default()
    }
}

/// 棋盘上 `play:` 归属出现次数最多的玩法下标；并列取枚举序靠前者。
/// 棋盘没有带玩法的随从时返回 `None`。
pub fn dominant_playstyle<'a>(
    cards: impl IntoIterator<Item = &'a str>,
    facts: &CardFacts,
) -> Option<usize> {
    let mut counts = [0u32; Playstyle::ALL.len()];
    for card_id in cards {
        if let Some(fact) = facts.get(card_id) {
            for (position, count) in counts.iter_mut().enumerate() {
                if fact.matches(position) {
                    *count += 1;
                }
            }
        }
    }
    let best = counts.iter().copied().max().unwrap_or(0);
    if best == 0 {
        return None;
    }
    counts.iter().position(|count| *count == best)
}

/// 对手压力：存活对手中最高的时代/棋盘规模与本人的差值，归一化后夹到 [-1, 1]。
///
/// 时代合法域 `1..=7`，最大跨度为 6，故时代差 `/ 6`；棋盘 `0..=7`，最大跨度为
/// 7，故棋盘规模差 `/ 7`。两者都能在合法数据下吃满 `[-1, 1]`。
/// 自身口径与对手同源，都取 `view.players` 里按座位索引的公开摘要；找不到本人
/// 摘要时时代回退 `self_view.era`、棋盘回退 0。没有存活对手时两维为 0。
fn opponent_pressure(view: &SeatView) -> (f32, f32) {
    let mut self_era = view.self_view.era;
    let mut self_board = 0u8;
    let mut era = None::<u8>;
    let mut board = None::<u8>;
    for summary in &view.players {
        if summary.seat == view.seat {
            self_era = summary.era;
            self_board = summary.board_count;
            continue;
        }
        if !summary.alive {
            continue;
        }
        era = Some(era.map_or(summary.era, |value| value.max(summary.era)));
        board = Some(board.map_or(summary.board_count, |value| value.max(summary.board_count)));
    }
    let era_gap = era.map_or(0.0, |value| (f32::from(value) - f32::from(self_era)) / 6.0);
    let board_gap = board.map_or(0.0, |value| {
        (f32::from(value) - f32::from(self_board)) / 7.0
    });
    (era_gap.clamp(-1.0, 1.0), board_gap.clamp(-1.0, 1.0))
}

/// 索引特征：存在时为 `(index + 1) / divisor`，落在 `(0, 1]`；缺失为 0。
///
/// 索引原是原始整数直接写出（卡到 431、玩法掩码到 8191），主干第一层会被
/// 几千量级的输入打爆，初始策略退化成单一动作类别。
fn index_feature(index: i32, divisor: f32) -> f32 {
    if index < 0 {
        0.0
    } else {
        (index as f32 + 1.0) / divisor
    }
}

/// 把视图编码成观测。
#[derive(Debug, Clone)]
pub struct Encoder {
    index: CardIndex,
    facts: CardFacts,
}

impl Encoder {
    pub fn new(index: CardIndex, facts: CardFacts) -> Self {
        Self { index, facts }
    }

    pub fn index(&self) -> &CardIndex {
        &self.index
    }

    pub fn facts(&self) -> &CardFacts {
        &self.facts
    }

    pub fn encode(&self, view: &SeatView, history: &History) -> Observation {
        let me = &view.self_view;

        // 份数按同卡全量计数；三连只统计非金色随从副本（含非池召唤物，规则引擎口径）。
        let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
        let mut triple_counts: BTreeMap<&str, u32> = BTreeMap::new();
        let shop_ids = me
            .shop
            .iter()
            .filter_map(|slot| slot.card_id.as_deref().map(|card_id| (card_id, false)));
        let hand_ids = me
            .hand
            .iter()
            .map(|slot| (slot.card_id.as_str(), slot.golden));
        let board_ids = me
            .board
            .iter()
            .map(|slot| (slot.card_id.as_str(), slot.golden));
        for (card_id, golden) in shop_ids.chain(hand_ids).chain(board_ids) {
            if card_id.is_empty() {
                continue;
            }
            *counts.entry(card_id).or_default() += 1;
            let eligible = !golden && self.facts.get(card_id).is_some_and(|fact| fact.minion);
            if eligible {
                *triple_counts.entry(card_id).or_default() += 1;
            }
        }
        let count_of = |card_id: &str| counts.get(card_id).copied().unwrap_or(0);
        let triple_count_of = |card_id: &str| triple_counts.get(card_id).copied().unwrap_or(0);
        // 主导玩法只看本人棋盘；商店与手牌的玩法匹配位都按它计算。
        let dominant = dominant_playstyle(
            me.board.iter().map(|slot| slot.card_id.as_str()),
            &self.facts,
        );

        let mut shop = [Slot::default(); SHOP_SLOTS];
        for (target, slot) in shop.iter_mut().zip(&me.shop) {
            if let Some(card_id) = slot.card_id.as_deref() {
                let extended = slot_extended(
                    card_id,
                    false,
                    count_of(card_id),
                    triple_count_of(card_id),
                    dominant,
                    &self.facts,
                );
                *target = Slot {
                    card: self.index.card(card_id),
                    frozen: f32::from(u8::from(slot.frozen)),
                    valid: extended.valid,
                    copies: extended.copies,
                    triple_ready: extended.triple_ready,
                    aura_core: extended.aura_core,
                    value: extended.value,
                    playstyle_match: extended.playstyle_match,
                    ..Slot::default()
                };
            }
        }

        let mut hand = [Slot::default(); HAND_SLOTS];
        for (target, slot) in hand.iter_mut().zip(&me.hand) {
            let extended = slot_extended(
                &slot.card_id,
                slot.golden,
                count_of(&slot.card_id),
                triple_count_of(&slot.card_id),
                dominant,
                &self.facts,
            );
            *target = Slot {
                card: self.index.card(&slot.card_id),
                attack: slot.attack.unwrap_or(0) as f32,
                health: slot.health.unwrap_or(0) as f32,
                golden: f32::from(u8::from(slot.golden)),
                frozen: 0.0,
                valid: extended.valid,
                copies: extended.copies,
                triple_ready: extended.triple_ready,
                aura_core: extended.aura_core,
                value: extended.value,
                playstyle_match: extended.playstyle_match,
            };
        }

        let mut board = [Slot::default(); BOARD_SLOTS];
        for (target, slot) in board.iter_mut().zip(&me.board) {
            let extended = slot_extended(
                &slot.card_id,
                slot.golden,
                count_of(&slot.card_id),
                triple_count_of(&slot.card_id),
                dominant,
                &self.facts,
            );
            *target = Slot {
                card: self.index.card(&slot.card_id),
                attack: slot.attack as f32,
                health: slot.health as f32,
                golden: f32::from(u8::from(slot.golden)),
                frozen: 0.0,
                valid: extended.valid,
                copies: extended.copies,
                triple_ready: extended.triple_ready,
                aura_core: extended.aura_core,
                value: extended.value,
                playstyle_match: extended.playstyle_match,
            };
        }

        let mut players = [Opponent::default(); SEATS];
        for summary in &view.players {
            let seat = usize::from(summary.seat);
            if seat >= SEATS {
                continue;
            }
            players[seat] = Opponent {
                alive: f32::from(u8::from(summary.alive)),
                hp: summary.hp as f32,
                era: f32::from(summary.era),
                board_count: f32::from(summary.board_count),
                hero: summary
                    .hero_card_id
                    .as_deref()
                    .map(|id| self.index.hero(id))
                    .unwrap_or(-1),
                rank: summary.rank.map(f32::from).unwrap_or(0.0),
                last_board: history.board(summary.seat),
            };
        }

        // 可购买性取引擎 affordance，不按金币自行推算，避免与引擎判定分叉。
        let mut shop_buyable = [0.0f32; SHOP_SLOTS];
        for (target, slot) in shop_buyable.iter_mut().zip(&me.shop) {
            let buyable = me
                .affordances
                .shop_slots
                .iter()
                .find(|affordance| affordance.index == slot.index)
                .is_some_and(|affordance| affordance.buyable);
            *target = f32::from(u8::from(buyable));
        }

        let mut board_keywords = [[0.0f32; KEYWORD_BITS]; BOARD_SLOTS];
        let mut board_keyword_layers = [[0.0f32; KEYWORD_LAYERS]; BOARD_SLOTS];
        for (index, minion) in me.board.iter().enumerate().take(BOARD_SLOTS) {
            let (bits, layers) = encode_keywords(&minion.keywords);
            board_keywords[index] = bits;
            board_keyword_layers[index] = layers;
        }

        let mut hero_powers = [HeroPower::default(); HERO_POWER_SLOTS];
        for (target, power) in hero_powers.iter_mut().zip(&me.hero_powers) {
            *target = HeroPower {
                skill: self.index.skill(&power.skill_id),
                uses: f32::from(power.uses_left) / MAX_USES_PER_TURN,
                can_use: f32::from(u8::from(power.can_use)),
            };
        }
        let hero_power_count = me.hero_powers.len().min(HERO_POWER_SLOTS) as u8;

        let mut board_abilities = [Ability::default(); BOARD_SLOTS];
        for (target, minion) in board_abilities.iter_mut().zip(&me.board) {
            if let Some(ability) = minion.abilities.first() {
                *target = Ability {
                    has: 1.0,
                    skill: self.index.skill(&ability.skill_id),
                    uses: f32::from(ability.uses_left) / MAX_USES_PER_TURN,
                    can_use: f32::from(u8::from(ability.can_use)),
                };
            }
        }

        let mut discover = [-1i32; DISCOVER_SLOTS];
        let mut discover_count = 0u8;
        let mut target_candidates = 0u8;
        match me.pending_choices.first() {
            Some(PendingChoiceView::Discover { candidates }) => {
                for (target, card_id) in discover.iter_mut().zip(candidates) {
                    *target = self.index.card(card_id);
                }
                discover_count = candidates.len().min(usize::from(u8::MAX)) as u8;
            }
            Some(PendingChoiceView::Target { candidates, .. })
            | Some(PendingChoiceView::PairTarget { candidates }) => {
                target_candidates = candidates.len().min(usize::from(u8::MAX)) as u8;
            }
            Some(PendingChoiceView::Evolve { .. }) | None => {}
        }

        let (opponent_era_pressure, opponent_board_pressure) = opponent_pressure(view);

        Observation {
            seat: view.seat,
            turn: view.turn,
            phase: phase_code(view.phase),
            hero: me
                .hero_card_id
                .as_deref()
                .map(|id| self.index.hero(id))
                .unwrap_or(-1),
            playstyles: playstyle_mask(&view.enabled_playstyles),
            hp: me.hp,
            gold: me.gold,
            era: me.era,
            shop,
            hand,
            board,
            players,
            pending: pending_code(me.pending_choices.first()),
            shop_buyable,
            board_keywords,
            board_keyword_layers,
            hero_powers,
            hero_power_count,
            board_abilities,
            discover,
            discover_count,
            target_candidates,
            opponent_seat: view.opponent_seat.map(|seat| seat as i8).unwrap_or(-1),
            opponent_era_pressure,
            opponent_board_pressure,
        }
    }
}

fn phase_code(phase: Phase) -> u8 {
    match phase {
        Phase::Lobby => 0,
        Phase::Recruit => 1,
        Phase::Combat => 2,
        Phase::Settle => 3,
        Phase::GameOver => 4,
    }
}

/// 把视图里的关键词字符串编码成「基名位 + 叠加层数」。
///
/// `KeywordSet::names()` 对 `breed` / `assemble` / `armor` 输出带层数的串；
/// 这里按 [`parse_keyword`] 的口径拆开，未知串直接忽略（没有对应位）。
pub fn encode_keywords(names: &[String]) -> ([f32; KEYWORD_BITS], [f32; KEYWORD_LAYERS]) {
    let mut bits = [0.0f32; KEYWORD_BITS];
    let mut layers = [0.0f32; KEYWORD_LAYERS];
    for raw in names {
        let Some((keyword, layer)) = parse_keyword(raw) else {
            continue;
        };
        bits[keyword.index()] = 1.0;
        let layer_slot = match keyword {
            Keyword::Breed => 0,
            Keyword::Assemble => 1,
            Keyword::Armor => 2,
            _ => continue,
        };
        layers[layer_slot] = f32::from(layer) / KEYWORD_LAYER_DIVISOR;
    }
    (bits, layers)
}

fn pending_code(pending: Option<&PendingChoiceView>) -> u8 {
    match pending {
        None => 0,
        Some(PendingChoiceView::Discover { .. }) => 1,
        Some(PendingChoiceView::Evolve { .. }) => 2,
        // 成对目标与单一目标共用同一待选类；动作空间仍是 `ChooseTarget`。
        Some(PendingChoiceView::Target { .. } | PendingChoiceView::PairTarget { .. }) => 3,
    }
}

/// 本局玩法集合的位掩码；位序与 [`Playstyle::ALL`] 一致。
pub fn playstyle_mask(enabled: &[String]) -> u16 {
    let mut mask = 0u16;
    for (bit, playstyle) in Playstyle::ALL.iter().enumerate() {
        if enabled.iter().any(|id| id == playstyle.id()) {
            mask |= 1 << bit;
        }
    }
    mask
}
