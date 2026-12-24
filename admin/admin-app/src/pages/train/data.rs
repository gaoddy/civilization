//! 训练列表页数据：记录列表、启动训练抽屉与按阶段复用的旧数据候选。
//!
//! 状态字段与变更方法不对外公开；UI 只经只读访问器读取，写操作走 `dispatch`。

use rattune_app::RattuneAppHost;
use serde_json::{Value, json};

use crate::AppState;
use crate::rattune_rune::{OverlayTarget, TextEdit};
use crate::state::ResumeMode;
use crate::{api, commands};

/// 启动训练底部抽屉的宿主层；宿主挂在应用外壳上，未打开时没有内容。
pub const START_SHEET: OverlayTarget = OverlayTarget::new("train-start-sheet");
/// 实验组启动抽屉的宿主层。
pub const EXPERIMENT_SHEET: OverlayTarget = OverlayTarget::new("train-experiment-sheet");

/// 启动表单的参数预设。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainPreset {
    /// 正式训练默认值。
    Default,
    /// 快速诊断：只验证流程跑通与是否塌缩的最小参数，不用于判定策略形态。
    Smoke,
}

/// 可复用训练产物的阶段；顺序与服务端阶段表一致。
#[derive(Clone, Copy)]
pub struct ReuseStage {
    /// 请求体 `reuse` 的字段名。
    key: &'static str,
    /// 阶段 key，与服务端 `reuse-options` 响应一致。
    stage: &'static str,
    label: &'static str,
}

impl ReuseStage {
    pub fn key(self) -> &'static str {
        self.key
    }

    pub fn stage(self) -> &'static str {
        self.stage
    }

    pub fn label(self) -> &'static str {
        self.label
    }
}

pub const REUSE_STAGES: [ReuseStage; 6] = [
    ReuseStage {
        key: "board_pairs",
        stage: "board-pairs",
        label: "棋盘对",
    },
    ReuseStage {
        key: "board_value",
        stage: "board-value",
        label: "棋盘估值",
    },
    ReuseStage {
        key: "teacher_demos",
        stage: "teacher-demos",
        label: "教师演示",
    },
    ReuseStage {
        key: "behavior_cloning",
        stage: "behavior-cloning",
        label: "行为克隆",
    },
    ReuseStage {
        key: "recruit",
        stage: "recruit",
        label: "单座位构筑",
    },
    ReuseStage {
        key: "full_game",
        stage: "full-game",
        label: "八人完整对局",
    },
];

/// 单个阶段的复用设置：产物路径；是否复用由执行阶段选择决定。
#[derive(Default)]
pub struct ReuseField {
    path: TextEdit,
}

/// 服务端维护的一份旧数据：某 run 的某阶段产物。
#[derive(Clone, PartialEq)]
pub struct ReuseOption {
    run_id: String,
    created_at: String,
    path: String,
}

impl ReuseOption {
    pub fn run_id(&self) -> &str {
        &self.run_id
    }

    pub fn created_at(&self) -> &str {
        &self.created_at
    }

    pub fn path(&self) -> &str {
        &self.path
    }
}

/// 某个阶段的旧数据候选；`options` 为空表示暂无可用旧数据。
pub struct StageReuseOptions {
    stage: String,
    options: Vec<ReuseOption>,
}

impl StageReuseOptions {
    pub fn stage(&self) -> &str {
        &self.stage
    }

    pub fn options(&self) -> &[ReuseOption] {
        &self.options
    }
}

/// 解析 `/api/reuse-options` 响应；缺字段按空处理，不让整表失败。
pub fn parse_reuse_options(value: &Value) -> Vec<StageReuseOptions> {
    value
        .get("stages")
        .and_then(Value::as_array)
        .map(|stages| {
            stages
                .iter()
                .filter_map(|stage| {
                    Some(StageReuseOptions {
                        stage: stage.get("stage").and_then(Value::as_str)?.to_string(),
                        options: stage
                            .get("options")
                            .and_then(Value::as_array)
                            .map(|options| {
                                options
                                    .iter()
                                    .filter_map(|option| {
                                        Some(ReuseOption {
                                            run_id: option
                                                .get("run_id")
                                                .and_then(Value::as_str)?
                                                .to_string(),
                                            created_at: option
                                                .get("created_at")
                                                .and_then(Value::as_str)
                                                .unwrap_or_default()
                                                .to_string(),
                                            path: option
                                                .get("path")
                                                .and_then(Value::as_str)?
                                                .to_string(),
                                        })
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 启动表单可勾选执行的阶段；顺序与服务端阶段表一致。
pub struct StageOption {
    key: &'static str,
    label: &'static str,
}

impl StageOption {
    pub fn key(&self) -> &'static str {
        self.key
    }

    pub fn label(&self) -> &'static str {
        self.label
    }
}

pub const STAGE_OPTIONS: [StageOption; 7] = [
    StageOption {
        key: "board-pairs",
        label: "棋盘对",
    },
    StageOption {
        key: "board-value",
        label: "棋盘估值",
    },
    StageOption {
        key: "teacher-demos",
        label: "教师演示",
    },
    StageOption {
        key: "behavior-cloning",
        label: "行为克隆",
    },
    StageOption {
        key: "recruit",
        label: "单座位构筑",
    },
    StageOption {
        key: "full-game",
        label: "八人完整对局",
    },
    StageOption {
        key: "eval",
        label: "最终评测",
    },
];

/// 产物阶段在 `REUSE_STAGES` 中的下标；非产物阶段返回 `None`。
pub fn reuse_index(stage_key: &str) -> Option<usize> {
    REUSE_STAGES
        .iter()
        .position(|stage| stage.stage == stage_key)
}

/// 阶段在 `STAGE_OPTIONS` 中的下标。
fn stage_index(stage_key: &str) -> Option<usize> {
    STAGE_OPTIONS
        .iter()
        .position(|option| option.key == stage_key)
}

/// 势函数塑形口径，与服务端 `shaping` 取值一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapingMode {
    Rule,
    Enhanced,
    Learned,
    Guide,
}

impl ShapingMode {
    pub const ALL: [ShapingMode; 4] = [
        ShapingMode::Rule,
        ShapingMode::Enhanced,
        ShapingMode::Learned,
        ShapingMode::Guide,
    ];

    /// 默认选中的三种势函数（管理页默认预设）；后端内置默认仍为
    /// `enhanced,rule,learned`，不强制要求构筑指引路径。
    pub const DEFAULT: [ShapingMode; 3] =
        [ShapingMode::Rule, ShapingMode::Enhanced, ShapingMode::Guide];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rule => "rule",
            Self::Enhanced => "enhanced",
            Self::Learned => "learned",
            Self::Guide => "guide",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Rule => "规则型",
            Self::Enhanced => "增强规则型",
            Self::Learned => "学习型",
            Self::Guide => "构筑指引型",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Rule => "棋盘槽卡牌规则价值的均值（仅作对照）。",
            Self::Enhanced => {
                "棋盘 + 手牌 + 可购商店正价值 − 闲置金币（默认），鼓励刷新找效果牌与花掉闲置金币。"
            }
            Self::Learned => "棋盘估值价值头的读数（tanh），仅建议用于消融对照。",
            Self::Guide => {
                "棋盘与最强组合核心随从的匹配度 × 时代就绪度，需要同时填写构筑指引路径。"
            }
        }
    }
}

/// 单座位构筑 combat 奖励塑形口径，与服务端 `recruit_reward_shape` 取值一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewardShapeMode {
    Binary,
    Margin,
}

impl RewardShapeMode {
    pub const ALL: [RewardShapeMode; 2] = [RewardShapeMode::Binary, RewardShapeMode::Margin];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Binary => "binary",
            Self::Margin => "margin",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Binary => "胜/负/平",
            Self::Margin => "胜负+存活差",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Binary => "胜 +1、负 −1、平 0（默认）。",
            Self::Margin => "0.8×胜负 + 0.2×存活差/7，仍落在 [-1, 1]。",
        }
    }
}

/// 单座位构筑英雄抽样口径，与服务端 `recruit_hero_mode` 取值一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeroMode {
    Uniform,
    Random,
}

impl HeroMode {
    pub const ALL: [HeroMode; 2] = [HeroMode::Uniform, HeroMode::Random];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Uniform => "uniform",
            Self::Random => "random",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Uniform => "均匀轮转",
            Self::Random => "独立随机",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Uniform => "每轮每个英雄恰好一次，训练次数只差 0/1（默认）。",
            Self::Random => "每局独立均匀抽样；只作对照，少局数下次数会偏斜。",
        }
    }
}

