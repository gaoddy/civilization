//! 房间服务复核：在 `GameTask` 真实驱动路径上复测训练产物。
//!
//! 口径与 `make ai-eval` 对齐：每局默认 3 个学习者座位 + 5 个启发式锚点，学习者座位
//! 按局轮换，贪心解码，评测种子从 `REVIEW_SEED_BASE`（默认 `1_000_000`）起，与训练
//! 种子池不相交。输出平均名次、名次优势、吃鸡率、前四率、学习者决策数与延迟分位，
//! 并在前若干种子上重跑对局校验确定性。`REVIEW_LEARNERS=1` 复现历史的「1 学习者 + 7 锚点」。
//!
//! 锚点默认按线上真实强度下棋（意图被拒会重规划）。`REVIEW_ANCHORS=offline`
//! 把锚点限制成 `ai-eval` 的候选口径（`heuristic_choice`）：意图映射不进候选
//! 就直接结束回合，用于与离线基线逐项对比。
//!
//! 解码默认贪心（`REVIEW_SEARCH=off`）。`REVIEW_SEARCH` 取 `rerank` / `puct`
//! 时学习者走搜索解码，参数与 `make ai-eval` 的 `DECODE` / `TOP_K` / `SIMS` /
//! `END_TURN_PENALTY` 同口径，用于在线上真实锚点下量化解码差异。
//!
//! 只做验证、不训练；默认 `#[ignore]`，由 `make room-review` 显式运行。

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bot_ai::neural::NeuralPolicy;
use bot_ai::search::{SearchConfig, SearchMode};
use bot_ai::{DecisionContext, HeuristicPolicy, Policy};
use room_service::clock::{Clock, FixedClock};
use room_service::envelope::SeatChannel;
use room_service::game::{
    GameStage, GameTask, HERO_PICK_SECONDS, RoomCommand, SeatUpdate, UpdateKind,
};
use room_service::room::PlayerSlot;
use rule_engine::data::Catalog;
use rule_engine::engine::Engine;
use rule_engine::intent::Intent;
use rule_engine::state::{GameState, Seat};

const CARDS_JSON: &str = include_str!("../../../data/current/cards.json");
const HEROES_JSON: &str = include_str!("../../../data/current/heroes.json");
const SKILLS_JSON: &str = include_str!("../../../data/current/skills.json");
const CONFIG_JSON: &str = include_str!("../../../data/current/config.json");
const TAXONOMY_JSON: &str = include_str!("../../../data/current/taxonomy.json");

/// 单局最多推进的回合数；规则上限 20 回合，留足终止余量。
const MAX_TURNS: usize = 40;

/// 单个学习者每回合的决策上限。正常回合十几次决策就结束；超过上限说明策略在
/// 状态间打转，记一次 `decision_cap_hits` 并交回启发式收尾，避免复核卡死。
const MAX_LEARNER_DECISIONS_PER_TURN: u32 = 200;

/// 默认每局学习者座位数；与 `ai-eval` 的 `--learners` 默认一致。
const DEFAULT_REVIEW_LEARNERS: usize = 3;

/// 本局的学习者座位：按种子下标在 8 个座位里轮换 `learners` 个。
fn learner_seats(index: u64, learners: usize) -> Vec<Seat> {
    (0..learners)
        .map(|offset| ((index as usize + offset) % 8) as Seat)
        .collect()
}

fn catalog() -> Catalog {
    Catalog::from_json(
        CARDS_JSON,
        HEROES_JSON,
        SKILLS_JSON,
        CONFIG_JSON,
        TAXONOMY_JSON,
    )
    .expect("卡表应能加载")
}

/// 按座位号升序的 8 个机器人；下标即座位号。
fn players() -> Vec<PlayerSlot> {
    (0..8)
        .map(|seat| PlayerSlot {
            player_id: format!("p{seat}"),
            display_name: format!("机器人{seat}"),
            avatar_id: String::new(),
            ready: true,
            is_bot: true,
            channel: SeatChannel::new(),
            connected: true,
            disconnected_at_ms: None,
        })
        .collect()
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// 复核并行度：默认用可用核数，`REVIEW_THREADS` 可覆盖。
fn thread_count(seeds: u64) -> usize {
    let requested = usize::try_from(env_u64("REVIEW_THREADS", 0)).unwrap_or(0);
    let threads = if requested == 0 {
        std::thread::available_parallelism()
            .map(std::num::NonZeroUsize::get)
            .unwrap_or(1)
    } else {
        requested
    };
    threads.clamp(1, usize::try_from(seeds.max(1)).unwrap_or(1))
}

fn model_dir() -> PathBuf {
    std::env::var_os("BOT_MODEL_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../output/models/full-game")
        })
}

