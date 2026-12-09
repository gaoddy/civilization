//! 机器人策略开关：坏模型路径回退启发式、默认行为不变、神经决策延迟门禁。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use room_service::clock::{Clock, FixedClock};
use room_service::envelope::SeatChannel;
use room_service::game::{
    GameStage, GameTask, HERO_PICK_SECONDS, RoomCommand, SeatUpdate, UpdateKind,
};
use room_service::room::PlayerSlot;
use rule_engine::data::{Catalog, Playstyle};
use rule_engine::engine::Engine;
use rule_engine::intent::Intent;
use rule_engine::state::{GameState, Seat};

const CARDS_JSON: &str = include_str!("../../../data/current/cards.json");
const HEROES_JSON: &str = include_str!("../../../data/current/heroes.json");
const SKILLS_JSON: &str = include_str!("../../../data/current/skills.json");
const CONFIG_JSON: &str = include_str!("../../../data/current/config.json");
const TAXONOMY_JSON: &str = include_str!("../../../data/current/taxonomy.json");

const HEROES: [&str; 8] = [
    "adam-smith",
    "darwin",
    "davinci",
    "edison",
    "einstein",
    "faraday",
    "galileo",
    "knuth",
];

const SEED: u64 = 7;

/// 环境变量是进程级共享状态，两个改环境的测试必须串行。
static ENV_LOCK: Mutex<()> = Mutex::new(());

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

fn playstyles() -> [Playstyle; 5] {
    [
        Playstyle::Mammal,
        Playstyle::Bird,
        Playstyle::Plant,
        Playstyle::Virus,
        Playstyle::Machine,
    ]
}

fn candidates() -> BTreeMap<Seat, Vec<String>> {
    (0..8)
        .map(|seat| {
            (
                seat as Seat,
                (0..4)
                    .map(|offset| HEROES[(seat + offset) % HEROES.len()].to_string())
                    .collect(),
            )
        })
        .collect()
}

/// 8 个座位全是机器人，从选英雄阶段开始。
fn all_bot_task() -> (GameTask, FixedClock) {
    let clock = FixedClock::new(1_000_000);
    let players: Vec<PlayerSlot> = (0..8)
        .map(|seat| PlayerSlot {
            player_id: format!("p{seat}"),
            display_name: format!("玩家{seat}"),
            avatar_id: String::new(),
            ready: true,
            is_bot: true,
            channel: SeatChannel::new(),
            connected: true,
            disconnected_at_ms: None,
        })
        .collect();
    let task = GameTask::new_picking(
        catalog(),
        SEED,
        playstyles(),
        candidates(),
        players,
        Arc::new(clock.clone()) as Arc<dyn Clock>,
        Arc::new(room_service::AchievementCatalog::embedded()),
    )
    .expect("选英雄阶段应能构造");
    (task.with_room_id("room_neural"), clock)
}

fn count_game_started(updates: &[SeatUpdate]) -> usize {
    updates
        .iter()
        .filter(|update| matches!(update.kind, UpdateKind::GameStarted))
        .count()
}

fn play_combat(task: &mut GameTask) -> Vec<SeatUpdate> {
    let mut updates = Vec::new();
    for seat in 0..8 {
        updates.extend(task.handle(RoomCommand::CombatPlayed {
            player_id: format!("p{seat}"),
        }));
    }
    updates
}

/// 打到出结果，返回最终名次列表；超过 30 回合视为异常。
fn drive_to_end(task: &mut GameTask, clock: &FixedClock) -> Vec<(String, u8)> {
    for _ in 0..30 {
        clock.advance(150_000);
        let mut updates = task.tick();
        updates.extend(play_combat(task));
        if updates
            .iter()
            .any(|update| matches!(update.kind, UpdateKind::GameOver(_)))
        {
            return task.placements();
        }
    }
    panic!("30 个回合内应结束对局");
}

