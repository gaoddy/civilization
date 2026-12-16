//! 纯 Rust 神经策略：确定性零权重在真实开局状态上给出引擎可接受的意图。

use std::collections::BTreeMap;

use ai_core::OBS_DIM;
use ai_model::{ModelConfig, WEIGHTS_FILE, Weights};
use bot_ai::Policy;
use bot_ai::neural::{NeuralPolicy, PolicyError};
use rule_engine::data::Catalog;
use rule_engine::engine::Engine;
use rule_engine::playstyles;
use rule_engine::rng::seed_from_u64;
use rule_engine::state::{HandCard, MinionInstance, PendingChoice, Seat};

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

fn model_config() -> ModelConfig {
    ModelConfig {
        obs_dim: OBS_DIM,
        card_emb: 16,
        hidden: 64,
        layers: 2,
    }
}

/// 全零权重：logits 全为 0，argmax 取第一个合法动作，正好验证「合法且可执行」。
fn zero_weights(catalog: &Catalog) -> Weights {
    let cfg = model_config();
    let index = ai_core::CardIndex::build(catalog);
    let hidden = cfg.hidden;
    let candidate_input = cfg.candidate_input();
    let mut tensors = BTreeMap::new();
    let mut put = |name: &str, len: usize| {
        tensors.insert(name.to_string(), vec![0.0f32; len]);
    };
    put("trunk.0.weight", hidden * cfg.obs_dim);
    put("trunk.0.bias", hidden);
    put("trunk.1.weight", hidden * hidden);
    put("trunk.1.bias", hidden);
    put("value.0.weight", hidden * hidden);
    put("value.0.bias", hidden);
    put("value.1.weight", hidden);
    put("value.1.bias", 1);
    put("cand.0.weight", hidden * candidate_input);
    put("cand.0.bias", hidden);
    for name in ["q", "k", "v", "o"] {
        put(&format!("attn.{name}.weight"), hidden * hidden);
        put(&format!("attn.{name}.bias"), hidden);
    }
    put("attn.ln.weight", hidden);
    put("attn.ln.bias", hidden);
    put("kind.weight", ai_core::ACTION_KIND_SLOTS * hidden);
    put("kind.bias", ai_core::ACTION_KIND_SLOTS);
    put("hero_head.0.weight", hidden * (cfg.card_emb + hidden));
    put("hero_head.0.bias", hidden);
    put("hero_head.1.weight", hidden);
    put("hero_head.1.bias", 1);
    put("group.0.weight", hidden * hidden);
    put("group.0.bias", hidden);
    put("group.1.weight", hidden);
    put("group.1.bias", 1);
    put("card.emb", index.card_count() * cfg.card_emb);
    put("hero.emb", index.hero_count() * cfg.card_emb);
    put("skill.emb", index.skill_count() * cfg.card_emb);
    // 主干每层后的 LayerNorm：gamma=1、beta=0。`put` 之后不再使用，可直接写 tensors。
    for layer in 0..cfg.layers {
        tensors.insert(format!("trunk_norm.{layer}.weight"), vec![1.0f32; hidden]);
        tensors.insert(format!("trunk_norm.{layer}.bias"), vec![0.0f32; hidden]);
    }
    Weights {
        tensors,
        card_count: index.card_count(),
        hero_count: index.hero_count(),
        skill_count: index.skill_count(),
    }
}

fn started_state(catalog: &Catalog) -> (Engine, rule_engine::state::GameState) {
    let engine = Engine::from_catalog(catalog.clone());
    let mut state = engine.initial_state(seed_from_u64(7), playstyles::draw(7));
    let heroes: BTreeMap<Seat, String> = catalog
        .heroes
        .keys()
        .take(8)
        .enumerate()
        .map(|(index, hero)| (index as Seat, hero.clone()))
        .collect();
    engine.start_game(&mut state, &heroes).expect("开局");
    (engine, state)
}

/// 尚未选英雄的初始局面：与 `Env::reset_with_candidates` 同口径。
fn picking_state(catalog: &Catalog) -> (Engine, rule_engine::state::GameState) {
    let engine = Engine::from_catalog(catalog.clone());
    let state = engine.initial_state(seed_from_u64(7), playstyles::draw(7));
    (engine, state)
}

/// 选英雄阶段同样走 `hero_head`：零权重下 logits 全等，取候选第一个；
/// 启发式策略不参与选英雄，返回 `None` 由调用方沿用候选顺序。
#[test]
fn neural_policy_picks_hero_from_candidates() {
    let catalog = catalog();
    let (engine, state) = picking_state(&catalog);
    let policy = NeuralPolicy::from_weights(zero_weights(&catalog), &catalog).expect("策略");
    let candidates: Vec<String> = catalog.heroes.keys().take(3).cloned().collect();
    let picked = policy
        .pick_hero(&state, 0, &engine, &candidates)
        .expect("应选出英雄");
    assert_eq!(picked, candidates[0], "零权重 logits 相同，应取第一个候选");
    assert_eq!(
        bot_ai::HeuristicPolicy.pick_hero(&state, 0, &engine, &candidates),
        None,
        "启发式不参与选英雄"
    );
}

