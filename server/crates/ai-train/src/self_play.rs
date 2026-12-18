//! 自对弈棋盘采样：用指定权重跑完整对局，按快照回合收集各座位棋盘。
//!
//! 产物是纯棋盘样本（不带胜负标签），供 `train-recruit --self-play-boards`
//! 混入对手池，让对手分布随当前策略变化。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ai_core::{ActionFeatures, playstyle_mask};
use ai_model::{ModelConfig, Weights, forward};
use rule_engine::data::Catalog;
use rule_engine::state::{MinionInstance, MinionStats, Seat};

use crate::board_pairs::BoardSample;
use crate::env::PLAYER_COUNT;
use crate::env_full::FullEnv;
use crate::league::League;
use crate::random_policy::RandomPolicy;

/// 采样回合：与棋盘对数据一致。
const SNAPSHOT_TURNS: [u8; 4] = [5, 10, 15, 20];
/// 单局最多推进的决策数；超过视为异常并截断。
const MAX_STEPS: usize = 20_000;
/// 每个座位给出的英雄候选数。
const HERO_CANDIDATES: usize = 4;

#[derive(serde::Serialize, serde::Deserialize)]
struct BoardLine {
    hero: String,
    playstyles: u16,
    turn: u8,
    /// 采样时的时代；旧数据缺省 0，向后兼容。
    #[serde(default)]
    era: u8,
    board: Vec<MinionLine>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct MinionLine {
    card: String,
    golden: bool,
    attack: i32,
    health: i32,
}

/// 用给定权重跑 `episodes` 局八人完整对局，收集快照回合的棋盘。
pub fn generate_self_play_boards(
    catalog: &Catalog,
    weights: &Weights,
    episodes: usize,
    seed: u64,
) -> Result<Vec<BoardSample>, String> {
    if episodes == 0 || catalog.heroes.is_empty() {
        return Err("自对弈需要至少 1 局与至少 1 个英雄".to_string());
    }
    let model = ModelConfig::from_weights(weights).map_err(|error| error.to_string())?;
    let mut boards = Vec::new();
    for episode in 0..episodes {
        let game_seed = seed.wrapping_add(episode as u64);
        let candidates = hero_candidates(catalog, game_seed);
        let heroes: BTreeMap<Seat, String> = candidates
            .iter()
            .map(|(seat, options)| (*seat, options[0].clone()))
            .collect();
        let mut env = FullEnv::new(catalog, League::new(0, 0));
        env.reset(game_seed, &candidates)
            .map_err(|error| error.to_string())?;
        env.start_with_heroes(&heroes)
            .map_err(|error| error.to_string())?;
        let playstyles = state_playstyles(&env);
        let mut sampled = BTreeSet::new();
        let mut steps = 0usize;
        while let Some(seat) = env.current_seat() {
            let turn = env.turn();
            if SNAPSHOT_TURNS.contains(&turn) && sampled.insert(turn) {
                for player in &env.state().players {
                    if player.eliminated || player.board.is_empty() {
                        continue;
                    }
                    let Some(hero) = player.hero.clone() else {
                        continue;
                    };
                    boards.push(BoardSample {
                        hero,
                        playstyles,
                        turn,
                        era: player.era as u8,
                        board: player.board.clone(),
                    });
                }
            }
            let options = env.action_candidates(seat);
            if options.is_empty() {
                break;
            }
            let features: Vec<ActionFeatures> =
                options.iter().map(|(_, feature)| *feature).collect();
            let (logits, _) = forward(weights, &model, &env.observe(seat), &features)
                .map_err(|error| error.to_string())?;
            let choice = argmax(&logits);
            env.step(options[choice].0.clone())
                .map_err(|error| error.to_string())?;
            steps += 1;
            if steps >= MAX_STEPS {
                break;
            }
        }
    }
    Ok(boards)
}

/// 写自对弈棋盘 JSONL；一行一个样本。
pub fn write_boards(path: &Path, boards: &[BoardSample]) -> Result<(), String> {
    let mut text = String::new();
    for board in boards {
        let line = BoardLine {
            hero: board.hero.clone(),
            playstyles: board.playstyles,
            turn: board.turn,
            era: board.era,
            board: board
                .board
                .iter()
                .map(|minion| MinionLine {
                    card: minion.card_id.clone(),
                    golden: minion.golden,
                    attack: minion.attack(),
                    health: minion.health(),
                })
                .collect(),
        };
        text.push_str(&serde_json::to_string(&line).map_err(|error| error.to_string())?);
        text.push('\n');
    }
    std::fs::write(path, text).map_err(|error| format!("写自对弈棋盘失败：{error}"))
}

/// 读自对弈棋盘 JSONL；空行跳过，实例编号从 `base` 起分配。
pub fn read_boards(path: &Path, catalog: &Catalog) -> Result<Vec<BoardSample>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("读取自对弈棋盘 {} 失败：{error}", path.display()))?;
    let mut boards = Vec::new();
    let mut next_id = 1_000_000u64;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parsed: BoardLine =
            serde_json::from_str(line).map_err(|error| format!("解析自对弈棋盘失败：{error}"))?;
        let board = parsed
            .board
            .iter()
            .map(|minion| {
                let mut instance =
                    MinionInstance::new(catalog, next_id, &minion.card, minion.golden);
                next_id += 1;
                instance.stats = MinionStats::new(minion.attack, minion.health);
                instance
            })
            .collect();
        boards.push(BoardSample {
            hero: parsed.hero,
            playstyles: parsed.playstyles,
            turn: parsed.turn,
            era: parsed.era,
            board,
        });
    }
    Ok(boards)
}