/// 学习者解码配置：取值与房间服务的 `BOT_SEARCH` 系列一致。
///
/// `REVIEW_SEARCH` 缺省 `off`（贪心，保持历史复核基线可比）；`rerank` / `puct`
/// 走搜索解码，参数读 `REVIEW_TOP_K` / `REVIEW_SIMS` / `REVIEW_END_TURN_PENALTY`。
fn review_search_config() -> SearchConfig {
    let mode = std::env::var("REVIEW_SEARCH").unwrap_or_else(|_| "off".to_string());
    let top_k = usize::try_from(env_u64("REVIEW_TOP_K", 2).max(1)).unwrap_or(2);
    let simulations = usize::try_from(env_u64("REVIEW_SIMS", 64)).unwrap_or(64);
    let end_turn_penalty = std::env::var("REVIEW_END_TURN_PENALTY")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.0);
    let mode = match mode.as_str() {
        "rerank" => SearchMode::Rerank { top_k },
        "puct" => SearchMode::Puct { simulations },
        _ => SearchMode::Off,
    };
    SearchConfig {
        mode,
        end_turn_penalty,
    }
}

/// 学习者座位的延迟与决策计数；只影响报告，不影响对局结果。
#[derive(Default)]
struct LearnerStats {
    /// 每次神经决策的耗时（微秒）。
    latency_us: Mutex<Vec<u64>>,
    decisions: Mutex<u64>,
    decision_cap_hits: Mutex<u64>,
    /// 选英雄：策略给出结果与其中与候选第一张不同的次数。
    hero_picks: Mutex<u64>,
    hero_pick_changes: Mutex<u64>,
    /// 诊断用：神经策略返回 `None`、由 `drive_bots` 回退启发式的次数。
    neural_none: Mutex<u64>,
    /// 诊断用：带非空 `blocked` 的推理次数（上一次意图被引擎以规划类错误拒绝）。
    replans: Mutex<u64>,
}

impl LearnerStats {
    fn record(&self, elapsed_us: u64) {
        *self.decisions.lock().expect("决策计数锁") += 1;
        self.latency_us.lock().expect("延迟锁").push(elapsed_us);
    }

    fn cap_hit(&self) {
        *self.decision_cap_hits.lock().expect("上限计数锁") += 1;
    }

    fn record_hero_pick(&self, first: &str, picked: &str) {
        *self.hero_picks.lock().expect("选英雄计数锁") += 1;
        if picked != first {
            *self.hero_pick_changes.lock().expect("选英雄计数锁") += 1;
        }
    }
}

/// 学习者走神经策略、其余座位走启发式；按座位分派。
struct DispatchPolicy {
    learners: Vec<Seat>,
    neural: Arc<NeuralPolicy>,
    heuristic: HeuristicPolicy,
    stats: Arc<LearnerStats>,
    /// 每个学习者座位的回合与本回合已决策次数；`GameTask` 单线程驱动。
    turn_state: Mutex<[TurnState; 8]>,
}

#[derive(Default, Clone, Copy)]
struct TurnState {
    turn: u8,
    decisions_this_turn: u32,
}

impl Policy for DispatchPolicy {
    fn plan(
        &self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        blocked: &[Intent],
    ) -> Option<Intent> {
        // `GameTask::drive_bots` 只走 `plan_with_context`；这里保持 trait 默认语义，
        // 直接复用同一分派逻辑。
        self.plan_with_context(
            state,
            seat,
            engine,
            blocked,
            &DecisionContext {
                history: &ai_core::History::new(),
                rearrange: None,
            },
        )
    }

