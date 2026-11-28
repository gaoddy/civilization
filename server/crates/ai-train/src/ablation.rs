//! 特征消融：把新增（R1–R6）的观测/候选特征整组置零，用于归因实验。
//!
//! 消融只作用于「喂给网络的观测与候选特征」，不改变规则引擎、奖励或状态推进。
//! 开关关闭时所有函数都是 no-op，路径与未引入消融时逐位一致。

use ai_core::features::{FEATURE_EFFECT_BOARD_VALUE, FEATURE_EFFECT_HAND_VALUE};
use ai_core::{ActionFeatures, Observation};

/// 消融开关。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ablation {
    /// 是否置零扩展特征。`false` 与未引入消融时完全一致。
    pub extended: bool,
}

impl Ablation {
    /// 关闭消融。
    pub const OFF: Self = Self { extended: false };
    /// 开启消融。
    pub const ON: Self = Self { extended: true };

    /// 解析命令行/配置里的 `on` / `off`；其他取值返回 `None`。
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "on" => Some(Self::ON),
            "off" => Some(Self::OFF),
            _ => None,
        }
    }
}

/// 清零观测里的扩展特征。
///
/// 清零面（裁决 P12 + P22）：
/// - shop/hand/board 三组槽位的 `copies`、`triple_ready`、`aura_core`、
///   `value`、`playstyle_match`；
/// - 观测级 `opponent_era_pressure`、`opponent_board_pressure`。
///
/// 其余字段保持原值：`valid`、`card`、`attack`、`health`、`golden`、`frozen`、
/// `players`、`shop_buyable`、`board_keywords`、`board_keyword_layers`、
/// `hero_powers`、`board_abilities`、`discover`、`playstyles` 等。向量维度不变。
pub fn zero_extended(obs: &mut Observation) {
    for slot in obs
        .shop
        .iter_mut()
        .chain(obs.hand.iter_mut())
        .chain(obs.board.iter_mut())
    {
        slot.copies = 0.0;
        slot.triple_ready = 0.0;
        slot.aura_core = 0.0;
        slot.value = 0.0;
        slot.playstyle_match = 0.0;
    }
    obs.opponent_era_pressure = 0.0;
    obs.opponent_board_pressure = 0.0;
}

/// 清零候选动作里的两个效果价值位。
///
/// 只清 `FEATURE_EFFECT_BOARD_VALUE` 与 `FEATURE_EFFECT_HAND_VALUE`，其余位
/// （类别 one-hot、原特征与其他效果摘要）保持原值。
pub fn zero_candidate_value(features: &mut ActionFeatures) {
    features.values[FEATURE_EFFECT_BOARD_VALUE] = 0.0;
    features.values[FEATURE_EFFECT_HAND_VALUE] = 0.0;
}

#[cfg(test)]
mod tests {
    use ai_core::{
        ACTION_FEATURE_DIM, ActionFeatures, OBS_DIM, Observation, Slot,
        features::{FEATURE_EFFECT_BOARD_VALUE, FEATURE_EFFECT_HAND_VALUE},
    };

    use super::*;

    fn fixture_slot(card: i32) -> Slot {
        Slot {
            card,
            attack: 1.5,
            health: 2.5,
            golden: 1.0,
            frozen: 1.0,
            valid: 1.0,
            copies: 0.5,
            triple_ready: 1.0,
            aura_core: 1.0,
            value: 0.25,
            playstyle_match: 1.0,
        }
    }

    fn fixture_obs() -> Observation {
        let mut obs = Observation {
            seat: 3,
            turn: 7,
            phase: 1,
            hero: 5,
            playstyles: 0b101,
            hp: 22,
            gold: 8,
            era: 4,
            opponent_era_pressure: 0.75,
            opponent_board_pressure: -0.5,
            ..Observation::default()
        };
        for (index, slot) in obs.shop.iter_mut().enumerate() {
            *slot = fixture_slot(index as i32);
        }
        for (index, slot) in obs.hand.iter_mut().enumerate() {
            *slot = fixture_slot(100 + index as i32);
        }
        for (index, slot) in obs.board.iter_mut().enumerate() {
            *slot = fixture_slot(200 + index as i32);
        }
        obs
    }

    fn fixture_features() -> ActionFeatures {
        let mut values = [0.0f32; ACTION_FEATURE_DIM];
        for (index, value) in values.iter_mut().enumerate() {
            *value = index as f32 + 0.5;
        }
        ActionFeatures {
            kind: 3,
            card: 11,
            target_card: 12,
            skill: 13,
            hero: 14,
            values,
        }
    }

    fn assert_primary_fields_kept(after: &Slot, before: &Slot) {
        assert_eq!(after.card, before.card, "card 不在清零面");
        assert_eq!(after.attack, before.attack, "attack 不在清零面");
        assert_eq!(after.health, before.health, "health 不在清零面");
        assert_eq!(after.golden, before.golden, "golden 不在清零面");
        assert_eq!(after.frozen, before.frozen, "frozen 不在清零面");
        assert_eq!(after.valid, before.valid, "valid 不在清零面");
    }

