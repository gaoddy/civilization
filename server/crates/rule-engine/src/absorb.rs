//! 「吸收」关键词的结算。
//!
//! 吸收是关键词驱动的确定性行为，不走效果 DSL：由 [`Engine::absorb_configs`]
//! 收集随从卡面与已授予技能上的吸收配置，再由死亡/击杀路径调用本模块。
//! 数值写入成长层并记来源，完全吸收把关键词与亡语写入该随从的授予记录。

use crate::combat::{CombatAction, keyword_set};
use crate::data::{AbsorbConfig, Catalog, SkillId};
use crate::effects::{Duration, Trigger};
use crate::engine::Engine;
use crate::rng::RngStreams;
use crate::state::{
    GameState, InstanceId, MinionInstance, Seat, StatSourceLayer, StatSourceOrigin, keyword_base,
};

impl Engine {
    /// 收集随从当前生效的吸收技能与参数。
    ///
    /// 顺序为卡面技能在前、已授予技能在后；吸收关键词被压制时整条跳过。
    /// 同一随从的多个吸收技能各自独立结算。
    pub(crate) fn absorb_configs(&self, minion: &MinionInstance) -> Vec<(SkillId, AbsorbConfig)> {
        if minion.is_keyword_revoked("absorb") {
            return Vec::new();
        }
        let mut configs = Vec::new();
        if let Some(card) = self.catalog.cards.get(&minion.card_id) {
            for skill_id in &card.skills {
                push_absorb(&self.catalog, &mut configs, *skill_id);
            }
        }
        for (skill_id, duration) in &minion.granted_skills {
            if *duration != Duration::Instant {
                push_absorb(&self.catalog, &mut configs, *skill_id);
            }
        }
        configs
    }

    /// 死亡/离场时的相邻吸收：按死亡瞬间左右邻位，各吸一份。
    pub(crate) fn absorb_death_neighbors(
        &self,
        field: &mut crate::combat::BattleField,
        rng: &mut RngStreams,
        dead: InstanceId,
    ) {
        let Some((side, index)) = field.locate(dead) else {
            return;
        };
        // 死亡可能已被复生/复苏撤销；只有仍处于死亡态时才吸收。
        if field.sides[side].alive[index]
            || field.sides[side].minions[index].stats.health.current > 0
        {
            return;
        }
        let source = field.sides[side].minions[index].clone();
        let mut absorbers = Vec::new();
        for neighbor in [index.checked_sub(1), Some(index + 1)] {
            let Some(neighbor) = neighbor else {
                continue;
            };
            let Some(minion) = field.sides[side].minions.get(neighbor) else {
                continue;
            };
            if !field.sides[side].alive[neighbor] || minion.stats.health.current <= 0 {
                continue;
            }
            let configs = self
                .absorb_configs(minion)
                .into_iter()
                .filter(|(_, config)| config.adjacent)
                .collect::<Vec<_>>();
            if !configs.is_empty() {
                absorbers.push((minion.instance_id, configs));
            }
        }
        for (absorber, configs) in absorbers {
            for (skill_id, config) in configs {
                self.apply_absorb(field, rng, absorber, &source, skill_id, config);
            }
        }
    }

    /// 击杀吸收：击杀者通过攻击、进击或反击击杀敌方目标后吸收被击杀者。
    pub(crate) fn absorb_from_kill(
        &self,
        field: &mut crate::combat::BattleField,
        rng: &mut RngStreams,
        killer: InstanceId,
        victim: InstanceId,
    ) {
        let Some((victim_side, victim_index)) = field.locate(victim) else {
            return;
        };
        // 复生/复苏会撤销该次死亡，击杀吸收随之取消。
        if field.sides[victim_side].alive[victim_index]
            || field.sides[victim_side].minions[victim_index]
                .stats
                .health
                .current
                > 0
        {
            return;
        }
        let Some((killer_side, killer_index)) = field.locate(killer) else {
            return;
        };
        if !field.sides[killer_side].alive[killer_index]
            || field.sides[killer_side].minions[killer_index]
                .stats
                .health
                .current
                <= 0
        {
            return;
        }
        let source = field.sides[victim_side].minions[victim_index].clone();
        let configs = self
            .absorb_configs(&field.sides[killer_side].minions[killer_index])
            .into_iter()
            .filter(|(_, config)| config.kill)
            .collect::<Vec<_>>();
        for (skill_id, config) in configs {
            self.apply_absorb(field, rng, killer, &source, skill_id, config);
        }
    }

