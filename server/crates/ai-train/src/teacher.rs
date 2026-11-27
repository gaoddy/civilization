//! R9 教师演示导出：用启发式 bot 跑整局、把每个决策写成行为克隆样本。
//!
//! `chosen` 是动作在该决策候选列表（`legal_actions` 顺序）中的下标。这与
//! `ai-model::forward_scored` 的 `logits` 下标一致：`forward_scored` 对传入的
//! `features` 逐条生成一个 logit，`hierarchical_logits` 只改变归一化范围
//! （先按 kind 再按 kind 内候选），不改变候选顺序；Python BC 的交叉熵因此
//! 直接用 `logits[chosen]`。它不是「kind 组内下标」。

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

use ai_core::{ACTION_FEATURE_DIM, Action, ActionFeatures, Observation};
use rule_engine::data::Catalog;
use rule_engine::intent::Intent;
use rule_engine::playstyles;
use rule_engine::state::Seat;
use serde::{Deserialize, Serialize};

use crate::env::Env;

/// 一行教师演示：一条决策的观测、候选与教师选择。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DemoRow {
    /// 观测向量（`ai_core::OBS_DIM` 维）。
    pub obs: Vec<f32>,
    /// 候选数值特征，每行 `ACTION_FEATURE_DIM` 维，顺序与 `legal_actions` 一致。
    pub features: Vec<Vec<f32>>,
    pub cards: Vec<i32>,
    pub heroes: Vec<i32>,
    pub skills: Vec<i32>,
    pub targets: Vec<i32>,
    pub kinds: Vec<i32>,
    /// 教师在候选列表中的下标。
    pub chosen: usize,
    /// 演示数据版本；与 C0 数据表头同口径（`<git>-seed-<seed>`）。
    pub strategy_version: String,
}

/// 一次导出的统计。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DemoStats {
    pub episodes: usize,
    pub decisions: usize,
}

/// 为当前座位选一条教师动作，并构造演示行。
///
/// 与 `sim` 的整局驱动同口径：启发式第一次给出的意图可能被引擎拒绝
/// (例如手牌随从暂时打不出)、`legal_actions` 也把它排除在候选外。
/// 这里把不可枚举的意图加入 `blocked` 重新规划，直到得到候选内的动作。
pub fn decide(env: &Env, seat: Seat, version: &str) -> Result<(DemoRow, Action), String> {
    let candidates = env.action_candidates(seat);
    if candidates.is_empty() {
        return Err(format!("座位 {seat} 没有合法候选"));
    }
    let mut blocked: Vec<Intent> = Vec::new();
    loop {
        let intent = bot_ai::plan(env.state(), seat, env.engine(), &blocked)
            .ok_or_else(|| format!("座位 {seat} 没有教师决策"))?;
        let action = Action::from_intent(&intent)
            .ok_or_else(|| format!("教师意图 {intent:?} 无法转成动作"))?;
        if candidates.iter().any(|(candidate, _)| candidate == &action) {
            let row = row_from_candidates(&env.observe(seat), &action, &candidates, version)?;
            return Ok((row, action));
        }
        if blocked.contains(&intent) {
            return Err(format!(
                "座位 {seat} 的教师意图无法映射到合法候选：{intent:?}"
            ));
        }
        blocked.push(intent);
    }
}

/// 跑 `episodes` 局、把每条决策写进 `out` 的 JSONL。
pub fn export(
    catalog: &Catalog,
    out: &Path,
    episodes: usize,
    seed: u64,
    version: &str,
) -> Result<DemoStats, String> {
    if episodes == 0 {
        return Err("局数必须为正".to_string());
    }
    if let Some(parent) = out.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|error| format!("创建目录失败：{error}"))?;
    }
    let file = File::create(out).map_err(|error| format!("创建文件失败：{error}"))?;
    let mut writer = BufWriter::new(file);
    let mut decisions = 0usize;
    for index in 0..episodes {
        let game_seed = sim::derive_seed(seed, index);
        let enabled: BTreeSet<_> = playstyles::draw(game_seed).into_iter().collect();
        let heroes = sim::assign_heroes(catalog, &enabled).map_err(|error| error.to_string())?;
        let mut env = Env::new(catalog);
        env.reset(game_seed, &heroes)
            .map_err(|error| format!("第 {index} 局开局失败：{error}"))?;

        let mut steps = 0usize;
        while env.current_seat().is_some() {
            if steps >= sim::MAX_STEPS_PER_GAME {
                return Err(format!("第 {index} 局超过 {steps} 步仍未结束"));
            }
            let seat = env
                .current_seat()
                .ok_or_else(|| format!("第 {index} 局没有待决策座位"))?;
            let (row, action) = decide(&env, seat, version)
                .map_err(|error| format!("第 {index} 局座位 {seat}：{error}"))?;
            writeln!(
                writer,
                "{}",
                serde_json::to_string(&row).map_err(|error| format!("序列化失败：{error}"))?
            )
            .map_err(|error| format!("写入失败：{error}"))?;
            decisions += 1;
            steps += 1;
            let stepped = env
                .step(action)
                .map_err(|error| format!("第 {index} 局执行动作失败：{error}"))?;
            if stepped.done {
                break;
            }
        }
    }
    writer
        .flush()
        .map_err(|error| format!("刷新失败：{error}"))?;
    Ok(DemoStats {
        episodes,
        decisions,
    })
}

/// 教师动作在候选列表中的下标；找不到说明教师给出的不是合法动作。
fn chosen_index(actions: &[Action], action: &Action) -> Option<usize> {
    actions.iter().position(|candidate| candidate == action)
}