    fn assert_extended_zeroed(slot: &Slot) {
        assert_eq!(slot.copies, 0.0, "copies 应清零");
        assert_eq!(slot.triple_ready, 0.0, "triple_ready 应清零");
        assert_eq!(slot.aura_core, 0.0, "aura_core 应清零");
        assert_eq!(slot.value, 0.0, "value 应清零");
        assert_eq!(slot.playstyle_match, 0.0, "playstyle_match 应清零");
    }

    #[test]
    fn zeroing_clears_only_new_features() {
        let before = fixture_obs();
        let mut after = before;
        zero_extended(&mut after);

        assert_eq!(before.to_vec().len(), OBS_DIM, "清零前维度应是 OBS_DIM");
        assert_eq!(after.to_vec().len(), OBS_DIM, "清零后维度必须不变");

        for (group, before_group) in [
            (&after.shop[..], &before.shop[..]),
            (&after.hand[..], &before.hand[..]),
            (&after.board[..], &before.board[..]),
        ] {
            assert_eq!(group.len(), before_group.len());
            for (slot, before_slot) in group.iter().zip(before_group.iter()) {
                assert_extended_zeroed(slot);
                assert_primary_fields_kept(slot, before_slot);
            }
        }

        assert_eq!(after.opponent_era_pressure, 0.0, "压力差应清零");
        assert_eq!(after.opponent_board_pressure, 0.0, "压力差应清零");

        // 未列入清零面的观测级字段逐位不变。
        assert_eq!(after.seat, before.seat);
        assert_eq!(after.turn, before.turn);
        assert_eq!(after.phase, before.phase);
        assert_eq!(after.hero, before.hero);
        assert_eq!(after.playstyles, before.playstyles);
        assert_eq!(after.hp, before.hp);
        assert_eq!(after.gold, before.gold);
        assert_eq!(after.era, before.era);
        assert_eq!(after.players, before.players);
        assert_eq!(after.pending, before.pending);
        assert_eq!(after.shop_buyable, before.shop_buyable);
        assert_eq!(after.board_keywords, before.board_keywords);
        assert_eq!(after.board_keyword_layers, before.board_keyword_layers);
        assert_eq!(after.hero_powers, before.hero_powers);
        assert_eq!(after.hero_power_count, before.hero_power_count);
        assert_eq!(after.board_abilities, before.board_abilities);
        assert_eq!(after.discover, before.discover);
        assert_eq!(after.discover_count, before.discover_count);
        assert_eq!(after.target_candidates, before.target_candidates);
        assert_eq!(after.opponent_seat, before.opponent_seat);
    }

    #[test]
    fn zeroing_candidate_value_keeps_other_features() {
        let before = fixture_features();
        let mut after = before;
        zero_candidate_value(&mut after);

        assert_eq!(
            after.values[FEATURE_EFFECT_BOARD_VALUE], 0.0,
            "棋盘价值效果位应清零"
        );
        assert_eq!(
            after.values[FEATURE_EFFECT_HAND_VALUE], 0.0,
            "手牌价值效果位应清零"
        );
        assert_eq!(after.kind, before.kind);
        assert_eq!(after.card, before.card);
        assert_eq!(after.target_card, before.target_card);
        assert_eq!(after.skill, before.skill);
        assert_eq!(after.hero, before.hero);
        for (index, (after_value, before_value)) in
            after.values.iter().zip(before.values.iter()).enumerate()
        {
            if index == FEATURE_EFFECT_BOARD_VALUE || index == FEATURE_EFFECT_HAND_VALUE {
                continue;
            }
            assert_eq!(
                after_value, before_value,
                "第 {index} 位不在清零面，必须保持原值"
            );
        }
    }

    #[test]
    fn ablation_parse_only_accepts_on_off() {
        assert_eq!(Ablation::parse("on"), Some(Ablation::ON));
        assert_eq!(Ablation::parse("off"), Some(Ablation::OFF));
        assert_eq!(Ablation::parse("true"), None);
        assert_eq!(Ablation::parse(""), None);
        assert!(!Ablation::default().extended, "缺省必须是关闭");
    }

    fn catalog() -> rule_engine::data::Catalog {
        rule_engine::data::Catalog::from_json(
            include_str!("../../../data/v0.1/cards.json"),
            include_str!("../../../data/v0.1/heroes.json"),
            include_str!("../../../data/v0.1/skills.json"),
            include_str!("../../../data/v0.1/config.json"),
            include_str!("../../../data/v0.1/taxonomy.json"),
        )
        .expect("卡表")
    }

    fn heroes(
        catalog: &rule_engine::data::Catalog,
    ) -> std::collections::BTreeMap<rule_engine::state::Seat, String> {
        catalog
            .heroes
            .values()
            .take(crate::env::PLAYER_COUNT)
            .enumerate()
            .map(|(seat, hero)| (seat as rule_engine::state::Seat, hero.id.clone()))
            .collect()
    }

