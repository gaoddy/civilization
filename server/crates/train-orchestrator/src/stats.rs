//! 逐局明细的聚合：英雄名次、冠军阵容、随从统计与座位经济。

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::model::{
    BoardCombo, BoardComboCard, BoardMinion, CardStat, ChampionCardStat, ChampionEntry,
    EconomyAverage, EconomyDistribution, EconomyMetricStat, EconomyRow, GameDetail, HeroStat,
    SeatEconomy, Stats4,
};

/// 读取 JSONL；跳过解析失败的行（含最后一条写了一半的记录）。
#[derive(Debug, Clone, Default)]
pub struct DetailSet {
    pub games: Vec<GameDetail>,
    pub skipped_lines: usize,
}

pub fn load_details(path: &Path) -> DetailSet {
    let data = match fs::read_to_string(path) {
        Ok(data) => data,
        Err(_) => return DetailSet::default(),
    };
    let mut set = DetailSet::default();
    for line in data.lines() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<GameDetail>(line) {
            Ok(game) => set.games.push(game),
            Err(_) => set.skipped_lines += 1,
        }
    }
    set
}

/// 卡牌 id → 中文名与随从等级；名称缺失回退为 id。
#[derive(Debug, Clone, Default)]
pub struct NameMap {
    names: HashMap<String, String>,
    levels: HashMap<String, u8>,
}

impl NameMap {
    /// 从 `server/data/current/client-text.json` 读取 `locales[default_locale]`，
    /// 从 `server/data/current/cards.json` 读取随从等级（星级）。
    pub fn load(repo_root: &Path) -> Self {
        let names = load_names(&repo_root.join("server/data/current/client-text.json"));
        let levels = load_levels(&repo_root.join("server/data/current/cards.json"));
        Self { names, levels }
    }

    pub fn name(&self, id: &str) -> String {
        self.names
            .get(id)
            .cloned()
            .unwrap_or_else(|| id.to_string())
    }

    pub fn level(&self, id: &str) -> Option<u8> {
        self.levels.get(id).copied()
    }
}

fn load_names(path: &Path) -> HashMap<String, String> {
    let Ok(data) = fs::read(path) else {
        return HashMap::new();
    };
    let Ok(value) = serde_json::from_slice::<Value>(&data) else {
        return HashMap::new();
    };
    let locale = value
        .get("default_locale")
        .and_then(Value::as_str)
        .unwrap_or("zh-Hans");
    let mut names = HashMap::new();
    if let Some(entries) = value
        .get("locales")
        .and_then(|locales| locales.get(locale))
        .and_then(Value::as_object)
    {
        for (key, text) in entries {
            let Some(id) = key
                .strip_prefix("card.")
                .and_then(|rest| rest.strip_suffix(".name"))
            else {
                continue;
            };
            if let Some(text) = text.as_str() {
                names.insert(id.to_string(), text.to_string());
            }
        }
    }
    names
}

fn load_levels(path: &Path) -> HashMap<String, u8> {
    let Ok(data) = fs::read(path) else {
        return HashMap::new();
    };
    let Ok(value) = serde_json::from_slice::<Value>(&data) else {
        return HashMap::new();
    };
    let mut levels = HashMap::new();
    let Some(entries) = value.as_array() else {
        return levels;
    };
    for entry in entries {
        let Some(id) = entry.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(level) = entry
            .get("level")
            .and_then(Value::as_u64)
            .and_then(|value| u8::try_from(value).ok())
            .filter(|value| *value > 0)
        else {
            continue;
        };
        levels.insert(id.to_string(), level);
    }
    levels
}

fn role_matches(role: Option<&str>) -> impl Fn(&crate::model::SeatDetail) -> bool {
    let role = role.map(str::to_string);
    move |seat| role.as_deref().is_none_or(|role| seat.role == role)
}

