//! 状态哈希：对规范化编码做 FNV-1a 64，用于确定性校验。
//!
//! 编码约定：定长整数按小端写入；字符串与集合先写长度前缀；枚举写固定标签；
//! `Option` 先写存在标记。所有遍历都依赖 `BTreeMap` / `BTreeSet` / `Vec`
//! 的确定顺序，不包含地址、时间等非确定内容。随机流状态属于确定性状态，一并计入。

use crate::data::Era;
use crate::effects::Duration;
use crate::events::GameEvent;
use crate::rng::Stream;
use crate::state::{GameState, MinionInstance, Phase, PlayerState, StatComponent};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// 事件序列哈希：按产生顺序累计 [`GameEvent`]，用于重放时比对事件流。
///
/// 与 [`state_hash`] 相同，编码全部走规范化的 [`Hasher`]；调用方必须保证
/// 原始对局与重放以相同顺序、相同粒度调用 [`EventHasher::extend`]。
pub struct EventHasher {
    hasher: Hasher,
}

impl Default for EventHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl EventHasher {
    #[must_use]
    pub fn new() -> Self {
        Self {
            hasher: Hasher::new(),
        }
    }

    pub fn extend(&mut self, events: &[GameEvent]) {
        for event in events {
            self.push(event);
        }
    }

    pub fn push(&mut self, event: &GameEvent) {
        match event {
            GameEvent::TurnStarted { turn } => {
                self.hasher.u8(0);
                self.hasher.u8(*turn);
            }
            GameEvent::PhaseChanged { phase, turn } => {
                self.hasher.u8(1);
                self.hasher.u8(phase_tag(*phase));
                self.hasher.u8(*turn);
            }
            GameEvent::MinionBought {
                seat,
                slot,
                card_id,
            } => {
                self.hasher.u8(2);
                self.hasher.u8(*seat);
                self.hasher.u8(*slot);
                self.hasher.str(card_id);
            }
            GameEvent::MinionSold { seat, minion } => {
                self.hasher.u8(3);
                self.hasher.u8(*seat);
                self.hasher.u64(*minion);
            }
            GameEvent::ShopRolled { seat } => {
                self.hasher.u8(4);
                self.hasher.u8(*seat);
            }
            GameEvent::EraUpgraded { seat, era } => {
                self.hasher.u8(5);
                self.hasher.u8(*seat);
                self.hasher.u8(era_tag(*era));
            }
            GameEvent::TripleFormed {
                seat,
                card_id,
                golden_instance_id,
                sources,
            } => {
                self.hasher.u8(6);
                self.hasher.u8(*seat);
                self.hasher.str(card_id);
                self.hasher.u64(*golden_instance_id);
                self.hasher.len(sources.len());
                for source in sources {
                    self.hasher.u64(*source);
                }
            }
            GameEvent::CardDiscovered { seat, card_id } => {
                self.hasher.u8(7);
                self.hasher.u8(*seat);
                self.hasher.str(card_id);
            }
            GameEvent::DamageTaken { seat, amount } => {
                self.hasher.u8(8);
                self.hasher.u8(*seat);
                self.hasher.i32(*amount);
            }
            GameEvent::PlayerEliminated { seat, place } => {
                self.hasher.u8(9);
                self.hasher.u8(*seat);
                self.hasher.u8(*place);
            }
            GameEvent::MinionPlayed {
                seat,
                card_id,
                minion,
            } => {
                self.hasher.u8(13);
                self.hasher.u8(*seat);
                self.hasher.str(card_id);
                self.hasher.u64(*minion);
            }
            GameEvent::CombatResolved {
                winner,
                loser,
                damage,
            } => {
                self.hasher.u8(10);
                self.hasher.u8(*winner);
                self.hasher.u8(*loser);
                self.hasher.i32(*damage);
            }
            GameEvent::CardBurned { seat, card_id } => {
                self.hasher.u8(14);
                self.hasher.u8(*seat);
                self.hasher.str(card_id);
            }
            GameEvent::CombatDrawn { a, b } => {
                self.hasher.u8(11);
                self.hasher.u8(*a);
                self.hasher.u8(*b);
            }
            GameEvent::GameOver { ranking } => {
                self.hasher.u8(12);
                self.hasher.len(ranking.len());
                for seat in ranking {
                    self.hasher.u8(*seat);
                }
            }
        }
    }