fn hero_candidates(catalog: &Catalog, seed: u64) -> BTreeMap<Seat, Vec<String>> {
    let mut heroes: Vec<String> = catalog.heroes.keys().cloned().collect();
    let mut rng = RandomPolicy::new(seed ^ 0x4852_4552_4F45);
    for i in (1..heroes.len()).rev() {
        let j = rng.below((i + 1) as u64) as usize;
        heroes.swap(i, j);
    }
    let per_seat = HERO_CANDIDATES.min(heroes.len());
    (0..PLAYER_COUNT as Seat)
        .map(|seat| {
            let start = seat as usize % heroes.len();
            let options = (0..per_seat)
                .map(|offset| heroes[(start + offset) % heroes.len()].clone())
                .collect();
            (seat, options)
        })
        .collect()
}

fn state_playstyles(env: &FullEnv) -> u16 {
    let ids: Vec<String> = env
        .state()
        .enabled_playstyles
        .iter()
        .map(|style| style.id().to_string())
        .collect();
    playstyle_mask(&ids)
}

fn argmax(values: &[f32]) -> usize {
    values
        .iter()
        .enumerate()
        .max_by(|left, right| {
            left.1
                .partial_cmp(right.1)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(index, _)| index)
        .unwrap_or(0)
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
    fn hero_candidates_give_each_seat_four_options() {
        let catalog = catalog();
        let candidates = hero_candidates(&catalog, 7);
        assert_eq!(candidates.len(), PLAYER_COUNT);
        for options in candidates.values() {
            assert_eq!(options.len(), HERO_CANDIDATES.min(catalog.heroes.len()));
        }
    }

    #[test]
    fn board_round_trip_keeps_turn_and_stats() {
        let catalog = catalog();
        let hero = catalog.heroes.keys().next().expect("英雄").clone();
        let card = catalog
            .cards
            .values()
            .find(|card| card.in_shop_pool && card.enabled && card.attack.is_some())
            .expect("商店随从")
            .id
            .clone();
        let mut minion = MinionInstance::new(&catalog, 1, &card, false);
        minion.stats = MinionStats::new(3, 5);
        let boards = vec![BoardSample {
            hero,
            playstyles: 3,
            turn: 10,
            era: 1,
            board: vec![minion],
        }];
        let dir = std::env::temp_dir().join("ai-train-self-play-test");
        std::fs::create_dir_all(&dir).expect("目录");
        let path = dir.join("boards.jsonl");
        write_boards(&path, &boards).expect("写");
        let parsed = read_boards(&path, &catalog).expect("读");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].hero, boards[0].hero);
        assert_eq!(parsed[0].playstyles, 3);
        assert_eq!(parsed[0].turn, 10);
        assert_eq!(parsed[0].board.len(), 1);
        assert_eq!(parsed[0].board[0].card_id, card);
        assert_eq!(parsed[0].board[0].attack(), 3);
        assert_eq!(parsed[0].board[0].health(), 5);
        std::fs::remove_file(&path).ok();
    }
}