/// 英雄名次统计；只计有名次的座位。
pub fn hero_stats(games: &[GameDetail], role: Option<&str>, names: &NameMap) -> Vec<HeroStat> {
    struct Acc {
        games: u32,
        placements: Vec<f64>,
        wins: u32,
        top4: u32,
        champions: u32,
    }
    let mut map: HashMap<String, Acc> = HashMap::new();
    for game in games {
        let matches = role_matches(role);
        for seat in game.seats.iter().filter(|seat| matches(seat)) {
            let Some(hero_id) = seat.hero_id.as_deref() else {
                continue;
            };
            let Some(placement) = seat.placement else {
                continue;
            };
            let acc = map.entry(hero_id.to_string()).or_insert(Acc {
                games: 0,
                placements: Vec::new(),
                wins: 0,
                top4: 0,
                champions: 0,
            });
            acc.games += 1;
            acc.placements.push(f64::from(placement));
            if placement == 1 {
                acc.wins += 1;
                acc.champions += 1;
            }
            if placement <= 4 {
                acc.top4 += 1;
            }
        }
    }
    let mut heroes: Vec<HeroStat> = map
        .into_iter()
        .map(|(hero_id, acc)| {
            let games = f64::from(acc.games);
            HeroStat {
                name: names.name(&hero_id),
                mean_placement: acc.placements.iter().sum::<f64>() / games,
                placement_stats: Stats4::of(&acc.placements),
                win_rate: f64::from(acc.wins) / games,
                top4_rate: f64::from(acc.top4) / games,
                champion_count: acc.champions,
                games: acc.games,
                hero_id,
            }
        })
        .collect();
    heroes.sort_by(|left, right| {
        right
            .games
            .cmp(&left.games)
            .then_with(|| left.hero_id.cmp(&right.hero_id))
    });
    heroes
}

/// 冠军随从统计；分母为有冠军的局数。
pub fn champion_stats(games: &[GameDetail], names: &NameMap) -> Vec<ChampionCardStat> {
    struct Acc {
        appearances: u32,
        attacks: Vec<f64>,
        healths: Vec<f64>,
        golden: u32,
        position: i64,
    }
    let mut map: HashMap<String, Acc> = HashMap::new();
    let mut champions = 0u32;
    for game in games {
        let Some(champion) = game.champion_seat else {
            continue;
        };
        let Some(seat) = game.seats.iter().find(|seat| seat.seat == champion) else {
            continue;
        };
        champions += 1;
        for minion in &seat.board {
            let acc = map.entry(minion.card_id.clone()).or_insert(Acc {
                appearances: 0,
                attacks: Vec::new(),
                healths: Vec::new(),
                golden: 0,
                position: 0,
            });
            acc.appearances += 1;
            acc.attacks.push(f64::from(minion.attack));
            acc.healths.push(f64::from(minion.health));
            acc.golden += u32::from(minion.golden);
            acc.position += i64::from(minion.position);
        }
    }
    let denominator = f64::from(champions.max(1));
    let mut stats: Vec<ChampionCardStat> = map
        .into_iter()
        .map(|(card_id, acc)| {
            let count = f64::from(acc.appearances);
            ChampionCardStat {
                name: names.name(&card_id),
                appearance_rate: f64::from(acc.appearances) / denominator,
                mean_attack: acc.attacks.iter().sum::<f64>() / count,
                attack_stats: Stats4::of(&acc.attacks),
                mean_health: acc.healths.iter().sum::<f64>() / count,
                health_stats: Stats4::of(&acc.healths),
                golden_rate: f64::from(acc.golden) / count,
                mean_position: acc.position as f64 / count,
                appearances: acc.appearances,
                card_id,
            }
        })
        .collect();
    stats.sort_by(|left, right| {
        right
            .appearances
            .cmp(&left.appearances)
            .then_with(|| left.card_id.cmp(&right.card_id))
    });
    stats
}