    #[must_use]
    pub fn finish(&self) -> u64 {
        self.hasher.value
    }
}

/// 计算对局状态哈希。
pub fn state_hash(state: &GameState) -> u64 {
    let mut hasher = Hasher::new();

    hasher.u8(state.turn);
    hasher.u8(phase_tag(state.phase));
    hasher.u64(state.first_seat.into());
    hasher.u64(state.next_instance_id);

    hasher.len(state.players.len());
    for player in &state.players {
        hash_player(&mut hasher, player);
    }

    hasher.len(state.pool.len());
    for (card_id, count) in &state.pool {
        hasher.str(card_id);
        hasher.u16(*count);
    }

    for stream in Stream::ALL {
        for word in state.rng.words(stream) {
            hasher.u64(word);
        }
    }

    hasher.len(state.enabled_playstyles.len());
    for playstyle in &state.enabled_playstyles {
        hasher.u8(playstyle.ordinal());
    }

    hasher.len(state.previous_opponent.len());
    for (seat, opponent) in &state.previous_opponent {
        hasher.u8(*seat);
        match opponent {
            Some(seat) => {
                hasher.u8(1);
                hasher.u8(*seat);
            }
            None => hasher.u8(0),
        }
    }

    match state.last_winner {
        Some(seat) => {
            hasher.u8(1);
            hasher.u8(seat);
        }
        None => hasher.u8(0),
    }

    hasher.len(state.pairings.len());
    for pairing in &state.pairings {
        hasher.u8(pairing.a);
        hasher.u8(pairing.b);
        match pairing.ghost {
            Some(seat) => {
                hasher.u8(1);
                hasher.u8(seat);
            }
            None => hasher.u8(0),
        }
    }

    hasher.len(state.pending_effect_cards.len());
    for item in &state.pending_effect_cards {
        hasher.u8(item.seat);
        hasher.str(&item.card_id);
        match item.level_override {
            Some(level) => {
                hasher.u8(1);
                hasher.u8(level);
            }
            None => hasher.u8(0),
        }
    }

    hasher.len(state.pending_settle.len());
    for (seat, damage) in &state.pending_settle {
        hasher.u8(*seat);
        hasher.i32(*damage);
    }

    hasher.len(state.last_won.len());
    for seat in &state.last_won {
        hasher.u8(*seat);
    }

    hasher.len(state.pending.len());
    for choice in &state.pending {
        match choice {
            crate::state::PendingChoice::Discover {
                seat,
                candidates,
                source,
            } => {
                hasher.u8(0);
                hasher.u8(*seat);
                hasher.len(candidates.len());
                for candidate in candidates {
                    hasher.str(candidate);
                }
                hasher.u64(*source);
            }
            crate::state::PendingChoice::Evolve {
                seat,
                source,
                remaining,
            } => {
                hasher.u8(1);
                hasher.u8(*seat);
                hasher.u64(*source);
                hasher.u8(*remaining);
            }
            crate::state::PendingChoice::Target {
                seat,
                source,
                hand_card,
                hand_index,
                fire_ally_evolve,
            } => {
                hasher.u8(2);
                hasher.u8(*seat);
                hasher.u64(*source);
                hasher.str(hand_card.card_id());
                hasher.u8(u8::from(hand_card.golden()));
                hasher.u8(*hand_index);
                hasher.u8(u8::from(*fire_ally_evolve));
            }
            crate::state::PendingChoice::PairTarget {
                seat,
                hand_card,
                hand_index,
                first,
            } => {
                hasher.u8(3);
                hasher.u8(*seat);
                hasher.str(hand_card.card_id());
                hasher.u8(u8::from(hand_card.golden()));
                hasher.u8(*hand_index);
                hasher.u64(*first);
            }
        }
    }

    hasher.len(state.auras.len());
    for (instance_id, aura) in &state.auras {
        hasher.u64(*instance_id);
        hasher.i32(aura.attack);
        hasher.i32(aura.health);
        let keywords = aura.keywords.names();
        hasher.len(keywords.len());
        for keyword in keywords {
            hasher.str(&keyword);
        }
        hasher.bool(aura.floor_one);
    }

    hasher.len(state.ranking.len());
    for seat in &state.ranking {
        hasher.u8(*seat);
    }

    hasher.finish()
}