    fn plan_with_context(
        &self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        blocked: &[Intent],
        context: &DecisionContext<'_>,
    ) -> Option<Intent> {
        if !self.learners.contains(&seat) {
            // 诊断开关：`REVIEW_ANCHORS=offline` 时按 `ai-eval` 的
            // `heuristic_choice` 口径约束锚点——启发式意图必须落在候选集合内，
            // 否则回退 `End`（没有 `End` 候选时取第一个候选）。用于定位线上与
            // 离线复核的差距来源；默认 `full`，即线上真实强度。
            if std::env::var("REVIEW_ANCHORS").is_ok_and(|value| value == "offline") {
                return Some(offline_anchor_intent(state, seat, engine, blocked));
            }
            return self
                .heuristic
                .plan_with_context(state, seat, engine, blocked, context);
        }
        let index = usize::from(seat);
        {
            let mut states = self.turn_state.lock().expect("回合状态锁");
            if state.turn != states[index].turn {
                states[index] = TurnState {
                    turn: state.turn,
                    decisions_this_turn: 0,
                };
            }
        }
        if !blocked.is_empty() {
            *self.stats.replans.lock().expect("重规划计数锁") += 1;
        }
        {
            let mut states = self.turn_state.lock().expect("回合状态锁");
            if states[index].decisions_this_turn >= MAX_LEARNER_DECISIONS_PER_TURN {
                self.stats.cap_hit();
                return None;
            }
            states[index].decisions_this_turn += 1;
        }
        let started = Instant::now();
        let intent = self
            .neural
            .plan_with_context(state, seat, engine, blocked, context);
        if intent.is_none() {
            *self.stats.neural_none.lock().expect("回退计数锁") += 1;
        }
        self.stats
            .record(u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX));
        intent
    }

    /// 学习者座位与 `ai-eval` 同口径，用 `hero_head` 选英雄；锚点座位不参与，
    /// 沿用候选第一张（`ai-eval` 的启发式锚点在选英雄阶段同样回落到第一个候选）。
    fn pick_hero(
        &self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        candidates: &[String],
    ) -> Option<String> {
        if !self.learners.contains(&seat) {
            return None;
        }
        let picked = self.neural.pick_hero(state, seat, engine, candidates)?;
        if let Some(first) = candidates.first() {
            self.stats.record_hero_pick(first, &picked);
        }
        Some(picked)
    }
}

/// `ai-eval` 的启发式锚点口径：意图必须能从候选动作映射出来，否则 `End`。
fn offline_anchor_intent(
    state: &GameState,
    seat: Seat,
    engine: &Engine,
    blocked: &[Intent],
) -> Intent {
    let mut actions: Vec<ai_core::Action> = rule_engine::legal::legal_actions(engine, state, seat)
        .iter()
        .filter_map(ai_core::Action::from_intent)
        .collect();
    ai_core::append_fizzling_effect_plays(engine, state, seat, &mut actions);
    if let Some(intent) = bot_ai::plan(state, seat, engine, blocked)
        && let Some(action) = ai_core::Action::from_intent(&intent)
        && actions.contains(&action)
    {
        return intent;
    }
    if actions.contains(&ai_core::Action::End) || actions.is_empty() {
        Intent::EndRecruit
    } else {
        actions[0].to_intent().unwrap_or(Intent::EndRecruit)
    }
}

/// 对局结果：各学习者座位的名次与终局排名（按玩家 id）。
struct GameOutcome {
    placements: Vec<Option<u8>>,
    ranking: Option<Vec<String>>,
}

fn game_over(updates: &[SeatUpdate]) -> Option<protocol::server::GameOver> {
    updates.iter().find_map(|update| match &update.kind {
        UpdateKind::GameOver(payload) => Some(payload.clone()),
        _ => None,
    })
}

fn play_combat(task: &mut GameTask) -> Vec<SeatUpdate> {
    let mut all = Vec::new();
    for seat in 0..8 {
        all.extend(task.handle(RoomCommand::CombatPlayed {
            player_id: format!("p{seat}"),
        }));
    }
    all
}

