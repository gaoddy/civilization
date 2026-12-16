//! 配合对照数据：同一棋盘只改一处，标签是引擎结算出的胜率差。
//!
//! 变体种类：
//! - [`ControlKind::Replace`]：同费用替换一张随从（卡牌配合）；
//! - [`ControlKind::Reposition`]：只交换两个站位（站位配合）。
//!
//! 基准与变体各对同一组对手棋盘模拟，胜率差绝对值不足 [`MIN_DELTA`] 的对照被丢弃，
//! 保证标签有区分度。随机流只由种子推导，不读时钟。

use rule_engine::combat;
use rule_engine::data::{CardType, Catalog};
use rule_engine::effects::Duration;
use rule_engine::engine::Engine;
use rule_engine::intent::Intent;
use rule_engine::playstyles;
use rule_engine::rng::{RngStreams, seed_from_u64};
use rule_engine::state::{HandCard, MinionInstance};

use crate::board_pairs::{BoardPair, BoardSample, generate_pairs, pair_seed};
use crate::random_policy::RandomPolicy;

#[path = "control_hero_recruit.rs"]
mod control_hero_recruit;
pub use control_hero_recruit::{RECRUIT_HEROES, generate_hero_recruit_controls};

/// 每个棋盘对照的对手数；胜率分辨率为 `1 / OPPONENTS`。
pub const OPPONENTS: usize = 32;
/// 胜率差低于该值的对照不入库。
pub const MIN_DELTA: f32 = 0.25;
/// 换站位、效果牌、出牌顺序、换英雄对胜率影响小，改用更多对手评估，分辨率为 `1 / FINE_OPPONENTS`。
pub const FINE_OPPONENTS: usize = 256;
/// 小改动对照的胜率差下限：16 个对手的差距，超出 256 个对手下的采样噪声。
pub const FINE_MIN_DELTA: f32 = 16.0 / FINE_OPPONENTS as f32;
/// 每份基准棋盘尝试的换站位次数。
const REPOSITION_TRIES: usize = 4;
/// 每份基准棋盘尝试的出牌顺序对数。
const ORDER_TRIES: usize = 4;
/// 棋盘容量，顺序对照要求能容纳新打出的两张随从。
const MAX_BOARD: usize = 7;

/// 近期新机制涉及的已启用商店随从：进击（13 张）与头足纲（5 张，`giant-squid` 同属进击）。
///
/// 生成时按轮转强制放入对照，保证覆盖；效果牌 `disarm`（移除关键词）需要打出流程，
/// 不在棋盘替换对照内。只列 `enabled` 的卡：首版收缩后未启用的进击随从
/// （`crocodile-king`、`robot-dog`、`steam-locomotive`、`viking-warrior`、`virus-king`、
/// `war-elephant`）不在对局卡池里，强制放进对照会产出对局中不可能出现的棋盘。
pub const NEW_MECHANIC_MINIONS: [&str; 17] = [
    "bacteria-king",
    "giant-squid",
    "locust",
    "parasitic-wasp",
    "parrot",
    "penguin",
    "plant-photosynthesis",
    "python",
    "salmon",
    "shiitake",
    "staghorn-coral",
    "trypanosome",
    "whale-shark",
    "cuttlefish",
    "nautilus-juvenile",
    "octopus-hunter",
    "tentacle-storm",
];

/// 把对照的类别、胜率差与引入的卡逐条序列化成 JSON 行，行序与 `pairs.jsonl` 的数据行一一对应。
///
/// 训练侧据此做按类别加权与新机制卡子集指标。
pub fn metadata_lines(controls: &[ControlPair]) -> Vec<String> {
    controls
        .iter()
        .map(|control| {
            let kind = match control.kind {
                ControlKind::Replace => "replace",
                ControlKind::Reposition => "reposition",
                ControlKind::Effect => "effect",
                ControlKind::Order => "order",
                ControlKind::Hero => "hero",
                ControlKind::HeroRecruit => "hero_recruit",
            };
            serde_json::json!({
                "kind": kind,
                "delta": control.delta,
                "introduced_card": control.introduced_card,
                "group": control.group,
            })
            .to_string()
        })
        .collect()
}