/// 默认构筑指引路径（仓库根相对）。
pub const DEFAULT_BUILD_GUIDE: &str = "output/ai-guides/build-guide.json";

/// 默认座位策略：显式列满 8 个座位，与编排器 `RunParams` 默认值一致。
pub const DEFAULT_SEAT_STRATEGIES: &str =
    "0=current;1=current;2=current;3=heuristic;4=league;5=league;6=league;7=league";

/// 启动表单的数字参数；同一个值只存一份，多个阶段共用。
#[derive(Clone, Copy)]
pub enum Param {
    Games,
    Seed,
    DemoEpisodes,
    DemoShardEpisodes,
    BehaviorCloningEpochs,
    Episodes,
    FullGameEpisodes,
    BatchEpisodes,
    RecruitEvalSeeds,
    RecruitDistribution,
    RecruitHoldoutPercent,
    RecruitSnapshotEvery,
    RecruitEvalEvery,
    RecruitSnapshotEvalSeeds,
    RecruitCombatSamples,
    Seeds,
    Anchors,
    SeatStrategies,
    EvalCoarseSeeds,
    EvalScreenSeeds,
    EvalTopK,
    FullGameInit,
    RecruitMix,
    BuildGuide,
}

impl Param {
    pub fn label(self) -> &'static str {
        match self {
            Self::Games => "棋盘对局数",
            Self::Seed => "种子",
            Self::DemoEpisodes => "教师演示局数",
            Self::DemoShardEpisodes => "演示分片局数",
            Self::BehaviorCloningEpochs => "行为克隆轮数",
            Self::Episodes => "单座位构筑局数",
            Self::FullGameEpisodes => "完整对局局数",
            Self::BatchEpisodes => "每批局数",
            Self::RecruitEvalSeeds => "构筑评测种子",
            Self::RecruitDistribution => "构筑对手池",
            Self::RecruitHoldoutPercent => "holdout 比例(%)",
            Self::RecruitSnapshotEvery => "快照间隔（局）",
            Self::RecruitEvalEvery => "评测间隔（局）",
            Self::RecruitSnapshotEvalSeeds => "快照评测种子",
            Self::RecruitCombatSamples => "combat 场数",
            Self::Seeds => "最终评测种子",
            Self::Anchors => "锚点（逗号分隔）",
            Self::SeatStrategies => "座位策略（分号分隔）",
            Self::EvalCoarseSeeds => "粗筛种子数",
            Self::EvalScreenSeeds => "复筛种子数",
            Self::EvalTopK => "复筛检查点数",
            Self::FullGameInit => "完整对局初始化",
            Self::RecruitMix => "构筑局占比",
            Self::BuildGuide => "构筑指引路径",
        }
    }

    pub fn placeholder(self) -> &'static str {
        match self {
            Self::Games => "8000",
            Self::Seed => "0",
            Self::DemoEpisodes => "1000",
            Self::DemoShardEpisodes => "250",
            Self::BehaviorCloningEpochs => "8",
            Self::Episodes => "5000",
            Self::FullGameEpisodes => "600",
            Self::BatchEpisodes => "8",
            Self::RecruitEvalSeeds => "200",
            Self::RecruitDistribution => "2000",
            Self::RecruitHoldoutPercent => "20",
            Self::RecruitSnapshotEvery => "0",
            Self::RecruitEvalEvery => "0",
            Self::RecruitSnapshotEvalSeeds => "100",
            Self::RecruitCombatSamples => "1",
            Self::Seeds => "2000",
            Self::Anchors => "heuristic,weak",
            Self::SeatStrategies => "0=current;1=heuristic",
            Self::EvalCoarseSeeds => "100",
            Self::EvalScreenSeeds => "300",
            Self::EvalTopK => "2",
            Self::FullGameInit => "recruit",
            Self::RecruitMix => "0.3",
            Self::BuildGuide => "output/ai-guides/build-guide.json",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Self::Games => "生成棋盘强弱样本对的自博弈局数；默认 8000。",
            Self::Seed => {
                "全局随机种子，影响数据生成、训练采样与评测的可复现性；各阶段共用同一值。"
            }
            Self::DemoEpisodes => "启发式教师完整对局的演示局数；默认 1000。",
            Self::DemoShardEpisodes => "教师演示按该局数分片写出 demos-<n>.bin；默认每片 250 局。",
            Self::BehaviorCloningEpochs => "行为克隆 epoch 上限，验证集早停可提前结束；默认 8。",
            Self::Episodes => "单座位招募/构筑阶段的 PPO 对局数；默认 5000。",
            Self::FullGameEpisodes => {
                "八人完整对局 PPO 的自博弈局数；默认 600（更新累积会让策略退化，600 局是验证后的默认规模）。"
            }
            Self::BatchEpisodes => {
                "每次 PPO 更新采集的对局批大小，单座位构筑与完整对局共用；默认 8。"
            }
            Self::RecruitEvalSeeds => "单座位构筑阶段内评测的种子数；默认 200。",
            Self::RecruitDistribution => "单座位构筑的对手棋盘池大小；默认 2000。",
            Self::RecruitHoldoutPercent => "切出 holdout 的棋盘百分比；0 表示不切分。",
            Self::RecruitSnapshotEvery => "每多少局保存一次快照；0 表示不保存。",
            Self::RecruitEvalEvery => "每多少局在 holdout 上评测并写曲线；0 表示只在结束时评测。",
            Self::RecruitSnapshotEvalSeeds => "快照与曲线评测使用的种子数；默认 100。",
            Self::RecruitCombatSamples => "combat 奖励每次 EndRecruit 模拟的战斗场数；1 为单场。",
            Self::Seeds => "最终验收评测的种子数；默认 2000。",
            Self::Anchors => {
                "最终评测的对手锚点，支持 heuristic、weak 或 weights:<权重路径>；默认 heuristic,weak。"
            }
            Self::SeatStrategies => {
                "按座位覆盖策略，格式 座位=策略[,策略...]，多项用分号分隔（如 0=heuristic;1=weak_greedy;2=current,league）；座位 0..7，策略支持 current（当前策略/被评测权重）、league（联盟或锚点池抽样）、heuristic、weak_greedy、random；覆盖全部座位含轮换学习者，留空用默认安排。"
            }
            Self::EvalCoarseSeeds => "全部快照与训练终点粗筛的启发式评测种子数；默认 100。",
            Self::EvalScreenSeeds => "粗筛前 k 个检查点复筛的启发式评测种子数；默认 300。",
            Self::EvalTopK => "粗筛后进入复筛的检查点数；默认 2。",
            Self::FullGameInit => {
                "完整对局初始化权重来源：recruit（默认）/ behavior-cloning / board-value；跳过单座位构筑时用 behavior-cloning。"
            }
            Self::RecruitMix => "完整对局训练里单座位构筑局占比，0 到 1；默认 0.3。",
            Self::BuildGuide => {
                "构筑指引 JSON 路径（仓库根相对或绝对），如 output/ai-guides/build-guide.json；势函数选中「构筑指引型」时必填。"
            }
        }
    }
}

/// 实验臂表单行：标签与覆盖参数（留空继承公共参数）。
pub struct ExperimentArmForm {
    label: TextEdit,
    shaping: TextEdit,
    kl_coef: TextEdit,
    full_game_episodes: TextEdit,
}

impl ExperimentArmForm {
    pub fn label(&self) -> &TextEdit {
        &self.label
    }

    pub fn label_mut(&mut self) -> &mut TextEdit {
        &mut self.label
    }

