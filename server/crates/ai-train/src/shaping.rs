//! 势函数 Φ 的可切换实现。
//!
//! 八人完整对局训练用 `γΦ(s') − Φ(s)` 塑形奖励。学习型取棋盘估值价值头的棋盘强度读数
//! 并压缩到 `[-1, 1]`；规则型取观测棋盘槽卡牌规则价值的均值（同样落在 `[-1, 1]`）。
//!
//! 两种实现都做尺度归一化：终局名次奖励是 `[0, 1]`，未归一化的 Φ 会让
//! `γΦ(s') − Φ(s)` 的量级压过真实奖励，虽然不改变最优策略，但会放大方差并干扰
//! 熵与探索。缩放是单调变换，仍是合法势函数。

use ai_core::Observation;
use ai_model::{ModelConfig, ModelError, Weights, board_value};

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
/// 默认规则型：S14 消融里学习型（tanh 价值头读数）20 次更新内崩坏
/// （优势 +0.41，之后掉到 −3），规则型同期 +1.49 且稳定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShapingKind {
    /// 学习型：棋盘估值价值头，过 `tanh` 压到 [-1, 1]；用于消融对照。
    Learned,
    /// 规则型：棋盘槽卡牌价值均值，默认口径。
    #[default]
    Rule,
}

impl ShapingKind {
    /// 解析命令行取值；只接受 `learned` / `rule`。
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "learned" => Some(Self::Learned),
            "rule" => Some(Self::Rule),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Learned => "learned",
            Self::Rule => "rule",
        }
    }
}

/// 按配置选一个塑形器。
///
/// 学习型没有权重时返回 [`NoShaping`]；规则型不依赖权重。
pub fn select<'a>(
    kind: ShapingKind,
    weights: Option<&'a Weights>,
    cfg: &'a ModelConfig,
) -> Box<dyn Shaping + 'a> {
    match kind {
        ShapingKind::Learned => match weights {
            Some(weights) => Box::new(LearnedShaping { weights, cfg }),
            None => Box::new(NoShaping),
        },
        ShapingKind::Rule => Box::new(RuleShaping),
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
        let shaping = select(ShapingKind::Learned, Some(&weights), &cfg);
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
        let shaping = select(ShapingKind::Learned, Some(&weights), &cfg);
        let potential = shaping.potential(&obs).expect("学习势");
        assert!(
            potential.abs() <= 1.0 + 1e-6,
            "学习型势函数应落在 [-1, 1]，实际 {potential}"
        );
    }

    #[test]
    fn learned_without_weights_keeps_shaping_off() {
        let cfg = small_cfg();
        let shaping = select(ShapingKind::Learned, None, &cfg);
        assert_eq!(shaping.potential(&fixture_obs()).expect("势"), 0.0);
    }

    #[test]
    fn rule_shaping_needs_no_weights() {
        let cfg = small_cfg();
        let shaping = select(ShapingKind::Rule, None, &cfg);
        let expected = expected_rule_potential();
        let potential = shaping.potential(&fixture_obs()).expect("规则势");
        assert!((potential - expected).abs() < 1e-6);
    }

    #[test]
    fn shaping_kind_defaults_to_rule_and_rejects_unknown() {
        assert_eq!(ShapingKind::default(), ShapingKind::Rule);
        assert_eq!(ShapingKind::parse("learned"), Some(ShapingKind::Learned));
        assert_eq!(ShapingKind::parse("rule"), Some(ShapingKind::Rule));
        assert_eq!(ShapingKind::parse("bogus"), None);
        assert_eq!(ShapingKind::Learned.as_str(), "learned");
        assert_eq!(ShapingKind::Rule.as_str(), "rule");
    }
}