/// 返回没有被任何对照引入过的重点卡。
pub fn missing_focus(controls: &[ControlPair], focus: &[String]) -> Vec<String> {
    focus
        .iter()
        .filter(|card| {
            !controls
                .iter()
                .any(|control| control.introduced_card.as_deref() == Some(card.as_str()))
        })
        .cloned()
        .collect()
}

const ATTACKER_BASE: u64 = 1;
const DEFENDER_BASE: u64 = 1001;

/// 对照类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlKind {
    Replace,
    Reposition,
    /// 打出效果牌（目前是 `disarm`）。
    Effect,
    /// 同两张牌以不同顺序打出，结算后的棋盘只差顺序。
    Order,
    /// 同一棋盘只换英雄（限战斗内有效的英雄）。
    Hero,
    /// 同一起始棋盘、同种子与同商店序列，只换英雄跑若干回合招募，
    /// 以回合结束棋盘对同一组对手的胜率差为标签（限招募期生效的英雄）。
    HeroRecruit,
}

/// 技能在战斗内生效的英雄：光环（折进棋盘）与战斗开始/胜利被动。
pub const COMBAT_HEROES: [&str; 29] = [
    "abraham-trembley",
    "barbara-mcclintock",
    "dai-fanglan",
    "darwin",
    "dmitri-ivanovsky",
    "e-o-wilson",
    "ernst-mayr",
    "jennifer-mather",
    "jz-young",
    "lavoisier",
    "leeuwenhoek",
    "libbie-hyman",
    "linnaeus",
    "maria-sibylla-merian",
    "marie-curie",
    "micheli",
    "morgan",
    "mozi",
    "niko-tinbergen",
    "pasteur",
    "peter-artedi",
    "robert-hooke",
    "robert-koch",
    "rutherford",
    "simaqian",
    "stephenson",
    "sylvia-earle",
    "theophrastus",
    "wendell-stanley",
];
/// 每份基准棋盘尝试的换英雄次数。
const HERO_TRIES: usize = 2;

/// 一条对照：`pair.a` 与 `pair.b` 只差一处改动，`pair.a_wins` 表示 `a` 的胜率更高。
#[derive(Debug, Clone, PartialEq)]
pub struct ControlPair {
    pub pair: BoardPair,
    pub kind: ControlKind,
    /// `a` 胜率减 `b` 胜率。
    pub delta: f32,
    /// 变体引入了哪张卡（仅 `Replace`），用于统计新机制卡的覆盖。
    pub introduced_card: Option<String>,
    /// 起始基准棋盘的序号；同一基准派生的全部对照共用，切分训练集与留出集时按它分组。
    pub group: usize,
}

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

/// `board` 对 `opponents` 的胜率；平局记 0.5，结果只取决于种子。
pub fn win_rate(
    catalog: &Catalog,
    board: &[MinionInstance],
    opponents: &[&BoardSample],
    seed: u64,
) -> f32 {
    if opponents.is_empty() {
        return 0.0;
    }
    let attacker = renumber(board, ATTACKER_BASE);
    let mut score = 0.0;
    for (index, opponent) in opponents.iter().enumerate() {
        let defender = renumber(&opponent.board, DEFENDER_BASE);
        let mut rng = RngStreams::from_seed(seed_from_u64(pair_seed(seed, index)));
        let log = combat::simulate(catalog, &attacker, &defender, 0, 1, 0, &mut rng);
        score += match log.winner {
            Some(0) => 1.0,
            Some(_) => 0.0,
            None => 0.5,
        };
    }
    score / opponents.len() as f32
}

/// 把样本的英雄放进一份引擎状态，重算光环并折叠进棋盘克隆，返回战斗用的棋盘。
fn aura_board(engine: &Engine, sample: &BoardSample, base: u64) -> Vec<MinionInstance> {
    let mut state = engine.initial_state([0; 32], playstyles::draw(0));
    let board = renumber(&sample.board, base);
    if let Some(player) = state.players.get_mut(0) {
        player.hero = Some(sample.hero.clone());
        player.board = board.clone();
    }
    engine.recompute_auras_for(&mut state, 0);
    rule_engine::settle::fold_auras(&engine.catalog, &state.auras, &state.aura_sources, &board)
}