fn set_env(policy: Option<&str>, model_dir: Option<&str>) {
    // SAFETY: 每个测试二进制内串行设置环境变量，且在创建机器人线程之前完成；
    // 没有其他线程并发读写这些变量。
    unsafe {
        match policy {
            Some(value) => std::env::set_var("BOT_POLICY", value),
            None => std::env::remove_var("BOT_POLICY"),
        }
        match model_dir {
            Some(value) => std::env::set_var("BOT_MODEL_DIR", value),
            None => std::env::remove_var("BOT_MODEL_DIR"),
        }
    }
}

#[test]
fn bad_model_path_falls_back_to_heuristic() {
    let _guard = ENV_LOCK.lock().expect("环境锁");
    set_env(Some("neural"), Some("/nonexistent/bot-model"));

    let (mut task, clock) = all_bot_task();
    task.apply_env_policy();
    clock.advance(HERO_PICK_SECONDS * 1000);
    let updates = task.tick();

    set_env(None, None);

    assert_eq!(task.stage(), GameStage::Playing, "回退后对局照常推进");
    assert_eq!(count_game_started(&updates), 8, "8 个机器人都应开局");
}

#[test]
fn heuristic_default_is_unchanged() {
    let _guard = ENV_LOCK.lock().expect("环境锁");
    set_env(None, None);
    let (mut plain, plain_clock) = all_bot_task();

    set_env(Some("heuristic"), None);
    let (mut explicit, explicit_clock) = all_bot_task();
    explicit.apply_env_policy();
    set_env(None, None);

    assert_eq!(
        drive_to_end(&mut plain, &plain_clock),
        drive_to_end(&mut explicit, &explicit_clock),
        "显式 heuristic 与默认策略必须打出完全相同的一局"
    );
}

/// 永远拒绝决策的策略：驱动方必须回退启发式，而不是让机器人卡住。
struct NeverPolicy;

impl bot_ai::Policy for NeverPolicy {
    fn plan(
        &self,
        _state: &GameState,
        _seat: Seat,
        _engine: &Engine,
        _blocked: &[Intent],
    ) -> Option<Intent> {
        None
    }
}

#[test]
fn policy_returning_none_falls_back_to_heuristic() {
    let (mut plain, plain_clock) = all_bot_task();
    let (mut injected, injected_clock) = all_bot_task();
    injected.set_policy(Box::new(NeverPolicy));

    assert_eq!(
        drive_to_end(&mut plain, &plain_clock),
        drive_to_end(&mut injected, &injected_clock),
        "策略返回 None 时必须回退启发式，结果与默认策略一致"
    );
}