    /// 执行一次吸收；金色吸收者按两份循环，每份各自记成长事件并触发 `OnAllyGrowth`。
    fn apply_absorb(
        &self,
        field: &mut crate::combat::BattleField,
        rng: &mut RngStreams,
        absorber: InstanceId,
        source: &MinionInstance,
        skill_id: SkillId,
        config: AbsorbConfig,
    ) {
        let attack = source.attack();
        // 战斗内死亡以死前快照为准；离场/存活路径取当前生命。
        let health = field
            .pre_kill_health
            .get(&source.instance_id)
            .copied()
            .unwrap_or_else(|| source.stats.health.layers().max(1))
            .max(0);
        if attack == 0 && health == 0 {
            return;
        }
        let copies = if field.minion(absorber).is_some_and(|minion| minion.golden) {
            2
        } else {
            1
        };
        let origin = StatSourceOrigin::Card {
            card_id: Some(source.card_id.clone()),
            skill_id: Some(skill_id),
        };
        let keywords = if config.full {
            source_keywords(&self.catalog, source)
        } else {
            Vec::new()
        };
        let deathrattles = if config.full {
            source_deathrattles(&self.catalog, source)
        } else {
            Vec::new()
        };
        for _ in 0..copies {
            let Some((side, index)) = field.locate(absorber) else {
                return;
            };
            if !field.sides[side].alive[index]
                || field.sides[side].minions[index].stats.health.current <= 0
            {
                return;
            }
            // 先加数值与来源，再写转移效果；两者都在同一份吸收内。
            field.absorb_growth(absorber, attack, health, origin.clone());
            if config.full {
                field.absorb_effects(absorber, &keywords, &deathrattles, config.duration);
                if let Some(minion) = field.minion_mut(absorber) {
                    minion.breed = minion.breed.saturating_add(source.breed);
                    minion.contagion = minion.contagion.saturating_add(source.contagion);
                }
            }
            if let Some((side, _)) = field.locate(absorber) {
                self.fire_combat_board_trigger(
                    field,
                    rng,
                    Trigger::OnAllyGrowth,
                    side,
                    Some(absorber),
                    Some(absorber),
                );
            }
        }
        let states = field.snapshots(&self.catalog, &[absorber, source.instance_id]);
        field.push_action(
            CombatAction::Absorbed {
                absorber,
                source: source.instance_id,
                full: config.full,
            },
            states,
        );
    }

    /// 招募阶段离场吸收：出售、效果摧毁/移除、效果致死与回合开始传染致死共用。
    ///
    /// `neighbors` 是离场前左右邻位的实例编号；`source_health` 是离场前
    /// （致死路径为死前快照）的当前生命。招募阶段一律按永久记录。
    pub(crate) fn absorb_recruit_departure(
        &self,
        state: &mut GameState,
        seat: Seat,
        source: &MinionInstance,
        neighbors: &[InstanceId],
        source_health: i32,
    ) {
        let Some(player) = state.players.get(usize::from(seat)) else {
            return;
        };
        let mut absorbers = Vec::new();
        for id in neighbors {
            let Some(minion) = player.board.iter().find(|minion| minion.instance_id == *id) else {
                continue;
            };
            if minion.stats.health.current <= 0 {
                continue;
            }
            let configs = self
                .absorb_configs(minion)
                .into_iter()
                .filter(|(_, config)| config.adjacent)
                .collect::<Vec<_>>();
            if !configs.is_empty() {
                absorbers.push((*id, configs));
            }
        }
        for (absorber, configs) in absorbers {
            for (skill_id, config) in configs {
                self.apply_recruit_absorb(
                    state,
                    seat,
                    absorber,
                    source,
                    (skill_id, config),
                    source_health,
                );
            }
        }
    }

