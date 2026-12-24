//! 对局状态模型。
//!
//! 所有集合使用 `BTreeMap` / `BTreeSet` / `Vec`，保证遍历顺序确定；
//! 状态中只含整数，不含浮点、时间或地址。

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::achievements::Achievement;
use crate::data::{Catalog, Era, Playstyle, SkillId};
use crate::effects::Duration;
use crate::rng::RngStreams;

pub use crate::settle::Pairing;

/// 座位号，0..8。
pub type Seat = u8;

/// 随从实例编号，由 `GameState::next_instance_id` 单调分配。
pub type InstanceId = u64;

/// 对局阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Lobby,
    Recruit,
    Combat,
    Settle,
    GameOver,
}

/// 临时属性修正；`Combat` 结束后清除。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Modifier {
    pub attack: i32,
    pub health: i32,
    pub duration: Duration,
}

/// 随从单项属性（攻击或生命）的分层数值。
///
/// 各层语义：`initial` 为基础值，`growth` 为可移除的成长增量，
/// `permanent` 为不可移除的永久增量，`turn` 为本回合临时增量，
/// `aura` 为光环派生增量，`chain` 为量子链派生增量。`current` 为当前实际值，
/// 与各层之和（[`StatComponent::layers`]）的差即已受伤害。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StatComponent {
    pub initial: i32,
    pub growth: i32,
    pub permanent: i32,
    pub turn: i32,
    pub aura: i32,
    pub chain: i32,
    pub current: i32,
}

impl StatComponent {
    /// 以基础值创建；各层增量为 0，当前值等于基础值。
    pub fn new(initial: i32) -> Self {
        Self {
            initial,
            growth: 0,
            permanent: 0,
            turn: 0,
            aura: 0,
            chain: 0,
            current: initial,
        }
    }

    /// 各层增量之和，即未受伤时的应有值。
    pub fn layers(&self) -> i32 {
        self.initial
            .saturating_add(self.growth)
            .saturating_add(self.permanent)
            .saturating_add(self.turn)
            .saturating_add(self.aura)
            .saturating_add(self.chain)
    }

    /// 已受伤害；复生等情况下可为负。
    pub fn damage(&self) -> i32 {
        self.layers().saturating_sub(self.current)
    }

    /// 成长增量与当前值同时增加。
    pub fn add_growth(&mut self, delta: i32) {
        self.growth = self.growth.saturating_add(delta);
        self.current = self.current.saturating_add(delta);
    }

    /// 永久增量与当前值同时增加。
    pub fn add_permanent(&mut self, delta: i32) {
        self.permanent = self.permanent.saturating_add(delta);
        self.current = self.current.saturating_add(delta);
    }

    /// 本回合临时增量与当前值同时增加。
    pub fn add_turn(&mut self, delta: i32) {
        self.turn = self.turn.saturating_add(delta);
        self.current = self.current.saturating_add(delta);
    }

    /// 按差值把光环层更新到 `value`，当前值同步变化。
    pub fn set_aura(&mut self, value: i32) {
        let delta = value.saturating_sub(self.aura);
        self.aura = value;
        self.current = self.current.saturating_add(delta);
    }

    /// 按差值把量子链层更新到 `value`，当前值同步变化。
    ///
    /// 与光环层一样整体重算；解除链接时把该层清零即可恢复自身数值。
    pub fn set_chain(&mut self, value: i32) {
        let delta = value.saturating_sub(self.chain);
        self.chain = value;
        self.current = self.current.saturating_add(delta);
    }

    /// 清除本回合临时增量。
    pub fn clear_turn(&mut self) {
        self.add_turn(self.turn.saturating_neg());
    }

    /// 移除成长增量；永久增量不受影响。
    pub fn remove_growth(&mut self) {
        self.add_growth(self.growth.saturating_neg());
    }

    /// 移除永久增量；成长增量不受影响。
    pub fn remove_permanent(&mut self) {
        self.add_permanent(self.permanent.saturating_neg());
    }

    /// 按差值把基础值更新到 `value`，当前值同步变化。
    pub fn set_initial(&mut self, value: i32) {
        let delta = value.saturating_sub(self.initial);
        self.initial = value;
        self.current = self.current.saturating_add(delta);
    }

