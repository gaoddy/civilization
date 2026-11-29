//! 八人对局环境：按座位升序发放决策，阶段推进沿用 `sim` 的顺序。
//!
//! 与 `sim` 的整局驱动不同，这里每个决策单独返回，调用方拿到观测、动作列表与
//! 终局奖励；训练不关心日志、事件哈希与统计。

use std::collections::{BTreeMap, BTreeSet};

use ai_core::{Action, ActionFeatures, CardFacts, CardIndex, Encoder, History, Observation};
use rule_engine::data::Catalog;
use rule_engine::engine::Engine;
use rule_engine::error::EngineError;
use rule_engine::hash::state_hash;
use rule_engine::intent::{Intent, Reject};
use rule_engine::legal::legal_actions;
use rule_engine::playstyles;
use rule_engine::rng::seed_from_u64;
use rule_engine::state::{GameState, PendingChoice, Phase, Seat};
use rule_engine::view::{placement_of, view};

use crate::ablation::{zero_candidate_value, zero_extended};
use crate::candidates::{CandidateFilter, KeepAll};

/// 固定 8 人对局。
pub const PLAYER_COUNT: usize = 8;

/// 名次奖励：第 1 名 1.0，第 8 名 0.0，线性递减。
///
/// 环境自身的 `Step::terminal_reward` 与八人完整对局补记的终局 transition 都从这里取，
/// 两条路径用同一公式，名次目标才不会因出口不同而缩放不一致。
pub fn placement_reward(place: u8) -> f32 {
    (PLAYER_COUNT as f32 - f32::from(place)) / (PLAYER_COUNT as f32 - 1.0)
}

/// 教师驱动用的意图执行结果：区分「已执行」与「引擎拒绝」。
///
/// 拒绝不改变状态；调用方（教师演示）可像 `sim::run_turn` 一样把该意图加入
/// `blocked` 后重规划。推进失败仍用 [`EngineError`]，与拒绝分开。
#[derive(Debug, Clone, PartialEq)]
pub enum IntentOutcome {
    Applied(Step),
    Rejected(Reject),
}

/// 一次 `step` 的结果。
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// 对局是否结束。
    pub done: bool,
    /// 终局奖励，按座位索引；未结束时全 0。
    pub terminal_reward: [f32; PLAYER_COUNT],
}

impl Step {
    fn empty() -> Self {
        Self {
            done: false,
            terminal_reward: [0.0; PLAYER_COUNT],
        }
    }
}

/// 八人对局环境。
///
/// 支持两种开局：直接给定英雄（[`Env::reset`]），或先走选英雄步骤
/// （[`Env::reset_with_candidates`]，`PickHero` 是每个座位的第一个决策）。
pub struct Env {
    engine: Engine,
    state: GameState,
    /// 按观察者座位分开的对手棋盘历史：槽位是对手座位，不共用。
    histories: [History; PLAYER_COUNT],
    encoder: Encoder,
    candidates: BTreeMap<Seat, Vec<String>>,
    started: bool,
    /// 是否置零 R1–R6 扩展观测特征（消融实验）。
    ablate: bool,
}

impl Env {
    pub fn new(catalog: &Catalog) -> Self {
        let engine = Engine::from_catalog(catalog.clone());
        let state = engine.initial_state([0; 32], playstyles::draw(0));
        let encoder = Encoder::new(CardIndex::build(catalog), CardFacts::build(catalog));
        Self {
            engine,
            state,
            histories: std::array::from_fn(|_| History::new()),
            encoder,
            candidates: BTreeMap::new(),
            started: true,
            ablate: false,
        }
    }

    /// 设置是否置零扩展观测/候选特征；默认关闭。
    pub fn set_ablation(&mut self, enabled: bool) {
        self.ablate = enabled;
    }

    /// 当前消融开关。
    pub fn ablation(&self) -> bool {
        self.ablate
    }

    /// 以候选英雄重置：先逐个座位选英雄，全部选完后才发英雄并进入第 1 回合。
    pub fn reset_with_candidates(
        &mut self,
        seed: u64,
        candidates: &BTreeMap<Seat, Vec<String>>,
    ) -> Result<(), EngineError> {
        let playstyles = playstyles::draw(seed);
        self.state = self.engine.initial_state(seed_from_u64(seed), playstyles);
        self.histories = std::array::from_fn(|_| History::new());
        self.candidates = candidates.clone();
        self.started = false;
        Ok(())
    }