    pub fn shaping(&self) -> &TextEdit {
        &self.shaping
    }

    pub fn shaping_mut(&mut self) -> &mut TextEdit {
        &mut self.shaping
    }

    pub fn kl_coef(&self) -> &TextEdit {
        &self.kl_coef
    }

    pub fn kl_coef_mut(&mut self) -> &mut TextEdit {
        &mut self.kl_coef
    }

    pub fn full_game_episodes(&self) -> &TextEdit {
        &self.full_game_episodes
    }

    pub fn full_game_episodes_mut(&mut self) -> &mut TextEdit {
        &mut self.full_game_episodes
    }
}

/// 实验组表单：公共参数与各臂覆盖行。
pub struct ExperimentForm {
    group_id: TextEdit,
    shaping: TextEdit,
    full_game_episodes: TextEdit,
    seeds: TextEdit,
    kl_coef: TextEdit,
    arms: Vec<ExperimentArmForm>,
}

impl ExperimentForm {
    pub fn group_id(&self) -> &TextEdit {
        &self.group_id
    }

    pub fn group_id_mut(&mut self) -> &mut TextEdit {
        &mut self.group_id
    }

    pub fn shaping(&self) -> &TextEdit {
        &self.shaping
    }

    pub fn shaping_mut(&mut self) -> &mut TextEdit {
        &mut self.shaping
    }

    pub fn full_game_episodes(&self) -> &TextEdit {
        &self.full_game_episodes
    }

    pub fn full_game_episodes_mut(&mut self) -> &mut TextEdit {
        &mut self.full_game_episodes
    }

    pub fn seeds(&self) -> &TextEdit {
        &self.seeds
    }

    pub fn seeds_mut(&mut self) -> &mut TextEdit {
        &mut self.seeds
    }

    pub fn kl_coef(&self) -> &TextEdit {
        &self.kl_coef
    }

    pub fn kl_coef_mut(&mut self) -> &mut TextEdit {
        &mut self.kl_coef
    }

    pub fn arms(&self) -> &[ExperimentArmForm] {
        &self.arms
    }

    pub fn arm(&self, index: usize) -> &ExperimentArmForm {
        &self.arms[index]
    }

    pub fn arm_mut(&mut self, index: usize) -> &mut ExperimentArmForm {
        &mut self.arms[index]
    }
}

impl Default for ExperimentForm {
    fn default() -> Self {
        Self {
            group_id: TextEdit::new(""),
            shaping: TextEdit::new("enhanced,rule"),
            full_game_episodes: TextEdit::new("600"),
            seeds: TextEdit::new("2000"),
            kl_coef: TextEdit::new("0.03"),
            arms: vec![
                ExperimentArmForm::new("baseline"),
                ExperimentArmForm::new("variant"),
            ],
        }
    }
}

impl ExperimentArmForm {
    fn new(label: &str) -> Self {
        Self {
            label: TextEdit::new(label),
            shaping: TextEdit::new(""),
            kl_coef: TextEdit::new(""),
            full_game_episodes: TextEdit::new(""),
        }
    }
}

/// 把逗号分隔的势函数文本拆成数组；空串返回 `None`（不覆盖）。
fn shaping_tokens(text: &str) -> Option<Vec<String>> {
    let tokens: Vec<String> = text
        .split(',')
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect();
    (!tokens.is_empty()).then_some(tokens)
}