    /// 只扣减当前值；负数伤害按 0 处理。
    pub fn apply_damage(&mut self, amount: i32) {
        self.current = self.current.saturating_sub(amount.max(0));
    }

    /// 只设置当前值，允许偏离层和（复生）。
    pub fn revive_to(&mut self, value: i32) {
        self.current = value;
    }

    /// 当前值的非负形式，用于展示。
    pub fn current_non_negative(&self) -> i32 {
        self.current.max(0)
    }
}

/// 随从的攻击与生命分层数值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MinionStats {
    pub attack: StatComponent,
    pub health: StatComponent,
}

impl MinionStats {
    /// 以攻击、生命的基础值创建，两层增量均为 0。
    pub fn new(attack: i32, health: i32) -> Self {
        Self {
            attack: StatComponent::new(attack),
            health: StatComponent::new(health),
        }
    }
}

/// 来源账本中的分层，与 [`StatComponent`] 的增量层一一对应。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatSourceLayer {
    /// 可移除的成长；展示时并入永久层。
    Growth,
    Permanent,
    Turn,
    /// 光环重算时整体替换。
    Aura,
}

/// 规则引擎内部结算、不对应某张卡牌效果的系统来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatSystemSource {
    Evolve,
    Breed,
    Contagion,
    Revive,
    Recall,
    CombatGrowth,
    AuraFloor,
    Unknown,
}

/// 一条属性增量的来源；卡牌与技能都可能缺失。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatSourceOrigin {
    Card {
        card_id: Option<String>,
        skill_id: Option<SkillId>,
    },
    System(StatSystemSource),
}

/// 随从属性账本中的一条来源记录。
///
/// 只服务展示，不参与规则判定，也不进入 `state_hash`；
/// 数值语义仍以 [`StatComponent`] 的各层为准。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatSource {
    pub layer: StatSourceLayer,
    pub origin: StatSourceOrigin,
    pub attack: i32,
    pub health: i32,
}

/// 某个棋盘实例当前生效的光环派生值。
///
/// 光环只存在于派生缓存中，绝不写入 [`MinionInstance`] 的持久实例或
/// `granted`；战斗快照折叠时才临时并入克隆。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AuraEffect {
    pub attack: i32,
    pub health: i32,
    pub keywords: crate::keyword::KeywordSet,
    /// 受到任一光环作用；用于战斗快照的生命下限 1。
    pub floor_one: bool,
}

/// 单张贴光环卡的逐实例增量；同名光环卡合并为一行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuraSource {
    pub card_id: String,
    pub attack: i32,
    pub health: i32,
}

/// 解析卡牌的基础攻防；金色按卡面 ×2。
///
/// 衍生物与生成卡同样在 `cards` 中，按 `in_shop_pool` 区分仅影响入池，不影响取值。
/// 「金色 ×2」规则只在这里实现，`MinionInstance::new` 与三连升金共用。
pub(crate) fn base_stats(catalog: &Catalog, card_id: &str, golden: bool) -> Option<(i32, i32)> {
    let card = catalog.cards.get(card_id)?;
    let (attack, health) = (card.attack.unwrap_or(0), card.health.unwrap_or(0));
    Some(if golden {
        (attack.saturating_mul(2), health.saturating_mul(2))
    } else {
        (attack, health)
    })
}