    /// 本局已选定的英雄；未开始时为对应座位的候选列表。
    pub fn candidates(&self) -> &BTreeMap<Seat, Vec<String>> {
        &self.candidates
    }

    pub fn started(&self) -> bool {
        self.started
    }

    /// 用给定种子与座位英雄重置对局，并进入第 1 回合招募。
    pub fn reset(&mut self, seed: u64, heroes: &BTreeMap<Seat, String>) -> Result<(), EngineError> {
        let playstyles = playstyles::draw(seed);
        self.state = self.engine.initial_state(seed_from_u64(seed), playstyles);
        self.histories = std::array::from_fn(|_| History::new());
        self.candidates = BTreeMap::new();
        self.engine.start_game(&mut self.state, heroes)?;
        self.started = true;
        Ok(())
    }

    /// 下一个需要决策的座位；全部结束或对局结束时为 `None`。
    pub fn current_seat(&self) -> Option<Seat> {
        if !self.started {
            return (0..PLAYER_COUNT as Seat)
                .find(|seat| self.state.players[usize::from(*seat)].hero.is_none());
        }
        if self.state.phase != Phase::Recruit {
            return None;
        }
        (0..PLAYER_COUNT as Seat).find(|&seat| {
            let player = &self.state.players[usize::from(seat)];
            !player.eliminated && !player.recruit_done
        })
    }

    /// 指定座位当前的合法动作及其特征，顺序与 [`Env::legal`] 一致。
    pub fn action_candidates(&self, seat: Seat) -> Vec<(Action, ActionFeatures)> {
        self.action_candidates_filtered(seat, &KeepAll)
    }

    /// 过滤后的候选：过滤发生在 `legal_actions` 之后、特征构造之前。
    ///
    /// 动作枚举仍由 [`Env::legal`] 唯一提供；过滤器只做保留或丢弃。
    pub fn action_candidates_filtered(
        &self,
        seat: Seat,
        filter: &dyn CandidateFilter,
    ) -> Vec<(Action, ActionFeatures)> {
        self.legal(seat)
            .into_iter()
            .filter(|action| filter.keep(&self.state, seat, action))
            .map(|action| {
                let mut features = ActionFeatures::from_action(
                    &action,
                    &self.state,
                    seat,
                    self.encoder.index(),
                    &self.engine,
                    self.encoder.facts(),
                );
                if self.ablate {
                    zero_candidate_value(&mut features);
                }
                (action, features)
            })
            .collect()
    }

    /// 指定座位当前全部合法动作：前段与 `legal_actions` 同序，末尾追加
    /// `legal_actions` 省略、但引擎确实接受的「效果落空」出牌。
    pub fn legal(&self, seat: Seat) -> Vec<Action> {
        if !self.started {
            return self
                .candidates
                .get(&seat)
                .map(|heroes| {
                    heroes
                        .iter()
                        .map(|hero| Action::PickHero { hero: hero.clone() })
                        .collect()
                })
                .unwrap_or_default();
        }
        let mut actions: Vec<Action> = legal_actions(&self.engine, &self.state, seat)
            .iter()
            .filter_map(Action::from_intent)
            .collect();
        self.append_fizzling_effect_plays(seat, &mut actions);
        actions
    }