/// 用一份观测与候选列表构造演示行。
fn row_from_candidates(
    obs: &Observation,
    action: &Action,
    candidates: &[(Action, ActionFeatures)],
    version: &str,
) -> Result<DemoRow, String> {
    if candidates.is_empty() {
        return Err("候选列表为空".to_string());
    }
    let actions: Vec<Action> = candidates
        .iter()
        .map(|(candidate, _)| candidate.clone())
        .collect();
    let chosen = chosen_index(&actions, action)
        .ok_or_else(|| format!("教师动作 {action:?} 不在合法候选内"))?;
    let mut features = Vec::with_capacity(candidates.len());
    let mut cards = Vec::with_capacity(candidates.len());
    let mut heroes = Vec::with_capacity(candidates.len());
    let mut skills = Vec::with_capacity(candidates.len());
    let mut targets = Vec::with_capacity(candidates.len());
    let mut kinds = Vec::with_capacity(candidates.len());
    for (_, feature) in candidates {
        features.push(feature.values.to_vec());
        cards.push(feature.card);
        heroes.push(feature.hero);
        skills.push(feature.skill);
        targets.push(feature.target_card);
        kinds.push(i32::from(feature.kind));
    }
    debug_assert!(
        features
            .iter()
            .all(|values| values.len() == ACTION_FEATURE_DIM)
    );
    Ok(DemoRow {
        obs: obs.to_vec(),
        features,
        cards,
        heroes,
        skills,
        targets,
        kinds,
        chosen,
        strategy_version: version.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rule_engine::data::Catalog;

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

    fn env_with_heroes(catalog: &Catalog, seed: u64) -> Env {
        let enabled: std::collections::BTreeSet<_> = playstyles::draw(seed).into_iter().collect();
        let heroes = sim::assign_heroes(catalog, &enabled).expect("分配英雄");
        let mut env = Env::new(catalog);
        env.reset(seed, &heroes).expect("开局");
        env
    }

    /// `chosen` 是整条候选列表的下标，不是同 kind 组内下标。
    ///
    /// 候选 `[End, Buy0, Buy1, Reroll]` 里 `Buy1` 的组内下标是 1、整条列表
    /// 下标是 2；`ai-model::forward_scored` 的 logits 也按整条列表排列。
    #[test]
    fn chosen_index_is_position_in_full_candidate_order() {
        let actions = vec![
            Action::End,
            Action::Buy { slot: 0 },
            Action::Buy { slot: 1 },
            Action::Reroll,
        ];
        assert_eq!(chosen_index(&actions, &Action::Buy { slot: 1 }), Some(2));
        assert_eq!(chosen_index(&actions, &Action::End), Some(0));
        assert_eq!(chosen_index(&actions, &Action::Upgrade), None);
    }

    /// 首个招募决策的演示行：候选各列等长、chosen 指回教师动作。
    #[test]
    fn decide_records_candidate_layout_for_first_decision() {
        let catalog = catalog();
        let env = env_with_heroes(&catalog, 0);
        let seat = env.current_seat().expect("应有待决策座位");
        let (row, action) = decide(&env, seat, "v-test").expect("教师决策");
        let candidates = env.action_candidates(seat);
        let count = candidates.len();

        assert_eq!(row.obs.len(), ai_core::OBS_DIM);
        assert_eq!(row.features.len(), count);
        assert_eq!(row.cards.len(), count);
        assert_eq!(row.heroes.len(), count);
        assert_eq!(row.skills.len(), count);
        assert_eq!(row.targets.len(), count);
        assert_eq!(row.kinds.len(), count);
        assert!(
            row.features
                .iter()
                .all(|values| values.len() == ACTION_FEATURE_DIM)
        );
        assert!(row.chosen < count);
        assert_eq!(candidates[row.chosen].0, action);
        assert_eq!(
            row.kinds[row.chosen],
            i32::from(candidates[row.chosen].1.kind)
        );
        assert_eq!(
            row.features[row.chosen],
            candidates[row.chosen].1.values.to_vec()
        );
        assert_eq!(row.strategy_version, "v-test");
    }

    /// JSONL 往返：字段名与类型固定。
    #[test]
    fn demo_row_round_trips_json() {
        let row = DemoRow {
            obs: vec![0.25, -0.5],
            features: vec![vec![1.0; ACTION_FEATURE_DIM], vec![0.0; ACTION_FEATURE_DIM]],
            cards: vec![3, -1],
            heroes: vec![-1, 2],
            skills: vec![-1, -1],
            targets: vec![-1, 7],
            kinds: vec![0, 4],
            chosen: 1,
            strategy_version: "abc-seed-0".to_string(),
        };
        let text = serde_json::to_string(&row).expect("序列化");
        let back: DemoRow = serde_json::from_str(&text).expect("反序列化");
        assert_eq!(back, row);

        let value: serde_json::Value = serde_json::from_str(&text).expect("JSON 值");
        assert_eq!(value["chosen"], 1);
        assert_eq!(value["strategy_version"], "abc-seed-0");
        assert_eq!(value["features"].as_array().map(Vec::len), Some(2));
    }

    /// 0 局直接拒绝，避免写出空文件。
    #[test]
    fn export_rejects_zero_episodes() {
        let error = export(&catalog(), Path::new("unused.jsonl"), 0, 0, "v-test")
            .expect_err("0 局必须拒绝");
        assert!(error.contains("局数"), "{error}");
    }
}
