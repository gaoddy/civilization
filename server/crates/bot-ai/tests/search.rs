//! 搜索解码：价值重排与 PUCT 的等价性、确定性与边界行为。

use std::collections::BTreeMap;

use ai_core::{CardFacts, CardIndex, Encoder, History, OBS_DIM};
use ai_model::{ModelConfig, Weights};
use bot_ai::Policy;
use bot_ai::neural::NeuralPolicy;
use bot_ai::search::{SearchConfig, SearchContext, SearchMode, choose};
use rule_engine::data::Catalog;
use rule_engine::engine::Engine;
use rule_engine::intent::Intent;
use rule_engine::playstyles;
use rule_engine::rng::seed_from_u64;
use rule_engine::state::{GameState, Seat};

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

/// 全零权重：所有候选 logit 相同、价值恒为 0，用来测边界与罚项。
fn zero_weights(catalog: &Catalog) -> Weights {
    let cfg = model_config();
    let index = CardIndex::build(catalog);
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

/// 确定性的非零权重：logit 与价值都随候选变化，但完全可复现。
fn pseudo_weights(catalog: &Catalog) -> Weights {
    let mut weights = zero_weights(catalog);
    for (name, values) in weights.tensors.iter_mut() {
        for (position, value) in values.iter_mut().enumerate() {
            let mixed = (position as u64 + name.len() as u64).wrapping_mul(2654435761);
            *value = ((mixed % 2001) as f32 - 1000.0) / 20_000.0;
        }
    }
    weights
}

fn started_state(catalog: &Catalog) -> (Engine, GameState) {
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

fn decoder(catalog: &Catalog) -> Encoder {
    Encoder::new(CardIndex::build(catalog), CardFacts::build(catalog))
}

fn context<'a>(
    weights: &'a Weights,
    model: &'a ModelConfig,
    encoder: &'a Encoder,
    engine: &'a Engine,
    history: &'a History,
) -> SearchContext<'a> {
    SearchContext {
        weights,
        model,
        encoder,
        engine,
        history,
        rearrange: None,
    }
}

#[test]
fn rerank_with_top_k_one_matches_argmax() {
    let catalog = catalog();
    let (engine, state) = started_state(&catalog);
    let weights = pseudo_weights(&catalog);
    let encoder = decoder(&catalog);
    let model = model_config();
    let history = History::new();
    let ctx = context(&weights, &model, &encoder, &engine, &history);
    let off = choose(
        &ctx,
        &state,
        0,
        &[],
        &SearchConfig {
            mode: SearchMode::Off,
            end_turn_penalty: 0.0,
        },
    )
    .expect("Off 应有动作");
    let one = choose(
        &ctx,
        &state,
        0,
        &[],
        &SearchConfig {
            mode: SearchMode::Rerank { top_k: 1 },
            end_turn_penalty: 0.0,
        },
    )
    .expect("Rerank 应有动作");
    assert_eq!(off, one, "top_k=1 必须与贪心一致");
}

#[test]
fn search_is_deterministic() {
    let catalog = catalog();
    let (engine, state) = started_state(&catalog);
    let weights = pseudo_weights(&catalog);
    let encoder = decoder(&catalog);
    let model = model_config();
    let history = History::new();
    let ctx = context(&weights, &model, &encoder, &engine, &history);
    let cfg = SearchConfig {
        mode: SearchMode::Rerank { top_k: 8 },
        end_turn_penalty: 0.0,
    };
    let first = choose(&ctx, &state, 0, &[], &cfg);
    let second = choose(&ctx, &state, 0, &[], &cfg);
    assert_eq!(first, second, "同一状态必须给出同一意图");
}

#[test]
fn rejected_candidate_is_skipped() {
    let catalog = catalog();
    let (engine, state) = started_state(&catalog);
    let weights = pseudo_weights(&catalog);
    let encoder = decoder(&catalog);
    let model = model_config();
    let history = History::new();
    let ctx = context(&weights, &model, &encoder, &engine, &history);
    let cfg = SearchConfig {
        mode: SearchMode::Rerank { top_k: 8 },
        end_turn_penalty: 0.0,
    };
    let greedy = choose(&ctx, &state, 0, &[], &cfg).expect("应有动作");
    let blocked = vec![greedy.clone()];
    let chosen = choose(&ctx, &state, 0, &blocked, &cfg).expect("屏蔽后仍应有动作");
    assert_ne!(chosen, greedy, "被屏蔽的候选不应被选中");
}

#[test]
fn end_turn_uses_penalty() {
    let catalog = catalog();
    let (engine, state) = started_state(&catalog);
    let weights = zero_weights(&catalog);
    let encoder = decoder(&catalog);
    let model = model_config();
    let history = History::new();
    let ctx = context(&weights, &model, &encoder, &engine, &history);
    let cfg = SearchConfig {
        mode: SearchMode::Rerank { top_k: 64 },
        end_turn_penalty: 1.0,
    };
    let chosen = choose(&ctx, &state, 0, &[], &cfg).expect("应有动作");
    assert!(
        !matches!(chosen, Intent::EndRecruit),
        "结束回合要扣罚项，不应在还有其它候选时被选中"
    );
}

