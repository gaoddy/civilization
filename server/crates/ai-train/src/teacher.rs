//! R9 教师演示导出：用启发式 bot 跑整局、把每个决策写成行为克隆样本。
//!
//! `chosen` 是动作在该决策候选列表（`Env::legal`：`legal_actions` 顺序，
//! 末尾追加落空效果牌出牌）中的下标。这与
//! `ai-model::forward_scored` 的 `logits` 下标一致：`forward_scored` 对传入的
//! `features` 逐条生成一个 logit，`hierarchical_logits` 只改变归一化范围
//! （先按 kind 再按 kind 内候选），不改变候选顺序；Python 行为克隆的交叉熵因此
//! 直接用 `logits[chosen]`。它不是「kind 组内下标」。
//!
//! 驱动顺序镜像 `sim::run_turn`：先 `plan`、再让引擎 `apply`，只有被引擎拒绝
//! 且属于规划拒绝时才把意图加入 `blocked` 重规划。`EndRecruit` 遇到本座位仍有
//! 待选时与 sim 一样走超时路径：不执行该意图，放弃待选并结束本座位。

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use ai_core::{ACTION_FEATURE_DIM, Action, ActionFeatures, Observation};
use rule_engine::data::Catalog;
use rule_engine::intent::Intent;
use rule_engine::playstyles;
use rule_engine::state::Seat;

use crate::demos_bin::{DemoBinaryWriter, DemoMetadata, FLAG_ABLATE_FEATURES};
use crate::env::{Env, IntentOutcome};

/// 一行教师演示：一条决策的观测、候选与教师选择。
#[derive(Debug, Clone, PartialEq)]
pub struct DemoRow {
    /// 观测向量（`ai_core::OBS_DIM` 维）。
    pub obs: Vec<f32>,
    /// 候选数值特征，每行 `ACTION_FEATURE_DIM` 维，顺序与 `Env::legal` 一致
    /// （`legal_actions` + 末尾追加的落空效果牌出牌）。
    pub features: Vec<Vec<f32>>,
    pub cards: Vec<i32>,
    pub heroes: Vec<i32>,
    pub skills: Vec<i32>,
    pub targets: Vec<i32>,
    pub kinds: Vec<i32>,
    /// 教师在候选列表中的下标。
    pub chosen: usize,
    /// 演示数据版本；与棋盘估值数据表头同口径（`<git>-seed-<seed>`）。
    pub strategy_version: String,
}

/// 一次导出的统计。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DemoStats {
    pub episodes: usize,
    pub decisions: usize,
}

/// 教师对一个座位的单步结果；动作已在返回前执行。
#[derive(Debug, Clone, PartialEq)]
pub enum TeacherDecision {
    /// 教师执行了一个可记录的决策。
    Recorded {
        row: Box<DemoRow>,
        action: Action,
        done: bool,
    },
    /// 本座位仍有待选而教师已无可用意图：与 sim 超时路径一致，放弃待选并结束本座位。
    TimedOut { done: bool },
}

/// 为当前座位选一条教师动作、执行它，并构造演示行。
///
/// 与 `sim::run_turn` 同口径：不预先检查 `legal_actions`，而是把教师意图交给
/// 引擎；只有引擎以规划类错误拒绝时才加入 `blocked` 重规划。发现/进化预检
/// 全失败导致候选为空时，教师会返回 `EndRecruit`，本函数走超时路径而不是中止。
pub fn decide(env: &mut Env, seat: Seat, version: &str) -> Result<TeacherDecision, String> {
    let obs = env.observe(seat);
    let candidates = env.action_candidates(seat);
    // `blocked` / `replans` 是单次决策内的局部状态：成功即返回，因此等价于
    // `sim::run_turn` 在每次 apply 成功后 `blocked.clear()` 并重置计数。
    let mut blocked: Vec<Intent> = Vec::new();
    let mut replans = 0usize;
    loop {
        let intent = bot_ai::plan(env.state(), seat, env.engine(), &blocked)
            .ok_or_else(|| format!("座位 {seat} 没有教师决策"))?;
        if matches!(intent, Intent::EndRecruit) && bot_ai::has_pending_choice(env.state(), seat) {
            let step = env
                .timeout_seat(seat)
                .map_err(|error| format!("座位 {seat} 放弃待选失败：{error}"))?;
            return Ok(TeacherDecision::TimedOut { done: step.done });
        }
        let action = Action::from_intent(&intent)
            .ok_or_else(|| format!("教师意图 {intent:?} 无法转成动作"))?;
        match env
            .apply_intent(seat, intent.clone())
            .map_err(|error| format!("座位 {seat} 执行意图失败：{error}"))?
        {
            IntentOutcome::Applied(step) => {
                let row = row_from_candidates(&obs, &action, &candidates, version)?;
                return Ok(TeacherDecision::Recorded {
                    row: Box::new(row),
                    action,
                    done: step.done,
                });
            }
            IntentOutcome::Rejected(reject) => {
                if !bot_ai::planning_reject(reject.code) {
                    return Err(format!(
                        "座位 {seat} 的意图 {intent:?} 被拒绝：{} {}",
                        reject.code.as_str(),
                        reject.message
                    ));
                }
                replans += 1;
                if replans > bot_ai::MAX_REPLANS_PER_SEAT_TURN {
                    return Err(format!(
                        "座位 {seat} 重规划次数超过 {}，最后拒绝：{} {}",
                        bot_ai::MAX_REPLANS_PER_SEAT_TURN,
                        reject.code.as_str(),
                        reject.message
                    ));
                }
                blocked.push(intent);
            }
        }
    }
}

