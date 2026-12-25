//! 纯 Rust 神经策略：编码观测 → 对合法动作逐个打分 → 取 argmax。
//!
//! 不依赖任何 ML 运行时：训练产物是扁平 `f32` 权重，推理走 [`ai_model::forward`]。
//! 任何推理失败或候选为空都返回 `None`，由调用方回退启发式策略。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use ai_core::rearrange::RearrangeGuard;
use ai_core::{Action, ActionFeatures, CardFacts, CardIndex, Encoder, History};
use ai_model::{ModelConfig, ModelError, WEIGHTS_FILE, Weights, forward};
use rule_engine::data::Catalog;
use rule_engine::engine::Engine;
use rule_engine::intent::Intent;
use rule_engine::state::{GameState, PendingChoice, Phase, Seat};
use rule_engine::view::view;

use crate::search::{SearchConfig, SearchContext, SearchMode, choose as search_choose};
use crate::{DecisionContext, Policy};

/// 神经策略的加载与结构错误。
#[derive(Debug)]
pub enum PolicyError {
    Model(ModelError),
    /// 权重里的嵌入表条目数或清单指纹与当前卡表不符。
    Catalog(String),
    /// 训练产物清单读不出来。
    Manifest(String),
}

impl std::fmt::Display for PolicyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Model(error) => write!(f, "权重失败：{error}"),
            Self::Catalog(message) => write!(f, "卡表不符：{message}"),
            Self::Manifest(message) => write!(f, "清单失败：{message}"),
        }
    }
}

impl std::error::Error for PolicyError {}

impl From<ModelError> for PolicyError {
    fn from(error: ModelError) -> Self {
        Self::Model(error)
    }
}

/// 进程级共享缓存：键为（权重目录，卡表指纹）。
type SharedCache = Mutex<HashMap<(PathBuf, String, String), Arc<NeuralPolicy>>>;

/// 由训练产物驱动的策略。
pub struct NeuralPolicy {
    weights: Weights,
    model: ModelConfig,
    encoder: Encoder,
    /// 解码配置；默认 `Off`，与未接入搜索时的贪心路径一致。
    search: SearchConfig,
}

impl NeuralPolicy {
    /// 用内存中的权重构造；嵌入表条目数必须与卡表一致。
    pub fn from_weights(weights: Weights, catalog: &Catalog) -> Result<Self, PolicyError> {
        let model = ModelConfig::from_weights(&weights)?;
        let index = CardIndex::build(catalog);
        if weights.card_count != index.card_count()
            || weights.hero_count != index.hero_count()
            || weights.skill_count != index.skill_count()
        {
            return Err(PolicyError::Catalog(format!(
                "权重条目 {} / {} / {}，卡表 {} / {} / {}",
                weights.card_count,
                weights.hero_count,
                weights.skill_count,
                index.card_count(),
                index.hero_count(),
                index.skill_count()
            )));
        }
        Ok(Self {
            weights,
            model,
            encoder: Encoder::new(index, CardFacts::build(catalog)),
            search: SearchConfig {
                mode: SearchMode::Off,
                end_turn_penalty: 0.0,
            },
        })
    }

    /// 从目录下的 `deploy.safetensors` 加载。
    ///
    /// 同时校验同目录 `manifest.json` 的 `catalog_hash`：权重是旧卡表训出来的
    /// 时候直接拒绝，避免把嵌入查错。清单缺失或没有该字段时跳过校验（旧产物）。
    pub fn load(dir: &Path, catalog: &Catalog) -> Result<Self, PolicyError> {
        verify_catalog_hash(dir, catalog)?;
        let weights = Weights::load(&dir.join(WEIGHTS_FILE))?;
        Self::from_weights(weights, catalog)
    }

    /// 进程级共享加载：同一（目录，卡表指纹）只读一次权重，之后复用同一实例。
    ///
    /// 缓存不失效：换了权重文件需要重启进程才会重读。进程内的所有对局共用
    /// 一份只读策略，避免每个 `GameTask` 各加载一次。
    pub fn load_shared(dir: &Path, catalog: &Catalog) -> Result<Arc<Self>, PolicyError> {
        Self::load_shared_with_search(
            dir,
            catalog,
            SearchConfig {
                mode: SearchMode::Off,
                end_turn_penalty: 0.0,
            },
        )
    }

    /// 同 [`load_shared`]，但按给定的解码配置构造并缓存。
    ///
    /// 缓存键包含解码配置：同一份权重可以同时有贪心与搜索两种实例，
    /// 互不复用，避免一个房间的配置影响另一个房间。
    pub fn load_shared_with_search(
        dir: &Path,
        catalog: &Catalog,
        search: SearchConfig,
    ) -> Result<Arc<Self>, PolicyError> {
        static CACHE: OnceLock<SharedCache> = OnceLock::new();
        let key = (
            dir.to_path_buf(),
            ai_core::catalog_hash(catalog),
            format!("{search:?}"),
        );
        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        let mut guard = cache.lock().expect("神经策略缓存锁");
        if let Some(policy) = guard.get(&key) {
            return Ok(policy.clone());
        }
        let policy = Arc::new(Self::load(dir, catalog)?.with_search(search));
        guard.insert(key, policy.clone());
        Ok(policy)
    }
}