/// 与 [`win_rate`] 同口径，但带英雄：光环折进棋盘，战斗开始被动按双方英雄结算。
///
/// 防守方使用各自对手样本的英雄；结果只取决于种子。
pub fn win_rate_with_hero(
    engine: &Engine,
    sample: &BoardSample,
    opponents: &[&BoardSample],
    seed: u64,
) -> f32 {
    if opponents.is_empty() {
        return 0.0;
    }
    let attacker = aura_board(engine, sample, ATTACKER_BASE);
    let mut score = 0.0;
    for (index, opponent) in opponents.iter().enumerate() {
        let defender = aura_board(engine, opponent, DEFENDER_BASE);
        let mut rng = RngStreams::from_seed(seed_from_u64(pair_seed(seed, index)));
        let setup = combat::CombatSetup {
            attacker_hero: Some(sample.hero.as_str()),
            defender_hero: Some(opponent.hero.as_str()),
            ..combat::CombatSetup::default()
        };
        let log = combat::simulate_with(engine, &attacker, &defender, 0, 1, 0, &mut rng, setup);
        score += match log.winner {
            Some(0) => 1.0,
            Some(_) => 0.0,
            None => 0.5,
        };
    }
    score / opponents.len() as f32
}

/// 同费用替换一张随从；没有可替换的卡时返回 `None`。
fn replace_one(
    catalog: &Catalog,
    sample: &BoardSample,
    rng: &mut RandomPolicy,
) -> Option<(BoardSample, String)> {
    if sample.board.is_empty() {
        return None;
    }
    let index = rng.below(sample.board.len() as u64) as usize;
    let replaced = &sample.board[index];
    let level = catalog.cards.get(&replaced.card_id)?.level;
    let candidates: Vec<&String> = catalog
        .cards
        .values()
        .filter(|card| {
            card.card_type == CardType::Minion
                && card.in_shop_pool
                && card.enabled
                && card.level == level
                && card.id != replaced.card_id
        })
        .map(|card| &card.id)
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let pick = candidates[rng.below(candidates.len() as u64) as usize];
    let mut board = sample.board.clone();
    board[index] = MinionInstance::new(catalog, 0, pick, replaced.golden);
    let variant = BoardSample {
        hero: sample.hero.clone(),
        playstyles: sample.playstyles,
        turn: 0,
        board,
    };
    Some((variant, pick.clone()))
}

/// 随机换掉一个槽位，换上指定卡（不要求同费用）；用于覆盖重点卡。
fn replace_forced(
    catalog: &Catalog,
    sample: &BoardSample,
    card_id: &str,
    rng: &mut RandomPolicy,
) -> Option<BoardSample> {
    if sample.board.is_empty() || !catalog.cards.contains_key(card_id) {
        return None;
    }
    let index = rng.below(sample.board.len() as u64) as usize;
    if sample.board[index].card_id == card_id {
        return None;
    }
    let mut board = sample.board.clone();
    board[index] = MinionInstance::new(catalog, 0, card_id, false);
    Some(BoardSample {
        hero: sample.hero.clone(),
        playstyles: sample.playstyles,
        turn: 0,
        board,
    })
}

/// 模拟打出效果牌 `disarm`：永久压制一张带嘲讽随从的嘲讽；没有带嘲讽的随从时返回 `None`。
fn disarm_one(
    catalog: &Catalog,
    sample: &BoardSample,
    rng: &mut RandomPolicy,
) -> Option<BoardSample> {
    let taunted: Vec<usize> = sample
        .board
        .iter()
        .enumerate()
        .filter(|(_, minion)| {
            combat::keyword_set(catalog, minion)
                .names()
                .iter()
                .any(|name| name == "taunt")
        })
        .map(|(index, _)| index)
        .collect();
    if taunted.is_empty() {
        return None;
    }
    let index = taunted[rng.below(taunted.len() as u64) as usize];
    let mut board = sample.board.clone();
    board[index].revoke_keyword("taunt", Duration::Permanent);
    Some(BoardSample {
        hero: sample.hero.clone(),
        playstyles: sample.playstyles,
        turn: 0,
        board,
    })
}