/// 跑完一局，返回学习者名次与终局排名（按玩家 id）。
fn run_game(
    seed: u64,
    learners: Vec<Seat>,
    neural: &Arc<NeuralPolicy>,
    stats: &Arc<LearnerStats>,
    catalog: &Catalog,
) -> GameOutcome {
    let clock = FixedClock::new(1_000_000);
    let clock_arc: Arc<dyn Clock> = Arc::new(clock.clone());
    // 与 `ai-eval` 同口径：玩法与候选英雄都由对局种子决定。
    let playstyles = rule_engine::playstyles::draw(seed);
    let candidates = rule_engine::candidates::allocate_candidates(seed, &playstyles, catalog);
    let mut task = GameTask::new_picking(
        catalog.clone(),
        seed,
        playstyles,
        candidates,
        players(),
        clock_arc,
        Arc::new(room_service::AchievementCatalog::embedded()),
    )
    .expect("选英雄阶段应能构造")
    .with_room_id("room_review");
    task.set_policy(Box::new(DispatchPolicy {
        learners: learners.clone(),
        neural: neural.clone(),
        heuristic: HeuristicPolicy,
        stats: stats.clone(),
        turn_state: Mutex::new([TurnState::default(); 8]),
    }));

    assert_eq!(task.stage(), GameStage::HeroPick);
    clock.advance(HERO_PICK_SECONDS * 1000);
    let updates = task.tick();
    assert_eq!(
        task.stage(),
        GameStage::Playing,
        "机器人应在选英雄超时后开局"
    );
    if let Some(payload) = game_over(&updates) {
        return finish(payload, &learners);
    }

    // 开局后的首回合招募：不推进时钟，让 `drive_bots` 完成第 1 回合决策；
    // 之后每轮「推进到招募截止 → 进入战斗 → 回报战斗」。
    let updates = task.tick();
    if let Some(payload) = game_over(&updates) {
        return finish(payload, &learners);
    }

    for _ in 0..MAX_TURNS {
        clock.advance(150_000);
        let updates = task.tick();
        if let Some(payload) = game_over(&updates) {
            return finish(payload, &learners);
        }
        let updates = play_combat(&mut task);
        if let Some(payload) = game_over(&updates) {
            return finish(payload, &learners);
        }
    }
    GameOutcome {
        placements: vec![None; learners.len()],
        ranking: None,
    }
}

fn finish(payload: protocol::server::GameOver, learners: &[Seat]) -> GameOutcome {
    let placements = learners
        .iter()
        .map(|seat| {
            let learner_id = format!("p{seat}");
            payload
                .ranking
                .iter()
                .find(|item| item.player_id == learner_id)
                .map(|item| u8::try_from(item.place.get()).unwrap_or(u8::MAX))
        })
        .collect();
    GameOutcome {
        placements,
        ranking: Some(
            payload
                .ranking
                .iter()
                .map(|item| item.player_id.clone())
                .collect(),
        ),
    }
}

fn percentile(sorted_us: &[u64], p: f64) -> f64 {
    if sorted_us.is_empty() {
        return 0.0;
    }
    let index = ((sorted_us.len() - 1) as f64 * p).round() as usize;
    sorted_us[index] as f64 / 1000.0
}

fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.iter().sum::<f64>() / values.len() as f64
}