/// 冠军阵容历史，按种子倒序。
pub fn champions(games: &[GameDetail], names: &NameMap, limit: usize) -> Vec<ChampionEntry> {
    let mut entries: Vec<ChampionEntry> = games
        .iter()
        .filter(|game| !game.truncated)
        .filter_map(|game| {
            let champion = game.champion_seat?;
            let seat = game.seats.iter().find(|seat| seat.seat == champion)?;
            let hero_name = seat.hero_id.as_deref().map(|id| names.name(id));
            let board_names = seat
                .board
                .iter()
                .map(|minion| names.name(&minion.card_id))
                .collect();
            Some(ChampionEntry {
                seed: game.seed,
                turn: game.turn,
                era: seat.era,
                hero_id: seat.hero_id.clone(),
                hero_name,
                board: seat.board.clone(),
                names: board_names,
            })
        })
        .collect();
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.seed));
    entries.truncate(limit);
    entries
}

/// 冠军终局棋盘的最强组合。
///
/// 只统计未截断局，按随从（`card_id`、金色）多重集归并；战力为该次棋盘
/// 全部随从的攻击与生命之和。按最高战力降序、出现次数降序排序，代表随从
/// 取最高战力的一次实例。
pub fn board_combos(games: &[GameDetail], names: &NameMap, limit: usize) -> Vec<BoardCombo> {
    struct Acc {
        appearances: u32,
        power_sum: i64,
        max_power: i64,
        best_cards: Vec<BoardComboCard>,
        heroes: HashMap<String, u32>,
    }
    let mut map: HashMap<Vec<(String, bool)>, Acc> = HashMap::new();
    for game in games {
        if game.truncated {
            continue;
        }
        let Some(champion) = game.champion_seat else {
            continue;
        };
        let Some(seat) = game.seats.iter().find(|seat| seat.seat == champion) else {
            continue;
        };
        if seat.board.is_empty() {
            continue;
        }
        let mut board: Vec<&BoardMinion> = seat.board.iter().collect();
        board.sort_by_key(|minion| minion.position);
        let mut key: Vec<(String, bool)> = board
            .iter()
            .map(|minion| (minion.card_id.clone(), minion.golden))
            .collect();
        key.sort();
        let power: i64 = board
            .iter()
            .map(|minion| i64::from(minion.attack) + i64::from(minion.health))
            .sum();
        let acc = map.entry(key).or_insert_with(|| Acc {
            appearances: 0,
            power_sum: 0,
            max_power: i64::MIN,
            best_cards: Vec::new(),
            heroes: HashMap::new(),
        });
        acc.appearances += 1;
        acc.power_sum += power;
        if let Some(hero_id) = seat.hero_id.as_deref() {
            *acc.heroes.entry(hero_id.to_string()).or_insert(0) += 1;
        }
        if power > acc.max_power {
            acc.max_power = power;
            acc.best_cards = board
                .iter()
                .map(|minion| BoardComboCard {
                    card_id: minion.card_id.clone(),
                    name: names.name(&minion.card_id),
                    level: names.level(&minion.card_id),
                    golden: minion.golden,
                    attack: minion.attack,
                    health: minion.health,
                })
                .collect();
        }
    }
    let mut combos: Vec<(Vec<(String, bool)>, BoardCombo)> = map
        .into_iter()
        .map(|(key, acc)| {
            let hero_id = acc
                .heroes
                .iter()
                .max_by(|(left_id, left), (right_id, right)| {
                    left.cmp(right).then_with(|| right_id.cmp(left_id))
                })
                .map(|(hero_id, _)| hero_id.clone());
            let hero_name = hero_id.as_deref().map(|id| names.name(id));
            let combo = BoardCombo {
                cards: acc.best_cards,
                appearances: acc.appearances,
                max_power: acc.max_power,
                mean_power: acc.power_sum as f64 / f64::from(acc.appearances),
                hero_id,
                hero_name,
            };
            (key, combo)
        })
        .collect();
    combos.sort_by(|(left_key, left), (right_key, right)| {
        right
            .max_power
            .cmp(&left.max_power)
            .then_with(|| right.appearances.cmp(&left.appearances))
            .then_with(|| left_key.cmp(right_key))
    });
    combos
        .into_iter()
        .take(limit)
        .map(|(_, combo)| combo)
        .collect()
}