    /// 补上 `legal_actions` 漏掉、但引擎确实接受的「效果落空」出牌。
    ///
    /// 声明需目标的效果牌在当前没有合法目标时，`legal_actions` 视为不可打出；
    /// 规则却允许提交且效果落空（core-rules §4.4/§4.5）。教师演示沿用
    /// `bot_ai`，会发出这种不带目标的出牌意图；候选缺了它，`chosen` 下标就找不到。
    ///
    /// 只对「本次枚举里完全没有该手牌出牌动作」的效果牌，用克隆状态试跑
    /// `engine.apply`：被引擎拒绝的一律不加，保证候选 ⊆ 引擎可接受。
    fn append_fizzling_effect_plays(&self, seat: Seat, actions: &mut Vec<Action>) {
        let Some(player) = self.state.players.get(usize::from(seat)) else {
            return;
        };
        if self.state.phase != Phase::Recruit || player.eliminated || player.recruit_done {
            return;
        }
        // 与 `legal_actions` 同口径：有待选时只返回待选相关动作。发现/进化待选
        // 期间引擎仍接受出牌，但不属于该决策的动作空间。
        let pending = self.state.pending.iter().any(|pending| match pending {
            PendingChoice::Discover {
                seat: pending_seat, ..
            }
            | PendingChoice::Evolve {
                seat: pending_seat, ..
            }
            | PendingChoice::Target {
                seat: pending_seat, ..
            } => *pending_seat == seat,
        });
        if pending {
            return;
        }
        let enumerated: BTreeSet<u8> = actions
            .iter()
            .filter_map(|action| match action {
                Action::PlayCard { hand, .. } => Some(*hand),
                _ => None,
            })
            .collect();
        for (index, hand_card) in player.hand.iter().enumerate() {
            // 随从牌的出牌在棋盘有空位时已由 `legal_actions` 枚举，棋盘满时引擎
            // 也会拒绝；只有效果牌存在「引擎接受但枚举省略」的口径差。
            if hand_card.minion().is_some() {
                continue;
            }
            let Ok(hand) = u8::try_from(index) else {
                continue;
            };
            if enumerated.contains(&hand) {
                continue;
            }
            let intent = Intent::PlayCard {
                hand_index: hand,
                position: None,
                target: None,
            };
            let mut probe = self.state.clone();
            if self.engine.apply(&mut probe, seat, intent).is_ok() {
                actions.push(Action::PlayCard {
                    hand,
                    position: None,
                    target: None,
                });
            }
        }
    }

    /// 未消融的完整观测；`RuleShaping` 等需要未消融特征的奖励路径使用。
    ///
    /// 消融不改变基础名次奖励；网络输入、`LearnedShaping` 与单座位构筑价值奖励读消融观测。
    pub fn observe_unablated(&self, seat: Seat) -> Observation {
        let seat_view = view(&self.engine, &self.state, seat).expect("观测座位应存在");
        self.encoder
            .encode(&seat_view, &self.histories[usize::from(seat)])
    }

    pub fn observe(&self, seat: Seat) -> Observation {
        let mut obs = self.observe_unablated(seat);
        if self.ablate {
            zero_extended(&mut obs);
        }
        obs
    }

    /// 该座位亲眼见过的对手棋盘；槽位是对手座位。
    pub fn history(&self, seat: Seat) -> &History {
        &self.histories[usize::from(seat)]
    }

    pub fn placement(&self, seat: Seat) -> Option<u8> {
        placement_of(&self.state, seat)
    }

    pub fn turn(&self) -> u8 {
        self.state.turn
    }

    pub fn phase(&self) -> Phase {
        self.state.phase
    }

    /// 只读对局状态，供启发式锚点直接下棋（评测用）。
    pub fn state(&self) -> &GameState {
        &self.state
    }

    /// 只读引擎，供启发式锚点读取卡表与规则。
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    pub fn state_hash(&self) -> u64 {
        state_hash(&self.state)
    }

    /// 为当前座位执行一个动作；全员结束招募时自动推进到下一回合。
    pub fn step(&mut self, action: Action) -> Result<Step, EngineError> {
        let seat = self
            .current_seat()
            .ok_or_else(|| EngineError("当前没有待决策座位".to_string()))?;
        if !self.started {
            return self.pick_hero(seat, action);
        }
        let intent = action
            .to_intent()
            .ok_or_else(|| EngineError("该动作在招募阶段没有对应意图".to_string()))?;
        self.engine
            .apply(&mut self.state, seat, intent)
            .map_err(|reject| {
                EngineError(format!(
                    "座位 {seat} 的动作被拒绝: {} {}",
                    reject.code.as_str(),
                    reject.message
                ))
            })?;
        self.advance_if_complete()?;
        Ok(self.result())
    }

    /// 以意图执行一步，并把引擎拒绝原样返回给调用方。
    ///
    /// 只用于已开局的招募阶段：教师演示需要与 `sim::run_turn` 相同的
    /// 「先 apply、被规划拒绝后才 blocked」顺序，而不是先查 `legal_actions`。
    pub fn apply_intent(
        &mut self,
        seat: Seat,
        intent: Intent,
    ) -> Result<IntentOutcome, EngineError> {
        if !self.started {
            return Err(EngineError("对局尚未开局，不能执行招募意图".to_string()));
        }
        match self.engine.apply(&mut self.state, seat, intent) {
            Ok(_) => {
                self.advance_if_complete()?;
                Ok(IntentOutcome::Applied(self.result()))
            }
            Err(reject) => Ok(IntentOutcome::Rejected(reject)),
        }
    }

