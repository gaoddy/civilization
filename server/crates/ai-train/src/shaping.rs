//! 势函数 Φ 的可切换实现。
//!
//! 八人完整对局训练用 `γΦ(s') − Φ(s)` 塑形奖励。学习型取棋盘估值价值头的棋盘强度读数
//! 并压缩到 `[-1, 1]`；规则型取观测棋盘槽卡牌规则价值的均值（同样落在 `[-1, 1]`）；
//! 增强型在棋盘之外加入手牌、可购商店与当前时代的商店等级期望正价值，并扣减闲置金币惩罚。
//!
//! 同一局可以有多个受控座位各用一个势函数：[`ShapingSet`] 按配置列表预建各实现，
//! 受控座位按座位计划里的下标取自己的那一个。
//!
//! 各实现都做尺度归一化：终局名次奖励是 `[0, 1]`，未归一化的 Φ 会让
//! `γΦ(s') − Φ(s)` 的量级压过真实奖励，虽然不改变最优策略，但会放大方差并干扰
//! 熵与探索。缩放是单调变换，仍是合法势函数。

use ai_core::Observation;
use ai_model::{ModelConfig, ModelError, Weights, board_value};
use rule_engine::data::GameConfig;

use crate::build_guide::BuildGuide;

/// 势函数：把观测映射成标量棋盘强度。
///
/// 塑形项由调用方按 `γΦ(s') − Φ(s)` 计算；终局没有后继观测，调用方不取 `Φ(s')`。
/// 实现必须 `Send + Sync`，以便采样线程共享同一份塑形器。
pub trait Shaping: Send + Sync {
    fn potential(&self, obs: &Observation) -> Result<f32, ModelError>;

    /// 是否需要未消融的观测。
    ///
    /// 学习型与网络输入同口径，消融开启时读消融观测；规则型读取
    /// `Slot::value`，而该字段正是消融面，必须始终读未消融观测，否则势恒为 0。
    fn uses_unablated_observation(&self) -> bool {
        false
    }
}

/// 学习型势函数：棋盘估值价值头的棋盘强度读数，经 `tanh` 压到 `[-1, 1]`。
///
/// 价值头是 Bradley-Terry 相对强度，绝对尺度任意；`tanh` 不改变排序，
/// 只把塑形项限制在与终局奖励可比的范围内。
pub struct LearnedShaping<'a> {
    pub weights: &'a Weights,
    pub cfg: &'a ModelConfig,
}

impl Shaping for LearnedShaping<'_> {
    fn potential(&self, obs: &Observation) -> Result<f32, ModelError> {
        Ok(board_value(self.weights, self.cfg, obs)?.tanh())
    }
}

/// 规则型势函数：棋盘槽上卡牌规则价值的均值。
///
/// 口径是 `sum(obs.board[i].value) / 槽位数`。`Slot::value` 来自
/// `ai_core::value::CardFact::value`，按 `clamp(raw / 100, -1, 1)` 归一化到
/// `[-1, 1]`；空槽为 0，所以无需再判 `valid`。除以槽位数后势落在
/// `[-1, 1]`，与终局名次奖励同量级。
pub struct RuleShaping;

impl Shaping for RuleShaping {
    fn potential(&self, obs: &Observation) -> Result<f32, ModelError> {
        let slots = obs.board.len();
        if slots == 0 {
            return Ok(0.0);
        }
        let sum: f32 = obs.board.iter().map(|slot| slot.value).sum();
        Ok(sum / slots as f32)
    }

    fn uses_unablated_observation(&self) -> bool {
        true
    }
}

