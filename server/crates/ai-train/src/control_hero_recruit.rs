//! 招募期英雄对照：同一起始棋盘、同一随机流、同一商店序列，只换英雄，跑若干回合招募，
//! 以回合结束棋盘对同一组对手的战斗胜率差作为标签。
//!
//! # 口径
//!
//! 22 个英雄的技能不在战斗内生效（`crate::control_pairs::COMBAT_HEROES` 之外的英雄），
//! 只换英雄的战斗模拟测不到它们。这里改为模拟真实招募流程：
//!
//! 1. 只保留座位 0，其余座位开局前标记出局，商店与随机流只由唯一玩家消耗；
//! 2. 每回合开始前把共享牌池与随机流重置到同一快照，再用一次首刷触发
//!    `OnFirstRefresh`，保证双方在第一次刷新后看到同一商店序列；
//!    （免费刷新类英雄技能代替付费首刷，其余英雄付 1 金，差异本身就是英雄强度。）
//! 3. 每回合把基础金币补到 [`RECRUIT_START_GOLD`]（保留技能给的额外金币），
//!    统一升一次时代，再按固定策略使用英雄技能、买牌、打牌、卖最弱随从；
//! 4. 用 [`RECRUIT_TURNS`] 个回合后的棋盘对同一组 [`crate::control_pairs::FINE_OPPONENTS`]
//!    个对手模拟战斗，成对比较两个英雄的胜率；
//! 5. 每对英雄跑 [`RECRUIT_DRAWS`] 个不同商店/起始随机流样本，按成对差分求均值与标准误，
//!    只有 `|均值| >= FINE_MIN_DELTA` 且 `|均值| > RECRUIT_CI_FACTOR * 标准误` 才保留，
//!    避免把单个商店样本的偶然差异当成英雄强度。
//!
//! 抬升金币、重置牌池与随机流都只服务对照，不是对局规则；两侧完全一致，因此不引入
//! 英雄之外的偏差。

use std::collections::BTreeMap;

use rule_engine::data::CardType;
use rule_engine::effects::{Op, Trigger};
use rule_engine::engine::Engine;
use rule_engine::intent::Intent;
use rule_engine::legal::legal_actions;
use rule_engine::playstyles;
use rule_engine::rng::{RngStreams, seed_from_u64};
use rule_engine::state::{GameState, MinionInstance};

use crate::board_pairs::{BoardPair, BoardSample, pair_seed};
use crate::control_pairs::{ControlKind, ControlPair, FINE_MIN_DELTA, win_rate};

/// 技能不在战斗内生效的 22 个英雄；与 `COMBAT_HEROES` 一起覆盖全部 51 个英雄。
pub const RECRUIT_HEROES: [&str; 22] = [
    "adam-smith",
    "beethoven",
    "davinci",
    "edison",
    "einstein",
    "faraday",
    "fleming",
    "galileo",
    "gauss",
    "knuth",
    "lamarck",
    "lisshi",
    "luban",
    "luxun",
    "mendel",
    "quyuan",
    "shakespeare",
    "shenkuo",
    "tesla",
    "wright-brothers",
    "zhangzhongjing",
    "zhenghe",
];

/// 每对英雄模拟的招募回合数。
pub const RECRUIT_TURNS: u8 = 4;
/// 每对英雄用于成对差分的商店样本数。
pub const RECRUIT_DRAWS: usize = 4;
/// 每回合补到的基础金币；技能给的额外金币保留在基础上。
pub const RECRUIT_START_GOLD: u8 = 12;
/// 置信区间门槛：均值绝对值需大于 `RECRUIT_CI_FACTOR` 倍标准误。
pub const RECRUIT_CI_FACTOR: f32 = 2.0;
/// 单回合策略最多执行的意图数，防止异常状态下的死循环。
const MAX_POLICY_STEPS: usize = 256;
/// 座位 0；其余座位开局前标记出局。
const RECRUIT_SEAT: u8 = 0;
/// 出局座位仍要填一个合法英雄，才能调用 `start_game`。
const FILLER_HERO: &str = "darwin";