/// 全部座位随从统计；只统计未截断局。
pub fn card_stats(games: &[GameDetail], role: Option<&str>, names: &NameMap) -> Vec<CardStat> {
    struct Acc {
        appearances: u32,
        placement_sum: u64,
        placements: u32,
        attack: i64,
        health: i64,
        golden: u32,
        position: i64,
    }
    let valid: Vec<&GameDetail> = games.iter().filter(|game| !game.truncated).collect();
    let mut matched_seats = 0u64;
    let mut map: HashMap<String, Acc> = HashMap::new();
    for game in &valid {
        let matches = role_matches(role);
        for seat in game.seats.iter().filter(|seat| matches(seat)) {
            matched_seats += 1;
            for minion in &seat.board {
                let acc = map.entry(minion.card_id.clone()).or_insert(Acc {
                    appearances: 0,
                    placement_sum: 0,
                    placements: 0,
                    attack: 0,
                    health: 0,
                    golden: 0,
                    position: 0,
                });
                acc.appearances += 1;
                if let Some(placement) = seat.placement {
                    acc.placement_sum += u64::from(placement);
                    acc.placements += 1;
                }
                acc.attack += i64::from(minion.attack);
                acc.health += i64::from(minion.health);
                acc.golden += u32::from(minion.golden);
                acc.position += i64::from(minion.position);
            }
        }
    }
    let denominator = (matched_seats as f64).max(1.0);
    let mut stats: Vec<CardStat> = map
        .into_iter()
        .map(|(card_id, acc)| {
            let count = f64::from(acc.appearances.max(1));
            CardStat {
                name: names.name(&card_id),
                seat_appearance_rate: f64::from(acc.appearances) / denominator,
                mean_placement: if acc.placements == 0 {
                    0.0
                } else {
                    acc.placement_sum as f64 / f64::from(acc.placements)
                },
                mean_attack: acc.attack as f64 / count,
                mean_health: acc.health as f64 / count,
                golden_rate: f64::from(acc.golden) / count,
                mean_position: acc.position as f64 / count,
                appearances: acc.appearances,
                card_id,
            }
        })
        .collect();
    stats.sort_by(|left, right| {
        right
            .appearances
            .cmp(&left.appearances)
            .then_with(|| left.card_id.cmp(&right.card_id))
    });
    stats
}

/// 按角色的经济均值；截断局不进入均值。
pub fn economy_averages(games: &[GameDetail]) -> Vec<EconomyAverage> {
    #[derive(Default)]
    struct Acc {
        seats: u32,
        gold_earned: f64,
        gold_spent: f64,
        rerolls: f64,
        buys: f64,
        sells: f64,
        cards_played: f64,
        era_upgrades: f64,
        hero_power_uses: f64,
        minion_ability_uses: f64,
        damage_dealt: f64,
    }
    let mut map: HashMap<String, Acc> = HashMap::new();
    for game in games.iter().filter(|game| !game.truncated) {
        for seat in &game.seats {
            let acc = map.entry(seat.role.clone()).or_default();
            let economy = &seat.economy;
            acc.seats += 1;
            acc.gold_earned += f64::from(economy.gold_earned);
            acc.gold_spent += f64::from(economy.gold_spent);
            acc.rerolls += f64::from(economy.rerolls);
            acc.buys += f64::from(economy.buys);
            acc.sells += f64::from(economy.sells);
            acc.cards_played += f64::from(economy.cards_played);
            acc.era_upgrades += f64::from(economy.era_upgrades);
            acc.hero_power_uses += f64::from(economy.hero_power_uses);
            acc.minion_ability_uses += f64::from(economy.minion_ability_uses);
            acc.damage_dealt += f64::from(economy.damage_dealt);
        }
    }
    let mut averages: Vec<EconomyAverage> = map
        .into_iter()
        .map(|(role, acc)| {
            let count = f64::from(acc.seats.max(1));
            EconomyAverage {
                role,
                seats: acc.seats,
                gold_earned: acc.gold_earned / count,
                gold_spent: acc.gold_spent / count,
                rerolls: acc.rerolls / count,
                buys: acc.buys / count,
                sells: acc.sells / count,
                cards_played: acc.cards_played / count,
                era_upgrades: acc.era_upgrades / count,
                hero_power_uses: acc.hero_power_uses / count,
                minion_ability_uses: acc.minion_ability_uses / count,
                damage_dealt: acc.damage_dealt / count,
            }
        })
        .collect();
    averages.sort_by(|left, right| left.role.cmp(&right.role));
    averages
}