/// 把 `first`、`second` 两张随从牌按两种先后顺序真实打出（落点追加到末尾），
/// 返回「先 first 后 second」与「先 second 后 first」两份结算后的棋盘样本。
///
/// 由引擎结算战吼与成长，因此顺序敏感的加成会体现在结果里；任一打出被拒绝时返回 `None`。
fn play_in_both_orders(
    engine: &Engine,
    sample: &BoardSample,
    first: &str,
    second: &str,
) -> Option<(BoardSample, BoardSample)> {
    let play = |order: [&str; 2]| -> Option<BoardSample> {
        let mut state = engine.initial_state([0; 32], playstyles::draw(0));
        engine.start_turn(&mut state).ok()?;
        let player = state.players.get_mut(0)?;
        player.board = sample.board.clone();
        player.hand = order
            .iter()
            .enumerate()
            .map(|(index, card_id)| {
                HandCard::Minion(MinionInstance::new(
                    &engine.catalog,
                    9_000 + index as u64,
                    card_id,
                    false,
                ))
            })
            .collect();
        for _ in 0..2 {
            engine
                .apply(
                    &mut state,
                    0,
                    Intent::PlayCard {
                        hand_index: 0,
                        position: None,
                        target: None,
                    },
                )
                .ok()?;
            // 战吼留下待选（目标、发现等）时取第一个合法选项结算，保证两种顺序口径一致。
            for _ in 0..4 {
                if state.pending.is_empty() {
                    break;
                }
                let choice = rule_engine::legal::legal_actions(engine, &state, 0)
                    .into_iter()
                    .next()?;
                engine.apply(&mut state, 0, choice).ok()?;
            }
            if !state.pending.is_empty() {
                return None;
            }
        }
        Some(BoardSample {
            hero: sample.hero.clone(),
            playstyles: sample.playstyles,
            turn: 0,
            board: state.players.first()?.board.clone(),
        })
    };
    Some((play([first, second])?, play([second, first])?))
}

/// 棋盘上所有随从的卡牌 id，升序排列，用于比较两份棋盘的卡牌多重集。
fn sorted_card_ids(sample: &BoardSample) -> Vec<&str> {
    let mut ids: Vec<&str> = sample
        .board
        .iter()
        .map(|minion| minion.card_id.as_str())
        .collect();
    ids.sort_unstable();
    ids
}

/// 交换两个不同站位；棋盘少于两张随从时返回 `None`。
fn swap_positions(sample: &BoardSample, rng: &mut RandomPolicy) -> Option<BoardSample> {
    let len = sample.board.len();
    if len < 2 {
        return None;
    }
    let first = rng.below(len as u64) as usize;
    let offset = 1 + rng.below((len - 1) as u64) as usize;
    let second = (first + offset) % len;
    let mut board = sample.board.clone();
    board.swap(first, second);
    Some(BoardSample {
        hero: sample.hero.clone(),
        playstyles: sample.playstyles,
        turn: 0,
        board,
    })
}

/// 从棋盘池里抽 `count` 个对手，跳过基准自身。
fn pick_opponents<'a>(
    pool: &'a [BoardSample],
    index: usize,
    count: usize,
    rng: &mut RandomPolicy,
) -> Vec<&'a BoardSample> {
    (0..count)
        .map(|_| {
            let mut pick = rng.below(pool.len() as u64) as usize;
            if pick == index {
                pick = (pick + 1) % pool.len();
            }
            &pool[pick]
        })
        .collect()
}