/// 把 `board` 的实例编号重排到 `base` 起，避免与引擎新分配的编号冲突。
fn renumber(board: &[MinionInstance], base: u64) -> Vec<MinionInstance> {
    board
        .iter()
        .enumerate()
        .map(|(index, minion)| {
            let mut minion = minion.clone();
            minion.instance_id = base + index as u64;
            minion
        })
        .collect()
}

/// 英雄配对：基准序号轮转 `RECRUIT_HEROES`，第二英雄按组递增偏移，保证每个英雄都会出现。
pub fn hero_pair(index: usize) -> (&'static str, &'static str) {
    let len = RECRUIT_HEROES.len();
    let first = index % len;
    let offset = 1 + (index / len) % (len - 1);
    let second = (first + offset) % len;
    (RECRUIT_HEROES[first], RECRUIT_HEROES[second])
}

/// 建立单座位招募状态：座位 0 使用 `hero` 与基准棋盘，其余座位出局。
fn initial_recruit_state(
    engine: &Engine,
    base: &BoardSample,
    hero: &str,
    seed: u64,
) -> Option<(GameState, BTreeMap<String, u16>)> {
    let drawn = playstyles::draw(seed);
    let mut state = engine.initial_state(seed_from_u64(seed), drawn);
    let initial_pool = state.pool.clone();

    for player in state.players.iter_mut().skip(usize::from(RECRUIT_SEAT) + 1) {
        player.eliminated = true;
    }

    let board = renumber(&base.board, 1);
    state.next_instance_id = board.len() as u64 + 1;
    state.players[usize::from(RECRUIT_SEAT)].board = board;

    let mut heroes = BTreeMap::new();
    for seat in 0..8u8 {
        let name = if seat == RECRUIT_SEAT {
            hero.to_string()
        } else {
            FILLER_HERO.to_string()
        };
        heroes.insert(seat, name);
    }
    engine.start_game(&mut state, &heroes).ok()?;
    Some((state, initial_pool))
}

/// 把本回合基础金币补到 [`RECRUIT_START_GOLD`]；技能给的额外金币（下回合金币、
/// 七下西洋到账等）已包含在 `player.gold` 与基础金币的差里，补足时保留。
fn top_up_gold(engine: &Engine, state: &mut GameState, turn: u8) {
    let base = engine
        .catalog
        .config
        .gold_curve
        .get(usize::from(turn).saturating_sub(1))
        .copied()
        .unwrap_or(RECRUIT_START_GOLD);
    if let Some(player) = state.players.first_mut() {
        player.gold = player
            .gold
            .saturating_sub(base)
            .saturating_add(RECRUIT_START_GOLD);
    }
}

/// 免费刷新类英雄技能（`OnActivate` + `RefreshShop`）的合法使用意图。
fn free_refresh_intent(engine: &Engine, state: &GameState) -> Option<Intent> {
    let player = state.players.first()?;
    let hero = engine.catalog.heroes.get(player.hero.as_deref()?)?;
    let refresh_skills: Vec<&str> = hero
        .skills
        .iter()
        .map(|skill_id| engine.catalog.skill(*skill_id))
        .filter(|skill| {
            skill.cost.is_some()
                && skill.effects.iter().any(|effect| {
                    effect.trigger == Trigger::OnActivate && effect.op == Op::RefreshShop
                })
        })
        .map(|skill| skill.id.as_str())
        .collect();
    if refresh_skills.is_empty() {
        return None;
    }
    legal_actions(engine, state, RECRUIT_SEAT)
        .into_iter()
        .find(|intent| match intent {
            Intent::UseHeroPower { skill_id, .. } => refresh_skills.contains(&skill_id.as_str()),
            _ => false,
        })
}