/// 按角色的经济分项分布；截断局不进入分布。
pub fn economy_distributions(games: &[GameDetail]) -> Vec<EconomyDistribution> {
    #[derive(Default)]
    struct Acc {
        seats: u32,
        gold_earned: Vec<f64>,
        gold_spent: Vec<f64>,
        rerolls: Vec<f64>,
        buys: Vec<f64>,
        sells: Vec<f64>,
        era_upgrades: Vec<f64>,
        hero_power_uses: Vec<f64>,
        damage_dealt: Vec<f64>,
        /// 支出 / 收入；收入为 0 时记 0。
        utilization: Vec<f64>,
    }
    let mut map: HashMap<String, Acc> = HashMap::new();
    for game in games.iter().filter(|game| !game.truncated) {
        for seat in &game.seats {
            let acc = map.entry(seat.role.clone()).or_default();
            let economy = &seat.economy;
            acc.seats += 1;
            acc.gold_earned.push(f64::from(economy.gold_earned));
            acc.gold_spent.push(f64::from(economy.gold_spent));
            acc.rerolls.push(f64::from(economy.rerolls));
            acc.buys.push(f64::from(economy.buys));
            acc.sells.push(f64::from(economy.sells));
            acc.era_upgrades.push(f64::from(economy.era_upgrades));
            acc.hero_power_uses.push(f64::from(economy.hero_power_uses));
            acc.damage_dealt.push(f64::from(economy.damage_dealt));
            let earned = f64::from(economy.gold_earned);
            acc.utilization.push(if earned > 0.0 {
                f64::from(economy.gold_spent) / earned
            } else {
                0.0
            });
        }
    }
    let mut distributions: Vec<EconomyDistribution> = map
        .into_iter()
        .map(|(role, acc)| {
            let metrics = [
                ("收入", &acc.gold_earned),
                ("支出", &acc.gold_spent),
                ("金币利用率", &acc.utilization),
                ("刷新", &acc.rerolls),
                ("购买", &acc.buys),
                ("出售", &acc.sells),
                ("升时代", &acc.era_upgrades),
                ("技能", &acc.hero_power_uses),
                ("伤害", &acc.damage_dealt),
            ]
            .into_iter()
            .map(|(metric, values)| EconomyMetricStat {
                metric: metric.to_string(),
                stats: Stats4::of(values),
            })
            .collect();
            EconomyDistribution {
                role,
                seats: acc.seats,
                metrics,
            }
        })
        .collect();
    distributions.sort_by(|left, right| left.role.cmp(&right.role));
    distributions
}

/// 座位经济明细（含截断局，便于核对单局）。
pub fn economy_rows(
    games: &[GameDetail],
    role: Option<&str>,
    names: &NameMap,
    offset: usize,
    limit: usize,
) -> (Vec<EconomyRow>, usize) {
    let mut rows: Vec<EconomyRow> = Vec::new();
    for game in games {
        let matches = role_matches(role);
        for seat in game.seats.iter().filter(|seat| matches(seat)) {
            rows.push(EconomyRow {
                seed: game.seed,
                seat: seat.seat,
                role: seat.role.clone(),
                hero_name: seat.hero_id.as_deref().map(|id| names.name(id)),
                hero_id: seat.hero_id.clone(),
                placement: seat.placement,
                economy: seat.economy.clone(),
            });
        }
    }
    rows.sort_by(|left, right| {
        right
            .seed
            .cmp(&left.seed)
            .then_with(|| left.seat.cmp(&right.seat))
    });
    let total = rows.len();
    let items = rows.into_iter().skip(offset).take(limit).collect();
    (items, total)
}