/// 跑 `episodes` 局、把每条决策写进 `out` 的 JSONL。
pub fn export(
    catalog: &Catalog,
    out: &Path,
    episodes: usize,
    seed: u64,
    episode_offset: usize,
    version: &str,
    ablate: bool,
) -> Result<DemoStats, String> {
    export_sharded(
        catalog,
        out,
        episodes,
        seed,
        episode_offset,
        version,
        ablate,
        default_threads(),
    )
}

/// 默认导出线程数：`available_parallelism()`，取不到时 1。
fn default_threads() -> usize {
    std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
}

/// 与 [`export`] 相同，但显式指定并行导出线程数；结果与线程数无关。
///
/// 各局按 `local = game_index - episode_offset` 分片（`local % threads`）并行跑，
/// 每片自建 `Env` 收集本片各局的演示行；主线程按 `local` 升序逐条写回单一
/// `DemoBinaryWriter`，保证 `demos.bin` 逐字节与串行一致。任一局失败时按局号
/// 升序返回首个错误。`threads == 0` 按 1 处理，线程数按局数截断。
#[allow(
    clippy::too_many_arguments,
    reason = "并行导出需要目录、种子、偏移、版本与分片参数一并传递"
)]
fn export_sharded(
    catalog: &Catalog,
    out: &Path,
    episodes: usize,
    seed: u64,
    episode_offset: usize,
    version: &str,
    ablate: bool,
    threads: usize,
) -> Result<DemoStats, String> {
    if episodes == 0 {
        return Err("局数必须为正".to_string());
    }
    episode_offset.checked_add(episodes).ok_or("局号范围溢出")?;
    if let Some(parent) = out.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|error| format!("创建目录失败：{error}"))?;
    }
    let episodes_u32 = u32::try_from(episodes).map_err(|_| "局数超过 2^32".to_string())?;
    let flags = if ablate { FLAG_ABLATE_FEATURES } else { 0 };
    let metadata = DemoMetadata {
        strategy_version: version.to_string(),
        catalog_hash: ai_core::catalog_hash(catalog),
        producer: "ai-train teacher-demos".to_string(),
        episodes: episodes_u32,
    };
    let mut writer = DemoBinaryWriter::create(out, metadata, flags)?;

    let games_rows = export_games_sharded(
        catalog,
        seed,
        episode_offset,
        episodes,
        version,
        ablate,
        threads,
    )?;
    for rows in games_rows {
        for row in rows {
            writer.write_row(&row)?;
        }
    }

    let written = writer.finish()?;
    Ok(DemoStats {
        episodes,
        decisions: written.decisions as usize,
    })
}