/// 增强规则型四面势的权重：棋盘 0.50、手牌 0.15、可购商店 0.15、时代商店等级期望 0.10、
/// 闲置金币惩罚 0.10。
///
/// 绝对值之和为 1，各分量都在 `[-1, 1]` 内，因此 Φ 整个落在 `[-1, 1]`。
/// 「时代商店等级期望」取 `shop_weights[era]` 对星级（1..=7）的加权平均再除以 7；
/// 升时代会立即抬高这一项，给「花金币换未来更高星级商店」一个正向势差。
pub const ENHANCED_BOARD_WEIGHT: f32 = 0.50;
pub const ENHANCED_HAND_WEIGHT: f32 = 0.15;
pub const ENHANCED_SHOP_WEIGHT: f32 = 0.15;
pub const ENHANCED_ERA_WEIGHT: f32 = 0.10;
pub const ENHANCED_GOLD_WEIGHT: f32 = 0.10;

/// 增强规则型势函数：棋盘 + 手牌 + 可购商店 + 时代商店等级期望 − 闲置金币。
///
/// 各分量口径：
/// - 棋盘：棋盘槽 `value` 均值（与规则型相同）；
/// - 手牌：手牌槽 `max(value, 0)` 均值，空格为 0；
/// - 商店：`shop_buyable[i] * max(shop[i].value, 0)` 对全部商店槽求均值，
///   不可购买或空槽为 0；
/// - 时代商店等级期望：`shop_weights[era-1]` 按星级 1..=7 加权平均后 `/ 7`，
///   升时代不重抽当前商店也能抬高该项，给出远期商店质量的即时势差；
/// - 闲置金币：`(gold / 10).clamp(0, 1) * (1 - clamp(手牌 + 商店, 0, 1))`。
///
/// 手牌与商店的正价值抬高势，有金币却缺少可用手牌/可购牌时扣势。这样在棋盘已满、
/// 手牌打不出、手里还有金币的局面里，刷新出更好商店会提高势；花掉金币也会减少闲置
/// 惩罚，给「刷新找效果牌」提供正向势差。
pub struct EnhancedShaping {
    era_shop_level: [f32; 7],
}

impl EnhancedShaping {
    /// 按游戏配置的 `shop_weights` 预计算每个时代的商店星级期望（除以最高星级 7）。
    pub fn new(config: &GameConfig) -> Self {
        let mut era_shop_level = [0.0f32; 7];
        for (index, row) in config.shop_weights.iter().enumerate() {
            let total: f32 = row.iter().map(|weight| f32::from(*weight)).sum();
            if total <= 0.0 {
                continue;
            }
            let expected: f32 = row
                .iter()
                .enumerate()
                .map(|(level, weight)| f32::from(*weight) * (level as f32 + 1.0))
                .sum::<f32>()
                / total;
            era_shop_level[index] = (expected / 7.0).clamp(0.0, 1.0);
        }
        Self { era_shop_level }
    }

    /// 当前观测时代对应的商店等级期望读数；未知时代（0）按第一个时代处理。
    fn era_term(&self, era: u8) -> f32 {
        let index = usize::from(era.saturating_sub(1)).min(self.era_shop_level.len() - 1);
        self.era_shop_level[index]
    }
}

impl Shaping for EnhancedShaping {
    fn potential(&self, obs: &Observation) -> Result<f32, ModelError> {
        let board = mean_board(obs);
        let hand = mean_positive(&obs.hand);
        let shop = mean_shop(obs);
        let gold_norm = (f32::from(obs.gold) / 10.0).clamp(0.0, 1.0);
        let options = (hand + shop).clamp(0.0, 1.0);
        let idle_gold = gold_norm * (1.0 - options);
        let era = self.era_term(obs.era);
        Ok(ENHANCED_BOARD_WEIGHT * board
            + ENHANCED_HAND_WEIGHT * hand
            + ENHANCED_SHOP_WEIGHT * shop
            + ENHANCED_ERA_WEIGHT * era
            - ENHANCED_GOLD_WEIGHT * idle_gold)
    }

    fn uses_unablated_observation(&self) -> bool {
        true
    }
}

