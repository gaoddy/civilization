//! 观测与动作编码：训练与推理共用的唯一一份实现。
//!
//! 本 crate 只做纯数据转换，不读时钟、环境变量或文件，也不依赖任何 ML 运行时。

pub mod action;
pub mod catalog;
pub mod features;
pub mod history;
pub mod observe;
pub mod rearrange;
pub mod value;

pub use action::{
    Action, MAX_REARRANGE_PER_TURN, append_fizzling_effect_plays, rearrange_within_budget,
    rearrange_within_limit,
};
pub use catalog::{CardIndex, catalog_hash, enabled_catalog_hash};
pub use features::{ACTION_FEATURE_DIM, ACTION_KIND_SLOTS, ActionFeatures};
pub use history::{BoardSnapshot, History};
pub use observe::{
    ABILITY_FEATURES, Ability, BOARD_KEYWORD_FEATURES, BOARD_SLOTS, COPIES_DIVISOR,
    DISCOVER_FEATURES, DISCOVER_SLOTS, Encoder, HAND_SLOTS, HERO_POWER_FEATURES, HERO_POWER_SLOTS,
    HeroPower, KEYWORD_BITS, KEYWORD_LAYERS, MAX_TARGET_CANDIDATES, MAX_USES_PER_TURN, OBS_DIM,
    OPPONENT_SEAT_FEATURES, Observation, SEATS, SHOP_AFFORD_FEATURES, SHOP_SLOTS, Slot,
    TARGET_FEATURES, dominant_playstyle, encode_keywords, playstyle_mask, slot_extended,
};
pub use value::{CardFact, CardFacts, normalize_value, raw_card_value};

/// 观测/动作编码的 schema 版本；字段顺序或语义变更时递增。
///
/// 2：补齐商店可购买性、关键词与层数、英雄/随从技能次数、待选候选与本回合对手座位。
/// 3：修正 `History` 的语义——按观察者分份，槽位是对手座位；维度不变，旧检查点需重训。
/// 4：候选特征加 16 位效果摘要（应用后的盘面差值），`ACTION_FEATURE_DIM` 24→40。
/// 5：观测输入归一化——卡/英雄/技能索引与玩法掩码不再按原始整数写出，
///    玩法位 one-hot，`OBS_DIM` 431→443。
/// 6：效果层 R1–R6——槽位份数/三连/光环核心/边际价值/玩法匹配，
///    观测级对手压力；`OBS_DIM` 443 → 560，`ACTION_FEATURE_DIM` 40 → 42。
/// 7：吸收关键词位，`KEYWORD_BITS` 16 → 17，`OBS_DIM` 560 → 567。
pub const SCHEMA_VERSION: u32 = 7;

#[cfg(test)]
mod tests {
    #[test]
    fn schema_version_matches_observation_layout() {
        assert_eq!(super::SCHEMA_VERSION, 7);
    }
}