/// 分片并行跑 `episodes` 局，返回每局演示行（按 `local` 升序）。
fn export_games_sharded(
    catalog: &Catalog,
    seed: u64,
    episode_offset: usize,
    episodes: usize,
    version: &str,
    ablate: bool,
    threads: usize,
) -> Result<Vec<Vec<DemoRow>>, String> {
    let threads = threads.max(1).min(episodes.max(1));
    let error_indices: Vec<AtomicUsize> =
        (0..threads).map(|_| AtomicUsize::new(usize::MAX)).collect();
    let shard_results: Vec<Result<Vec<Vec<DemoRow>>, String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|shard| {
                let error_index = &error_indices[shard];
                scope.spawn(move || {
                    let mut games_rows = Vec::new();
                    let mut local = shard;
                    while local < episodes {
                        let game_index = episode_offset + local;
                        match export_game(catalog, seed, game_index, version, ablate) {
                            Ok(rows) => games_rows.push(rows),
                            Err(error) => {
                                error_index.store(local, Ordering::Relaxed);
                                return Err(error);
                            }
                        }
                        local += threads;
                    }
                    Ok(games_rows)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| match handle.join() {
                Ok(result) => result,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });

    let mut slots: Vec<Option<Vec<DemoRow>>> = (0..episodes).map(|_| None).collect();
    let mut first_error: Option<(usize, String)> = None;
    for (shard, result) in shard_results.into_iter().enumerate() {
        match result {
            Ok(games_rows) => {
                for (offset, rows) in games_rows.into_iter().enumerate() {
                    slots[shard + offset * threads] = Some(rows);
                }
            }
            Err(error) => {
                let index = error_indices[shard].load(Ordering::Relaxed);
                let earlier = match &first_error {
                    None => true,
                    Some((first, _)) => index < *first,
                };
                if earlier {
                    first_error = Some((index, error));
                }
            }
        }
    }
    if let Some((_, error)) = first_error {
        return Err(error);
    }
    Ok(slots
        .into_iter()
        .map(|rows| rows.expect("分片覆盖全部局"))
        .collect())
}

/// 跑一局教师演示，返回该局全部决策的演示行（按决策顺序）。
fn export_game(
    catalog: &Catalog,
    seed: u64,
    game_index: usize,
    version: &str,
    ablate: bool,
) -> Result<Vec<DemoRow>, String> {
    let game_seed = sim::derive_seed(seed, game_index);
    let enabled: BTreeSet<_> = playstyles::draw(game_seed).into_iter().collect();
    let heroes = sim::assign_heroes(catalog, &enabled).map_err(|error| error.to_string())?;
    let mut env = Env::new(catalog);
    env.set_ablation(ablate);
    env.reset(game_seed, &heroes)
        .map_err(|error| format!("第 {game_index} 局开局失败：{error}"))?;

    let mut rows = Vec::new();
    let mut steps = 0usize;
    while env.current_seat().is_some() {
        if steps >= sim::MAX_STEPS_PER_GAME {
            return Err(format!("第 {game_index} 局超过 {steps} 步仍未结束"));
        }
        let seat = env
            .current_seat()
            .ok_or_else(|| format!("第 {game_index} 局没有待决策座位"))?;
        let decision = decide(&mut env, seat, version)
            .map_err(|error| format!("第 {game_index} 局座位 {seat}：{error}"))?;
        let done = match decision {
            TeacherDecision::Recorded { row, done, .. } => {
                rows.push(*row);
                done
            }
            TeacherDecision::TimedOut { done } => done,
        };
        steps += 1;
        if done {
            break;
        }
    }
    Ok(rows)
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
    use std::sync::atomic::{AtomicUsize, Ordering};

    use rule_engine::data::Catalog;

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir()
                .join(format!("ai-train-teacher-{}-{counter}", std::process::id()));
            fs::create_dir_all(&dir).expect("创建测试目录");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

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

    fn env_with_heroes(catalog: &Catalog, seed: u64) -> Env {
        let enabled: std::collections::BTreeSet<_> = playstyles::draw(seed).into_iter().collect();
        let heroes = sim::assign_heroes(catalog, &enabled).expect("分配英雄");
        let mut env = Env::new(catalog);
        env.reset(seed, &heroes).expect("开局");
        env
    }

    fn recorded(decision: TeacherDecision) -> (DemoRow, Action, bool) {
        match decision {
            TeacherDecision::Recorded { row, action, done } => (*row, action, done),
            TeacherDecision::TimedOut { .. } => panic!("期望教师做出决策、实际走了超时路径"),
        }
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
        let mut env = env_with_heroes(&catalog, 0);
        let seat = env.current_seat().expect("应有待决策座位");
        let candidates = env.action_candidates(seat);
        let count = candidates.len();
        let (row, action, done) = recorded(decide(&mut env, seat, "v-test").expect("教师决策"));

        assert!(!done);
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
        assert!(candidates.iter().any(|(candidate, _)| candidate == &action));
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

    /// 教师首意图被引擎拒绝时必须 `blocked` 重规划，而不是中止或按候选预筛。
    #[test]
    fn decide_replans_when_teacher_intent_is_rejected() {
        let catalog = catalog();
        let mut saw_replan = false;
        'search: for seed in 0..32u64 {
            let mut env = env_with_heroes(&catalog, seed);
            for step in 0..500 {
                let Some(seat) = env.current_seat() else {
                    break;
                };
                let first = bot_ai::plan(env.state(), seat, env.engine(), &[]).expect("教师首意图");
                let mut probe = env.state().clone();
                let rejected = env.engine().apply(&mut probe, seat, first.clone()).is_err();
                let candidates: Vec<Action> = env
                    .action_candidates(seat)
                    .into_iter()
                    .map(|(action, _)| action)
                    .collect();
                let decision = decide(&mut env, seat, "v-test").expect("教师决策");
                if let TeacherDecision::Recorded { action, done, .. } = decision {
                    assert!(
                        candidates.contains(&action),
                        "seed {seed} 第 {step} 步的动作不在候选内"
                    );
                    if rejected {
                        saw_replan = true;
                        assert!(!done);
                        break 'search;
                    }
                    if done {
                        break;
                    }
                }
            }
        }
        assert!(
            saw_replan,
            "32 个种子、500 步内未找到首意图被引擎拒绝的状态"
        );
    }

    /// 整局导出：每一行的教师动作都来自该决策的候选列表。
    #[test]
    fn export_writes_every_teacher_action_from_its_candidate_list() {
        let catalog = catalog();
        let dir = TempDir::new();
        let out = dir.path().join("demos.bin");
        let stats = export(&catalog, &out, 1, 0, 0, "v-test", false).expect("导出");
        assert!(stats.decisions > 0);
        let rows = crate::demos_bin::read_all(&out).expect("读取演示").rows;
        assert_eq!(rows.len(), stats.decisions);

        let game_seed = sim::derive_seed(0, 0);
        let enabled: BTreeSet<_> = playstyles::draw(game_seed).into_iter().collect();
        let heroes = sim::assign_heroes(&catalog, &enabled).expect("分配英雄");
        let mut env = Env::new(&catalog);
        env.reset(game_seed, &heroes).expect("开局");
        let mut index = 0usize;
        let mut steps = 0usize;
        while env.current_seat().is_some() {
            assert!(steps < sim::MAX_STEPS_PER_GAME, "重走步数超限");
            let seat = env.current_seat().expect("待决策座位");
            let candidates: Vec<Action> = env
                .action_candidates(seat)
                .into_iter()
                .map(|(action, _)| action)
                .collect();
            let done = match decide(&mut env, seat, "v-test").expect("教师决策") {
                TeacherDecision::Recorded { row, action, done } => {
                    let chosen = candidates
                        .iter()
                        .position(|candidate| candidate == &action)
                        .expect("教师动作必须在候选内");
                    assert_eq!(row.chosen, chosen, "第 {index} 行的 chosen 不是候选下标");
                    assert_eq!(*row, rows[index], "第 {index} 行与导出不一致");
                    index += 1;
                    done
                }
                TeacherDecision::TimedOut { done } => done,
            };
            steps += 1;
            if done {
                break;
            }
        }
        assert_eq!(index, rows.len());
    }

    /// 分片：从局号偏移导出，拼起来与整段导出逐行一致。
    #[test]
    fn export_shards_match_full_run() {
        let catalog = catalog();
        let dir = TempDir::new();
        let full = dir.path().join("full.bin");
        let first = dir.path().join("shard-0.bin");
        let second = dir.path().join("shard-1.bin");
        export(&catalog, &full, 2, 0, 0, "v-test", false).expect("整段导出");
        export(&catalog, &first, 1, 0, 0, "v-test", false).expect("首片导出");
        export(&catalog, &second, 1, 0, 1, "v-test", false).expect("次片导出");

        let mut sharded = read_rows(&first);
        sharded.extend(read_rows(&second));
        assert_eq!(read_rows(&full), sharded, "分片拼接应与整段导出一致");
    }

    /// 同一局数与种子下 1 线程与多线程写出的演示文件逐字节相等。
    #[test]
    fn export_is_thread_count_invariant() {
        let catalog = catalog();
        let dir = TempDir::new();
        let single = dir.path().join("single.bin");
        let parallel = dir.path().join("parallel.bin");
        export_sharded(&catalog, &single, 2, 0, 0, "v-test", false, 1).expect("单线程导出");
        export_sharded(&catalog, &parallel, 2, 0, 0, "v-test", false, 4).expect("多线程导出");
        assert_eq!(
            fs::read(&single).expect("读取单线程"),
            fs::read(&parallel).expect("读取多线程"),
            "1 线程与 4 线程写出的演示文件应逐字节相等"
        );
    }

    /// 回归：`seed = 0` 的第 46 局（`derive_seed(0, 46) = 46`）里教师会打出
    /// 「声明需目标、但当前无合法目标」的效果牌。引擎接受这次落空出牌，候选必须
    /// 收录它，否则整局导出在 `chosen` 下标处失败。
    #[test]
    fn export_records_game_with_fizzling_effect_play() {
        let catalog = catalog();
        let dir = TempDir::new();
        let out = dir.path().join("demos.bin");
        let stats =
            export(&catalog, &out, 1, 46, 0, "v-test", false).expect("含落空出牌的整局应能导出");
        assert!(stats.decisions > 0, "整局应产出演示行");
        assert_eq!(stats.decisions, read_rows(&out).len(), "写入行数与统计一致");
    }

    /// 0 局直接拒绝，避免写出空文件。
    #[test]
    fn export_rejects_zero_episodes() {
        let error = export(
            &catalog(),
            Path::new("unused.bin"),
            0,
            0,
            0,
            "v-test",
            false,
        )
        .expect_err("0 局必须拒绝");
        assert!(error.contains("局数"), "{error}");
    }

    fn read_rows(path: &Path) -> Vec<DemoRow> {
        crate::demos_bin::read_all(path).expect("读取演示").rows
    }

    /// 教师导出的 `obs`/`features` 也走消融：开关打开后扩展位全为 0。
    #[test]
    fn export_with_ablation_zeroes_obs_and_candidate_values() {
        let catalog = catalog();
        let dir = TempDir::new();
        let plain_path = dir.path().join("demos-plain.bin");
        let ablated_path = dir.path().join("demos-ablated.bin");
        export(&catalog, &plain_path, 1, 0, 0, "v-test", false).expect("导出未消融演示");
        export(&catalog, &ablated_path, 1, 0, 0, "v-test", true).expect("导出消融演示");

        let plain_file = crate::demos_bin::read_all(&plain_path).expect("读取未消融演示");
        let ablated_file = crate::demos_bin::read_all(&ablated_path).expect("读取消融演示");
        assert_eq!(plain_file.flags, 0, "未消融演示不应带消融标记");
        assert_eq!(
            ablated_file.flags,
            crate::demos_bin::FLAG_ABLATE_FEATURES,
            "消融演示应带消融标记"
        );
        let plain = plain_file.rows;
        let ablated = ablated_file.rows;
        assert_eq!(plain.len(), ablated.len(), "消融不应改变教师决策数");
        assert!(!plain.is_empty());

        let extended = crate::ablation::extended_feature_indices();
        assert!(!extended.is_empty(), "消融下标不应为空");
        assert!(
            plain
                .iter()
                .any(|row| extended.iter().any(|index| row.obs[*index] != 0.0)),
            "未消融演示应带扩展观测特征，否则清零断言是空对空"
        );
        for row in &ablated {
            for index in &extended {
                assert_eq!(row.obs[*index], 0.0, "obs 第 {index} 位应清零");
            }
            for features in &row.features {
                assert_eq!(features[ai_core::features::FEATURE_EFFECT_BOARD_VALUE], 0.0);
                assert_eq!(features[ai_core::features::FEATURE_EFFECT_HAND_VALUE], 0.0);
            }
        }
        // 未消融行与消融行决策一致，只有特征不同；确保导出确实用了同一批状态。
        assert_eq!(
            plain.iter().map(|row| row.chosen).collect::<Vec<_>>(),
            ablated.iter().map(|row| row.chosen).collect::<Vec<_>>()
        );
    }
}