/// 构筑指引势函数：棋盘与最强组合核心随从的匹配度，落在 `[0, 1]`。
///
/// 直接读观测棋盘槽的卡牌索引与时代；指引为空时由 [`select`] 退化为
/// [`NoShaping`]。与规则型一样读未消融观测，避免消融把卡牌索引变成零。
pub struct GuideShaping<'a> {
    pub guide: &'a BuildGuide,
}

impl Shaping for GuideShaping<'_> {
    fn potential(&self, obs: &Observation) -> Result<f32, ModelError> {
        Ok(self.guide.potential(obs))
    }

    fn uses_unablated_observation(&self) -> bool {
        true
    }
}

fn mean_board(obs: &Observation) -> f32 {
    if obs.board.is_empty() {
        return 0.0;
    }
    obs.board.iter().map(|slot| slot.value).sum::<f32>() / obs.board.len() as f32
}

fn mean_positive(slots: &[ai_core::Slot]) -> f32 {
    if slots.is_empty() {
        return 0.0;
    }
    slots
        .iter()
        .map(|slot| slot.value.clamp(0.0, 1.0))
        .sum::<f32>()
        / slots.len() as f32
}

fn mean_shop(obs: &Observation) -> f32 {
    if obs.shop.is_empty() {
        return 0.0;
    }
    obs.shop
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let buyable = obs
                .shop_buyable
                .get(index)
                .copied()
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            buyable * slot.value.clamp(0.0, 1.0)
        })
        .sum::<f32>()
        / obs.shop.len() as f32
}

/// 不塑形：学习型缺少棋盘估值权重时的占位，势恒为 0。
///
/// 保持迁移前「没有棋盘估值权重就关闭塑形」的数值口径，而不是静默换成规则型。
pub struct NoShaping;

impl Shaping for NoShaping {
    fn potential(&self, _obs: &Observation) -> Result<f32, ModelError> {
        Ok(0.0)
    }
}

/// 塑形实现的选择。
///
/// 默认增强规则型：在棋盘均值之外奖励手牌与可购商店价值、惩罚闲置金币；
/// 覆盖刷新找效果牌与花掉闲置金币的行为。
/// S14 消融里学习型（tanh 价值头读数）20 次更新内崩坏
/// （优势 +0.41，之后掉到 −3），规则型同期 +1.49 且稳定，仅作对照。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShapingKind {
    /// 学习型：棋盘估值价值头，过 `tanh` 压到 [-1, 1]；用于消融对照。
    Learned,
    /// 规则型：棋盘槽卡牌价值均值，仅作对照。
    Rule,
    /// 增强规则型：棋盘 + 手牌 + 可购商店 − 闲置金币，默认口径。
    #[default]
    Enhanced,
    /// 构筑指引型：棋盘与最强组合核心随从的匹配度（按随从等级衡量时代就绪度）。
    Guide,
}

impl ShapingKind {
    /// 解析命令行取值；只接受 `learned` / `rule` / `enhanced` / `guide`。
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "learned" => Some(Self::Learned),
            "rule" => Some(Self::Rule),
            "enhanced" => Some(Self::Enhanced),
            "guide" => Some(Self::Guide),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Learned => "learned",
            Self::Rule => "rule",
            Self::Enhanced => "enhanced",
            Self::Guide => "guide",
        }
    }

    /// 内置默认的按座位势函数列表：每个 `current` 座位各用一个。
    pub const DEFAULT_SEAT_SHAPINGS: [Self; 3] = [Self::Enhanced, Self::Rule, Self::Learned];

    /// 解析逗号分隔的势函数列表；空串与未知取值报错，不静默回落。
    ///
    /// 列表长度决定默认 `current` 座位数，同一势函数可以重复写入以加权。
    pub fn parse_list(value: &str) -> Result<Vec<Self>, String> {
        if value.trim().is_empty() {
            return Err("势函数列表不能为空".to_string());
        }
        value
            .split(',')
            .map(|token| {
                let token = token.trim();
                Self::parse(token).ok_or_else(|| {
                    format!("势函数只支持 learned、rule、enhanced 或 guide：{token}")
                })
            })
            .collect()
    }
}