/// `turn_gold_total` 只用于客户端展示，不参与规则判断，因此不写入哈希。
fn hash_player(hasher: &mut Hasher, player: &PlayerState) {
    hasher.u8(player.seat);
    hasher.i32(player.hp);
    hasher.u8(player.gold);
    hasher.u8(player.gold_cap_bonus);
    hasher.u16(player.gold_debt);
    hasher.u8(player.gold_debt_installment);
    hasher.u16(player.pending_gold_gain);
    hasher.u16(player.gold_spent_this_turn);
    hasher.u8(era_tag(player.era));
    hasher.u8(player.era_start_turn);

    hasher.len(player.shop.len());
    for slot in &player.shop {
        match slot {
            Some(slot) => {
                hasher.u8(1);
                hasher.u64(slot.instance_id);
                hasher.str(&slot.card_id);
                hasher.bool(slot.frozen);
            }
            None => hasher.u8(0),
        }
    }

    hash_minions(hasher, &player.board);

    hasher.len(player.hand.len());
    for card in &player.hand {
        match card {
            crate::state::HandCard::Minion(minion) => {
                hasher.u8(0);
                hash_minion(hasher, minion);
            }
            crate::state::HandCard::Effect {
                instance_id,
                card_id,
                reward_level,
            } => {
                hasher.u8(1);
                hasher.u64(*instance_id);
                hasher.str(card_id);
                match reward_level {
                    Some(level) => {
                        hasher.u8(1);
                        hasher.u8(*level);
                    }
                    None => hasher.u8(0),
                }
            }
        }
    }

    hasher.opt_str(player.hero.as_deref());

    hasher.len(player.hero_uses.len());
    for (card_id, uses) in &player.hero_uses {
        hasher.str(card_id);
        hasher.u8(*uses);
    }

    hasher.len(player.minion_uses.len());
    for ((instance_id, skill_id), uses) in &player.minion_uses {
        hasher.u64(*instance_id);
        hasher.str(skill_id);
        hasher.u8(*uses);
    }

    hasher.i32(player.damage_dealt);
    hasher.bool(player.eliminated);
    hasher.bool(player.first_refresh_pending);
    hasher.bool(player.recruit_done);
    hasher.bool(player.froze_this_turn);

    match &player.seven_voyages {
        Some(voyage) => {
            hasher.u8(1);
            hasher.u8(voyage.remaining);
            hasher.u16(voyage.pending);
            hasher.u8(voyage.total);
        }
        None => hasher.u8(0),
    }

    hash_achievements(hasher, &player.achievements);
}

/// 成就进度参与状态哈希：解锁集合、成长计数与两个奖励状态。
fn hash_achievements(hasher: &mut Hasher, progress: &crate::state::AchievementProgress) {
    hasher.len(progress.unlocked.len());
    for achievement in &progress.unlocked {
        hasher.str(achievement.id());
    }
    hasher.u8(progress.growth_events);
    hasher.len(progress.grown_subtypes.len());
    for subtype in &progress.grown_subtypes {
        hasher.str(subtype);
    }
    hasher.u8(progress.next_turn_gold_bonus);
    match progress.machine_discount_turn {
        Some(turn) => {
            hasher.u8(1);
            hasher.u8(turn);
        }
        None => hasher.u8(0),
    }
}

fn hash_minions(hasher: &mut Hasher, minions: &[MinionInstance]) {
    hasher.len(minions.len());
    for minion in minions {
        hash_minion(hasher, minion);
    }
}