/// 实验组对比表的排序：按优势降序，缺失优势排最后。
pub fn experiment_arms_sorted(group: &Value) -> Vec<&Value> {
    let mut arms: Vec<&Value> = group
        .get("arms")
        .and_then(Value::as_array)
        .map(|arms| arms.iter().collect())
        .unwrap_or_default();
    arms.sort_by(|left, right| {
        let advantage = |arm: &&Value| {
            arm.get("advantage")
                .and_then(Value::as_f64)
                .unwrap_or(f64::NEG_INFINITY)
        };
        advantage(right)
            .partial_cmp(&advantage(left))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    arms
}

/// 验收门槛：启发式优势 ≥ +0.3 且 95% 置信区间不跨 0。
pub fn arm_passes_gate(advantage: Option<f64>, ci: Option<f64>) -> bool {
    matches!((advantage, ci), (Some(advantage), Some(ci)) if advantage >= 0.3 && advantage - ci > 0.0)
}

/// 实验臂覆盖参数摘要：`字段=值` 以 ` · ` 连接。
pub fn overrides_summary(overrides: &Value) -> String {
    let Some(object) = overrides.as_object() else {
        return "-".to_string();
    };
    if object.is_empty() {
        return "继承公共参数".to_string();
    }
    object
        .iter()
        .map(|(key, value)| {
            let text = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            format!("{key}={text}")
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// 启动表单的字段；只在本页内使用，写操作经 `TrainData` 与 `Action`。
pub struct Form {
    run_id: TextEdit,
    seed: TextEdit,
    games: TextEdit,
    demo_episodes: TextEdit,
    demo_shard_episodes: TextEdit,
    behavior_cloning_epochs: TextEdit,
    episodes: TextEdit,
    full_game_episodes: TextEdit,
    batch_episodes: TextEdit,
    recruit_eval_seeds: TextEdit,
    recruit_distribution: TextEdit,
    recruit_holdout_percent: TextEdit,
    recruit_snapshot_every: TextEdit,
    recruit_eval_every: TextEdit,
    recruit_snapshot_eval_seeds: TextEdit,
    recruit_combat_samples: TextEdit,
    seeds: TextEdit,
    anchors: TextEdit,
    seat_strategies: TextEdit,
    eval_coarse_seeds: TextEdit,
    eval_screen_seeds: TextEdit,
    eval_top_k: TextEdit,
    full_game_init: TextEdit,
    recruit_mix: TextEdit,
    build_guide: TextEdit,
    ablate_features: bool,
    resume_mode: ResumeMode,
    /// 完整对局势函数塑形口径。
    /// 已选势函数；每个 `current` 座位各用一个，默认选规则型、增强规则型与构筑指引型。
    shaping: Vec<ShapingMode>,
    /// 单座位构筑 combat 奖励塑形口径。
    reward_shape: RewardShapeMode,
    /// 单座位构筑英雄抽样口径。
    hero_mode: HeroMode,
    /// 七个阶段是否执行；默认全选。
    stages: [bool; 7],
    /// 按阶段复用已有 run 的产物；只对未启用阶段生效。
    reuse: [ReuseField; 6],
    /// 是否显示行级参数说明；默认收起，只在卡片说明之外按需展开。
    help_open: bool,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            run_id: TextEdit::new(""),
            seed: TextEdit::new("0"),
            games: TextEdit::new("8000"),
            demo_episodes: TextEdit::new("1000"),
            demo_shard_episodes: TextEdit::new("250"),
            behavior_cloning_epochs: TextEdit::new("8"),
            episodes: TextEdit::new("5000"),
            full_game_episodes: TextEdit::new("600"),
            batch_episodes: TextEdit::new("8"),
            recruit_eval_seeds: TextEdit::new("200"),
            recruit_distribution: TextEdit::new("2000"),
            recruit_holdout_percent: TextEdit::new("20"),
            recruit_snapshot_every: TextEdit::new("0"),
            recruit_eval_every: TextEdit::new("0"),
            recruit_snapshot_eval_seeds: TextEdit::new("100"),
            recruit_combat_samples: TextEdit::new("1"),
            seeds: TextEdit::new("2000"),
            anchors: TextEdit::new("heuristic,weak"),
            seat_strategies: TextEdit::new(DEFAULT_SEAT_STRATEGIES),
            eval_coarse_seeds: TextEdit::new("100"),
            eval_screen_seeds: TextEdit::new("300"),
            eval_top_k: TextEdit::new("2"),
            full_game_init: TextEdit::new("recruit"),
            recruit_mix: TextEdit::new("0.3"),
            build_guide: TextEdit::new(DEFAULT_BUILD_GUIDE),
            ablate_features: false,
            resume_mode: ResumeMode::RestartStage,
            shaping: ShapingMode::DEFAULT.to_vec(),
            reward_shape: RewardShapeMode::Binary,
            hero_mode: HeroMode::Uniform,
            stages: [true; 7],
            reuse: std::array::from_fn(|_| ReuseField::default()),
            help_open: false,
        }
    }
}

impl Form {
    pub fn run_id(&self) -> &TextEdit {
        &self.run_id
    }

    pub fn run_id_mut(&mut self) -> &mut TextEdit {
        &mut self.run_id
    }

    pub fn field(&self, param: Param) -> &TextEdit {
        match param {
            Param::Games => &self.games,
            Param::Seed => &self.seed,
            Param::DemoEpisodes => &self.demo_episodes,
            Param::DemoShardEpisodes => &self.demo_shard_episodes,
            Param::BehaviorCloningEpochs => &self.behavior_cloning_epochs,
            Param::Episodes => &self.episodes,
            Param::FullGameEpisodes => &self.full_game_episodes,
            Param::BatchEpisodes => &self.batch_episodes,
            Param::RecruitEvalSeeds => &self.recruit_eval_seeds,
            Param::RecruitDistribution => &self.recruit_distribution,
            Param::RecruitHoldoutPercent => &self.recruit_holdout_percent,
            Param::RecruitSnapshotEvery => &self.recruit_snapshot_every,
            Param::RecruitEvalEvery => &self.recruit_eval_every,
            Param::RecruitSnapshotEvalSeeds => &self.recruit_snapshot_eval_seeds,
            Param::RecruitCombatSamples => &self.recruit_combat_samples,
            Param::Seeds => &self.seeds,
            Param::Anchors => &self.anchors,
            Param::SeatStrategies => &self.seat_strategies,
            Param::EvalCoarseSeeds => &self.eval_coarse_seeds,
            Param::EvalScreenSeeds => &self.eval_screen_seeds,
            Param::EvalTopK => &self.eval_top_k,
            Param::FullGameInit => &self.full_game_init,
            Param::RecruitMix => &self.recruit_mix,
            Param::BuildGuide => &self.build_guide,
        }
    }

    pub fn field_mut(&mut self, param: Param) -> &mut TextEdit {
        match param {
            Param::Games => &mut self.games,
            Param::Seed => &mut self.seed,
            Param::DemoEpisodes => &mut self.demo_episodes,
            Param::DemoShardEpisodes => &mut self.demo_shard_episodes,
            Param::BehaviorCloningEpochs => &mut self.behavior_cloning_epochs,
            Param::Episodes => &mut self.episodes,
            Param::FullGameEpisodes => &mut self.full_game_episodes,
            Param::BatchEpisodes => &mut self.batch_episodes,
            Param::RecruitEvalSeeds => &mut self.recruit_eval_seeds,
            Param::RecruitDistribution => &mut self.recruit_distribution,
            Param::RecruitHoldoutPercent => &mut self.recruit_holdout_percent,
            Param::RecruitSnapshotEvery => &mut self.recruit_snapshot_every,
            Param::RecruitEvalEvery => &mut self.recruit_eval_every,
            Param::RecruitSnapshotEvalSeeds => &mut self.recruit_snapshot_eval_seeds,
            Param::RecruitCombatSamples => &mut self.recruit_combat_samples,
            Param::Seeds => &mut self.seeds,
            Param::Anchors => &mut self.anchors,
            Param::SeatStrategies => &mut self.seat_strategies,
            Param::EvalCoarseSeeds => &mut self.eval_coarse_seeds,
            Param::EvalScreenSeeds => &mut self.eval_screen_seeds,
            Param::EvalTopK => &mut self.eval_top_k,
            Param::FullGameInit => &mut self.full_game_init,
            Param::RecruitMix => &mut self.recruit_mix,
            Param::BuildGuide => &mut self.build_guide,
        }
    }

    pub fn help_open(&self) -> bool {
        self.help_open
    }

    /// 已选势函数，按 [`ShapingMode::ALL`] 的顺序。
    pub fn shapings(&self) -> Vec<ShapingMode> {
        ShapingMode::ALL
            .into_iter()
            .filter(|mode| self.shaping.contains(mode))
            .collect()
    }

    pub fn shaping_selected(&self, mode: ShapingMode) -> bool {
        self.shaping.contains(&mode)
    }

    pub fn reward_shape(&self) -> RewardShapeMode {
        self.reward_shape
    }

    pub fn hero_mode(&self) -> HeroMode {
        self.hero_mode
    }

    pub fn resume_mode(&self) -> ResumeMode {
        self.resume_mode
    }

    pub fn ablate(&self) -> bool {
        self.ablate_features
    }
}

/// 训练列表页状态。
#[derive(Default)]
pub struct TrainData {
    runs: Vec<Value>,
    /// 本卡表指纹的基座状态（`GET /api/base` 响应）。
    base: Value,
    /// 启动训练底部抽屉是否打开。
    start_sheet: bool,
    form: Form,
    /// 启动表单的旧数据候选；打开抽屉时从服务端拉取。
    reuse_options: Vec<StageReuseOptions>,
    /// 旧数据列表读取状态提示。
    reuse_notice: String,
    /// 等待确认删除的基座归档名。
    archive_confirm: Option<String>,
    /// 当前卡表指纹下的实验组记录（含各臂结果）。
    experiments: Vec<Value>,
    /// 实验组启动抽屉是否打开。
    experiment_sheet: bool,
    experiment_form: ExperimentForm,
    runs_seq: u64,
    base_seq: u64,
    experiment_seq: u64,
    reuse_options_seq: u64,
}

impl TrainData {
    pub fn runs(&self) -> &[Value] {
        &self.runs
    }

    pub fn base(&self) -> &Value {
        &self.base
    }

    pub fn base_exists(&self) -> bool {
        self.base.get("exists").and_then(Value::as_bool) == Some(true)
    }

    pub fn base_building(&self) -> bool {
        self.base.get("building").and_then(Value::as_bool) == Some(true)
    }

    /// 基座产物指纹校验结果；无基座或未知时为 `None`。
    pub fn base_valid(&self) -> Option<bool> {
        self.base.get("valid").and_then(Value::as_bool)
    }

    pub fn base_meta(&self) -> &Value {
        &self.base["meta"]
    }

    /// 历史基座归档目录名，按服务端排序。
    pub fn base_archives(&self) -> Vec<String> {
        self.base
            .get("archives")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn archive_confirm(&self) -> Option<&str> {
        self.archive_confirm.as_deref()
    }

    pub fn apply_base(&mut self, base: Value) {
        self.base = base;
    }

    /// 当前卡表指纹下的实验组记录，按创建时间倒序。
    pub fn experiments(&self) -> &[Value] {
        &self.experiments
    }

    pub fn experiment_sheet_open(&self) -> bool {
        self.experiment_sheet
    }

    pub fn experiment_form(&self) -> &ExperimentForm {
        &self.experiment_form
    }

    pub fn experiment_form_mut(&mut self) -> &mut ExperimentForm {
        &mut self.experiment_form
    }

    pub fn open_experiment_sheet(&mut self) {
        self.experiment_sheet = true;
    }

    pub fn close_experiment_sheet(&mut self) {
        self.experiment_sheet = false;
    }

    pub fn add_experiment_arm(&mut self) {
        let index = self.experiment_form.arms.len() + 1;
        self.experiment_form
            .arms
            .push(ExperimentArmForm::new(&format!("arm-{index}")));
    }

    /// 删除一臂；至少保留一臂。
    pub fn remove_experiment_arm(&mut self, index: usize) {
        if self.experiment_form.arms.len() > 1 && index < self.experiment_form.arms.len() {
            self.experiment_form.arms.remove(index);
        }
    }

    /// 实验臂数量。
    pub fn experiment_arm_count(&self) -> usize {
        self.experiment_form.arms.len()
    }

    pub fn apply_experiments(&mut self, experiments: Vec<Value>) {
        self.experiments = experiments;
    }

    /// 组装提交给 `/api/experiments` 的组配置：公共参数 + 各臂覆盖。
    pub fn experiment_body(&self) -> Value {
        let form = &self.experiment_form;
        let mut common = serde_json::Map::new();
        if let Some(shaping) = shaping_tokens(&form.shaping.text) {
            common.insert("shaping".to_string(), json!(shaping));
        }
        common.insert(
            "full_game_episodes".to_string(),
            json!(parse_u32(&form.full_game_episodes.text, 600)),
        );
        common.insert(
            "seeds".to_string(),
            json!(parse_u32(&form.seeds.text, 2000)),
        );
        common.insert(
            "kl_coef".to_string(),
            json!(parse_f64(&form.kl_coef.text, 0.03)),
        );
        let arms: Vec<Value> = form
            .arms
            .iter()
            .map(|arm| {
                let mut overrides = serde_json::Map::new();
                if let Some(shaping) = shaping_tokens(&arm.shaping.text) {
                    overrides.insert("shaping".to_string(), json!(shaping));
                }
                if !arm.kl_coef.text.trim().is_empty() {
                    overrides.insert(
                        "kl_coef".to_string(),
                        json!(parse_f64(&arm.kl_coef.text, 0.03)),
                    );
                }
                if !arm.full_game_episodes.text.trim().is_empty() {
                    overrides.insert(
                        "full_game_episodes".to_string(),
                        json!(parse_u32(&arm.full_game_episodes.text, 600)),
                    );
                }
                let mut entry = serde_json::Map::new();
                let label = arm.label.text.trim();
                if !label.is_empty() {
                    entry.insert("label".to_string(), json!(label));
                }
                entry.insert("overrides".to_string(), Value::Object(overrides));
                Value::Object(entry)
            })
            .collect();
        let mut body = serde_json::Map::new();
        let group_id = form.group_id.text.trim();
        if !group_id.is_empty() {
            body.insert("group_id".to_string(), json!(group_id));
        }
        body.insert("common".to_string(), Value::Object(common));
        body.insert("arms".to_string(), json!(arms));
        Value::Object(body)
    }

    pub fn ask_delete_archive(&mut self, name: String) {
        self.archive_confirm = Some(name);
    }

    pub fn cancel_delete_archive(&mut self) {
        self.archive_confirm = None;
    }

    pub fn start_sheet_open(&self) -> bool {
        self.start_sheet
    }

    pub fn form(&self) -> &Form {
        &self.form
    }

    pub fn form_mut(&mut self) -> &mut Form {
        &mut self.form
    }

    pub fn reuse_notice(&self) -> &str {
        &self.reuse_notice
    }

    /// 某个阶段的旧数据候选；没有该阶段时为空。
    pub fn reuse_options_for(&self, stage_key: &str) -> &[ReuseOption] {
        self.reuse_options
            .iter()
            .find(|stage| stage.stage == stage_key)
            .map(|stage| stage.options.as_slice())
            .unwrap_or(&[])
    }

    /// 某阶段选中的旧数据路径；未选时为空串。
    pub fn reuse_path(&self, stage_key: &str) -> &str {
        reuse_index(stage_key)
            .map(|index| self.form.reuse[index].path.text.trim())
            .unwrap_or("")
    }

    /// 某阶段是否勾选执行。
    pub fn stage_selected(&self, stage_key: &str) -> bool {
        stage_index(stage_key)
            .map(|index| self.form.stages[index])
            .unwrap_or(false)
    }

    /// 打开启动训练抽屉；旧数据候选由调用方随后的动作拉取。
    pub fn open_sheet(&mut self) {
        self.start_sheet = true;
    }

    pub fn close_sheet(&mut self) {
        self.start_sheet = false;
    }

    pub fn apply_runs(&mut self, runs: Vec<Value>) {
        self.runs = runs;
    }

    /// 应用旧数据候选响应。
    pub fn apply_reuse_options(&mut self, options: Vec<StageReuseOptions>) {
        self.reuse_options = options;
        self.reuse_notice.clear();
    }

    /// 旧数据候选读取失败时的提示。
    pub fn set_reuse_notice(&mut self, notice: String) {
        self.reuse_notice = notice;
    }

    /// 展开或收起行级参数说明。
    pub fn toggle_help(&mut self) {
        self.form.help_open = !self.form.help_open;
    }

    /// 切换一个势函数；至少保留一个，全不选时忽略本次操作。
    pub fn toggle_shaping(&mut self, mode: ShapingMode) {
        if self.form.shaping.contains(&mode) {
            if self.form.shaping.len() > 1 {
                self.form.shaping.retain(|selected| *selected != mode);
            }
        } else {
            self.form.shaping.push(mode);
        }
    }

    pub fn set_reward_shape(&mut self, shape: RewardShapeMode) {
        self.form.reward_shape = shape;
    }

    pub fn set_hero_mode(&mut self, mode: HeroMode) {
        self.form.hero_mode = mode;
    }

    pub fn set_resume_mode(&mut self, mode: ResumeMode) {
        self.form.resume_mode = mode;
    }

    pub fn set_ablate(&mut self, enabled: bool) {
        self.form.ablate_features = enabled;
    }

    /// 应用启动参数预设；种子、RUN_ID、座位策略、消融与续跑模式保持不变。
    pub fn apply_preset(&mut self, preset: TrainPreset) {
        let (
            games,
            demos,
            shard,
            epochs,
            episodes,
            full,
            batch,
            recruit,
            seeds,
            coarse,
            screen,
            top_k,
        ) = match preset {
            TrainPreset::Default => (
                "8000", "1000", "250", "8", "5000", "600", "8", "200", "2000", "100", "300", "2",
            ),
            TrainPreset::Smoke => (
                "4000", "800", "200", "8", "1000", "768", "8", "50", "100", "50", "50", "2",
            ),
        };
        self.form.games.text = games.to_string();
        self.form.demo_episodes.text = demos.to_string();
        self.form.demo_shard_episodes.text = shard.to_string();
        self.form.behavior_cloning_epochs.text = epochs.to_string();
        self.form.episodes.text = episodes.to_string();
        self.form.full_game_episodes.text = full.to_string();
        self.form.batch_episodes.text = batch.to_string();
        self.form.recruit_eval_seeds.text = recruit.to_string();
        self.form.seeds.text = seeds.to_string();
        self.form.eval_coarse_seeds.text = coarse.to_string();
        self.form.eval_screen_seeds.text = screen.to_string();
        self.form.eval_top_k.text = top_k.to_string();
        self.form.anchors.text = "heuristic,weak".to_string();
    }

    /// 单阶段的执行勾选；与批量选择同一规则，勾回执行时清空该阶段复用路径。
    pub fn set_stage(&mut self, stage_key: &str, selected: bool) {
        let picks: Vec<i64> = STAGE_OPTIONS
            .iter()
            .enumerate()
            .filter(|(index, option)| {
                if option.key == stage_key {
                    selected
                } else {
                    self.form.stages[*index]
                }
            })
            .map(|(index, _)| index as i64)
            .collect();
        self.set_stages(picks);
    }

    /// 按多选组回传的下标更新阶段选择；启用时清空该阶段旧数据路径。
    pub fn set_stages(&mut self, picks: Vec<i64>) {
        for (index, stage) in STAGE_OPTIONS.iter().enumerate() {
            let now = picks.contains(&(index as i64));
            if now
                && !self.form.stages[index]
                && let Some(reuse) = reuse_index(stage.key)
            {
                self.form.reuse[reuse].path.text.clear();
            }
            self.form.stages[index] = now;
        }
    }

    /// 选某阶段的旧数据；`Some` 写入路径并把该阶段设为不启用，`None` 清空。
    pub fn select_reuse(&mut self, stage_key: &str, path: Option<String>) {
        let Some(reuse) = reuse_index(stage_key) else {
            return;
        };
        match path {
            Some(path) => {
                self.form.reuse[reuse].path.text = path;
                if let Some(index) = stage_index(stage_key) {
                    self.form.stages[index] = false;
                }
            }
            None => self.form.reuse[reuse].path.text.clear(),
        }
    }

    /// 抽屉表单变成请求体；只发送未启用且填了路径的复用项。
    pub fn form_body(&self) -> Value {
        let mut reuse = serde_json::Map::new();
        for (index, stage) in REUSE_STAGES.iter().enumerate() {
            let path = self.form.reuse[index].path.text.trim();
            if !self.stage_selected(stage.stage) && !path.is_empty() {
                reuse.insert(stage.key.to_string(), Value::String(path.to_string()));
            }
        }
        let build_guide = self.form.build_guide.text.trim();
        let build_guide = (!build_guide.is_empty()).then_some(build_guide);
        let stages: Vec<&str> = STAGE_OPTIONS
            .iter()
            .zip(self.form.stages)
            .filter(|(_, selected)| *selected)
            .map(|(stage, _)| stage.key)
            .collect();
        json!({
            "run_id": self.form.run_id.text.trim(),
            "seed": parse_u64(&self.form.seed.text),
            "games": parse_u32(&self.form.games.text, 8000),
            "demo_episodes": parse_u32(&self.form.demo_episodes.text, 1000),
            "demo_shard_episodes": parse_u32(&self.form.demo_shard_episodes.text, 250),
            "behavior_cloning_epochs": parse_u32(&self.form.behavior_cloning_epochs.text, 8),
            "episodes": parse_u32(&self.form.episodes.text, 5000),
            "full_game_episodes": parse_u32(&self.form.full_game_episodes.text, 600),
            "batch_episodes": parse_u32(&self.form.batch_episodes.text, 8),
            "recruit_eval_seeds": parse_u32(&self.form.recruit_eval_seeds.text, 200),
            "recruit_distribution": parse_u32(&self.form.recruit_distribution.text, 2000),
            "recruit_holdout_percent": parse_u32(&self.form.recruit_holdout_percent.text, 20).min(100),
            "recruit_snapshot_every": parse_u32(&self.form.recruit_snapshot_every.text, 0),
            "recruit_eval_every": parse_u32(&self.form.recruit_eval_every.text, 0),
            "recruit_snapshot_eval_seeds": parse_u32(&self.form.recruit_snapshot_eval_seeds.text, 100),
            "recruit_combat_samples": parse_u32(&self.form.recruit_combat_samples.text, 1),
            "recruit_reward_shape": self.form.reward_shape.as_str(),
            "recruit_hero_mode": self.form.hero_mode.as_str(),
            "seeds": parse_u32(&self.form.seeds.text, 2000),
            "anchors": parse_anchors(&self.form.anchors.text),
            "seat_strategies": parse_seat_strategies(&self.form.seat_strategies.text),
            "eval_coarse_seeds": parse_u32(&self.form.eval_coarse_seeds.text, 100),
            "eval_screen_seeds": parse_u32(&self.form.eval_screen_seeds.text, 300),
            "eval_top_k": parse_u32(&self.form.eval_top_k.text, 2),
            "full_game_init": full_game_init_value(&self.form.full_game_init.text),
            "recruit_mix": parse_f64(&self.form.recruit_mix.text, 0.3),
            "build_guide": build_guide,
            "ablate_features": self.form.ablate_features,
            "resume_mode": self.form.resume_mode.as_str(),
            "shaping": self
                .form
                .shapings()
                .iter()
                .map(|mode| mode.as_str())
                .collect::<Vec<_>>(),
            "reuse": Value::Object(reuse),
            "stages": stages,
        })
    }
}

/// 训练列表页的 Action。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// 打开启动训练抽屉（并拉取旧数据候选）。
    OpenStartSheet,
    /// 关闭启动训练抽屉。
    CloseStartSheet,
    /// 打开某条训练记录。
    SelectRun(String),
    /// 刷新记录列表。
    Refresh,
    /// 打开实验组启动抽屉。
    OpenExperimentSheet,
    /// 关闭实验组启动抽屉。
    CloseExperimentSheet,
    /// 增加一臂。
    AddExperimentArm,
    /// 删除一臂。
    RemoveExperimentArm(usize),
    /// 提交实验组。
    StartExperiment,
    /// 触发构建本卡表指纹的基座。
    BuildBase,
    /// 询问是否删除某基座归档。
    AskDeleteArchive(String),
    /// 取消删除基座归档。
    CancelDeleteArchive,
    /// 删除基座归档。
    ConfirmDeleteArchive,
    /// 展开或收起行级参数说明。
    ToggleHelp,
    /// 应用参数预设。
    ApplyPreset(TrainPreset),
    /// 单阶段执行勾选。
    SetStage(&'static str, bool),
    /// 批量阶段勾选（多选组回传下标）。
    SetStages(Vec<i64>),
    /// 选某阶段的旧数据。
    SelectReuse(&'static str, Option<String>),
    /// 特征消融开关。
    SetAblate(bool),
    /// 势函数多选：勾选或取消一个。
    ToggleShaping(ShapingMode),
    /// 单座位构筑 combat 奖励塑形口径。
    SetRewardShape(RewardShapeMode),
    /// 单座位构筑英雄抽样口径。
    SetHeroMode(HeroMode),
    /// 续跑模式。
    SetResumeMode(ResumeMode),
    /// 用当前表单启动训练。
    StartRun,
}

/// 训练列表页的写入口。
pub fn dispatch(host: &mut RattuneAppHost<AppState>, action: Action) {
    dispatch_in(&mut host.state, action);
}

/// 写入口的宿主无关形式；边缘拖动等拿不到 host 的回调走这里。
pub fn dispatch_in(state: &mut AppState, action: Action) {
    match action {
        Action::OpenStartSheet => open_sheet(state),
        Action::CloseStartSheet => state.train_mut().close_sheet(),
        Action::SelectRun(run_id) => commands::open_run(state, run_id),
        Action::Refresh => reload_runs(state),
        Action::OpenExperimentSheet => state.train_mut().open_experiment_sheet(),
        Action::CloseExperimentSheet => state.train_mut().close_experiment_sheet(),
        Action::AddExperimentArm => state.train_mut().add_experiment_arm(),
        Action::RemoveExperimentArm(index) => state.train_mut().remove_experiment_arm(index),
        Action::StartExperiment => commands::start_experiment(state),
        Action::BuildBase => commands::build_base(state),
        Action::AskDeleteArchive(name) => state.train_mut().ask_delete_archive(name),
        Action::CancelDeleteArchive => state.train_mut().cancel_delete_archive(),
        Action::ConfirmDeleteArchive => {
            if let Some(name) = state.train_mut().archive_confirm().map(str::to_string) {
                commands::delete_base_archive(state, name);
            }
        }
        Action::ToggleHelp => state.train_mut().toggle_help(),
        Action::ApplyPreset(preset) => state.train_mut().apply_preset(preset),
        Action::SetStage(key, selected) => state.train_mut().set_stage(key, selected),
        Action::SetStages(picks) => state.train_mut().set_stages(picks),
        Action::SelectReuse(key, path) => state.train_mut().select_reuse(key, path),
        Action::SetAblate(enabled) => state.train_mut().set_ablate(enabled),
        Action::ToggleShaping(shaping) => state.train_mut().toggle_shaping(shaping),
        Action::SetRewardShape(shape) => state.train_mut().set_reward_shape(shape),
        Action::SetHeroMode(mode) => state.train_mut().set_hero_mode(mode),
        Action::SetResumeMode(mode) => state.train_mut().set_resume_mode(mode),
        Action::StartRun => start_run(state),
    }
}

/// 打开抽屉并刷新旧数据候选。
fn open_sheet(state: &mut AppState) {
    state.train_mut().open_sheet();
    reload_reuse_options(state);
}

/// 按当前服务端地址拉取训练记录与基座状态；过期响应按序号丢弃。
pub fn reload_runs(state: &mut AppState) {
    reload_base(state);
    reload_experiments(state);
    let (base, token) = (state.base(), state.effective_token());
    state.train_mut().runs_seq += 1;
    let seq = state.train().runs_seq;
    let _ = state.spawn_update(move || {
        let result = api::get(&base, &token, "/api/runs");
        Box::new(move |state: &mut AppState| {
            if state.train().runs_seq != seq {
                return;
            }
            match result {
                Ok(value) => {
                    state
                        .train_mut()
                        .apply_runs(value.as_array().cloned().unwrap_or_default());
                    state.set_connected(true);
                    state.clear_error();
                }
                Err(error) => {
                    state.set_connected(false);
                    state.set_error(error);
                }
            }
        })
    });
}

/// 拉取本卡表指纹的基座状态（存在、构建中、产物指纹与归档列表）。
pub fn reload_base(state: &mut AppState) {
    let (base, token) = (state.base(), state.effective_token());
    state.train_mut().base_seq += 1;
    let seq = state.train().base_seq;
    let _ = state.spawn_update(move || {
        let result = api::get(&base, &token, "/api/base");
        Box::new(move |state: &mut AppState| {
            if state.train().base_seq != seq {
                return;
            }
            if let Ok(value) = result {
                state.train_mut().apply_base(value);
            }
        })
    });
}

/// 拉取当前卡表指纹下的实验组记录。
pub fn reload_experiments(state: &mut AppState) {
    let (base, token) = (state.base(), state.effective_token());
    state.train_mut().experiment_seq += 1;
    let seq = state.train().experiment_seq;
    let _ = state.spawn_update(move || {
        let result = api::get(&base, &token, "/api/experiments");
        Box::new(move |state: &mut AppState| {
            if state.train().experiment_seq != seq {
                return;
            }
            if let Ok(value) = result {
                let items = value
                    .get("items")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                state.train_mut().apply_experiments(items);
            }
        })
    });
}

/// 拉取启动表单的旧数据候选；打开抽屉时调用。
pub fn reload_reuse_options(state: &mut AppState) {
    let (base, token) = (state.base(), state.effective_token());
    state.train_mut().reuse_options_seq += 1;
    let seq = state.train().reuse_options_seq;
    let _ = state.spawn_update(move || {
        let result = api::get(&base, &token, "/api/reuse-options");
        Box::new(move |state: &mut AppState| {
            if state.train().reuse_options_seq != seq {
                return;
            }
            match result {
                Ok(value) => {
                    let options = parse_reuse_options(&value);
                    state.train_mut().apply_reuse_options(options);
                }
                Err(error) => state
                    .train_mut()
                    .set_reuse_notice(format!("读取旧数据列表失败：{error}")),
            }
        })
    });
}

/// 用当前表单启动训练；成功后进入新 run 的记录页并收起抽屉。
fn start_run(state: &mut AppState) {
    let body = state.train().form_body();
    commands::start_run(state, body);
}

/// 停机前的在途请求可能晚到；递增序号让它们的结果失效。
pub fn invalidate(state: &mut AppState) {
    let train = state.train_mut();
    train.runs_seq += 1;
    train.base_seq += 1;
    train.experiment_seq += 1;
    train.reuse_options_seq += 1;
}

/// 初始化来源取值；空白回落到默认 `recruit`。
fn full_game_init_value(text: &str) -> &str {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        "recruit"
    } else {
        trimmed
    }
}

fn parse_f64(text: &str, fallback: f64) -> f64 {
    text.trim().parse().unwrap_or(fallback)
}

fn parse_u32(text: &str, fallback: u32) -> u32 {
    text.trim().parse().unwrap_or(fallback)
}

fn parse_u64(text: &str) -> u64 {
    text.trim().parse().unwrap_or(0)
}

fn parse_anchors(text: &str) -> Vec<String> {
    let anchors: Vec<String> = text
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect();
    if anchors.is_empty() {
        vec!["heuristic".to_string()]
    } else {
        anchors
    }
}

/// 把表单里的座位策略文本（分号分隔的 `座位=策略[,策略...]`）解析成服务端参数数组。
fn parse_seat_strategies(text: &str) -> Vec<String> {
    text.split(';')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn train() -> TrainData {
        TrainData::default()
    }

    #[test]
    fn form_body_has_defaults() {
        let body = train().form_body();
        assert_eq!(body["games"], 8000);
        assert_eq!(body["behavior_cloning_epochs"], 8);
        assert_eq!(body["full_game_episodes"], 600);
        assert_eq!(body["anchors"][0], "heuristic");
        assert_eq!(body["anchors"][1], "weak");
        assert_eq!(
            body["seat_strategies"],
            serde_json::json!([
                "0=current",
                "1=current",
                "2=current",
                "3=heuristic",
                "4=league",
                "5=league",
                "6=league",
                "7=league"
            ])
        );
        assert_eq!(body["run_id"], "");
        assert_eq!(
            body["shaping"],
            serde_json::json!(["rule", "enhanced", "guide"])
        );
        assert_eq!(body["build_guide"], DEFAULT_BUILD_GUIDE);
        assert_eq!(body["reuse"], serde_json::json!({}));
        assert_eq!(body["stages"].as_array().map(Vec::len), Some(7));
        assert_eq!(body["stages"][0], "board-pairs");
        assert_eq!(body["stages"][6], "eval");
    }

    #[test]
    fn form_body_sends_selected_shapings() {
        let mut train = train();
        train.toggle_shaping(ShapingMode::Guide);
        assert_eq!(
            train.form_body()["shaping"],
            serde_json::json!(["rule", "enhanced"])
        );
        train.toggle_shaping(ShapingMode::Rule);
        assert_eq!(
            train.form_body()["shaping"],
            serde_json::json!(["enhanced"])
        );
        // 全不选时保留最后一个，势函数列表不能为空。
        train.toggle_shaping(ShapingMode::Enhanced);
        assert_eq!(
            train.form_body()["shaping"],
            serde_json::json!(["enhanced"])
        );
        assert!(train.form().shaping_selected(ShapingMode::Enhanced));
        assert!(!train.form().shaping_selected(ShapingMode::Guide));
    }

    #[test]
    fn form_body_sends_guide_shaping_and_path() {
        let mut train = train();
        // 默认已选构筑指引型并预填路径；加选学习型后仍保留。
        train.toggle_shaping(ShapingMode::Learned);
        train.form_mut().field_mut(Param::BuildGuide).text =
            "  output/ai-guides/build-guide.json  ".to_string();
        let body = train.form_body();
        assert_eq!(
            body["shaping"],
            serde_json::json!(["rule", "enhanced", "learned", "guide"])
        );
        assert_eq!(body["build_guide"], "output/ai-guides/build-guide.json");
    }

    #[test]
    fn default_preset_restores_tuned_defaults() {
        let mut train = train();
        train.apply_preset(TrainPreset::Smoke);
        train.apply_preset(TrainPreset::Default);
        let body = train.form_body();
        assert_eq!(body["behavior_cloning_epochs"], 8);
        assert_eq!(body["full_game_episodes"], 600);
        assert_eq!(body["episodes"], 5000);
        assert_eq!(body["seeds"], 2000);
    }

    #[test]
    fn form_body_sends_selected_stages_only() {
        let mut train = train();
        train.set_stages(vec![0, 2, 6]);
        assert_eq!(
            train.form_body()["stages"],
            serde_json::json!(["board-pairs", "teacher-demos", "eval"])
        );
    }

    #[test]
    fn form_body_sends_reuse_only_for_unselected_non_empty() {
        let mut train = train();
        // 取消棋盘对：只有未勾选且路径非空的阶段才发送复用。
        train.set_stages(vec![1, 2, 3, 4, 5, 6, 7, 8, 9]);
        train.select_reuse("board-pairs", None);
        train.form.reuse[0].path.text = "/old/run/board-value/pairs.jsonl".to_string();
        train.form.reuse[2].path.text = "/old/run".to_string();
        train.form.reuse[4].path.text = "   ".to_string();
        let body = train.form_body();
        assert_eq!(
            body["reuse"]["board_pairs"],
            "/old/run/board-value/pairs.jsonl"
        );
        assert!(body["reuse"].get("teacher_demos").is_none());
        assert!(body["reuse"].get("recruit").is_none());
    }

    #[test]
    fn reselecting_stage_clears_reuse_path() {
        let mut train = train();
        train.set_stages(vec![1, 2, 3, 4, 5, 6, 7, 8, 9]);
        train.select_reuse("board-pairs", Some("/old/run".to_string()));
        assert!(!train.stage_selected("board-pairs"));
        assert_eq!(train.reuse_path("board-pairs"), "/old/run");
        train.set_stages(vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert!(train.stage_selected("board-pairs"));
        assert!(train.reuse_path("board-pairs").is_empty());
    }

    #[test]
    fn selecting_old_data_unselects_stage_and_clears_on_stop() {
        let mut train = train();
        train.select_reuse(
            "board-pairs",
            Some("/old/board-value/pairs.jsonl".to_string()),
        );
        assert!(!train.stage_selected("board-pairs"), "选旧数据后阶段不启用");
        let body = train.form_body();
        assert_eq!(body["reuse"]["board_pairs"], "/old/board-value/pairs.jsonl");
        assert!(
            !body["stages"]
                .as_array()
                .is_some_and(|stages| stages.iter().any(|stage| stage == "board-pairs"))
        );

        train.select_reuse("board-pairs", None);
        assert!(train.reuse_path("board-pairs").is_empty());
        assert!(!train.stage_selected("board-pairs"), "不共用即跳过");
        assert!(train.form_body()["reuse"].get("board_pairs").is_none());
    }

    #[test]
    fn parse_reuse_options_reads_stage_candidates() {
        let value = serde_json::json!({
            "catalog_hash": "abc",
            "stages": [
                {"stage": "full-game", "name": "八人完整对局", "options": [
                    {"run_id": "s15", "created_at": "2026-12-11 10:00:00", "path": "/a/full-game"},
                    {"run_id": "s14", "created_at": "2026-12-10 10:00:00", "path": "/b/full-game"}
                ]},
                {"stage": "report", "name": "报告", "options": []}
            ]
        });
        let stages = parse_reuse_options(&value);
        assert_eq!(stages.len(), 2);
        assert_eq!(stages[0].stage(), "full-game");
        assert_eq!(stages[0].options().len(), 2);
        assert_eq!(stages[0].options()[0].run_id(), "s15");
        assert_eq!(stages[0].options()[0].path(), "/a/full-game");
        assert!(stages[1].options().is_empty());
        assert!(parse_reuse_options(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn smoke_preset_minimizes_params() {
        let mut train = train();
        train.apply_preset(TrainPreset::Smoke);
        let body = train.form_body();
        assert_eq!(body["games"], 4000);
        assert_eq!(body["demo_episodes"], 800);
        assert_eq!(body["demo_shard_episodes"], 200);
        assert_eq!(body["behavior_cloning_epochs"], 8);
        assert_eq!(body["episodes"], 1000);
        assert_eq!(body["full_game_episodes"], 768);
        assert_eq!(body["seeds"], 100);
        assert_eq!(body["eval_coarse_seeds"], 50);
        assert_eq!(body["eval_screen_seeds"], 50);
        assert_eq!(body["eval_top_k"], 2);
        assert_eq!(body["anchors"][0], "heuristic");
    }

    #[test]
    fn seat_strategies_parse_semicolon_separated_entries() {
        assert_eq!(parse_seat_strategies(" "), Vec::<String>::new());
        assert_eq!(
            parse_seat_strategies("0=heuristic; 2=current,league ;;7=random"),
            vec![
                "0=heuristic".to_string(),
                "2=current,league".to_string(),
                "7=random".to_string(),
            ]
        );
        let mut train = train();
        train.form_mut().field_mut(Param::SeatStrategies).text = "0=heuristic".to_string();
        assert_eq!(
            train.form_body()["seat_strategies"],
            serde_json::json!(["0=heuristic"])
        );
    }

    #[test]
    fn anchors_ignore_empty() {
        assert_eq!(parse_anchors(" , "), vec!["heuristic".to_string()]);
        assert_eq!(
            parse_anchors("heuristic, weak"),
            vec!["heuristic".to_string(), "weak".to_string()]
        );
    }

    #[test]
    fn base_status_accessors_and_archive_confirm() {
        let mut train = train();
        assert!(!train.base_exists());
        assert!(train.base_archives().is_empty());
        train.apply_base(json!({
            "catalog_hash": "abc",
            "exists": true,
            "building": false,
            "valid": true,
            "meta": {"catalog_hash": "abc"},
            "archives": ["base.old-20261224-100000"]
        }));
        assert!(train.base_exists());
        assert!(!train.base_building());
        assert_eq!(train.base_valid(), Some(true));
        assert_eq!(train.base_meta()["catalog_hash"], "abc");
        assert_eq!(
            train.base_archives(),
            vec!["base.old-20261224-100000".to_string()]
        );
        train.ask_delete_archive("base.old-20261224-100000".to_string());
        assert_eq!(train.archive_confirm(), Some("base.old-20261224-100000"));
        train.cancel_delete_archive();
        assert!(train.archive_confirm().is_none());
    }

    #[test]
    fn numbers_fall_back() {
        assert_eq!(parse_u32("x", 7), 7);
        assert_eq!(parse_u32("12", 7), 12);
        assert_eq!(parse_u64("9"), 9);
        assert_eq!(parse_f64("x", 1.5), 1.5);
        assert_eq!(parse_f64("0.4", 1.5), 0.4);
    }

    #[test]
    fn experiment_body_builds_common_and_arm_overrides() {
        let mut train = train();
        train.open_experiment_sheet();
        assert!(train.experiment_sheet_open());
        let body = train.experiment_body();
        assert_eq!(
            body["common"],
            json!({
                "shaping": ["enhanced", "rule"],
                "full_game_episodes": 600,
                "seeds": 2000,
                "kl_coef": 0.03
            })
        );
        assert_eq!(body["arms"].as_array().map(Vec::len), Some(2));
        assert_eq!(body["arms"][0]["label"], "baseline");
        assert_eq!(body["arms"][0]["overrides"], json!({}));

        train.experiment_form_mut().group_id_mut().text = " exp-demo ".to_string();
        let form = train.experiment_form_mut();
        form.arm_mut(1).shaping_mut().text = "rule".to_string();
        form.arm_mut(1).kl_coef_mut().text = "0.01".to_string();
        form.arm_mut(1).full_game_episodes_mut().text = "300".to_string();
        let body = train.experiment_body();
        assert_eq!(body["group_id"], "exp-demo");
        assert_eq!(
            body["arms"][1]["overrides"],
            json!({
                "shaping": ["rule"],
                "kl_coef": 0.01,
                "full_game_episodes": 300
            })
        );
        train.add_experiment_arm();
        assert_eq!(train.experiment_arm_count(), 3);
        assert_eq!(train.experiment_form().arm(2).label().text, "arm-3");
        train.remove_experiment_arm(2);
        train.remove_experiment_arm(1);
        train.remove_experiment_arm(0);
        assert_eq!(train.experiment_arm_count(), 1, "至少保留一臂");
    }

    #[test]
    fn experiment_arms_sort_desc_and_gate_marks_pass() {
        let group = json!({
            "arms": [
                {"label": "low", "advantage": 0.10, "ci": 0.05},
                {"label": "pending", "advantage": null, "ci": null},
                {"label": "high", "advantage": 0.42, "ci": 0.11}
            ]
        });
        let sorted = experiment_arms_sorted(&group);
        let labels: Vec<&str> = sorted
            .iter()
            .map(|arm| arm["label"].as_str().unwrap_or(""))
            .collect();
        assert_eq!(labels, vec!["high", "low", "pending"]);
        assert!(arm_passes_gate(Some(0.42), Some(0.11)));
        assert!(!arm_passes_gate(Some(0.29), Some(0.05)), "优势未达 +0.3");
        assert!(!arm_passes_gate(Some(0.35), Some(0.40)), "置信区间跨 0");
        assert!(!arm_passes_gate(None, None));
        assert_eq!(overrides_summary(&json!({})), "继承公共参数");
        assert_eq!(
            overrides_summary(&json!({"shaping": ["rule"], "kl_coef": 0.0})),
            "kl_coef=0.0 · shaping=[\"rule\"]"
        );
    }
}