    /// 与 `sim` 的超时路径同义：本座位未消费的待选视为放弃。
    ///
    /// `sim::run_turn` 在教师返回 `EndRecruit` 且仍有待选时直接跳出该座位，
    /// 由回合末 `finish_recruit` 统一清空待选。这里标记本座位结束，等全员
    /// 结束后由 [`Env::advance_if_complete`] 走同一个 `finish_recruit`。
    pub fn timeout_seat(&mut self, seat: Seat) -> Result<Step, EngineError> {
        let player = self
            .state
            .players
            .get_mut(usize::from(seat))
            .ok_or_else(|| EngineError(format!("座位 {seat} 不存在")))?;
        player.recruit_done = true;
        self.advance_if_complete()?;
        Ok(self.result())
    }

    /// 开局选英雄：只接受候选内的 `PickHero`；全员选完后开局。
    fn pick_hero(&mut self, seat: Seat, action: Action) -> Result<Step, EngineError> {
        let Action::PickHero { hero } = action else {
            return Err(EngineError(format!(
                "座位 {seat} 处于选英雄阶段，只接受 PickHero"
            )));
        };
        let allowed = self.candidates.get(&seat).cloned().unwrap_or_default();
        if !allowed.contains(&hero) {
            return Err(EngineError(format!("座位 {seat} 的英雄 {hero} 不在候选内")));
        }
        self.state.players[usize::from(seat)].hero = Some(hero);
        let heroes: BTreeMap<Seat, String> = self
            .state
            .players
            .iter()
            .filter_map(|player| player.hero.clone().map(|hero| (player.seat, hero)))
            .collect();
        if heroes.len() == PLAYER_COUNT {
            self.engine.start_game(&mut self.state, &heroes)?;
            self.started = true;
        }
        Ok(Step::empty())
    }

    fn recruit_complete(&self) -> bool {
        self.state
            .players
            .iter()
            .all(|player| player.eliminated || player.recruit_done)
    }

    fn advance_if_complete(&mut self) -> Result<(), EngineError> {
        // 最后一名玩家 `EndRecruit` 时引擎已把阶段推进到 `Combat`，
        // 所以这里既要看阶段，也要看招募是否真的结束。
        let ready = match self.state.phase {
            Phase::Combat => true,
            Phase::Recruit => self.recruit_complete(),
            _ => false,
        };
        if !ready {
            return Ok(());
        }
        self.engine.finish_recruit(&mut self.state)?;
        self.record_history();
        self.engine.resolve_combat_with(&mut self.state, false)?;
        self.engine.resolve_settle(&mut self.state)?;
        if self.state.phase != Phase::GameOver {
            self.engine.start_turn(&mut self.state)?;
        }
        Ok(())
    }

    /// 记录每个真实对战座位看到的对手棋盘；幽灵战没有可记录的实体棋盘。
    ///
    /// `History` 按观察者分份、槽位是对手座位：`a` 看到 `b` 的棋盘，就写进
    /// `histories[a]` 的 `b` 槽位；反过来同样。8 个座位共用一份会让没交手的座位
    /// 也看到别人的战果。
    fn record_history(&mut self) {
        let pairings = self.state.pairings.clone();
        for pairing in pairings {
            if pairing.is_ghost() {
                continue;
            }
            let board_a = self.board_cards(pairing.a);
            let board_b = self.board_cards(pairing.b);
            self.histories[usize::from(pairing.a)].record(pairing.b, &board_b);
            self.histories[usize::from(pairing.b)].record(pairing.a, &board_a);
        }
    }

    fn board_cards(&self, seat: Seat) -> Vec<i32> {
        self.state.players[usize::from(seat)]
            .board
            .iter()
            .map(|minion| self.encoder.index().card(&minion.card_id))
            .collect()
    }