#[test]
#[ignore = "房间服务复核需要真实权重与较长运行时间；用 make room-review 运行"]
fn room_review_runs_learner_against_heuristic() {
    let dir = model_dir();
    let catalog = catalog();
    let search = review_search_config();
    let neural = Arc::new(
        NeuralPolicy::load(&dir, &catalog)
            .unwrap_or_else(|error| panic!("神经策略加载失败 dir={}: {error}", dir.display()))
            .with_search(search),
    );
    let seeds = env_u64("REVIEW_SEEDS", 200);
    let seed_base = env_u64("REVIEW_SEED_BASE", 1_000_000);
    let learners = usize::try_from(env_u64("REVIEW_LEARNERS", DEFAULT_REVIEW_LEARNERS as u64))
        .unwrap_or(DEFAULT_REVIEW_LEARNERS)
        .clamp(1, 8);
    let determinism_seeds = env_u64("REVIEW_DETERMINISM_SEEDS", 5);
    let threads = thread_count(seeds);

    let stats = Arc::new(LearnerStats::default());
    // 每局独立，按种子并行；神经网络推理是纯函数，线程间共享同一份只读权重。
    let next = AtomicU64::new(0);
    let outcomes: Mutex<Vec<Option<GameOutcome>>> = Mutex::new((0..seeds).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if index >= seeds {
                        break;
                    }
                    let outcome = run_game(
                        seed_base + index,
                        learner_seats(index, learners),
                        &neural,
                        &stats,
                        &catalog,
                    );
                    outcomes.lock().expect("结果锁")[index as usize] = Some(outcome);
                }
            });
        }
    });
    let mut placements = Vec::new();
    let mut per_seed: Vec<Option<f64>> = Vec::with_capacity(seeds as usize);
    let mut advantages = Vec::new();
    let mut rankings: Vec<Vec<String>> = Vec::new();
    let mut truncated = 0u64;
    let anchors = (8 - learners).max(1) as f64;

    for outcome in outcomes
        .into_inner()
        .expect("结果锁")
        .into_iter()
        .map(|outcome| outcome.expect("每局都应完成"))
    {
        let finished: Vec<u8> = outcome.placements.iter().filter_map(|seat| *seat).collect();
        if finished.len() < outcome.placements.len() {
            truncated += 1;
            per_seed.push(None);
        } else {
            // 该局学习者座位名次均值；锚点平均名次 = (36 − 学习者名次和) / 锚点座位数。
            let own: f64 =
                finished.iter().map(|place| f64::from(*place)).sum::<f64>() / finished.len() as f64;
            per_seed.push(Some(own));
            placements.extend(finished.iter().map(|place| f64::from(*place)));
            advantages.push((36.0 - 8.0 * own) / anchors);
        }
        if let Some(ranking) = outcome.ranking {
            rankings.push(ranking);
        }
    }

    let mut deterministic = true;
    let mut determinism_mismatches = 0u64;
    for index in 0..determinism_seeds.min(seeds) {
        let replay = run_game(
            seed_base + index,
            learner_seats(index, learners),
            &neural,
            &Arc::new(LearnerStats::default()),
            &catalog,
        );
        let matches = match (&replay.ranking, rankings.get(index as usize)) {
            (Some(replay_ranking), Some(first_ranking)) => replay_ranking == first_ranking,
            _ => false,
        };
        if !matches {
            deterministic = false;
            determinism_mismatches += 1;
        }
    }

    let mean_placement = mean(&placements);
    let variance = if placements.len() > 1 {
        placements
            .iter()
            .map(|value| (value - mean_placement).powi(2))
            .sum::<f64>()
            / (placements.len() - 1) as f64
    } else {
        0.0
    };
    let ci95 = 1.96 * variance.sqrt() / (placements.len().max(1) as f64).sqrt();
    let top4 = placements.iter().filter(|value| **value <= 4.0).count();
    let wins = placements.iter().filter(|value| **value == 1.0).count();
    let seat_count = placements.len().max(1) as f64;

    let mut latency = stats.latency_us.lock().expect("延迟锁").clone();
    latency.sort_unstable();
    let decisions = *stats.decisions.lock().expect("决策计数锁");
    let cap_hits = *stats.decision_cap_hits.lock().expect("上限计数锁");
    let hero_picks = *stats.hero_picks.lock().expect("选英雄计数锁");
    let hero_pick_changes = *stats.hero_pick_changes.lock().expect("选英雄计数锁");

    let report = serde_json::json!({
        "model_dir": dir.display().to_string(),
        "search": format!("{:?}", search.mode),
        "seeds": seeds,
        "seed_base": seed_base,
        "threads": threads,
        "learners": learners,
        "games_finished": per_seed.iter().filter(|value| value.is_some()).count(),
        "truncated": truncated,
        "learner_seats_counted": placements.len(),
        "mean_placement": mean_placement,
        "placement_ci95": ci95,
        "mean_advantage": mean(&advantages),
        "top4_rate": top4 as f64 / seat_count,
        "win_rate": wins as f64 / seat_count,
        "placements": per_seed,
        "decisions": decisions,
        "decision_cap_hits": cap_hits,
        "hero_picks": hero_picks,
        "hero_pick_changes": hero_pick_changes,
        "neural_none": *stats.neural_none.lock().expect("回退计数锁"),
        "replans": *stats.replans.lock().expect("重规划计数锁"),
        "latency_ms": {
            "p50": percentile(&latency, 0.50),
            "p99": percentile(&latency, 0.99),
            "max": percentile(&latency, 1.0),
        },
        "determinism": {
            "checked_seeds": determinism_seeds.min(seeds),
            "mismatches": determinism_mismatches,
            "deterministic": deterministic,
        },
    });
    let text = serde_json::to_string_pretty(&report).expect("报告应能序列化");
    println!("{text}");
    if let Some(path) = std::env::var_os("REVIEW_OUT") {
        std::fs::write(path, format!("{text}\n")).expect("复核报告应能写入");
    }
    assert_eq!(truncated, 0, "不应出现截断对局");
    assert!(deterministic, "同种子同策略必须得到同一终局排名");
}

/// 学习者座位按种子下标轮换：8 局里每个座位各当 `learners` 次学习者。
#[test]
fn review_learner_seats_rotate_every_seat() {
    let mut counts = [0usize; 8];
    for index in 0..8u64 {
        let seats = learner_seats(index, DEFAULT_REVIEW_LEARNERS);
        assert_eq!(seats.len(), DEFAULT_REVIEW_LEARNERS);
        for seat in &seats {
            counts[usize::from(*seat)] += 1;
        }
    }
    assert_eq!(counts, [DEFAULT_REVIEW_LEARNERS; 8]);
    assert_eq!(learner_seats(6, 3), vec![6, 7, 0]);
    assert_eq!(learner_seats(7, 1), vec![7]);
}