/// 棋盘上的随从实例。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinionInstance {
    pub instance_id: InstanceId,
    pub card_id: String,
    pub golden: bool,
    /// 该实例创建时实际从共享牌池扣除的份数。
    ///
    /// 普通随从为 0 或 1；金色为其 3 张合成材料的合计，取值 0–3。
    /// 未从公共池取得的副本（复制、三连奖励、回收等）为 0，出售时不退还份数。
    pub pool_copies: u8,
    /// 攻击与生命的分层构成，`current` 为战斗与视图读取的当前量。
    pub stats: MinionStats,
    /// 各层属性增量的来源账本；只服务展示，不参与规则判定。
    pub stat_sources: Vec<StatSource>,
    pub breed: i32,
    pub breed_applied: i32,
    pub contagion: i32,
    pub granted: Vec<(String, Duration)>,
    /// 完全吸收转移来的亡语技能；与卡面技能一起参与死亡触发。
    /// 允许重复，重复条目各自触发一次。
    pub granted_skills: Vec<(SkillId, Duration)>,
    /// 招募阶段承受致命伤害前的当前生命；由吸收取值，结算后清空。
    /// 只服务离场吸收，不参与规则判定，也不进入 `state_hash`。
    pub recruit_pre_kill_health: Option<i32>,
    /// 被压制的关键词；同名词来自卡面、授予或光环都不再生效。
    pub revoked: Vec<(String, Duration)>,
    pub shield_used: bool,
    pub reborn_used: bool,
    /// 潜行是否已被打破；没有潜行关键词时无意义。
    pub stealth_broken: bool,
    /// 复苏是否已使用；与 `reborn_used` 独立。
    pub revive_used: bool,
    /// 潜伏爆发是否已使用；爆发每场最多一次。
    pub latent_used: bool,
    /// 延迟战吼是否已在某场战斗开始时结算；每个实例只结算一次。
    pub delayed_battlecry_used: bool,
    pub attacks_left: u8,
    pub cannot_attack: bool,
    /// 量子纠缠：与之建立链接的随从实例；任一方离场即解除。
    pub entangled_with: Option<InstanceId>,
    /// 量子纠缠的停攻标记：链接来源死亡后，本随从下一轮攻击被跳过。
    pub entangle_stun: bool,
    /// 波粒二象性容器在本回合选中的被持有技能；仅在持有容器时使用。
    pub duality_choice: Option<SkillId>,
    /// 量子链：与之建立链接的友方随从实例；双向保存，任一方离场即解除。
    pub chain_with: Option<InstanceId>,
    /// 战斗内被沉默：全部技能与关键词失效，战斗结束清除。
    pub silenced: bool,
    /// 战斗内被冻结：整场不能主动攻击，仍可被攻击与反击。
    pub frozen: bool,
    /// 本场战斗内免疫获得新的传染层；战斗结束清除。
    pub contagion_immune: bool,
}

impl MinionInstance {
    /// 按目录解析卡面攻防；token 取注册表数值，普通卡取卡牌攻防，金色 ×2。
    pub fn new(catalog: &Catalog, instance_id: InstanceId, card_id: &str, golden: bool) -> Self {
        let (attack, health) = base_stats(catalog, card_id, golden).unwrap_or((0, 0));
        Self {
            instance_id,
            card_id: card_id.to_string(),
            golden,
            pool_copies: 0,
            stats: MinionStats::new(attack, health),
            stat_sources: Vec::new(),
            breed: 0,
            breed_applied: 0,
            contagion: 0,
            granted: Vec::new(),
            granted_skills: Vec::new(),
            recruit_pre_kill_health: None,
            revoked: Vec::new(),
            shield_used: false,
            reborn_used: false,
            stealth_broken: false,
            revive_used: false,
            latent_used: false,
            delayed_battlecry_used: false,
            attacks_left: 0,
            cannot_attack: false,
            entangled_with: None,
            entangle_stun: false,
            duality_choice: None,
            chain_with: None,
            silenced: false,
            frozen: false,
            contagion_immune: false,
        }
    }

    /// 压制一个关键词；同名保留时长更长的版本，`Instant` 不入账。
    pub fn revoke_keyword(&mut self, name: &str, duration: Duration) {
        if duration == Duration::Instant {
            return;
        }
        if let Some(existing) = self
            .revoked
            .iter_mut()
            .find(|(existing, _)| keyword_base(existing) == name)
        {
            if duration_rank(duration) > duration_rank(existing.1) {
                existing.1 = duration;
            }
            return;
        }
        self.revoked.push((name.to_string(), duration));
    }

    /// 该关键词是否正被压制；按基名匹配 `armor N` 这类带层数的词。
    pub fn is_keyword_revoked(&self, name: &str) -> bool {
        self.revoked.iter().any(|(revoked, duration)| {
            *duration != Duration::Instant && keyword_base(revoked) == keyword_base(name)
        })
    }