/// 生成对照数据。
///
/// 先用 `games` 局启发式对局采出棋盘池，再对每份棋盘各出一条换牌对照与一条换站位对照。
/// 同 `seed` 同参数输出逐位一致。
pub fn generate_control_pairs(
    catalog: &Catalog,
    games: usize,
    seed: u64,
    focus: &[String],
) -> Vec<ControlPair> {
    let mut pool: Vec<BoardSample> = Vec::new();
    for pair in generate_pairs(catalog, games, seed) {
        pool.push(pair.a);
        pool.push(pair.b);
    }
    if pool.len() < OPPONENTS + 1 {
        return Vec::new();
    }

    let mut rng = RandomPolicy::new(seed ^ 0xC041_7201_5EED_0001);
    let engine = Engine::from_catalog(catalog.clone());
    let shop_minions: Vec<&String> = catalog
        .cards
        .values()
        .filter(|card| card.card_type == CardType::Minion && card.in_shop_pool && card.enabled)
        .map(|card| &card.id)
        .collect();
    let mut out = Vec::new();
    for (index, base) in pool.iter().enumerate() {
        // 重点卡按基准序号轮转，每张均分尝试次数，不被少数难过阈值的卡饿死别的卡。
        let forced_card = (!focus.is_empty()).then(|| focus[index % focus.len()].as_str());
        let opponents = pick_opponents(&pool, index, OPPONENTS, &mut rng);
        let fine_opponents = pick_opponents(&pool, index, FINE_OPPONENTS, &mut rng);
        let eval_seed = pair_seed(seed, index);
        let base_rate = win_rate(catalog, &base.board, &opponents, eval_seed);
        let fine_base_rate = win_rate(catalog, &base.board, &fine_opponents, eval_seed);

        let mut variants: Vec<(BoardSample, ControlKind, Option<String>)> = Vec::new();
        if let Some((variant, card)) = replace_one(catalog, base, &mut rng) {
            variants.push((variant, ControlKind::Replace, Some(card)));
        }
        if let Some(card) = forced_card
            && let Some(variant) = replace_forced(catalog, base, card, &mut rng)
        {
            variants.push((variant, ControlKind::Replace, Some(card.to_string())));
        }
        if let Some(variant) = disarm_one(catalog, base, &mut rng) {
            variants.push((variant, ControlKind::Effect, Some("disarm".to_string())));
        }
        for _ in 0..REPOSITION_TRIES {
            if let Some(variant) = swap_positions(base, &mut rng) {
                variants.push((variant, ControlKind::Reposition, None));
            }
        }
        for (variant, kind, introduced_card) in variants {
            let (delta, threshold) = match kind {
                ControlKind::Replace => (
                    win_rate(catalog, &variant.board, &opponents, eval_seed) - base_rate,
                    MIN_DELTA,
                ),
                ControlKind::Reposition
                | ControlKind::Effect
                | ControlKind::Order
                | ControlKind::Hero
                | ControlKind::HeroRecruit => (
                    win_rate(catalog, &variant.board, &fine_opponents, eval_seed) - fine_base_rate,
                    FINE_MIN_DELTA,
                ),
            };
            if delta.abs() < threshold {
                continue;
            }
            out.push(ControlPair {
                pair: BoardPair {
                    a: variant,
                    b: base.clone(),
                    a_wins: delta > 0.0,
                },
                kind,
                delta,
                introduced_card,
                group: index,
            });
        }
        // 出牌顺序：同两张牌先后顺序不同，由引擎真实结算后比较胜率；需要为两张新牌留出空位。
        if base.board.len() + 2 <= MAX_BOARD && shop_minions.len() >= 2 {
            for _ in 0..ORDER_TRIES {
                let first = shop_minions[rng.below(shop_minions.len() as u64) as usize];
                let second = shop_minions[rng.below(shop_minions.len() as u64) as usize];
                if first == second {
                    continue;
                }
                let Some((forward, backward)) = play_in_both_orders(&engine, base, first, second)
                else {
                    continue;
                };
                // 某种顺序下有牌被消耗或多出牌时，两侧不再只差顺序，丢弃。
                if forward.board == backward.board
                    || sorted_card_ids(&forward) != sorted_card_ids(&backward)
                {
                    continue;
                }
                let delta = win_rate(catalog, &forward.board, &fine_opponents, eval_seed)
                    - win_rate(catalog, &backward.board, &fine_opponents, eval_seed);
                if delta.abs() < FINE_MIN_DELTA {
                    continue;
                }
                out.push(ControlPair {
                    pair: BoardPair {
                        a: forward,
                        b: backward,
                        a_wins: delta > 0.0,
                    },
                    kind: ControlKind::Order,
                    delta,
                    introduced_card: None,
                    group: index,
                });
            }
        }
        // 换英雄：同一棋盘只换英雄，用带英雄的战斗口径比较胜率。
        for _ in 0..HERO_TRIES {
            let first = COMBAT_HEROES[rng.below(COMBAT_HEROES.len() as u64) as usize];
            let second = COMBAT_HEROES[rng.below(COMBAT_HEROES.len() as u64) as usize];
            if first == second {
                continue;
            }
            let with = |hero: &str| BoardSample {
                hero: hero.to_string(),
                playstyles: base.playstyles,
                turn: 0,
                board: base.board.clone(),
            };
            let (a, b) = (with(first), with(second));
            let delta = win_rate_with_hero(&engine, &a, &fine_opponents, eval_seed)
                - win_rate_with_hero(&engine, &b, &fine_opponents, eval_seed);
            if delta.abs() < FINE_MIN_DELTA {
                continue;
            }
            out.push(ControlPair {
                pair: BoardPair {
                    a,
                    b,
                    a_wins: delta > 0.0,
                },
                kind: ControlKind::Hero,
                delta,
                introduced_card: None,
                group: index,
            });
        }
        // 招募期英雄：同一起始棋盘、同种子与同商店序列，只换英雄跑若干回合招募，
        // 以回合结束棋盘的战斗胜率差为标签。口径与噪声门槛见 `control_hero_recruit`。
        out.extend(control_hero_recruit::generate_hero_recruit_controls(
            &engine,
            base,
            &fine_opponents,
            eval_seed,
            index,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn same_seed_gives_identical_controls() {
        let catalog = catalog();
        let focus = focus_cards();
        let first = generate_control_pairs(&catalog, 2, 7, &focus);
        let second = generate_control_pairs(&catalog, 2, 7, &focus);
        assert_eq!(first, second);
    }

    fn focus_cards() -> Vec<String> {
        NEW_MECHANIC_MINIONS
            .iter()
            .map(|id| id.to_string())
            .collect()
    }

    #[test]
    fn focus_cards_exist_in_catalog_as_shop_minions() {
        let catalog = catalog();
        for id in NEW_MECHANIC_MINIONS {
            let card = catalog
                .cards
                .get(id)
                .unwrap_or_else(|| panic!("卡表缺少 {id}"));
            assert!(
                card.card_type == CardType::Minion && card.in_shop_pool && card.enabled,
                "{id}"
            );
        }
    }

    #[test]
    fn small_change_controls_use_fine_resolution_and_threshold() {
        let catalog = catalog();
        let controls = generate_control_pairs(&catalog, 6, 5, &focus_cards());
        let small: Vec<&ControlPair> = controls
            .iter()
            .filter(|control| control.kind != ControlKind::Replace)
            .collect();
        assert!(!small.is_empty(), "应产出小改动对照");
        // 招募期英雄必须全部有对照：22 个英雄在 games=6 的样本上都要至少出现一次。
        let covered: std::collections::BTreeSet<&str> = controls
            .iter()
            .filter(|control| control.kind == ControlKind::HeroRecruit)
            .flat_map(|control| [control.pair.a.hero.as_str(), control.pair.b.hero.as_str()])
            .collect();
        let missing: Vec<&str> = RECRUIT_HEROES
            .iter()
            .copied()
            .filter(|hero| !covered.contains(hero))
            .collect();
        assert!(missing.is_empty(), "招募期英雄缺少对照：{missing:?}");
        for control in small {
            assert!(control.delta.abs() >= FINE_MIN_DELTA, "{:?}", control.kind);
            // 平局记 0.5，差值的最小粒度是 1 / (2 * FINE_OPPONENTS)。
            let steps = control.delta.abs() * (2 * FINE_OPPONENTS) as f32;
            assert!(
                (steps - steps.round()).abs() < 1e-3,
                "差值应是 1/(2*FINE_OPPONENTS) 的整数倍"
            );
        }
    }

    #[test]
    fn labels_follow_delta_and_meet_threshold() {
        let catalog = catalog();
        let controls = generate_control_pairs(&catalog, 2, 11, &focus_cards());
        assert!(!controls.is_empty(), "小规模也应产出对照");
        for control in &controls {
            let threshold = match control.kind {
                ControlKind::Replace => MIN_DELTA,
                ControlKind::Reposition
                | ControlKind::Effect
                | ControlKind::Order
                | ControlKind::Hero
                | ControlKind::HeroRecruit => FINE_MIN_DELTA,
            };
            assert!(control.delta.abs() >= threshold);
            assert_eq!(control.pair.a_wins, control.delta > 0.0);
        }
    }

    fn has_taunt(catalog: &Catalog, minion: &MinionInstance) -> bool {
        combat::keyword_set(catalog, minion)
            .names()
            .iter()
            .any(|name| name == "taunt")
    }

    #[test]
    fn disarm_removes_taunt_from_one_minion_only() {
        let catalog = catalog();
        let knight = MinionInstance::new(&catalog, 1, "knight", false);
        let parrot = MinionInstance::new(&catalog, 2, "parrot", false);
        assert!(has_taunt(&catalog, &knight), "夹具要求 knight 带嘲讽");
        let sample = BoardSample {
            hero: "h".to_string(),
            playstyles: 0,
            turn: 0,
            board: vec![knight, parrot],
        };
        let mut rng = RandomPolicy::new(1);
        let variant = disarm_one(&catalog, &sample, &mut rng).expect("有嘲讽随从应能构造");
        assert!(!has_taunt(&catalog, &variant.board[0]));
        assert_eq!(variant.board[1], sample.board[1]);
    }

    #[test]
    fn disarm_needs_a_taunt_minion() {
        let catalog = catalog();
        let parrot = MinionInstance::new(&catalog, 1, "parrot", false);
        assert!(!has_taunt(&catalog, &parrot), "夹具要求 parrot 无嘲讽");
        let sample = BoardSample {
            hero: "h".to_string(),
            playstyles: 0,
            turn: 0,
            board: vec![parrot],
        };
        let mut rng = RandomPolicy::new(1);
        assert!(disarm_one(&catalog, &sample, &mut rng).is_none());
    }

    #[test]
    fn play_in_both_orders_settles_both_cards() {
        use rule_engine::engine::Engine;

        let catalog = catalog();
        let engine = Engine::from_catalog(catalog.clone());
        let sample = BoardSample {
            hero: "h".to_string(),
            playstyles: 0,
            turn: 0,
            board: vec![
                MinionInstance::new(&catalog, 1, "parrot", false),
                MinionInstance::new(&catalog, 2, "penguin", false),
            ],
        };
        let (forward, backward) = play_in_both_orders(&engine, &sample, "archimedes", "albatross")
            .expect("两张无目标随从应能按两种顺序打出");
        for board in [&forward.board, &backward.board] {
            assert_eq!(board.len(), 4);
            for card in ["archimedes", "albatross"] {
                assert!(board.iter().any(|minion| minion.card_id == card), "{card}");
            }
        }
        assert_eq!(forward.board[2].card_id, "archimedes");
        assert_eq!(backward.board[2].card_id, "albatross");
    }

    #[test]
    fn hero_changes_win_rate_for_combat_heroes() {
        let catalog = catalog();
        let engine = Engine::from_catalog(catalog.clone());
        let pool: Vec<BoardSample> = generate_pairs(&catalog, 4, 3)
            .into_iter()
            .flat_map(|pair| [pair.a, pair.b])
            .collect();
        assert!(pool.len() > OPPONENTS + 1);
        let opponents: Vec<&BoardSample> = pool.iter().take(OPPONENTS).collect();
        let mut differing = 0;
        for base in pool.iter().skip(OPPONENTS) {
            let with = |hero: &str| {
                let sample = BoardSample {
                    hero: hero.to_string(),
                    playstyles: base.playstyles,
                    turn: 0,
                    board: base.board.clone(),
                };
                win_rate_with_hero(&engine, &sample, &opponents, 1)
            };
            if (with("rutherford") - with("mozi")).abs() > 0.0
                || (with("simaqian") - with("rutherford")).abs() > 0.0
            {
                differing += 1;
            }
        }
        assert!(differing > 0, "换英雄应在部分棋盘上改变胜率");
    }

    #[test]
    fn hero_controls_share_board_and_differ_only_in_hero() {
        let catalog = catalog();
        let controls = generate_control_pairs(&catalog, 6, 5, &focus_cards());
        let heroes: Vec<&ControlPair> = controls
            .iter()
            .filter(|control| control.kind == ControlKind::Hero)
            .collect();
        assert!(!heroes.is_empty(), "应产出换英雄对照");
        for control in heroes {
            assert_eq!(control.pair.a.board, control.pair.b.board);
            assert_ne!(control.pair.a.hero, control.pair.b.hero);
            assert!(
                COMBAT_HEROES.contains(&control.pair.a.hero.as_str())
                    && COMBAT_HEROES.contains(&control.pair.b.hero.as_str())
            );
        }
    }

    #[test]
    fn order_controls_share_cards_and_differ_only_in_order() {
        let catalog = catalog();
        let controls = generate_control_pairs(&catalog, 6, 5, &focus_cards());
        let orders: Vec<&ControlPair> = controls
            .iter()
            .filter(|control| control.kind == ControlKind::Order)
            .collect();
        assert!(!orders.is_empty(), "应产出出牌顺序对照");
        for control in orders {
            let ids = |sample: &BoardSample| {
                let mut ids: Vec<String> = sample
                    .board
                    .iter()
                    .map(|minion| minion.card_id.clone())
                    .collect();
                ids.sort();
                ids
            };
            assert_eq!(ids(&control.pair.a), ids(&control.pair.b));
            assert_ne!(control.pair.a.board, control.pair.b.board);
        }
    }

    #[test]
    fn effect_controls_record_disarm_and_drop_taunt() {
        let catalog = catalog();
        let controls = generate_control_pairs(&catalog, 2, 5, &focus_cards());
        // release 下 171 个样本实测 disarm 的胜率差最大 8/256、中位约 1/256，
        // 达不到 FINE_MIN_DELTA，所以常态下不会产出效果牌对照，这里只校验产出时的性质。
        let effects: Vec<&ControlPair> = controls
            .iter()
            .filter(|control| control.kind == ControlKind::Effect)
            .collect();
        for control in effects {
            assert_eq!(control.introduced_card.as_deref(), Some("disarm"));
            let taunts = |sample: &BoardSample| {
                sample
                    .board
                    .iter()
                    .filter(|minion| has_taunt(&catalog, minion))
                    .count()
            };
            assert_eq!(taunts(&control.pair.a) + 1, taunts(&control.pair.b));
        }
    }

    #[test]
    fn metadata_lines_align_with_controls() {
        let catalog = catalog();
        let controls = generate_control_pairs(&catalog, 2, 11, &focus_cards());
        let lines = metadata_lines(&controls);
        assert_eq!(lines.len(), controls.len());
        for (control, line) in controls.iter().zip(&lines) {
            let value: serde_json::Value = serde_json::from_str(line).expect("合法 JSON");
            let kind = match control.kind {
                ControlKind::Replace => "replace",
                ControlKind::Reposition => "reposition",
                ControlKind::Effect => "effect",
                ControlKind::Order => "order",
                ControlKind::Hero => "hero",
                ControlKind::HeroRecruit => "hero_recruit",
            };
            assert_eq!(value["kind"], kind);
            assert_eq!(
                value["delta"].as_f64().expect("delta") as f32,
                control.delta
            );
            match &control.introduced_card {
                Some(card) => assert_eq!(value["introduced_card"], card.as_str()),
                None => assert!(value["introduced_card"].is_null()),
            }
            assert_eq!(
                value["group"].as_u64().expect("group"),
                control.group as u64
            );
        }
        // 对照按基准棋盘顺序生成，组号即基准序号，只增不减。
        assert!(
            controls
                .windows(2)
                .all(|pair| pair[0].group <= pair[1].group)
        );
    }
}