/// 共享实例也能直接当策略用（`GameTask` 持有 `Box<dyn Policy>`）。
impl Policy for Arc<NeuralPolicy> {
    fn plan(
        &self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        blocked: &[Intent],
    ) -> Option<Intent> {
        Policy::plan(self.as_ref(), state, seat, engine, blocked)
    }

    fn plan_with_context(
        &self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        blocked: &[Intent],
        context: &DecisionContext<'_>,
    ) -> Option<Intent> {
        Policy::plan_with_context(self.as_ref(), state, seat, engine, blocked, context)
    }

    fn pick_hero(
        &self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        candidates: &[String],
    ) -> Option<String> {
        Policy::pick_hero(self.as_ref(), state, seat, engine, candidates)
    }
}

impl NeuralPolicy {
    /// 换一套解码配置；`Off` 保持贪心，其余走 [`crate::search`]。
    pub fn with_search(mut self, search: SearchConfig) -> Self {
        self.search = search;
        self
    }

    /// 当前解码配置。
    pub fn search(&self) -> SearchConfig {
        self.search
    }

    /// 用给定的单局上下文推理；`plan` 用空历史调用它。
    fn plan_inner(
        &self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        blocked: &[Intent],
        history: &History,
        rearrange: Option<&RearrangeGuard>,
    ) -> Option<Intent> {
        if state.phase != Phase::Recruit {
            return None;
        }
        if self.search.mode != SearchMode::Off {
            let context = SearchContext {
                weights: &self.weights,
                model: &self.model,
                encoder: &self.encoder,
                engine,
                history,
                rearrange,
            };
            return search_choose(&context, state, seat, blocked, &self.search);
        }
        let seat_view = view(engine, state, seat)?;
        let obs = self.encoder.encode(&seat_view, history);
        let (intents, features) =
            crate::candidates::collect(engine, state, seat, blocked, &self.encoder, rearrange);
        if features.is_empty() {
            // 有待选时引擎拒绝 `EndRecruit`（也拒绝与待选类型不匹配的选择）：这里
            // 猜任何一个意图都会被拒，交给上层按超时放弃。
            let pending_open = state.pending.iter().any(|choice| seat_of(choice) == seat);
            if pending_open {
                return None;
            }
            return (!blocked.contains(&Intent::EndRecruit)).then_some(Intent::EndRecruit);
        }
        let (logits, _) = forward(&self.weights, &self.model, &obs, &features).ok()?;
        intents.get(argmax(&logits)).cloned()
    }
}

/// 清单里记录训练时的卡表指纹；与当前卡表不一致即拒绝加载。
fn verify_catalog_hash(dir: &Path, catalog: &Catalog) -> Result<(), PolicyError> {
    let Ok(bytes) = std::fs::read(dir.join("manifest.json")) else {
        return Ok(());
    };
    let manifest: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|error| PolicyError::Manifest(format!("manifest.json 解析失败：{error}")))?;
    let Some(expected) = manifest
        .get("catalog_hash")
        .and_then(|value| value.as_str())
    else {
        return Ok(());
    };
    let actual = ai_core::catalog_hash(catalog);
    if expected != actual {
        return Err(PolicyError::Catalog(format!(
            "清单 catalog_hash {expected} 与当前卡表 {actual} 不符"
        )));
    }
    Ok(())
}

impl Policy for NeuralPolicy {
    fn plan(
        &self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        blocked: &[Intent],
    ) -> Option<Intent> {
        self.plan_inner(state, seat, engine, blocked, &History::new(), None)
    }

    fn plan_with_context(
        &self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        blocked: &[Intent],
        context: &DecisionContext<'_>,
    ) -> Option<Intent> {
        self.plan_inner(
            state,
            seat,
            engine,
            blocked,
            context.history,
            context.rearrange,
        )
    }

    /// 选英雄走独立头（设计 D2）：整批 `PickHero` 由 `forward` 分派到 `hero_head.*`。
    /// 搜索解码不处理选英雄阶段，这里固定用贪心，与离线评测的回退一致。
    fn pick_hero(
        &self,
        state: &GameState,
        seat: Seat,
        engine: &Engine,
        candidates: &[String],
    ) -> Option<String> {
        if candidates.is_empty() {
            return None;
        }
        let seat_view = view(engine, state, seat)?;
        let obs = self.encoder.encode(&seat_view, &History::new());
        let features: Vec<ActionFeatures> = candidates
            .iter()
            .map(|hero| {
                ActionFeatures::from_action(
                    &Action::PickHero { hero: hero.clone() },
                    state,
                    seat,
                    self.encoder.index(),
                    engine,
                    self.encoder.facts(),
                )
            })
            .collect();
        let (logits, _) = forward(&self.weights, &self.model, &obs, &features).ok()?;
        if logits.len() != candidates.len() {
            return None;
        }
        candidates.get(argmax(&logits)).cloned()
    }
}

/// 待选所属座位。
fn seat_of(choice: &PendingChoice) -> Seat {
    match choice {
        PendingChoice::Discover { seat, .. }
        | PendingChoice::Evolve { seat, .. }
        | PendingChoice::Target { seat, .. }
        | PendingChoice::PairTarget { seat, .. } => *seat,
    }
}

fn argmax(logits: &[f32]) -> usize {
    let mut best = 0usize;
    for (index, value) in logits.iter().enumerate() {
        if *value > logits[best] {
            best = index;
        }
    }
    best
}