/// 一局里各受控座位可用的势函数集合：按配置列表预建，按下标取用。
pub struct ShapingSet<'a> {
    shapings: Vec<Box<dyn Shaping + 'a>>,
}

impl ShapingSet<'static> {
    /// 不塑形：测试与计时用，势恒为 0。
    pub fn disabled() -> Self {
        Self {
            shapings: vec![Box::new(NoShaping)],
        }
    }
}

impl<'a> ShapingSet<'a> {
    /// 按势函数列表预建各实现；`weights` 缺失时学习型退化为不塑形。
    pub fn new(
        kinds: &[ShapingKind],
        weights: Option<&'a Weights>,
        cfg: &'a ModelConfig,
        game: &'a GameConfig,
        guide: Option<&'a BuildGuide>,
    ) -> Self {
        Self {
            shapings: kinds
                .iter()
                .map(|kind| select(*kind, weights, cfg, game, guide))
                .collect(),
        }
    }

    /// 集合里的势函数个数，即默认 `current` 座位数。
    pub fn len(&self) -> usize {
        self.shapings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.shapings.is_empty()
    }

    /// 取下标对应的势函数；下标越界时按长度取模，不在采样热路径上 panic。
    pub fn get(&self, index: usize) -> &dyn Shaping {
        &*self.shapings[index % self.shapings.len()]
    }
}