/// 清空旧商店、重置牌池与随机流，并触发本回合首次刷新。
///
/// 免费刷新技能优先，省下 1 金首刷费；没有可用技能时付 1 金手动刷新。
/// 清空旧商店而不归还牌池，是为了不受上一回合双方购买差异影响；牌池随即被重置。
fn trigger_first_refresh(
    engine: &Engine,
    state: &mut GameState,
    initial_pool: &BTreeMap<String, u16>,
    turn: u8,
    seed: u64,
) -> bool {
    if let Some(player) = state.players.first_mut() {
        player.shop = vec![None; engine.catalog.config.shop_slots];
    }
    state.pool = initial_pool.clone();
    state.rng = RngStreams::from_seed(seed_from_u64(pair_seed(seed, 9_000 + usize::from(turn))));

    if let Some(intent) = free_refresh_intent(engine, state)
        && engine.apply(state, RECRUIT_SEAT, intent).is_ok()
    {
        return true;
    }
    engine
        .apply(state, RECRUIT_SEAT, Intent::RerollShop)
        .is_ok()
}

/// 本回合最弱的棋盘随从（综合强度，同强度按实例编号稳定取小）。
fn weakest_minion(engine: &Engine, state: &GameState) -> Option<u64> {
    state
        .players
        .first()?
        .board
        .iter()
        .min_by_key(|minion| {
            (
                bot_ai::strength(&engine.catalog, minion),
                minion.instance_id,
            )
        })
        .map(|minion| minion.instance_id)
}

/// 下一条招募意图：待选 → 打出手牌随从 → 满盘时卖最弱随从 → 买随从。
///
/// 只做与对照相关的动作，不刷新、不冻结、不调整站位；英雄技能由
/// [`use_hero_powers`] 单独处理，避免商店随刷新变化。
fn next_recruit_intent(engine: &Engine, state: &GameState) -> Option<Intent> {
    let player = state.players.first()?;
    let actions = legal_actions(engine, state, RECRUIT_SEAT);
    if actions.is_empty() {
        return None;
    }

    if let Some(intent) = actions.iter().find(|intent| {
        matches!(
            intent,
            Intent::ChooseDiscover { .. } | Intent::ChooseTarget { .. } | Intent::AbandonTarget
        )
    }) {
        return Some(intent.clone());
    }

    let board_full = player.board.len() >= engine.catalog.config.board_slots;
    // 取手牌里最强的随从；只做能让棋盘变强的替换，避免「多买一张反而更弱」。
    let hand_minion = player
        .hand
        .iter()
        .enumerate()
        .filter_map(|(index, card)| {
            card.minion()
                .map(|minion| (index, bot_ai::strength(&engine.catalog, minion)))
        })
        .max_by_key(|(index, strength)| (*strength, std::cmp::Reverse(*index)));

    if !board_full
        && let Some((index, _)) = hand_minion
        && let Ok(hand_index) = u8::try_from(index)
        && let Some(intent) = actions.iter().find(|intent| {
            matches!(
                intent,
                Intent::PlayCard {
                    hand_index: played,
                    position: None,
                    ..
                } if *played == hand_index
            )
        })
    {
        return Some(intent.clone());
    }

    // 满盘时只有手牌随从强于场上最弱随从才替换；顺带触发 `OnSell` 类英雄被动。
    if board_full
        && let Some((_, hand_strength)) = hand_minion
        && let Some(minion) = weakest_minion(engine, state)
        && let Some(weakest) = player
            .board
            .iter()
            .find(|candidate| candidate.instance_id == minion)
        && hand_strength > bot_ai::strength(&engine.catalog, weakest)
    {
        return Some(Intent::SellMinion { minion });
    }

    // 手牌满时打出一张效果牌腾空间；只影响手牌，不改变商店。
    if player.hand.len() >= engine.catalog.config.hand_slots
        && let Some(intent) = actions
            .iter()
            .find(|intent| matches!(intent, Intent::PlayCard { .. }))
    {
        return Some(intent.clone());
    }

    // 只买随从；效果牌不在本对照的考察范围内。
    actions.into_iter().find(|intent| match intent {
        Intent::BuyMinion { slot } => player
            .shop
            .get(usize::from(*slot))
            .and_then(Option::as_ref)
            .and_then(|shop_slot| engine.catalog.cards.get(&shop_slot.card_id))
            .is_some_and(|card| card.card_type == CardType::Minion),
        _ => false,
    })
}