    /// 读取攻击力：`current` 的非负值。
    pub fn attack(&self) -> i32 {
        self.stats.attack.current_non_negative()
    }

    /// 读取生命值，下限 0。
    pub fn health(&self) -> i32 {
        self.stats.health.current_non_negative()
    }

    pub fn stats_view(&self) -> &MinionStats {
        &self.stats
    }

    pub fn stats_view_mut(&mut self) -> &mut MinionStats {
        &mut self.stats
    }

    /// 记录一条属性增量来源；同 `(layer, origin)` 合并累加，增量为 0 时忽略。
    pub fn record_stat_source(
        &mut self,
        layer: StatSourceLayer,
        origin: StatSourceOrigin,
        attack: i32,
        health: i32,
    ) {
        if attack == 0 && health == 0 {
            return;
        }
        if let Some(existing) = self
            .stat_sources
            .iter_mut()
            .find(|source| source.layer == layer && source.origin == origin)
        {
            existing.attack = existing.attack.saturating_add(attack);
            existing.health = existing.health.saturating_add(health);
            return;
        }
        self.stat_sources.push(StatSource {
            layer,
            origin,
            attack,
            health,
        });
    }

    /// 移除成长层来源；永久层不受影响。
    pub fn remove_growth_sources(&mut self) {
        self.stat_sources
            .retain(|source| source.layer != StatSourceLayer::Growth);
    }

    /// 移除永久层来源；成长层不受影响。
    pub fn remove_permanent_sources(&mut self) {
        self.stat_sources
            .retain(|source| source.layer != StatSourceLayer::Permanent);
    }

    /// 移除本回合临时来源。
    pub fn clear_turn_sources(&mut self) {
        self.stat_sources
            .retain(|source| source.layer != StatSourceLayer::Turn);
    }

    /// 用新的光环来源整体替换旧的光环来源。
    pub fn replace_aura_sources(&mut self, sources: Vec<StatSource>) {
        self.stat_sources
            .retain(|source| source.layer != StatSourceLayer::Aura);
        self.stat_sources.extend(sources);
    }
}

/// 关键词的基名：`armor 2` → `armor`，`taunt` → `taunt`。
pub(crate) fn keyword_base(name: &str) -> &str {
    name.split_whitespace().next().unwrap_or(name)
}

fn duration_rank(duration: Duration) -> u8 {
    match duration {
        Duration::Instant | Duration::Aura => 0,
        Duration::Combat => 1,
        Duration::Permanent => 2,
    }
}

/// 商店中的一个卡槽。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopSlot {
    /// 这次出现的卡牌实例编号；买入后由手牌沿用。
    pub instance_id: InstanceId,
    pub card_id: String,
    pub frozen: bool,
}

/// 手牌中的一张卡。
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::large_enum_variant,
    reason = "随从牌持有完整状态，效果牌只有身份；手牌数量小，不为体量差引入间接层"
)]
pub enum HandCard {
    /// 随从牌：编号、卡牌、金色标记与全部状态都在随从实例上。
    Minion(MinionInstance),
    /// 效果牌：只有身份与「三连奖励」锁定的发现星级。
    Effect {
        instance_id: InstanceId,
        card_id: String,
        reward_level: Option<u8>,
    },
}

impl HandCard {
    /// 按卡牌目录构造一张无状态的效果牌。
    pub fn effect(instance_id: InstanceId, card_id: &str) -> Self {
        Self::Effect {
            instance_id,
            card_id: card_id.to_string(),
            reward_level: None,
        }
    }

    pub fn card_id(&self) -> &str {
        match self {
            Self::Minion(minion) => &minion.card_id,
            Self::Effect { card_id, .. } => card_id,
        }
    }

    pub fn instance_id(&self) -> InstanceId {
        match self {
            Self::Minion(minion) => minion.instance_id,
            Self::Effect { instance_id, .. } => *instance_id,
        }
    }

    pub fn golden(&self) -> bool {
        match self {
            Self::Minion(minion) => minion.golden,
            Self::Effect { .. } => false,
        }
    }