#[test]
fn puct_with_one_simulation_matches_rerank_top_one() {
    let catalog = catalog();
    let (engine, state) = started_state(&catalog);
    let weights = pseudo_weights(&catalog);
    let encoder = decoder(&catalog);
    let model = model_config();
    let history = History::new();
    let ctx = context(&weights, &model, &encoder, &engine, &history);
    let rerank = choose(
        &ctx,
        &state,
        0,
        &[],
        &SearchConfig {
            mode: SearchMode::Rerank { top_k: 1 },
            end_turn_penalty: 0.0,
        },
    )
    .expect("Rerank 应有动作");
    let puct = choose(
        &ctx,
        &state,
        0,
        &[],
        &SearchConfig {
            mode: SearchMode::Puct { simulations: 1 },
            end_turn_penalty: 0.0,
        },
    )
    .expect("Puct 应有动作");
    assert_eq!(rerank, puct, "一次模拟应退化为 top-1 重排");
}

#[test]
fn puct_is_deterministic() {
    let catalog = catalog();
    let (engine, state) = started_state(&catalog);
    let weights = pseudo_weights(&catalog);
    let encoder = decoder(&catalog);
    let model = model_config();
    let history = History::new();
    let ctx = context(&weights, &model, &encoder, &engine, &history);
    let cfg = SearchConfig {
        mode: SearchMode::Puct { simulations: 16 },
        end_turn_penalty: 0.0,
    };
    let first = choose(&ctx, &state, 0, &[], &cfg);
    let second = choose(&ctx, &state, 0, &[], &cfg);
    assert_eq!(first, second, "同一预算下必须给出同一意图");
}

#[test]
fn puct_with_zero_simulations_matches_argmax() {
    let catalog = catalog();
    let (engine, state) = started_state(&catalog);
    let weights = pseudo_weights(&catalog);
    let encoder = decoder(&catalog);
    let model = model_config();
    let history = History::new();
    let ctx = context(&weights, &model, &encoder, &engine, &history);
    let greedy = choose(
        &ctx,
        &state,
        0,
        &[],
        &SearchConfig {
            mode: SearchMode::Off,
            end_turn_penalty: 0.0,
        },
    )
    .expect("Off 应有动作");
    let empty = choose(
        &ctx,
        &state,
        0,
        &[],
        &SearchConfig {
            mode: SearchMode::Puct { simulations: 0 },
            end_turn_penalty: 0.0,
        },
    )
    .expect("Puct 应有动作");
    assert_eq!(greedy, empty, "零预算应退化为贪心");
}

/// 展开预算覆盖全部候选时，PUCT 与全量重排必须给出同一意图。
#[test]
fn puct_covering_all_candidates_matches_full_rerank() {
    let catalog = catalog();
    let (engine, state) = started_state(&catalog);
    let weights = pseudo_weights(&catalog);
    let encoder = decoder(&catalog);
    let model = model_config();
    let history = History::new();
    let ctx = context(&weights, &model, &encoder, &engine, &history);
    let full = choose(
        &ctx,
        &state,
        0,
        &[],
        &SearchConfig {
            mode: SearchMode::Rerank { top_k: usize::MAX },
            end_turn_penalty: 0.0,
        },
    )
    .expect("Rerank 应有动作");
    let puct = choose(
        &ctx,
        &state,
        0,
        &[],
        &SearchConfig {
            mode: SearchMode::Puct {
                simulations: usize::MAX,
            },
            end_turn_penalty: 0.0,
        },
    )
    .expect("Puct 应有动作");
    assert_eq!(full, puct, "全量展开时两种模式必须一致");
}

/// 搜索模式必须仍给出引擎可接受的意图。
#[test]
fn neural_policy_with_search_returns_legal_intent() {
    let catalog = catalog();
    let (engine, state) = started_state(&catalog);
    let policy = NeuralPolicy::from_weights(pseudo_weights(&catalog), &catalog)
        .expect("策略")
        .with_search(SearchConfig {
            mode: SearchMode::Rerank { top_k: 8 },
            end_turn_penalty: 0.0,
        });
    let intent = policy.plan(&state, 0, &engine, &[]).expect("应有动作");
    let mut next = state.clone();
    engine.apply(&mut next, 0, intent).expect("引擎接受");
}

/// `Off` 与未配置搜索的策略逐位一致。
#[test]
fn neural_policy_off_mode_matches_baseline() {
    let catalog = catalog();
    let (engine, state) = started_state(&catalog);
    let weights = pseudo_weights(&catalog);
    let baseline = NeuralPolicy::from_weights(weights.clone(), &catalog).expect("策略");
    let off = NeuralPolicy::from_weights(weights, &catalog)
        .expect("策略")
        .with_search(SearchConfig {
            mode: SearchMode::Off,
            end_turn_penalty: 0.0,
        });
    assert_eq!(
        baseline.plan(&state, 0, &engine, &[]),
        off.plan(&state, 0, &engine, &[]),
        "Off 必须与旧贪心一致"
    );
}

/// 默认解码配置：重排只比较最前两个候选（更宽的 top-k 实测会崩）。
#[test]
fn search_config_defaults_to_top_two_rerank() {
    let cfg = SearchConfig::default();
    assert_eq!(cfg.mode, SearchMode::Rerank { top_k: 2 });
    assert_eq!(cfg.end_turn_penalty, 0.0);
}