#[test]
fn neural_policy_returns_legal_action_on_fixture() {
    let catalog = catalog();
    let (engine, mut state) = started_state(&catalog);
    let policy = NeuralPolicy::from_weights(zero_weights(&catalog), &catalog).expect("策略");
    let intent = policy.plan(&state, 0, &engine, &[]).expect("应有动作");
    engine.apply(&mut state, 0, intent).expect("引擎接受");
}

#[test]
fn neural_policy_loads_weights_from_dir() {
    let catalog = catalog();
    let dir = std::env::temp_dir().join(format!("bot-ai-neural-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("建目录");
    zero_weights(&catalog)
        .save(&dir.join(WEIGHTS_FILE))
        .expect("写权重");
    let policy = NeuralPolicy::load(&dir, &catalog).expect("加载");
    let (engine, state) = started_state(&catalog);
    assert!(policy.plan(&state, 0, &engine, &[]).is_some());
    std::fs::remove_dir_all(&dir).expect("清理");
}

#[test]
fn policy_trait_wraps_heuristic() {
    let catalog = catalog();
    let (engine, state) = started_state(&catalog);
    let wrapped = bot_ai::HeuristicPolicy;
    assert_eq!(
        wrapped.plan(&state, 0, &engine, &[]),
        bot_ai::plan(&state, 0, &engine, &[])
    );
}

/// 清单记录了训练时的卡表指纹：与当前卡表不符必须拒绝加载，避免嵌入查错。
#[test]
fn load_rejects_weights_from_another_catalog() {
    let catalog = catalog();
    let dir = std::env::temp_dir().join(format!("bot-ai-catalog-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("建目录");
    zero_weights(&catalog)
        .save(&dir.join(WEIGHTS_FILE))
        .expect("写权重");
    let manifest = dir.join("manifest.json");

    std::fs::write(&manifest, r#"{"catalog_hash":"0000000000000000"}"#).expect("写清单");
    let error = match NeuralPolicy::load(&dir, &catalog) {
        Ok(_) => panic!("旧卡表的权重必须被拒绝"),
        Err(error) => error,
    };
    assert!(
        matches!(error, PolicyError::Catalog(ref message) if message.contains("catalog_hash")),
        "应是卡表指纹不符：{error:?}"
    );

    let hash = ai_core::catalog_hash(&catalog);
    std::fs::write(&manifest, format!(r#"{{"catalog_hash":"{hash}"}}"#)).expect("写清单");
    NeuralPolicy::load(&dir, &catalog).expect("指纹一致时应加载成功");

    std::fs::remove_dir_all(&dir).expect("清理");
}

/// 有待选且没有合法动作时（手牌满 + 发现待选），不能猜 `EndRecruit`——引擎会拒绝，
/// 应该返回 `None` 让上层按超时放弃。
#[test]
fn neural_policy_returns_none_while_a_pending_is_open() {
    let catalog = catalog();
    let (engine, mut state) = started_state(&catalog);
    let minion_id = catalog
        .cards
        .values()
        .find(|card| card.in_shop_pool && card.enabled && card.attack.is_some())
        .expect("有随从卡")
        .id
        .clone();
    let hand_slots = engine.catalog.config.hand_slots;
    state.players[0].hand = (0..hand_slots)
        .map(|index| {
            HandCard::Minion(MinionInstance::new(
                &catalog,
                9_000 + index as u64,
                &minion_id,
                false,
            ))
        })
        .collect();
    state.pending.push_back(PendingChoice::Discover {
        seat: 0,
        candidates: vec![minion_id],
        source: 0,
    });

    let policy = NeuralPolicy::from_weights(zero_weights(&catalog), &catalog).expect("策略");
    assert_eq!(
        policy.plan(&state, 0, &engine, &[]),
        None,
        "有待选时不能返回会被引擎拒绝的意图"
    );
}

/// 同一权重目录与同一卡表在进程内只加载一次：重复取用得到同一个策略实例，
/// 避免每个 `GameTask` 都重新读一遍权重。
#[test]
fn shared_load_reuses_one_instance_per_directory_and_catalog() {
    let catalog = catalog();
    let dir = std::env::temp_dir().join(format!("bot-ai-shared-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("建目录");
    zero_weights(&catalog)
        .save(&dir.join(WEIGHTS_FILE))
        .expect("写权重");

    let first = NeuralPolicy::load_shared(&dir, &catalog).expect("第一次加载");
    let second = NeuralPolicy::load_shared(&dir, &catalog).expect("第二次加载");
    assert!(
        std::sync::Arc::ptr_eq(&first, &second),
        "同一目录应复用同一个实例"
    );

    let (engine, state) = started_state(&catalog);
    let boxed: Box<dyn Policy + Send + Sync> = Box::new(first);
    assert!(boxed.plan(&state, 0, &engine, &[]).is_some());

    std::fs::remove_dir_all(&dir).expect("清理");
}