    /// 开启消融后，观测里被清零的字段确实全为 0，且维度不变。
    fn assert_observation_ablated(obs: &Observation) {
        assert_eq!(obs.to_vec().len(), OBS_DIM, "消融不能改变维度");
        for slot in obs
            .shop
            .iter()
            .chain(obs.hand.iter())
            .chain(obs.board.iter())
        {
            assert_extended_zeroed(slot);
        }
        assert_eq!(obs.opponent_era_pressure, 0.0);
        assert_eq!(obs.opponent_board_pressure, 0.0);
    }

    fn observation_has_extended_values(obs: &Observation) -> bool {
        obs.shop
            .iter()
            .chain(obs.hand.iter())
            .chain(obs.board.iter())
            .any(|slot| {
                slot.copies != 0.0
                    || slot.triple_ready != 0.0
                    || slot.aura_core != 0.0
                    || slot.value != 0.0
                    || slot.playstyle_match != 0.0
            })
            || obs.opponent_era_pressure != 0.0
            || obs.opponent_board_pressure != 0.0
    }

    #[test]
    fn ablate_off_is_identity() {
        const SEED: u64 = 17;
        let catalog = catalog();
        let heroes = heroes(&catalog);

        let mut plain = crate::env::Env::new(&catalog);
        plain.reset(SEED, &heroes).expect("重置");
        let mut off = crate::env::Env::new(&catalog);
        off.set_ablation(false);
        off.reset(SEED, &heroes).expect("重置");

        assert!(!plain.ablation());
        assert!(!off.ablation());
        assert_eq!(
            plain.observe(0).to_vec(),
            off.observe(0).to_vec(),
            "off 与不带开关的观测必须逐位相等"
        );
        assert_eq!(
            plain.action_candidates(0),
            off.action_candidates(0),
            "off 与不带开关的候选特征必须逐位相等"
        );
        // 该状态本身应含扩展特征，否则上面的等价是空对空。
        assert!(
            observation_has_extended_values(&plain.observe(0)),
            "夹具状态下应能观察到扩展特征，等价性才有意义"
        );
    }

    #[test]
    fn ablate_on_reaches_env_and_full_env_observations() {
        const SEED: u64 = 23;
        assert_eq!(OBS_DIM, 560, "当前观测维度应为 560");
        let catalog = catalog();
        let heroes = heroes(&catalog);

        let mut env = crate::env::Env::new(&catalog);
        env.set_ablation(true);
        env.reset(SEED, &heroes).expect("重置");
        assert!(env.ablation());
        let obs = env.observe(0);
        assert_observation_ablated(&obs);
        assert!(
            observation_has_extended_values(&env.observe_unablated(0)),
            "未置零的观测仍应带扩展特征，才能证明消融确实生效"
        );
        for (_, features) in env.action_candidates(0) {
            assert_eq!(
                features.values[ai_core::features::FEATURE_EFFECT_BOARD_VALUE],
                0.0,
                "候选的棋盘价值效果位应清零"
            );
            assert_eq!(
                features.values[ai_core::features::FEATURE_EFFECT_HAND_VALUE],
                0.0,
                "候选的手牌价值效果位应清零"
            );
        }

        let mut full = crate::env_full::FullEnv::new(&catalog, crate::league::League::new(0, 0));
        full.set_ablation(true);
        let candidates = rule_engine::candidates::allocate_candidates(
            SEED,
            &rule_engine::playstyles::draw(SEED),
            &catalog,
        );
        full.reset(SEED, &candidates).expect("完整环境重置");
        while !full.started() {
            let seat = full.current_seat().expect("选英雄阶段应有待决策座位");
            let hero = candidates[&seat]
                .first()
                .expect("每个座位都应有候选英雄")
                .clone();
            full.step(ai_core::Action::PickHero { hero })
                .expect("选英雄");
        }
        assert!(full.ablation());
        assert_observation_ablated(&full.observe(0));
    }

    #[test]
    fn ablate_on_reaches_recruit_env_for_c1() {
        let catalog = catalog();
        let hero = catalog.heroes.keys().next().expect("至少一个英雄").clone();
        let model = ai_model::ModelConfig {
            obs_dim: OBS_DIM,
            card_emb: 4,
            hidden: 8,
            layers: 1,
        };
        let opponent = crate::data_c0::BoardSample {
            hero: hero.clone(),
            playstyles: 0,
            board: Vec::new(),
        };
        let mut env = crate::env_recruit::RecruitEnv::new(&catalog, None, model);
        env.set_ablation(true);
        env.reset(5, &hero, &opponent).expect("C1 环境重置");
        assert!(env.ablation());
        assert_observation_ablated(&env.observe());
        assert!(
            observation_has_extended_values(&env.observe_unablated()),
            "未置零的 C1 观测仍应带扩展特征"
        );
        for (_, features) in env.action_candidates() {
            assert_eq!(
                features.values[ai_core::features::FEATURE_EFFECT_BOARD_VALUE],
                0.0
            );
            assert_eq!(
                features.values[ai_core::features::FEATURE_EFFECT_HAND_VALUE],
                0.0
            );
        }
    }
}