/// 按配置选一个塑形器。
///
/// 学习型没有权重时返回 [`NoShaping`]；规则型不依赖权重；增强型读取
/// `game.shop_weights` 预计算各时代的商店星级期望。
pub fn select<'a>(
    kind: ShapingKind,
    weights: Option<&'a Weights>,
    cfg: &'a ModelConfig,
    game: &'a GameConfig,
    guide: Option<&'a BuildGuide>,
) -> Box<dyn Shaping + 'a> {
    match kind {
        ShapingKind::Learned => match weights {
            Some(weights) => Box::new(LearnedShaping { weights, cfg }),
            None => Box::new(NoShaping),
        },
        ShapingKind::Rule => Box::new(RuleShaping),
        ShapingKind::Enhanced => Box::new(EnhancedShaping::new(game)),
        ShapingKind::Guide => match guide {
            Some(guide) => Box::new(GuideShaping { guide }),
            None => Box::new(NoShaping),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ai_core::{OBS_DIM, Observation, Slot};
    use ai_model::{ModelConfig, Weights};

    fn small_cfg() -> ModelConfig {
        ModelConfig {
            obs_dim: OBS_DIM,
            card_emb: 4,
            hidden: 4,
            layers: 1,
        }
    }

    /// 真实游戏配置（内嵌 `config.json`），用于增强型势函数的时代商店等级期望。
    fn game_config() -> GameConfig {
        serde_json::from_str(include_str!("../../../data/current/config.json"))
            .expect("data/current/config.json 应能解析为 GameConfig")
    }

    /// 期望某时代商店星级期望读数：按 `shop_weights` 加权平均后 `/7`。
    fn era_level(era: u8) -> f32 {
        let weights = game_config().shop_weights[usize::from(era) - 1];
        let total: f32 = weights.iter().map(|weight| f32::from(*weight)).sum();
        let expected: f32 = weights
            .iter()
            .enumerate()
            .map(|(level, weight)| f32::from(*weight) * (level as f32 + 1.0))
            .sum::<f32>()
            / total;
        expected / 7.0
    }

    /// 观测里各棋盘槽 `value` 特征的位置。
    ///
    /// 直接按 `HEADER_FEATURES + ...` 手算会踩到「对手压力特征写在框头内、
    /// 但常量里另算」的既有布局，所以用差异法探测：只改 `value` 再比较编码结果。
    fn board_value_positions() -> Vec<usize> {
        let empty = Observation::default().to_vec();
        let mut probe = Observation::default();
        for slot in probe.board.iter_mut() {
            slot.value = 1.0;
        }
        let strong = probe.to_vec();
        strong
            .iter()
            .zip(&empty)
            .enumerate()
            .filter(|(_, (a, b))| (*a - *b).abs() > f32::EPSILON)
            .map(|(index, _)| index)
            .collect()
    }

    /// 造一个「价值 = 棋盘槽规则价值之和」的价值头。
    ///
    /// 随机初始化的价值头对「强盘」没有稳定偏好，无法用来验证两种实现同向；
    /// 这里把主干第 0 维直接接到各棋盘槽的 `value` 特征，价值头原样读出，
    /// 使学习型势函数在夹具上与规则型势函数同口径。
    fn linear_board_value_weights(cfg: &ModelConfig) -> Weights {
        let mut weights = Weights::default();
        let mut trunk = vec![0.0f32; cfg.hidden * cfg.obs_dim];
        for position in board_value_positions() {
            trunk[position] = 1.0;
        }
        weights.set("trunk.0.weight", trunk);
        weights.set("trunk.0.bias", vec![0.0; cfg.hidden]);
        weights.set("trunk_norm.0.weight", vec![1.0; cfg.hidden]);
        weights.set("trunk_norm.0.bias", vec![0.0; cfg.hidden]);
        let mut value0 = vec![0.0f32; cfg.hidden * cfg.hidden];
        value0[0] = 1.0;
        weights.set("value.0.weight", value0);
        weights.set("value.0.bias", vec![0.0; cfg.hidden]);
        let mut value1 = vec![0.0f32; cfg.hidden];
        value1[0] = 1.0;
        weights.set("value.1.weight", value1);
        weights.set("value.1.bias", vec![0.0]);
        weights
    }

    /// 夹具棋盘：两个槽的规则价值 0.6 + 0.3。
    fn fixture_obs() -> Observation {
        let mut obs = Observation::default();
        obs.board[0] = Slot {
            valid: 1.0,
            value: 0.6,
            ..Slot::default()
        };
        obs.board[1] = Slot {
            valid: 1.0,
            value: 0.3,
            ..Slot::default()
        };
        obs
    }

    /// 夹具两槽规则价值 0.9；势取全部槽位的均值，所以再除以槽位数。
    fn expected_rule_potential() -> f32 {
        0.9 / fixture_obs().board.len() as f32
    }

    #[test]
    fn rule_shaping_averages_slot_values() {
        let expected = expected_rule_potential();
        let potential = RuleShaping.potential(&fixture_obs()).expect("规则势");
        assert!(
            (potential - expected).abs() < 1e-6,
            "规则势应为 {expected}，实际 {potential}"
        );
    }

    #[test]
    fn rule_shaping_stays_within_unit_range() {
        let mut obs = Observation::default();
        for slot in &mut obs.board {
            slot.valid = 1.0;
            slot.value = 1.0;
        }
        let potential = RuleShaping.potential(&obs).expect("规则势");
        assert!(
            (potential - 1.0).abs() < 1e-6,
            "满盘规则势应为 1，实际 {potential}"
        );
    }

    #[test]
    fn learned_and_rule_shaping_share_sign_on_strong_board() {
        let cfg = small_cfg();
        let weights = linear_board_value_weights(&cfg);
        let learned = LearnedShaping {
            weights: &weights,
            cfg: &cfg,
        };
        let rule = RuleShaping;
        let empty = Observation::default();
        let strong = fixture_obs();

        assert!(
            learned.potential(&strong).expect("学习势")
                > learned.potential(&empty).expect("学习势"),
            "学习型势函数应认为强盘 > 空盘"
        );
        assert!(
            rule.potential(&strong).expect("规则势") > rule.potential(&empty).expect("规则势"),
            "规则型势函数应认为强盘 > 空盘"
        );
    }

    #[test]
    fn learned_shaping_is_tanh_of_board_value() {
        let cfg = small_cfg();
        let weights = linear_board_value_weights(&cfg);
        let obs = fixture_obs();
        let game = game_config();
        let shaping = select(ShapingKind::Learned, Some(&weights), &cfg, &game, None);
        let direct = ai_model::board_value(&weights, &cfg, &obs).expect("价值头");
        assert_eq!(shaping.potential(&obs).expect("学习势"), direct.tanh());
    }

    #[test]
    fn learned_shaping_stays_within_unit_range() {
        let cfg = small_cfg();
        let weights = linear_board_value_weights(&cfg);
        let mut obs = Observation::default();
        for (index, slot) in obs.board.iter_mut().enumerate() {
            // 给价值头一个远超 1 的读数，确认 tanh 把它压回范围内。
            slot.valid = 1.0;
            slot.value = 100.0 + index as f32;
        }
        let game = game_config();
        let shaping = select(ShapingKind::Learned, Some(&weights), &cfg, &game, None);
        let potential = shaping.potential(&obs).expect("学习势");
        assert!(
            potential.abs() <= 1.0 + 1e-6,
            "学习型势函数应落在 [-1, 1]，实际 {potential}"
        );
    }

    #[test]
    fn learned_without_weights_keeps_shaping_off() {
        let cfg = small_cfg();
        let game = game_config();
        let shaping = select(ShapingKind::Learned, None, &cfg, &game, None);
        assert_eq!(shaping.potential(&fixture_obs()).expect("势"), 0.0);
    }

    #[test]
    fn rule_shaping_needs_no_weights() {
        let cfg = small_cfg();
        let game = game_config();
        let shaping = select(ShapingKind::Rule, None, &cfg, &game, None);
        let expected = expected_rule_potential();
        let potential = shaping.potential(&fixture_obs()).expect("规则势");
        assert!((potential - expected).abs() < 1e-6);
    }

    #[test]
    fn shaping_kind_defaults_to_enhanced_and_rejects_unknown() {
        assert_eq!(ShapingKind::default(), ShapingKind::Enhanced);
        assert_eq!(ShapingKind::parse("learned"), Some(ShapingKind::Learned));
        assert_eq!(ShapingKind::parse("rule"), Some(ShapingKind::Rule));
        assert_eq!(ShapingKind::parse("enhanced"), Some(ShapingKind::Enhanced));
        assert_eq!(ShapingKind::parse("guide"), Some(ShapingKind::Guide));
        assert_eq!(ShapingKind::parse("bogus"), None);
        assert_eq!(ShapingKind::Learned.as_str(), "learned");
        assert_eq!(ShapingKind::Rule.as_str(), "rule");
        assert_eq!(ShapingKind::Enhanced.as_str(), "enhanced");
        assert_eq!(ShapingKind::Guide.as_str(), "guide");
    }

    /// 列表解析：逗号分隔、允许重复与空白；空串与未知取值报错。
    #[test]
    fn shaping_kind_parses_list_and_rejects_bad_input() {
        assert_eq!(
            ShapingKind::parse_list("enhanced,rule,learned").expect("三项列表"),
            vec![
                ShapingKind::Enhanced,
                ShapingKind::Rule,
                ShapingKind::Learned
            ]
        );
        assert_eq!(
            ShapingKind::parse_list(" rule , rule ").expect("重复与空白"),
            vec![ShapingKind::Rule, ShapingKind::Rule]
        );
        assert_eq!(
            ShapingKind::parse_list("enhanced").expect("单值兼容"),
            vec![ShapingKind::Enhanced]
        );
        assert!(ShapingKind::parse_list("").is_err());
        assert!(ShapingKind::parse_list("  ").is_err());
        assert!(ShapingKind::parse_list("enhanced,bogus").is_err());
        assert!(ShapingKind::parse_list("enhanced,").is_err());
        assert_eq!(ShapingKind::DEFAULT_SEAT_SHAPINGS.len(), 3);
    }

    /// 势函数集合按列表预建：各下标取到对应实现，越界按下标取模。
    #[test]
    fn shaping_set_builds_every_kind_and_wraps_index() {
        let cfg = small_cfg();
        let weights = linear_board_value_weights(&cfg);
        let game = game_config();
        let set = ShapingSet::new(
            &ShapingKind::DEFAULT_SEAT_SHAPINGS,
            Some(&weights),
            &cfg,
            &game,
            None,
        );
        assert_eq!(set.len(), 3);
        let obs = fixture_obs();
        let rule = RuleShaping.potential(&obs).expect("规则势");
        let enhanced = EnhancedShaping::new(&game).potential(&obs).expect("增强势");
        assert!((set.get(1).potential(&obs).expect("下标 1") - rule).abs() < 1e-6);
        assert!((set.get(0).potential(&obs).expect("下标 0") - enhanced).abs() < 1e-6);
        assert!((set.get(4).potential(&obs).expect("下标 4") - rule).abs() < 1e-6);
        assert_eq!(ShapingSet::disabled().len(), 1);
        assert_eq!(
            ShapingSet::disabled().get(0).potential(&obs).expect("势"),
            0.0
        );
    }

    fn enhanced_fixture() -> Observation {
        let mut obs = Observation {
            gold: 4,
            era: 1,
            ..Observation::default()
        };
        obs.board[0].value = 0.5;
        obs.hand[0].value = 0.8;
        obs.shop[0].value = 0.6;
        obs.shop_buyable[0] = 1.0;
        obs
    }

    #[test]
    fn enhanced_shaping_matches_weighted_formula() {
        let obs = enhanced_fixture();
        let board = 0.5 / obs.board.len() as f32;
        let hand = 0.8 / obs.hand.len() as f32;
        let shop = 0.6 / obs.shop.len() as f32;
        let options = (hand + shop).clamp(0.0, 1.0);
        let idle_gold = (4.0 / 10.0) * (1.0 - options);
        let expected = ENHANCED_BOARD_WEIGHT * board
            + ENHANCED_HAND_WEIGHT * hand
            + ENHANCED_SHOP_WEIGHT * shop
            + ENHANCED_ERA_WEIGHT * era_level(obs.era)
            - ENHANCED_GOLD_WEIGHT * idle_gold;
        let potential = EnhancedShaping::new(&game_config())
            .potential(&obs)
            .expect("增强势");
        assert!(
            (potential - expected).abs() < 1e-6,
            "增强势应为 {expected}，实际 {potential}"
        );
    }

    #[test]
    fn enhanced_shaping_rewards_refresh_from_bad_shop_with_idle_gold() {
        let mut before = Observation::default();
        before.board[0].valid = 1.0;
        before.board[0].value = 0.4;
        before.shop[0].valid = 1.0;
        before.shop[0].value = 0.1;
        before.shop_buyable[0] = 1.0;
        before.gold = 5;
        let mut after = before;
        after.gold = 4;
        after.shop[0].value = 0.8;
        let before_potential = EnhancedShaping::new(&game_config())
            .potential(&before)
            .expect("刷新前势");
        let after_potential = EnhancedShaping::new(&game_config())
            .potential(&after)
            .expect("刷新后势");
        assert!(
            after_potential > before_potential,
            "刷新找到更好商店应提高势：{before_potential} -> {after_potential}"
        );
    }

    #[test]
    fn enhanced_shaping_penalizes_idle_gold_when_no_options() {
        let poor = Observation::default();
        let mut rich = poor;
        rich.gold = 5;
        let poor_potential = EnhancedShaping::new(&game_config())
            .potential(&poor)
            .expect("无金币势");
        let rich_potential = EnhancedShaping::new(&game_config())
            .potential(&rich)
            .expect("闲置金币势");
        assert!(
            rich_potential < poor_potential,
            "没有可用手牌或商店时，闲置金币应扣势：{poor_potential} vs {rich_potential}"
        );
        assert!(
            (poor_potential - rich_potential - ENHANCED_GOLD_WEIGHT * 0.5).abs() < 1e-6,
            "闲置金币扣势口径不符"
        );
    }

    #[test]
    fn enhanced_shaping_gold_penalty_disappears_with_options() {
        let mut obs = Observation::default();
        for slot in &mut obs.shop {
            slot.value = 1.0;
        }
        obs.shop_buyable.fill(1.0);
        let mut rich = obs;
        rich.gold = 10;
        let poor_potential = EnhancedShaping::new(&game_config())
            .potential(&obs)
            .expect("无金币势");
        let rich_potential = EnhancedShaping::new(&game_config())
            .potential(&rich)
            .expect("有金币势");
        assert!(
            (poor_potential - rich_potential).abs() < 1e-6,
            "商店可购选项充足时不应再扣闲置金币：{poor_potential} vs {rich_potential}"
        );
    }

    #[test]
    fn enhanced_shaping_stays_within_unit_range() {
        let mut low = Observation::default();
        for slot in &mut low.board {
            slot.value = -1.0;
        }
        low.gold = 10;
        let low_potential = EnhancedShaping::new(&game_config())
            .potential(&low)
            .expect("最低势");
        assert!(
            low_potential.abs() <= 1.0 + 1e-6,
            "增强势下限应在 [-1, 1]，实际 {low_potential}"
        );

        let mut high = Observation {
            era: 7,
            ..Observation::default()
        };
        for slot in &mut high.board {
            slot.value = 1.0;
        }
        for slot in &mut high.hand {
            slot.value = 1.0;
        }
        for slot in &mut high.shop {
            slot.value = 1.0;
        }
        high.shop_buyable.fill(1.0);
        let high_potential = EnhancedShaping::new(&game_config())
            .potential(&high)
            .expect("最高势");
        assert!(
            high_potential.abs() <= 1.0 + 1e-6,
            "增强势上限应在 [-1, 1]，实际 {high_potential}"
        );
    }

    #[test]
    fn enhanced_shaping_rewards_higher_era() {
        let game = game_config();
        let shaping = EnhancedShaping::new(&game);
        let prehistoric = shaping
            .potential(&Observation {
                era: 1,
                ..Observation::default()
            })
            .expect("史前势");
        let primitive = shaping
            .potential(&Observation {
                era: 2,
                ..Observation::default()
            })
            .expect("原始势");
        assert!(
            primitive > prehistoric,
            "升时代应抬高时代商店等级期望项：{prehistoric} -> {primitive}"
        );
        let expected_delta = ENHANCED_ERA_WEIGHT * (era_level(2) - era_level(1));
        assert!(
            (primitive - prehistoric - expected_delta).abs() < 1e-6,
            "升时代势差应为 {expected_delta}，实际 {}",
            primitive - prehistoric
        );
        let future = shaping
            .potential(&Observation {
                era: 7,
                ..Observation::default()
            })
            .expect("未来势");
        assert!(
            future > primitive,
            "更晚时代势应更高：{primitive} -> {future}"
        );
    }

    #[test]
    fn enhanced_shaping_needs_no_weights_and_reads_unablated_obs() {
        let cfg = small_cfg();
        let game = game_config();
        let shaping = select(ShapingKind::Enhanced, None, &cfg, &game, None);
        assert!(shaping.uses_unablated_observation());
        let potential = shaping.potential(&enhanced_fixture()).expect("增强势");
        assert!(potential.is_finite());
    }
}