    fn apply_recruit_absorb(
        &self,
        state: &mut GameState,
        seat: Seat,
        absorber: InstanceId,
        source: &MinionInstance,
        config: (SkillId, AbsorbConfig),
        source_health: i32,
    ) {
        let (skill_id, config) = config;
        let attack = source.attack();
        let health = source_health.max(0);
        if attack == 0 && health == 0 {
            return;
        }
        let golden = state
            .players
            .get(usize::from(seat))
            .and_then(|player| {
                player
                    .board
                    .iter()
                    .find(|minion| minion.instance_id == absorber)
            })
            .is_some_and(|minion| minion.golden);
        let copies = if golden { 2 } else { 1 };
        let origin = StatSourceOrigin::Card {
            card_id: Some(source.card_id.clone()),
            skill_id: Some(skill_id),
        };
        let keywords = if config.full {
            source_keywords(&self.catalog, source)
        } else {
            Vec::new()
        };
        let deathrattles = if config.full {
            source_deathrattles(&self.catalog, source)
        } else {
            Vec::new()
        };
        for _ in 0..copies {
            let Some(player) = state.players.get_mut(usize::from(seat)) else {
                return;
            };
            let Some(minion) = player
                .board
                .iter_mut()
                .find(|minion| minion.instance_id == absorber)
            else {
                return;
            };
            if minion.stats.health.current <= 0 {
                return;
            }
            minion.stats.attack.add_growth(attack);
            minion.stats.health.add_growth(health);
            minion.record_stat_source(StatSourceLayer::Growth, origin.clone(), attack, health);
            if config.full {
                for keyword in &keywords {
                    minion.granted.push((keyword.clone(), Duration::Permanent));
                }
                for skill in &deathrattles {
                    minion.granted_skills.push((*skill, Duration::Permanent));
                }
                minion.breed = minion.breed.saturating_add(source.breed);
                minion.contagion = minion.contagion.saturating_add(source.contagion);
            }
            self.fire_ally_growth_recruit(state, seat, &[absorber]);
        }
    }
}

/// 来源当前实际拥有的关键词（含层数），排除「吸收」自身与被压制项。
fn source_keywords(catalog: &Catalog, source: &MinionInstance) -> Vec<String> {
    keyword_set(catalog, source)
        .names()
        .into_iter()
        .filter(|keyword| keyword_base(keyword) != "absorb")
        .collect()
}

/// 来源的亡语技能：卡面技能与已授予技能中任一 `OnDeath` 效果。
///
/// 允许重复；播种由关键词转移覆盖，不在这里重复登记。
fn source_deathrattles(catalog: &Catalog, source: &MinionInstance) -> Vec<SkillId> {
    let mut skills = Vec::new();
    let mut push = |skill_id: SkillId| {
        let skill = catalog.skill(skill_id);
        // 来源被压制的关键词不转移；亡语被压制时整条亡语不进入转移列表。
        if let Some(keyword) = skill.keyword.as_deref()
            && source.is_keyword_revoked(keyword)
        {
            return;
        }
        if skill
            .effects
            .iter()
            .any(|effect| effect.trigger == Trigger::OnDeath)
        {
            skills.push(skill_id);
        }
    };
    if let Some(card) = catalog.cards.get(&source.card_id) {
        for skill_id in &card.skills {
            push(*skill_id);
        }
    }
    for (skill_id, duration) in &source.granted_skills {
        if *duration != Duration::Instant {
            push(*skill_id);
        }
    }
    skills
}

fn push_absorb(catalog: &Catalog, configs: &mut Vec<(SkillId, AbsorbConfig)>, skill_id: SkillId) {
    let skill = catalog.skill(skill_id);
    if skill.keyword.as_deref() == Some("absorb")
        && let Some(config) = skill.absorb
    {
        configs.push((skill_id, config));
    }
}

impl crate::combat::BattleField {
    /// 吸收成长：攻击与生命分别加 X/Y，写一条成长来源，并记一次成长事件。
    pub(crate) fn absorb_growth(
        &mut self,
        id: InstanceId,
        attack: i32,
        health: i32,
        origin: StatSourceOrigin,
    ) {
        if attack == 0 && health == 0 {
            return;
        }
        let Some((side, index)) = self.locate(id) else {
            return;
        };
        let card_id = self.sides[side].minions[index].card_id.clone();
        self.growth_events.push((side, card_id));
        let minion = &mut self.sides[side].minions[index];
        minion.stats.attack.add_growth(attack);
        minion.stats.health.add_growth(health);
        minion.record_stat_source(StatSourceLayer::Growth, origin, attack, health);
    }

    /// 写入完全吸收转移来的关键词与亡语；时长统一取吸收技能参数。
    pub(crate) fn absorb_effects(
        &mut self,
        id: InstanceId,
        keywords: &[String],
        deathrattles: &[SkillId],
        duration: Duration,
    ) {
        let Some(minion) = self.minion_mut(id) else {
            return;
        };
        for keyword in keywords {
            minion.granted.push((keyword.clone(), duration));
        }
        for skill_id in deathrattles {
            minion.granted_skills.push((*skill_id, duration));
        }
    }
}