/// 读取 `full-game/eval.json` 里的锚点汇总，供训练曲线与概要卡使用。
pub fn anchor_summaries(eval_json: &Path) -> Vec<crate::model::AnchorSummary> {
    let Ok(data) = fs::read(eval_json) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_slice::<Value>(&data) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let Some(checkpoints) = value.get("checkpoints").and_then(Value::as_array) else {
        return out;
    };
    for checkpoint in checkpoints {
        let Some(rows) = checkpoint
            .get("report")
            .and_then(|report| report.get("anchors"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for row in rows {
            out.push(crate::model::AnchorSummary {
                anchor: row
                    .get("anchor")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string(),
                games: row.get("games").and_then(Value::as_u64).unwrap_or(0),
                mean_placement: row.get("mean").and_then(Value::as_f64).unwrap_or(0.0),
                advantage: row.get("advantage").and_then(Value::as_f64).unwrap_or(0.0),
                advantage_ci95: row
                    .get("advantage_ci95")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0),
            });
        }
    }
    out
}

/// 座位经济默认值，供测试与缺字段读取。
pub fn empty_economy() -> SeatEconomy {
    SeatEconomy::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BoardMinion, GameDetail, SeatDetail};

    fn minion(card: &str, position: u8, attack: i32, health: i32, golden: bool) -> BoardMinion {
        BoardMinion {
            position,
            card_id: card.to_string(),
            golden,
            attack,
            health,
            keywords: Vec::new(),
        }
    }

    fn game(seed: u64, truncated: bool) -> GameDetail {
        let champion = !truncated;
        let seats = (0..8u8)
            .map(|seat| SeatDetail {
                seat,
                role: if seat == 0 {
                    "learner".into()
                } else {
                    "league".into()
                },
                hero_id: Some(format!("hero-{seat}")),
                placement: if truncated { None } else { Some(seat + 1) },
                era: 7,
                hp: 0,
                eliminated: true,
                board: if seat == 0 {
                    vec![
                        minion("alpha", 0, 10, 20, false),
                        minion("beta", 1, 4, 6, true),
                    ]
                } else {
                    vec![minion("alpha", 0, 2, 3, false)]
                },
                economy: crate::model::SeatEconomy {
                    gold_earned: 100,
                    gold_spent: 90,
                    ..Default::default()
                },
            })
            .collect();
        GameDetail {
            schema: 1,
            source: "train".into(),
            run_id: "r".into(),
            checkpoint: None,
            anchor: None,
            seed,
            learner_seat: Some(0),
            truncated,
            complete: Some(!truncated),
            turn: 18,
            champion_seat: champion.then_some(0),
            seats,
            episode_index: Some(0),
            heuristic_seats: None,
        }
    }

    #[test]
    fn stats4_reports_min_median_max_mean() {
        assert_eq!(Stats4::of(&[]), Stats4::default());
        let odd = Stats4::of(&[3.0, 1.0, 2.0]);
        assert_eq!(
            odd,
            Stats4 {
                min: 1.0,
                median: 2.0,
                max: 3.0,
                mean: 2.0,
            }
        );
        let even = Stats4::of(&[4.0, 1.0, 3.0, 2.0]);
        assert_eq!(even.median, 2.5);
        assert_eq!(even.mean, 2.5);
    }

    #[test]
    fn hero_totals_equal_valid_seats() {
        let games = vec![game(1, false), game(2, false), game(3, true)];
        let heroes = hero_stats(&games, None, &NameMap::default());
        let total: u32 = heroes.iter().map(|hero| hero.games).sum();
        assert_eq!(total, 2 * 8, "截断局不计入英雄名次");
        let alpha = heroes
            .iter()
            .find(|hero| hero.hero_id == "hero-0")
            .expect("learner 英雄");
        assert_eq!(alpha.champion_count, 2);
        assert_eq!(alpha.win_rate, 1.0);
    }

    #[test]
    fn champion_stats_count_one_per_game() {
        let games = vec![game(1, false), game(2, false)];
        let stats = champion_stats(&games, &NameMap::default());
        let alpha = stats
            .iter()
            .find(|card| card.card_id == "alpha")
            .expect("冠军随从");
        // 每局冠军棋盘都有 alpha：出现率 100%，两局各一次。
        assert_eq!(alpha.appearances, 2);
        assert!((alpha.appearance_rate - 1.0).abs() < f64::EPSILON);
        assert!((alpha.mean_attack - 10.0).abs() < f64::EPSILON);
    }

    #[test]
    fn board_combos_group_identical_lineups_and_rank_by_power() {
        let games = vec![game(1, false), game(2, false), game(3, true)];
        let combos = board_combos(&games, &NameMap::default(), 10);
        // 两局冠军棋盘相同（alpha 10/20 + 金色 beta 4/6），截断局不计。
        assert_eq!(combos.len(), 1, "{combos:?}");
        let combo = &combos[0];
        assert_eq!(combo.appearances, 2);
        assert_eq!(combo.max_power, 40);
        assert!((combo.mean_power - 40.0).abs() < f64::EPSILON);
        assert_eq!(combo.hero_id.as_deref(), Some("hero-0"));
        assert_eq!(combo.hero_name.as_deref(), Some("hero-0"));
        assert_eq!(combo.cards.len(), 2);
        assert_eq!(combo.cards[0].card_id, "alpha");
        assert!(combo.cards[1].golden);
    }

    #[test]
    fn card_stats_skip_truncated_and_use_denominator() {
        let games = vec![game(1, false), game(2, true)];
        let stats = card_stats(&games, None, &NameMap::default());
        let alpha = stats
            .iter()
            .find(|card| card.card_id == "alpha")
            .expect("随从");
        // 只有未截断局参与：8 个座位都带 alpha，分母 8。
        assert_eq!(alpha.appearances, 8);
        assert!((alpha.seat_appearance_rate - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn economy_averages_exclude_truncated() {
        let games = vec![game(1, false), game(2, true)];
        let averages = economy_averages(&games);
        let learner = averages
            .iter()
            .find(|row| row.role == "learner")
            .expect("学习者均值");
        assert_eq!(learner.seats, 1);
        assert!((learner.gold_earned - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn board_combos_carry_minion_levels() {
        let root = std::env::temp_dir().join(format!(
            "stats-levels-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("系统时钟")
                .as_nanos()
        ));
        let current = root.join("server/data/current");
        fs::create_dir_all(&current).expect("创建目录");
        fs::write(
            current.join("cards.json"),
            r#"[{"id":"alpha","level":6},{"id":"beta","level":2}]"#,
        )
        .expect("写卡表");
        fs::write(
            current.join("client-text.json"),
            r#"{"default_locale":"zh-Hans","locales":{"zh-Hans":{"card.alpha.name":"甲","card.beta.name":"乙"}}}"#,
        )
        .expect("写文本");
        let names = NameMap::load(&root);
        let games = vec![game(1, false)];
        let combos = board_combos(&games, &names, 10);
        assert_eq!(combos.len(), 1);
        assert_eq!(combos[0].cards[0].name, "甲");
        assert_eq!(combos[0].cards[0].level, Some(6));
        assert_eq!(combos[0].cards[1].name, "乙");
        assert_eq!(combos[0].cards[1].level, Some(2));
        let _ = fs::remove_dir_all(&root);
    }
}