/// v3 网络（主干 256×3、嵌入 32、候选自注意力）下的决策延迟。
///
/// 线上默认解码是 `Rerank { top_k: 2 }`，所以两种解码都测：贪心给出前向成本下限，
/// 重排给出线上真实单决策成本。权重全零，延迟只与结构有关。
#[test]
fn neural_decision_latency_p99_under_20ms() {
    use bot_ai::search::{SearchConfig, SearchMode};

    let catalog = catalog();
    let (engine, state) = started_game(&catalog);
    let weights = zero_weights(&catalog);
    use bot_ai::Policy;

    for (label, config) in [
        (
            "greedy",
            SearchConfig {
                mode: SearchMode::Off,
                end_turn_penalty: 0.0,
            },
        ),
        (
            "rerank",
            SearchConfig {
                mode: SearchMode::Rerank { top_k: 2 },
                end_turn_penalty: 0.0,
            },
        ),
    ] {
        let policy = bot_ai::neural::NeuralPolicy::from_weights(weights.clone(), &catalog)
            .expect("零权重策略")
            .with_search(config);

        let mut samples = Vec::with_capacity(1000);
        for _ in 0..1000 {
            let start = Instant::now();
            let _ = policy.plan(&state, 0, &engine, &[]);
            samples.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        samples.sort_by(f64::total_cmp);
        let p50 = samples[samples.len() / 2];
        let p99 = samples[samples.len() * 99 / 100];
        println!("NeuralPolicy（v3，{label}）决策延迟：p50 {p50:.2}ms，p99 {p99:.2}ms");
        // 生产为 release 构建；debug 下前向慢一个数量级以上，只打印不设门禁。
        if !cfg!(debug_assertions) {
            assert!(
                p99 < 20.0,
                "{label} 的 p99 {p99:.2}ms 超过 20ms（p50 {p50:.2}ms）"
            );
        }
    }
}

fn started_game(catalog: &Catalog) -> (rule_engine::engine::Engine, rule_engine::state::GameState) {
    let engine = rule_engine::engine::Engine::from_catalog(catalog.clone());
    let mut state = engine.initial_state(rule_engine::rng::seed_from_u64(SEED), playstyles());
    let heroes: BTreeMap<Seat, String> = HEROES
        .iter()
        .enumerate()
        .map(|(seat, hero)| (seat as Seat, (*hero).to_string()))
        .collect();
    engine.start_game(&mut state, &heroes).expect("开局");
    (engine, state)
}

/// 全零权重：logits 全 0，argmax 取第一个合法动作；延迟测量与数值无关。
fn zero_weights(catalog: &Catalog) -> ai_model::Weights {
    use ai_model::ModelConfig;
    // 与训练默认结构一致：主干 256×3、嵌入 32，延迟门禁才有线上意义。
    let cfg = ModelConfig {
        obs_dim: ai_core::OBS_DIM,
        card_emb: 32,
        hidden: 256,
        layers: 3,
    };
    let index = ai_core::CardIndex::build(catalog);
    let hidden = cfg.hidden;
    let mut tensors = BTreeMap::new();
    let mut put = |name: &str, len: usize| {
        tensors.insert(name.to_string(), vec![0.0f32; len]);
    };
    put("trunk.0.weight", hidden * cfg.obs_dim);
    put("trunk.0.bias", hidden);
    for layer in 1..cfg.layers {
        put(&format!("trunk.{layer}.weight"), hidden * hidden);
        put(&format!("trunk.{layer}.bias"), hidden);
    }
    // 主干每层后的 LayerNorm；全零权重下输出恒为 0，延迟测量不受影响。
    for layer in 0..cfg.layers {
        put(&format!("trunk_norm.{layer}.weight"), hidden);
        put(&format!("trunk_norm.{layer}.bias"), hidden);
    }
    put("value.0.weight", hidden * hidden);
    put("value.0.bias", hidden);
    put("value.1.weight", hidden);
    put("value.1.bias", 1);
    put("cand.0.weight", hidden * cfg.candidate_input());
    put("cand.0.bias", hidden);
    for name in ["q", "k", "v", "o"] {
        put(&format!("attn.{name}.weight"), hidden * hidden);
        put(&format!("attn.{name}.bias"), hidden);
    }
    put("attn.ln.weight", hidden);
    put("attn.ln.bias", hidden);
    put("kind.weight", ai_core::ACTION_KIND_SLOTS * hidden);
    put("kind.bias", ai_core::ACTION_KIND_SLOTS);
    put("group.0.weight", hidden * hidden);
    put("group.0.bias", hidden);
    put("group.1.weight", hidden);
    put("group.1.bias", 1);
    let hero_inner = cfg.card_emb + hidden;
    put("hero_head.0.weight", hidden * hero_inner);
    put("hero_head.0.bias", hidden);
    put("hero_head.1.weight", hidden);
    put("hero_head.1.bias", 1);
    put("card.emb", index.card_count() * cfg.card_emb);
    put("hero.emb", index.hero_count() * cfg.card_emb);
    put("skill.emb", index.skill_count() * cfg.card_emb);
    ai_model::Weights {
        tensors,
        card_count: index.card_count(),
        hero_count: index.hero_count(),
        skill_count: index.skill_count(),
    }
}