    fn result(&self) -> Step {
        if self.state.phase != Phase::GameOver {
            return Step::empty();
        }
        let mut terminal_reward = [0.0; PLAYER_COUNT];
        for seat in 0..PLAYER_COUNT as Seat {
            if let Some(place) = self.placement(seat) {
                terminal_reward[usize::from(seat)] = placement_reward(place);
            }
        }
        Step {
            done: true,
            terminal_reward,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rule_engine::state::{HandCard, MinionInstance, Pairing, PendingChoice};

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

    fn heroes(catalog: &Catalog) -> BTreeMap<Seat, String> {
        catalog
            .heroes
            .values()
            .take(PLAYER_COUNT)
            .enumerate()
            .map(|(seat, hero)| (seat as Seat, hero.id.clone()))
            .collect()
    }

    /// History 按观察者分份、槽位是对手座位：`a` 看到 `b` 的棋盘写进
    /// `histories[a]` 的 `b` 槽位；没交手的座位不受影响。
    #[test]
    fn history_is_recorded_per_observer() {
        let catalog = catalog();
        let mut env = Env::new(&catalog);
        env.reset(7, &heroes(&catalog)).expect("重置");
        for player in &mut env.state.players {
            player.board.clear();
            player.eliminated = false;
        }
        env.state.players[0].board = vec![MinionInstance::new(&catalog, 1, "bruce-lee", false)];
        env.state.players[1].board = vec![MinionInstance::new(&catalog, 2, "baiyi", false)];
        env.state.pairings = vec![Pairing {
            a: 0,
            b: 1,
            ghost: None,
        }];

        env.record_history();

        let index = env.encoder.index();
        assert_eq!(
            env.histories[0].board(1)[0],
            index.card("baiyi"),
            "座位 0 应看到对手 1 的棋盘"
        );
        assert_eq!(
            env.histories[1].board(0)[0],
            index.card("bruce-lee"),
            "座位 1 应看到对手 0 的棋盘"
        );
        assert!(
            env.histories[0].board(0).iter().all(|card| *card == -1),
            "自己的槽位不应记录"
        );
        assert!(
            env.histories[2].board(1).iter().all(|card| *card == -1),
            "未参战座位不应看到别人的战斗"
        );
    }

    /// 声明需目标、运行期没有合法目标的效果牌：引擎接受不带目标的出牌并让效果
    /// 落空（core-rules §4.4/§4.5），候选里必须包含这个动作，否则教师演示拿不到
    /// `chosen` 下标。
    #[test]
    fn legal_includes_fizzling_effect_card_without_target() {
        let catalog = catalog();
        let mut env = Env::new(&catalog);
        env.reset(7, &heroes(&catalog)).expect("重置");
        let seat = 0;
        // friendly single 的候选来自本人棋盘、手牌与商店；全部清空，只留一张需目标
        // 的效果牌「潜伏期」（选择器要求友方病毒随从）。
        for player in &mut env.state.players {
            player.board.clear();
            player.shop.clear();
            player.hand.clear();
        }
        env.state.pending.clear();
        env.state.players[0]
            .hand
            .push(HandCard::effect(9001, "qianfuqi"));

        let plain = Action::PlayCard {
            hand: 0,
            position: None,
            target: None,
        };
        assert!(
            env.legal(seat).contains(&plain),
            "候选应包含引擎接受的落空出牌：{:?}",
            env.legal(seat)
        );
        // 断言候选 ⊆ 引擎可接受：该动作在未被修改的状态上确实被引擎接受。
        let mut probe = env.state.clone();
        env.engine()
            .apply(&mut probe, seat, plain.to_intent().expect("意图"))
            .expect("引擎应接受落空出牌");
    }

    /// 超时结束座位：未消费待选在回合末统一放弃，整轮仍能推进。
    #[test]
    fn timeout_seat_abandons_pending_and_finishes_recruit() {
        let catalog = catalog();
        let mut env = Env::new(&catalog);
        env.reset(3, &heroes(&catalog)).expect("重置");
        env.state.pending.push_back(PendingChoice::Discover {
            seat: 0,
            candidates: vec!["bruce-lee".to_string()],
            source: 0,
        });

        let mut last = env.timeout_seat(0).expect("座位 0 超时结束");
        assert!(!last.done);
        assert!(env.state.players[0].recruit_done);
        for seat in 1..PLAYER_COUNT as Seat {
            match env
                .apply_intent(seat, Intent::EndRecruit)
                .expect("结束招募")
            {
                IntentOutcome::Applied(step) => last = step,
                IntentOutcome::Rejected(reject) => panic!("EndRecruit 被拒绝：{reject:?}"),
            }
        }
        assert!(!last.done);
        assert!(env.state.pending.is_empty(), "回合末应放弃全部待选");
        assert!(env.current_seat().is_some(), "应进入下一回合招募");
    }
}