    pub fn reward_level(&self) -> Option<u8> {
        match self {
            Self::Minion(_) => None,
            Self::Effect { reward_level, .. } => *reward_level,
        }
    }

    pub fn minion(&self) -> Option<&MinionInstance> {
        match self {
            Self::Minion(minion) => Some(minion),
            Self::Effect { .. } => None,
        }
    }

    pub fn minion_mut(&mut self) -> Option<&mut MinionInstance> {
        match self {
            Self::Minion(minion) => Some(minion),
            Self::Effect { .. } => None,
        }
    }
}

/// 七下西洋的航程状态。
///
/// 激活回合记为第 1 个航行回合；每回合战斗结算后 `remaining` 减 1，
/// 收益累加到 `pending`；减到 0 后的下一个招募阶段开始一次性到账并清空。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SevenVoyagesState {
    /// 剩余航行回合数；为 0 时等待到账。
    pub remaining: u8,
    /// 已累计、尚未到账的金币。
    pub pending: u16,
    /// 本次航程总回合数，供视图展示。
    pub total: u8,
}

/// 本局成就进度。
///
/// 每个成就本局最多触发一次；不同成就之间不设每局总数上限。
/// 状态参与 `state_hash`，同一操作序列重放结果一致。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AchievementProgress {
    /// 本局已触发的成就。
    pub unlocked: BTreeSet<Achievement>,
    /// 累计成长结算次数（生物进化）；招募、回合开始与战斗内成长都计入。
    pub growth_events: u8,
    /// 获得过成长的随从 `subtype`（有教无类）。
    pub grown_subtypes: BTreeSet<String>,
    /// 下一次回合开始时额外发放的金币（人类一小步）。
    pub next_turn_gold_bonus: u8,
    /// 机械随从费用减免生效的回合号（机器轰鸣）。
    pub machine_discount_turn: Option<u8>,
}

/// 单个玩家的状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerState {
    pub seat: Seat,
    pub hp: i32,
    pub gold: u8,
    /// 每回合发放金币的永久加成（金币经济卡提供）。
    pub gold_cap_bonus: u8,
    /// 未偿还的借款总额；还清后归零。
    pub gold_debt: u16,
    /// 每回合开始自动偿还的借款金额。
    pub gold_debt_installment: u8,
    /// 本回合开始阶段结算出的金币收益；基础金币发放完成后统一叠加。
    pub pending_gold_gain: u16,
    /// 本回合通过购买、刷新、升时代与主动技能实际扣掉的金币；时间倒流返还后清零。
    pub gold_spent_this_turn: u16,
    /// 本回合开局发放并到手的金币总量，用于客户端显示「剩余/上限」。
    ///
    /// 包含金币曲线、金币上限加成、成就奖励、七下西洋到账、回合开始效果收益与借款扣款；
    /// 回合内出售等额外收入不计入。只用于展示，不参与规则判断，因此不写入 `state_hash`。
    pub turn_gold_total: u8,
    pub era: Era,
    /// 进入当前时代的回合号；升级费用按它与当前回合的差值递减。
    pub era_start_turn: u8,
    pub shop: Vec<Option<ShopSlot>>,
    pub board: Vec<MinionInstance>,
    pub hand: Vec<HandCard>,
    pub hero: Option<String>,
    pub hero_uses: BTreeMap<String, u8>,
    /// 棋盘随从主动技能的本回合使用次数：键为（随从实例，技能 id）。
    pub minion_uses: BTreeMap<(InstanceId, String), u8>,
    pub damage_dealt: i32,
    pub eliminated: bool,
    /// 本回合的首次刷新是否尚未触发 `OnFirstRefresh`。
    pub first_refresh_pending: bool,
    /// 本回合是否已提交 `EndRecruit`（本玩家结束招募）；全员结束或超时后才进入 `Combat`。
    pub recruit_done: bool,
    /// 本回合是否冻结过商店。解冻只在冻结的当回合可用，进入下一回合后清零；
    /// 冻结标记本身跨回合保留，只由手动刷新或解冻清除。
    pub froze_this_turn: bool,
    /// 进行中的七下西洋航程；没有航程时为 `None`。
    pub seven_voyages: Option<SevenVoyagesState>,
    /// 本局成就进度。
    pub achievements: AchievementProgress,
}