/// 随从哈希不包含 `stat_sources`：来源是展示派生数据，聚合层已完整表达数值语义，
/// 哈希它只会放大合并顺序的影响。
fn hash_minion(hasher: &mut Hasher, minion: &MinionInstance) {
    hasher.u64(minion.instance_id);
    hasher.str(&minion.card_id);
    hasher.bool(minion.golden);
    hasher.u8(minion.pool_copies);
    hash_stat(hasher, &minion.stats.attack);
    hash_stat(hasher, &minion.stats.health);
    hasher.i32(minion.breed);
    hasher.i32(minion.breed_applied);
    hasher.i32(minion.contagion);

    hasher.len(minion.granted.len());
    for (keyword, duration) in &minion.granted {
        hasher.str(keyword);
        hasher.u8(duration_tag(*duration));
    }

    hasher.len(minion.granted_skills.len());
    for (skill, duration) in &minion.granted_skills {
        hasher.u64(skill.index() as u64);
        hasher.u8(duration_tag(*duration));
    }

    hasher.len(minion.revoked.len());
    for (keyword, duration) in &minion.revoked {
        hasher.str(keyword);
        hasher.u8(duration_tag(*duration));
    }

    hasher.bool(minion.shield_used);
    hasher.bool(minion.reborn_used);
    hasher.bool(minion.stealth_broken);
    hasher.bool(minion.revive_used);
    hasher.bool(minion.latent_used);
    hasher.bool(minion.delayed_battlecry_used);
    hasher.u8(minion.attacks_left);
    hasher.bool(minion.cannot_attack);
    match minion.entangled_with {
        Some(id) => {
            hasher.bool(true);
            hasher.u64(id);
        }
        None => hasher.bool(false),
    }
    hasher.bool(minion.entangle_stun);
    match minion.duality_choice {
        Some(id) => {
            hasher.bool(true);
            hasher.u64(id.index() as u64);
        }
        None => hasher.bool(false),
    }
    match minion.chain_with {
        Some(id) => {
            hasher.bool(true);
            hasher.u64(id);
        }
        None => hasher.bool(false),
    }
}

fn hash_stat(hasher: &mut Hasher, stat: &StatComponent) {
    hasher.i32(stat.initial);
    hasher.i32(stat.growth);
    hasher.i32(stat.permanent);
    hasher.i32(stat.turn);
    hasher.i32(stat.aura);
    hasher.i32(stat.chain);
    hasher.i32(stat.current);
}

fn phase_tag(phase: Phase) -> u8 {
    match phase {
        Phase::Lobby => 0,
        Phase::Recruit => 1,
        Phase::Combat => 2,
        Phase::Settle => 3,
        Phase::GameOver => 4,
    }
}

fn era_tag(era: Era) -> u8 {
    era as u8
}

fn duration_tag(duration: Duration) -> u8 {
    match duration {
        Duration::Instant => 0,
        Duration::Permanent => 1,
        Duration::Combat => 2,
        Duration::Aura => 3,
    }
}

struct Hasher {
    value: u64,
}

impl Hasher {
    fn new() -> Self {
        Self { value: FNV_OFFSET }
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.value ^= u64::from(byte);
            self.value = self.value.wrapping_mul(FNV_PRIME);
        }
    }

    fn u8(&mut self, value: u8) {
        self.write(&[value]);
    }

    fn u16(&mut self, value: u16) {
        self.write(&value.to_le_bytes());
    }

    fn u64(&mut self, value: u64) {
        self.write(&value.to_le_bytes());
    }

    fn i32(&mut self, value: i32) {
        self.write(&value.to_le_bytes());
    }

    fn bool(&mut self, value: bool) {
        self.u8(u8::from(value));
    }

    fn len(&mut self, value: usize) {
        self.u64(value as u64);
    }

    fn str(&mut self, value: &str) {
        self.len(value.len());
        self.write(value.as_bytes());
    }

    fn opt_str(&mut self, value: Option<&str>) {
        match value {
            Some(text) => {
                self.u8(1);
                self.str(text);
            }
            None => self.u8(0),
        }
    }

    fn finish(self) -> u64 {
        self.value
    }
}
