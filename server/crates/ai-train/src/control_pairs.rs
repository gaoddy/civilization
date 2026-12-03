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
use rule_engine::rng::{RngStreams, seed_from_u64};
use rule_engine::state::MinionInstance;

use crate::board_pairs::{BoardPair, BoardSample, generate_pairs, pair_seed};
use crate::random_policy::RandomPolicy;

/// 每个棋盘对照的对手数；胜率分辨率为 `1 / OPPONENTS`。
pub const OPPONENTS: usize = 8;
/// 胜率差低于该值的对照不入库。
pub const MIN_DELTA: f32 = 0.25;
/// 换站位对胜率影响小，阈值取一个对手的分辨率。
pub const REPOSITION_MIN_DELTA: f32 = 1.0 / OPPONENTS as f32;
/// 每份基准棋盘尝试的换站位次数。
const REPOSITION_TRIES: usize = 4;

/// 近期新机制涉及的商店随从：进击（19 张）与头足纲（5 张，`giant-squid` 同属进击）。
///
/// 生成时按轮转强制放入对照，保证覆盖；效果牌 `disarm`（移除关键词）需要打出流程，
/// 不在棋盘替换对照内。
pub const NEW_MECHANIC_MINIONS: [&str; 23] = [
    "bacteria-king",
    "crocodile-king",
    "giant-squid",
    "locust",
    "parasitic-wasp",
    "parrot",
    "penguin",
    "plant-photosynthesis",
    "python",
    "robot-dog",
    "salmon",
    "shiitake",
    "staghorn-coral",
    "steam-locomotive",
    "trypanosome",
    "viking-warrior",
    "virus-king",
    "war-elephant",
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
            };
            serde_json::json!({
                "kind": kind,
                "delta": control.delta,
                "introduced_card": control.introduced_card,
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
}

/// 一条对照：`pair.a` 与 `pair.b` 只差一处改动，`pair.a_wins` 表示 `a` 的胜率更高。
#[derive(Debug, Clone, PartialEq)]
pub struct ControlPair {
    pub pair: BoardPair,
    pub kind: ControlKind,
    /// `a` 胜率减 `b` 胜率。
    pub delta: f32,
    /// 变体引入了哪张卡（仅 `Replace`），用于统计新机制卡的覆盖。
    pub introduced_card: Option<String>,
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
        board,
    })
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
        board,
    })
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
    let mut out = Vec::new();
    for (index, base) in pool.iter().enumerate() {
        // 重点卡按基准序号轮转，每张均分尝试次数，不被少数难过阈值的卡饿死别的卡。
        let forced_card = (!focus.is_empty()).then(|| focus[index % focus.len()].as_str());
        let opponents: Vec<&BoardSample> = (0..OPPONENTS)
            .map(|_| {
                let mut pick = rng.below(pool.len() as u64) as usize;
                if pick == index {
                    pick = (pick + 1) % pool.len();
                }
                &pool[pick]
            })
            .collect();
        let eval_seed = pair_seed(seed, index);
        let base_rate = win_rate(catalog, &base.board, &opponents, eval_seed);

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
            let rate = win_rate(catalog, &variant.board, &opponents, eval_seed);
            let delta = rate - base_rate;
            let threshold = match kind {
                ControlKind::Replace => MIN_DELTA,
                ControlKind::Reposition | ControlKind::Effect => REPOSITION_MIN_DELTA,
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
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Catalog {
        Catalog::from_json(
            include_str!("../../../data/v0.1/cards.json"),
            include_str!("../../../data/v0.1/heroes.json"),
            include_str!("../../../data/v0.1/skills.json"),
            include_str!("../../../data/v0.1/config.json"),
            include_str!("../../../data/v0.1/taxonomy.json"),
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
                card.card_type == CardType::Minion && card.in_shop_pool,
                "{id}"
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
                ControlKind::Reposition | ControlKind::Effect => REPOSITION_MIN_DELTA,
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
            board: vec![parrot],
        };
        let mut rng = RandomPolicy::new(1);
        assert!(disarm_one(&catalog, &sample, &mut rng).is_none());
    }

    #[test]
    fn effect_controls_record_disarm_and_drop_taunt() {
        let catalog = catalog();
        let controls = generate_control_pairs(&catalog, 6, 5, &focus_cards());
        let effects: Vec<&ControlPair> = controls
            .iter()
            .filter(|control| control.kind == ControlKind::Effect)
            .collect();
        assert!(!effects.is_empty(), "应产出效果牌对照");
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
        }
    }
}