/// 等待玩家做出的选择。
///
/// `Target` 持有整张手牌的副本用于放弃时原样退回；为保持状态结构简单，
/// 允许该变体比其它变体大。
#[allow(
    clippy::large_enum_variant,
    reason = "Target 持有整张手牌副本，便于放弃时原样退回"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingChoice {
    /// 三连或效果驱动的发现：从 `candidates` 中选一张进入手牌，扣 1 份共享池。
    Discover {
        seat: Seat,
        candidates: Vec<String>,
        source: InstanceId,
    },
    /// 进化：来源随从从 `EVOLVE_CHOICES` 中选一项，`remaining` 为还需选择的次数。
    ///
    /// 进化不算发现：不扣池、不进手牌，结算在来源随从身上完成。
    Evolve {
        seat: Seat,
        source: InstanceId,
        remaining: u8,
    },
    /// 战吼已入场但尚未选定目标。
    ///
    /// `hand_card` 是入场前的原手牌，`hand_index` 是它原来的位置：放弃时原样退回，
    /// 保留成长、护盾与金色标记。`fire_ally_evolve` 表示入场观察者是否推迟到
    /// 目标结算后触发——来源登记了进化待选时为假，由进化结算负责触发。
    Target {
        seat: Seat,
        source: InstanceId,
        hand_card: HandCard,
        hand_index: u8,
        fire_ally_evolve: bool,
    },
    /// 成对效果牌已选定第一个目标，等待第二个目标。
    ///
    /// 卡牌仍留在手牌原位：放弃或超时直接丢弃待选即可，不需要退还；选定第二个
    /// 目标后才移出手牌并结算。`first` 是第一次选定的目标实例。
    PairTarget {
        seat: Seat,
        hand_card: HandCard,
        hand_index: u8,
        first: InstanceId,
    },
}

/// 已打出但敌方部分尚未结算的效果牌。
///
/// 招募阶段没有敌方棋盘，指向敌方的 `OnPlayEffect` 效果落空；这里记下卡牌身份，
/// 在本回合战斗开始时只补算敌方部分（友方部分已按卡面正常结算）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingEffectCard {
    pub seat: Seat,
    pub card_id: String,
    /// 奖励等级；与 [`HandCard::Effect`] 的 `reward_level` 同义。
    pub level_override: Option<u8>,
}

/// 整局对局状态，`state_hash` 的输入。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameState {
    pub turn: u8,
    pub phase: Phase,
    pub players: Vec<PlayerState>,
    pub pool: BTreeMap<String, u16>,
    pub rng: RngStreams,
    pub first_seat: Seat,
    /// 本局启用的 5 个玩法；不含 `Neutral`。
    pub enabled_playstyles: BTreeSet<Playstyle>,
    pub previous_opponent: BTreeMap<Seat, Option<Seat>>,
    pub last_winner: Option<Seat>,
    /// 本回合配对结果，由招募结束写入、结算结束清空。
    pub pairings: Vec<Pairing>,
    /// 本回合打出的敌方效果牌，战斗开始时补算、结算结束清空。
    pub pending_effect_cards: Vec<PendingEffectCard>,
    /// 本回合每名败者将受到的伤害，由战斗结算写入、结算清空。
    pub pending_settle: BTreeMap<Seat, i32>,
    /// 本回合赢下自己战斗的座位（幽灵战获胜计入，平局与失败不计）。
    pub last_won: BTreeSet<Seat>,
    pub pending: VecDeque<PendingChoice>,
    /// 已确定的排名（从第 1 名到末名）；出局者先进入尾部，结束时补齐。
    pub ranking: Vec<Seat>,
    pub next_instance_id: InstanceId,
    /// 按实例编号索引的光环派生值；每次区域变化后全量重算。
    pub auras: BTreeMap<InstanceId, AuraEffect>,
    /// 按实例编号索引的光环逐来源增量；与 `auras` 同生命周期，成对更新。
    pub aura_sources: BTreeMap<InstanceId, Vec<AuraSource>>,
}