/// 反复执行 [`next_recruit_intent`]，直到没有可做的动作。
fn buy_and_play(engine: &Engine, state: &mut GameState) {
    for _ in 0..MAX_POLICY_STEPS {
        let Some(intent) = next_recruit_intent(engine, state) else {
            return;
        };
        if engine.apply(state, RECRUIT_SEAT, intent).is_err() {
            return;
        }
    }
}

/// 使用当前可支付的所有英雄主动技能，并消费技能留下的待选。
fn use_hero_powers(engine: &Engine, state: &mut GameState) {
    for _ in 0..MAX_POLICY_STEPS {
        let actions = legal_actions(engine, state, RECRUIT_SEAT);
        let Some(intent) = actions.iter().find(|intent| {
            matches!(
                intent,
                Intent::UseHeroPower { .. }
                    | Intent::ChooseDiscover { .. }
                    | Intent::ChooseTarget { .. }
                    | Intent::AbandonTarget
            )
        }) else {
            return;
        };
        if engine.apply(state, RECRUIT_SEAT, intent.clone()).is_err() {
            return;
        }
    }
}

/// 英雄是否带 `OnSell` 被动（目前是爱迪生的「发明火花」）。
fn hero_has_on_sell(engine: &Engine, hero_id: &str) -> bool {
    engine.catalog.heroes.get(hero_id).is_some_and(|hero| {
        hero.skills.iter().any(|skill_id| {
            engine
                .catalog
                .skill(*skill_id)
                .effects
                .iter()
                .any(|effect| effect.trigger == Trigger::OnSell)
        })
    })
}

/// 卖一次最弱随从，触发 `OnSell` 被动。
fn sell_weakest_once(engine: &Engine, state: &mut GameState) {
    if let Some(minion) = weakest_minion(engine, state) {
        let _ = engine.apply(state, RECRUIT_SEAT, Intent::SellMinion { minion });
    }
}

/// 单个英雄的招募模拟：同一起始棋盘与种子，跑 [`RECRUIT_TURNS`] 个回合。
///
/// 返回回合结束时的棋盘与英雄；英雄不在目录中时返回 `None`。
pub fn rollout(engine: &Engine, base: &BoardSample, hero: &str, seed: u64) -> Option<BoardSample> {
    let (mut state, initial_pool) = initial_recruit_state(engine, base, hero, seed)?;
    for turn in 1..=RECRUIT_TURNS {
        if turn > 1 {
            engine.start_turn(&mut state).ok()?;
        }
        top_up_gold(engine, &mut state, turn);
        // 统一升一次时代：双方时代一致，商店权重与卡池口径一致；
        // 顺带触发 `OnUpgradeEra` 被动（沈括）。金币不足时引擎拒绝，忽略。
        let _ = engine.apply(&mut state, RECRUIT_SEAT, Intent::UpgradeEra);
        trigger_first_refresh(engine, &mut state, &initial_pool, turn, seed);
        // 先在满金币时使用主动技能，保证技能不会被买牌挤掉金币；
        // 买牌后再补一次，覆盖需要新手牌/新随从目标的技能。
        use_hero_powers(engine, &mut state);
        buy_and_play(engine, &mut state);
        use_hero_powers(engine, &mut state);
        if hero_has_on_sell(engine, hero) {
            sell_weakest_once(engine, &mut state);
        }
        buy_and_play(engine, &mut state);
    }

    Some(BoardSample {
        hero: hero.to_string(),
        playstyles: base.playstyles,
        turn: base.turn,
        era: state.players.first()?.era as u8,
        board: state.players.first()?.board.clone(),
    })
}

/// 为一个基准棋盘生成招募期英雄对照。
///
/// `base_index` 决定本棋盘使用哪一对英雄（轮转覆盖全部 22 个英雄）；
/// `eval_seed` 是战斗评估种子，同一棋盘下所有商店样本共用，减少额外随机噪声。
pub fn generate_hero_recruit_controls(
    engine: &Engine,
    base: &BoardSample,
    opponents: &[&BoardSample],
    eval_seed: u64,
    base_index: usize,
) -> Vec<ControlPair> {
    if opponents.is_empty() {
        return Vec::new();
    }
    let (hero_a, hero_b) = hero_pair(base_index);
    let mut deltas = Vec::with_capacity(RECRUIT_DRAWS);
    let mut rendered = Vec::with_capacity(RECRUIT_DRAWS);

    for draw in 0..RECRUIT_DRAWS {
        let rollout_seed = pair_seed(
            eval_seed,
            0x4000 + base_index.saturating_mul(RECRUIT_DRAWS) + draw,
        );
        let Some(a) = rollout(engine, base, hero_a, rollout_seed) else {
            continue;
        };
        let Some(b) = rollout(engine, base, hero_b, rollout_seed) else {
            continue;
        };
        let delta = win_rate(&engine.catalog, &a.board, opponents, eval_seed)
            - win_rate(&engine.catalog, &b.board, opponents, eval_seed);
        deltas.push(delta);
        rendered.push((a, b));
    }

    let count = deltas.len();
    if count < 2 {
        return Vec::new();
    }
    let mean = deltas.iter().sum::<f32>() / count as f32;
    let variance = deltas
        .iter()
        .map(|delta| (delta - mean) * (delta - mean))
        .sum::<f32>()
        / (count as f32 - 1.0);
    let standard_error = (variance / count as f32).sqrt();
    if mean.abs() + 1e-6 < FINE_MIN_DELTA || mean.abs() <= RECRUIT_CI_FACTOR * standard_error {
        return Vec::new();
    }

    rendered
        .into_iter()
        .zip(deltas)
        .filter(|(_, delta)| delta.abs() + 1e-6 >= FINE_MIN_DELTA)
        .map(|((a, b), delta)| ControlPair {
            pair: BoardPair {
                a,
                b,
                a_wins: delta > 0.0,
            },
            kind: ControlKind::HeroRecruit,
            delta,
            introduced_card: None,
            group: base_index,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::control_pairs::COMBAT_HEROES;
    use rule_engine::data::Catalog;
    use rule_engine::state::{MinionInstance, ShopSlot};

    fn catalog() -> Catalog {
        Catalog::from_json(
            include_str!("../../../data/current/cards.json"),
            include_str!("../../../data/current/heroes.json"),
            include_str!("../../../data/current/skills.json"),
            include_str!("../../../data/current/config.json"),
            include_str!("../../../data/current/taxonomy.json"),
        )
        .expect("卡表")
    }

    fn fixture_board(catalog: &Catalog) -> BoardSample {
        let cards = ["archer", "moss", "gear", "phage", "e-coli", "lizard"];
        BoardSample {
            hero: "beethoven".to_string(),
            playstyles: 0,
            turn: 0,
            era: 1,
            board: cards
                .iter()
                .enumerate()
                .map(|(index, card_id)| {
                    MinionInstance::new(catalog, index as u64 + 1, card_id, false)
                })
                .collect(),
        }
    }

    #[test]
    fn recruit_heroes_partition_all_heroes() {
        let catalog = catalog();
        let combat: BTreeSet<&str> = COMBAT_HEROES.into_iter().collect();
        let recruit: BTreeSet<&str> = RECRUIT_HEROES.into_iter().collect();
        assert_eq!(recruit.len(), 22, "招募期英雄应为 22 个");
        assert!(recruit.is_disjoint(&combat), "两类英雄不得重叠");
        for hero in &recruit {
            assert!(catalog.heroes.contains_key(*hero), "英雄目录缺少 {hero}");
        }
        let all: BTreeSet<&str> = catalog.heroes.keys().map(String::as_str).collect();
        let union: BTreeSet<&str> = recruit.union(&combat).copied().collect();
        assert_eq!(union, all, "两类英雄应覆盖全部英雄");
    }

    #[test]
    fn hero_pair_schedule_is_distinct_and_covers_every_hero() {
        let mut seen = BTreeSet::new();
        for index in 0..RECRUIT_HEROES.len() {
            let (first, second) = hero_pair(index);
            assert_ne!(first, second);
            seen.insert(first);
            seen.insert(second);
        }
        assert_eq!(seen.len(), RECRUIT_HEROES.len());
    }

    #[test]
    fn rollout_is_deterministic_and_uses_requested_hero() {
        let catalog = catalog();
        let engine = Engine::from_catalog(catalog.clone());
        let base = fixture_board(&catalog);
        let first = rollout(&engine, &base, "adam-smith", 42).expect("招募模拟");
        let second = rollout(&engine, &base, "adam-smith", 42).expect("招募模拟");
        assert_eq!(first, second, "同种子应逐位一致");
        assert_eq!(first.hero, "adam-smith");
        assert!(!first.board.is_empty(), "回合结束棋盘不应为空");
    }

    #[test]
    fn first_refresh_shop_is_identical_across_heroes() {
        let catalog = catalog();
        let engine = Engine::from_catalog(catalog.clone());
        let base = fixture_board(&catalog);
        let seed = 99;
        let shop_ids = |hero: &str| {
            let (mut state, initial_pool) =
                initial_recruit_state(&engine, &base, hero, seed).expect("初始状态");
            top_up_gold(&engine, &mut state, 1);
            let _ = engine.apply(&mut state, RECRUIT_SEAT, Intent::UpgradeEra);
            assert!(trigger_first_refresh(
                &engine,
                &mut state,
                &initial_pool,
                1,
                seed
            ));
            state.players[0]
                .shop
                .iter()
                .filter_map(|slot| slot.as_ref().map(|slot: &ShopSlot| slot.card_id.clone()))
                .collect::<Vec<_>>()
        };
        let manual = shop_ids("adam-smith");
        assert_eq!(
            manual,
            shop_ids("beethoven"),
            "同样付首刷费的英雄商店应一致"
        );
        assert_eq!(manual, shop_ids("zhenghe"), "免费刷新技能的首刷商店应一致");
        let extra_slot = shop_ids("shenkuo");
        assert_eq!(extra_slot.len(), manual.len() + 1, "观星应多一个槽位");
        assert_eq!(&extra_slot[..manual.len()], &manual[..], "基础槽位应一致");
    }

    #[test]
    fn recruit_controls_have_distinct_heroes_and_fine_threshold() {
        let catalog = catalog();
        let engine = Engine::from_catalog(catalog.clone());
        let base = fixture_board(&catalog);
        let opponents: Vec<BoardSample> = crate::board_pairs::generate_pairs(&catalog, 1, 13)
            .into_iter()
            .flat_map(|pair| [pair.a, pair.b])
            .collect();
        assert!(opponents.len() >= 8, "对局样本不足");
        let refs: Vec<&BoardSample> = opponents.iter().collect();
        let controls = generate_hero_recruit_controls(&engine, &base, &refs, 7, 0);
        assert!(!controls.is_empty(), "夹具下应产出招募期英雄对照");
        for control in controls {
            assert_eq!(control.kind, ControlKind::HeroRecruit);
            assert_ne!(control.pair.a.hero, control.pair.b.hero);
            assert!(control.delta.abs() + 1e-6 >= FINE_MIN_DELTA);
            assert_eq!(control.pair.a_wins, control.delta > 0.0);
            assert!(control.pair.a.hero == "adam-smith" || control.pair.b.hero == "adam-smith");
        }
    }
}
