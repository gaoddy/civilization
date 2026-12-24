//! 训练管理服务端的数据结构：run 元信息、阶段状态、逐局明细与报告。
//!
//! 这些类型同时是磁盘格式（`run-meta.json`、`stages/*.json`、`*-games.jsonl`）
//! 与 REST 响应的契约；字段改名会破坏旧 run 的只读展示。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 磁盘与接口共用的 schema 版本。
pub const SCHEMA_VERSION: u32 = 1;

/// 续跑模式：决定中断后从阶段起点重跑，还是保留阶段目录从检查点续训。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResumeMode {
    /// 清空该阶段目录，从阶段起点重跑（默认）。
    #[default]
    RestartStage,
    /// 保留该阶段目录，从 `checkpoint.safetensors` 续训并补剩余局数。
    ///
    /// 只有单座位构筑与八人完整对局支持；其他阶段或缺少检查点/进度记录时续跑直接报错。
    ContinueStage,
}

impl ResumeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RestartStage => "restart-stage",
            Self::ContinueStage => "continue-stage",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "restart-stage" => Some(Self::RestartStage),
            "continue-stage" => Some(Self::ContinueStage),
            _ => None,
        }
    }

    /// 客户端与提示文案用的中文名。
    pub fn label(self) -> &'static str {
        match self {
            Self::RestartStage => "重跑本阶段",
            Self::ContinueStage => "阶段内续训",
        }
    }
}

/// 单座位构筑 combat 奖励塑形口径；与 `ai-train --reward-shape` 取值一致。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecruitRewardShape {
    #[default]
    Binary,
    Margin,
}

impl RecruitRewardShape {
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
}

/// 单座位构筑英雄抽样口径；与 `ai-train --hero-mode` 取值一致。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecruitHeroMode {
    #[default]
    Uniform,
    Random,
}

impl RecruitHeroMode {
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
}

/// 势函数塑形口径；与 `ai-train --shaping` 取值一致。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shaping {
    /// 规则型：棋盘槽卡牌价值均值（仅作对照）。
    Rule,
    /// 增强规则型：棋盘 + 手牌 + 可购商店 − 闲置金币（默认）。
    #[default]
    Enhanced,
    /// 学习型：棋盘估值价值头；用于消融对照。
    Learned,
    /// 构筑指引型：棋盘与最强组合核心随从的匹配度（按随从等级衡量时代就绪度）。
    Guide,
}

impl Shaping {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "rule" => Some(Self::Rule),
            "enhanced" => Some(Self::Enhanced),
            "learned" => Some(Self::Learned),
            "guide" => Some(Self::Guide),
            _ => None,
        }
    }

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
}

/// 各阶段复用已有产物的来源路径；空字符串或缺失表示不复用。
///
/// 路径直接引用旧 run，不复制；字段名与阶段 key 一一对应（`-` 换成 `_`）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReuseParams {
    pub board_pairs: Option<String>,
    pub board_value: Option<String>,
    pub teacher_demos: Option<String>,
    pub behavior_cloning: Option<String>,
    pub recruit: Option<String>,
    pub full_game: Option<String>,
}

impl ReuseParams {
    /// 取某阶段的复用路径；空白字符串视为未配置。
    pub fn source(&self, stage: &str) -> Option<&str> {
        let value = match stage {
            "board-pairs" => self.board_pairs.as_deref(),
            "board-value" => self.board_value.as_deref(),
            "teacher-demos" => self.teacher_demos.as_deref(),
            "behavior-cloning" => self.behavior_cloning.as_deref(),
            "recruit" => self.recruit.as_deref(),
            "full-game" => self.full_game.as_deref(),
            _ => None,
        };
        value.map(str::trim).filter(|text| !text.is_empty())
    }

    /// 是否配置了任一阶段的复用。
    pub fn is_empty(&self) -> bool {
        [
            "board-pairs",
            "board-value",
            "teacher-demos",
            "behavior-cloning",
            "recruit",
            "full-game",
        ]
        .iter()
        .all(|stage| self.source(stage).is_none())
    }
}

/// 八人完整对局的初始化权重来源。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FullGameInit {
    /// 单座位构筑权重（默认）。
    #[default]
    Recruit,
    /// 行为克隆权重：跳过单座位构筑，从行为克隆起跑。
    BehaviorCloning,
    /// 棋盘估值权重：无行为克隆与单座位构筑时的起点。
    BoardValue,
}

impl FullGameInit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recruit => "recruit",
            Self::BehaviorCloning => "behavior-cloning",
            Self::BoardValue => "board-value",
        }
    }
}

/// 启动训练的参数；重启时唯一参数来源。
///
/// 严格拒绝未知字段：新增参数必须同时改客户端表单与阶段拼装，
/// 不能让拼错的键在重启时静默漂移。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunParams {
    #[serde(default)]
    pub seed: u64,
    #[serde(default = "default_games")]
    pub games: u32,
    #[serde(default = "default_demo_episodes")]
    pub demo_episodes: u32,
    #[serde(default = "default_demo_shard_episodes")]
    pub demo_shard_episodes: u32,
    #[serde(default = "default_behavior_cloning_epochs")]
    pub behavior_cloning_epochs: u32,
    #[serde(default = "default_episodes")]
    pub episodes: u32,
    #[serde(default = "default_full_game_episodes")]
    pub full_game_episodes: u32,
    #[serde(default = "default_batch_episodes")]
    pub batch_episodes: u32,
    #[serde(default = "default_recruit_eval_seeds")]
    pub recruit_eval_seeds: u32,
    #[serde(default = "default_recruit_distribution")]
    pub recruit_distribution: u32,
    /// holdout 棋盘百分比；`0` 表示不切分。
    #[serde(default = "default_recruit_holdout_percent")]
    pub recruit_holdout_percent: u32,
    /// 每多少局保存快照；`0` 表示不保存。
    #[serde(default)]
    pub recruit_snapshot_every: u32,
    /// 每多少局评测并写曲线；`0` 表示只在结束时评测。
    #[serde(default)]
    pub recruit_eval_every: u32,
    #[serde(default = "default_recruit_snapshot_eval_seeds")]
    pub recruit_snapshot_eval_seeds: u32,
    #[serde(default = "default_recruit_combat_samples")]
    pub recruit_combat_samples: u32,
    #[serde(default)]
    pub recruit_reward_shape: RecruitRewardShape,
    #[serde(default)]
    pub recruit_hero_mode: RecruitHeroMode,
    #[serde(default = "default_seeds")]
    pub seeds: u32,
    #[serde(default = "default_anchors")]
    pub anchors: Vec<String>,
    /// 按座位覆盖完整对局对手/学习策略；每项 `座位=策略[,策略...]`，座位 0..7，
    /// 策略支持 `current`/`league`/`heuristic`/`weak_greedy`/`random`。
    /// 默认写满 8 个座位：0..2 为 current（与默认三个势函数对应）、3 为 heuristic、4..7 为 league。
    #[serde(default = "default_seat_strategies")]
    pub seat_strategies: Vec<String>,
    /// 评测粗筛种子数：全部快照与训练终点先用该种子做启发式评测。
    #[serde(default = "default_eval_coarse_seeds")]
    pub eval_coarse_seeds: u32,
    /// 评测复筛种子数：粗筛前 k 个检查点用该种子复评。
    #[serde(default = "default_eval_screen_seeds")]
    pub eval_screen_seeds: u32,
    /// 粗筛后进入复筛的检查点数。
    #[serde(default = "default_eval_top_k")]
    pub eval_top_k: u32,
    #[serde(default)]
    pub ablate_features: bool,
    /// 中断后默认使用的续跑模式；手动续跑可以为本次覆盖，不写回。
    #[serde(default)]
    pub resume_mode: ResumeMode,
    /// 按阶段复用已有 run 的产物；缺省全部重新生成。
    #[serde(default)]
    pub reuse: ReuseParams,
    /// 势函数列表：每个 `current` 座位各用一个；与 `ai-train --shaping` 取值一致。
    ///
    /// 旧 `run-meta.json` 写的是单个字符串，读取时按单元素列表处理。
    #[serde(
        default = "default_shapings",
        deserialize_with = "deserialize_shapings"
    )]
    pub shaping: Vec<Shaping>,
    /// 本次要执行的阶段 key；`None` 表示旧 run 未记录选择，按复用字段推导。
    ///
    /// 数组只表达集合，执行顺序固定按 `STAGE_KEYS`；执行与复用互斥。
    #[serde(default = "default_stages", skip_serializing_if = "Option::is_none")]
    pub stages: Option<Vec<String>>,
    /// 八人完整对局 PPO 相对行为克隆参考策略的经济动作类别下限惩罚系数。
    ///
    /// `0` 关闭；参考策略固定为行为克隆阶段产物，只约束出售 / 刷新 / 升时代
    /// 类别概率不低于参考概率的固定比例，防止类别灭绝而不强迫分布对齐。
    #[serde(default = "default_kl_coef")]
    pub kl_coef: f32,
    /// 八人完整对局的初始化权重来源。
    #[serde(default)]
    pub full_game_init: FullGameInit,
    /// 八人完整对局训练里单座位构筑局占比；与 `ai-train --recruit-mix` 一致。
    #[serde(default = "default_recruit_mix")]
    pub recruit_mix: f32,
    /// 构筑指引 JSON 路径（仓库根相对或绝对）；`full-game` 的 `shaping` 含
    /// `guide` 时必填，由 `python -m train.build_guide` 从逐局明细生成。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_guide: Option<String>,
}

impl RunParams {
    /// 某阶段是否在本次执行范围内。
    ///
    /// 旧 `run-meta.json` 没有 `stages` 时沿用旧语义：配了复用来源的阶段跳过，其余执行。
    pub fn stage_selected(&self, key: &str) -> bool {
        match &self.stages {
            Some(stages) => stages.iter().any(|stage| stage == key),
            None => self.reuse.source(key).is_none(),
        }
    }
}

/// 全部阶段 key；新建 run 的默认选择。
pub fn all_stages() -> Vec<String> {
    STAGE_KEYS.iter().map(|key| (*key).to_string()).collect()
}

fn default_stages() -> Option<Vec<String>> {
    Some(all_stages())
}

fn default_games() -> u32 {
    8000
}
fn default_demo_episodes() -> u32 {
    1000
}
fn default_demo_shard_episodes() -> u32 {
    250
}
fn default_behavior_cloning_epochs() -> u32 {
    8
}
fn default_episodes() -> u32 {
    5000
}
fn default_full_game_episodes() -> u32 {
    600
}
fn default_batch_episodes() -> u32 {
    8
}
fn default_recruit_eval_seeds() -> u32 {
    200
}
fn default_recruit_distribution() -> u32 {
    2000
}
fn default_recruit_holdout_percent() -> u32 {
    20
}
fn default_recruit_snapshot_eval_seeds() -> u32 {
    100
}
fn default_recruit_combat_samples() -> u32 {
    1
}
fn default_seeds() -> u32 {
    2000
}
fn default_anchors() -> Vec<String> {
    vec!["heuristic".to_string(), "weak".to_string()]
}
/// 默认座位策略：显式列满 8 个座位，座位 0..2 学当前策略、座位 3 启发式、其余走联盟。
fn default_seat_strategies() -> Vec<String> {
    vec![
        "0=current".to_string(),
        "1=current".to_string(),
        "2=current".to_string(),
        "3=heuristic".to_string(),
        "4=league".to_string(),
        "5=league".to_string(),
        "6=league".to_string(),
        "7=league".to_string(),
    ]
}
fn default_eval_coarse_seeds() -> u32 {
    100
}
fn default_eval_screen_seeds() -> u32 {
    300
}
fn default_eval_top_k() -> u32 {
    2
}
fn default_kl_coef() -> f32 {
    0.03
}
fn default_recruit_mix() -> f32 {
    0.3
}
/// 默认势函数列表：与 `ai-train` 内置默认一致，每个 `current` 座位各用一个。
fn default_shapings() -> Vec<Shaping> {
    vec![Shaping::Enhanced, Shaping::Rule]
}

/// 读取势函数列表：接受数组（当前格式）与单个字符串（旧 `run-meta.json`）。
fn deserialize_shapings<'de, D>(deserializer: D) -> Result<Vec<Shaping>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(Shaping),
        Many(Vec<Shaping>),
    }
    Ok(match OneOrMany::deserialize(deserializer)? {
        OneOrMany::One(shaping) => vec![shaping],
        OneOrMany::Many(shapings) => shapings,
    })
}

/// 势函数列表的校验与规范化：空列表报错；返回可透传给 `ai-train --shaping` 的逗号分隔串。
pub fn parse_shapings(shapings: &[Shaping]) -> Result<String, String> {
    if shapings.is_empty() {
        return Err("势函数列表为空：至少需要一个势函数".to_string());
    }
    Ok(shapings
        .iter()
        .map(|shaping| shaping.as_str())
        .collect::<Vec<_>>()
        .join(","))
}

impl Default for RunParams {
    fn default() -> Self {
        Self {
            seed: 0,
            games: default_games(),
            demo_episodes: default_demo_episodes(),
            demo_shard_episodes: default_demo_shard_episodes(),
            behavior_cloning_epochs: default_behavior_cloning_epochs(),
            episodes: default_episodes(),
            full_game_episodes: default_full_game_episodes(),
            batch_episodes: default_batch_episodes(),
            recruit_eval_seeds: default_recruit_eval_seeds(),
            recruit_distribution: default_recruit_distribution(),
            recruit_holdout_percent: default_recruit_holdout_percent(),
            recruit_snapshot_every: 0,
            recruit_eval_every: 0,
            recruit_snapshot_eval_seeds: default_recruit_snapshot_eval_seeds(),
            recruit_combat_samples: default_recruit_combat_samples(),
            recruit_reward_shape: RecruitRewardShape::default(),
            recruit_hero_mode: RecruitHeroMode::default(),
            seeds: default_seeds(),
            anchors: default_anchors(),
            seat_strategies: default_seat_strategies(),
            eval_coarse_seeds: default_eval_coarse_seeds(),
            eval_screen_seeds: default_eval_screen_seeds(),
            eval_top_k: default_eval_top_k(),
            ablate_features: false,
            resume_mode: ResumeMode::default(),
            reuse: ReuseParams::default(),
            shaping: default_shapings(),
            stages: default_stages(),
            kl_coef: default_kl_coef(),
            full_game_init: FullGameInit::default(),
            recruit_mix: default_recruit_mix(),
            build_guide: None,
        }
    }
}

/// 校验并规范化座位策略配置：每项 `座位=策略[,策略...]`，座位 0..7，
/// 策略只允许 `current`/`league`/`heuristic`/`weak_greedy`/`random`；返回可透传
/// 给 `ai-train --seat-strategy` 的规范字符串。
pub fn parse_seat_strategies(specs: &[String]) -> Result<Vec<String>, String> {
    let mut normalized = Vec::with_capacity(specs.len());
    for spec in specs {
        let (seat_text, strategies_text) = spec
            .split_once('=')
            .ok_or_else(|| format!("座位策略需要 <座位>=<策略[,策略...]> 形式：{spec}"))?;
        let seat: u8 = seat_text
            .trim()
            .parse()
            .map_err(|_| format!("座位策略的座位不是整数：{seat_text}"))?;
        if seat >= 8 {
            return Err(format!("座位策略的座位超出范围 0..8：{seat}"));
        }
        let mut strategies = Vec::new();
        for token in strategies_text.split(',') {
            let token = token.trim();
            if !matches!(
                token,
                "current" | "league" | "heuristic" | "weak_greedy" | "random"
            ) {
                return Err(format!(
                    "未知座位策略 {token}，只支持 current、league、heuristic、weak_greedy、random"
                ));
            }
            strategies.push(token.to_string());
        }
        if strategies.is_empty() {
            return Err(format!("座位策略至少需要一个候选：{spec}"));
        }
        normalized.push(format!("{seat}={}", strategies.join(",")));
    }
    Ok(normalized)
}

/// 一次训练 run 的元信息，`train-data/<卡表指纹>/<run_id>/run-meta.json`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunMeta {
    pub schema: u32,
    pub run_id: String,
    /// 产出与可复用范围所属的卡表指纹。
    #[serde(default)]
    pub catalog_hash: String,
    /// 本次 run 的启用集合指纹；不参与产物目录分层，只用于分辨启用集合。
    #[serde(default)]
    pub enabled_catalog_hash: String,
    pub created_at: String,
    pub commit: String,
    pub repo_root: String,
    pub ai_train_bin: String,
    pub pid: u32,
    pub pgid: u32,
    pub log: String,
    pub restart_count: u32,
    pub last_restart_at: Option<String>,
    pub params: RunParams,
    /// 所属实验组编号（fan-out 成员 run 的反向关联）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub experiment_group: Option<String>,
}

/// fan-out 实验组提交配置：公共参数 + 各臂覆盖参数。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperimentConfig {
    /// 实验组编号；缺省生成 `exp-<YYYYMMDD-HHMMSS>`。
    #[serde(default)]
    pub group_id: Option<String>,
    /// 公共参数（RunParams 字段子集）；缺省按默认预设，`stages` 缺省为分支阶段 `full-game`、`eval`。
    #[serde(default)]
    pub common: Value,
    /// 各臂配置，按提交顺序串行执行。
    pub arms: Vec<ExperimentArmConfig>,
}

/// 单个实验臂的提交配置。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperimentArmConfig {
    /// 臂标签；缺省 `arm-<序号>`。
    #[serde(default)]
    pub label: Option<String>,
    /// 只覆盖公共参数的字段。
    #[serde(default)]
    pub overrides: Value,
}

/// 单个实验臂的记录与结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExperimentArm {
    pub run_id: String,
    pub label: String,
    pub overrides: Value,
    /// `pending` / `running` / `completed` / `failed`。
    pub status: String,
    #[serde(default)]
    pub advantage: Option<f64>,
    #[serde(default)]
    pub ci: Option<f64>,
    #[serde(default)]
    pub mean_placement: Option<f64>,
    #[serde(default)]
    pub best_snapshot: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `experiments/<group_id>.json`：实验组公共配置、各臂结果与统一评测口径。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExperimentGroup {
    pub schema: u32,
    pub group_id: String,
    pub created_at: String,
    pub catalog_hash: String,
    pub base_fingerprint: String,
    /// 生效后的公共参数（已合并默认预设与分支阶段缺省）。
    pub common: Value,
    pub arms: Vec<ExperimentArm>,
    /// 统一评测口径：种子集、锚点、解码与座位策略。
    pub eval: Value,
    /// 组状态：`running` / `completed`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

/// 基座阶段 key：同一卡表指纹下的分支 run 隐式共享这些阶段的产物。
pub const BASE_STAGE_KEYS: [&str; 5] = [
    "board-pairs",
    "board-value",
    "teacher-demos",
    "behavior-cloning",
    "recruit",
];

/// 基座来源：显式构建，或从已完成 run 提升。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum BaseSource {
    /// `base-build` 直接生成。
    Build,
    /// `base-build --from-run <run_id>` 从已完成 run 提升。
    FromRun { run_id: String },
}

/// `train-data/<卡表指纹>/base/base-meta.json`：基座元信息与产物哈希。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BaseMeta {
    pub schema: u32,
    pub catalog_hash: String,
    pub created_at: String,
    pub source: BaseSource,
    /// 基座阶段参数（默认预设）。
    pub params: RunParams,
    /// 阶段 key → 产物指纹。
    pub artifacts: BTreeMap<String, String>,
}

impl BaseMeta {
    pub fn new(
        catalog_hash: impl Into<String>,
        created_at: impl Into<String>,
        source: BaseSource,
        params: RunParams,
        artifacts: BTreeMap<String, String>,
    ) -> Self {
        Self {
            schema: SCHEMA_VERSION,
            catalog_hash: catalog_hash.into(),
            created_at: created_at.into(),
            source,
            params,
            artifacts,
        }
    }
}

/// 保留名：基座、评测缓存、实验组与指引目录，不作为 run 目录也不允许用作 run_id。
pub const RESERVED_DIRS: [&str; 4] = ["base", "eval-cache", "experiments", "guides"];

/// 阶段列表的顺序与 key 固定；key 同时是 `stages/<key>.json` 的文件名。
///
/// 行为克隆门槛折进行为克隆阶段收尾，报告折进评测阶段收尾，
/// 快照粗筛与最终验收合并进单个分级评测阶段。
pub const STAGE_KEYS: [&str; 7] = [
    "board-pairs",
    "board-value",
    "teacher-demos",
    "behavior-cloning",
    "recruit",
    "full-game",
    "eval",
];

/// 阶段中文名，用于客户端与报告展示。
pub fn stage_name(key: &str) -> &'static str {
    match key {
        "board-pairs" => "棋盘对",
        "board-value" => "棋盘估值",
        "teacher-demos" => "教师演示",
        "behavior-cloning" => "行为克隆",
        "recruit" => "单座位构筑",
        "full-game" => "八人完整对局",
        "eval" => "最终评测",
        _ => "未知阶段",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageStatus {
    Pending,
    Running,
    Done,
    Failed,
    Skipped,
    Cancelled,
}

impl StageStatus {
    pub fn is_done(self) -> bool {
        self == Self::Done || self == Self::Skipped
    }
}

/// 阶段产物校验结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtifactCheck {
    pub ok: bool,
    #[serde(default)]
    pub missing: Vec<String>,
}

/// 运行中阶段的实时进度；只出现在详情响应里，不写入 `stages/<key>.json`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageProgress {
    pub done: u64,
    pub total: u64,
    pub unit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// `stages/<key>.json`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageState {
    pub schema: u32,
    pub stage: String,
    pub status: StageStatus,
    pub attempt: u32,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub exit_code: Option<i32>,
    pub artifacts: ArtifactCheck,
    pub note: Option<String>,
    /// 行为克隆阶段收尾写入的门槛判定：`behavior-cloning` 或 `board-value`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<String>,
    /// 阶段运行中的实时进度；由详情接口从日志或分片文件即时计算，不落盘。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<StageProgress>,
}

impl StageState {
    pub fn pending(key: &str) -> Self {
        Self {
            schema: SCHEMA_VERSION,
            stage: key.to_string(),
            status: StageStatus::Pending,
            attempt: 0,
            started_at: None,
            ended_at: None,
            exit_code: None,
            artifacts: ArtifactCheck {
                ok: true,
                missing: Vec::new(),
            },
            note: None,
            gate: None,
            progress: None,
        }
    }
}

/// run 的派生状态。`run-meta.json` 不存终态，避免与进程和阶段状态不一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Pending,
    Running,
    Completed,
    Cancelled,
    Failed,
    /// 旧 run：没有 `run-meta.json`，只读展示。
    Legacy,
}

/// 浏览器/客户端展示用的 run 摘要。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunSummary {
    pub run_id: String,
    #[serde(default)]
    pub catalog_hash: String,
    pub status: RunStatus,
    pub current_stage: Option<String>,
    pub started_at: Option<String>,
    pub elapsed_seconds: u64,
    pub progress: Progress,
    pub legacy: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

/// 终局棋盘上的一名随从。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardMinion {
    pub position: u8,
    pub card_id: String,
    pub golden: bool,
    pub attack: i32,
    pub health: i32,
    #[serde(default)]
    pub keywords: Vec<String>,
}

/// 单个座位的整局经济与操作摘要。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SeatEconomy {
    pub gold_earned: u32,
    pub gold_spent: u32,
    pub final_gold: u8,
    pub rerolls: u16,
    pub buys: u16,
    pub sells: u16,
    pub cards_played: u16,
    pub era_upgrades: u8,
    #[serde(default)]
    pub era_upgrade_turns: Vec<u8>,
    pub hero_power_uses: u16,
    pub minion_ability_uses: u16,
    pub damage_dealt: i32,
}

/// 一局中一个座位的终局明细。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatDetail {
    pub seat: u8,
    pub role: String,
    pub hero_id: Option<String>,
    pub placement: Option<u8>,
    pub era: u8,
    pub hp: i32,
    pub eliminated: bool,
    pub board: Vec<BoardMinion>,
    pub economy: SeatEconomy,
}

/// `eval-games.jsonl` / `train-games.jsonl` 的一行。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameDetail {
    pub schema: u32,
    /// `eval` 或 `train`。
    pub source: String,
    pub run_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    pub seed: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learner_seat: Option<u8>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub complete: Option<bool>,
    pub turn: u16,
    pub champion_seat: Option<u8>,
    pub seats: Vec<SeatDetail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode_index: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heuristic_seats: Option<Vec<u8>>,
}

/// 对局数据源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameSource {
    Eval,
    Train,
}

impl GameSource {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "eval" => Some(Self::Eval),
            "train" => Some(Self::Train),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Eval => "eval",
            Self::Train => "train",
        }
    }

    pub fn file_name(self) -> &'static str {
        match self {
            Self::Eval => "eval-games.jsonl",
            Self::Train => "train-games.jsonl",
        }
    }
}

/// 一组数值的四统计量：最小、中位、最大与平均。
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats4 {
    pub min: f64,
    pub median: f64,
    pub max: f64,
    pub mean: f64,
}

impl Stats4 {
    /// 空样本返回全零。
    pub fn of(values: &[f64]) -> Self {
        if values.is_empty() {
            return Self::default();
        }
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        let count = sorted.len();
        let median = if count.is_multiple_of(2) {
            (sorted[count / 2 - 1] + sorted[count / 2]) / 2.0
        } else {
            sorted[count / 2]
        };
        Self {
            min: sorted[0],
            median,
            max: sorted[count - 1],
            mean: sorted.iter().sum::<f64>() / count as f64,
        }
    }
}

/// 英雄名次统计。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeroStat {
    pub hero_id: String,
    pub name: String,
    pub games: u32,
    pub mean_placement: f64,
    #[serde(default)]
    pub placement_stats: Stats4,
    pub win_rate: f64,
    pub top4_rate: f64,
    pub champion_count: u32,
}

/// 冠军随从统计。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChampionCardStat {
    pub card_id: String,
    pub name: String,
    pub appearances: u32,
    pub appearance_rate: f64,
    pub mean_attack: f64,
    #[serde(default)]
    pub attack_stats: Stats4,
    pub mean_health: f64,
    #[serde(default)]
    pub health_stats: Stats4,
    pub golden_rate: f64,
    pub mean_position: f64,
}

/// 全部座位随从统计。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CardStat {
    pub card_id: String,
    pub name: String,
    pub appearances: u32,
    pub seat_appearance_rate: f64,
    pub mean_placement: f64,
    pub mean_attack: f64,
    pub mean_health: f64,
    pub golden_rate: f64,
    pub mean_position: f64,
}

/// 冠军阵容历史的一条。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChampionEntry {
    pub seed: u64,
    pub turn: u16,
    pub era: u8,
    pub hero_id: Option<String>,
    pub hero_name: Option<String>,
    pub board: Vec<BoardMinion>,
    /// 与 `board` 等长的随从中文名，供客户端直接展示。
    #[serde(default)]
    pub names: Vec<String>,
}

/// 最强棋盘组合里的一个随从（取自该组合最高战力的一次实例）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardComboCard {
    pub card_id: String,
    pub name: String,
    /// 随从等级（星级，1–7）；卡表查不到时为空。
    #[serde(default)]
    pub level: Option<u8>,
    pub golden: bool,
    pub attack: i32,
    pub health: i32,
}

/// 冠军终局棋盘的卡牌组合聚合；战力为随从攻击与生命之和。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardCombo {
    pub cards: Vec<BoardComboCard>,
    pub appearances: u32,
    pub max_power: i64,
    pub mean_power: f64,
    pub hero_id: Option<String>,
    pub hero_name: Option<String>,
}

/// 座位经济摘要（按角色均值）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomyAverage {
    pub role: String,
    pub seats: u32,
    pub gold_earned: f64,
    pub gold_spent: f64,
    pub rerolls: f64,
    pub buys: f64,
    pub sells: f64,
    pub cards_played: f64,
    pub era_upgrades: f64,
    pub hero_power_uses: f64,
    pub minion_ability_uses: f64,
    pub damage_dealt: f64,
}

/// 经济分项的四统计量；`metric` 为中文指标名。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomyMetricStat {
    pub metric: String,
    pub stats: Stats4,
}

/// 按角色的经济分布；供报告展示最小、中位、最大与平均。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomyDistribution {
    pub role: String,
    pub seats: u32,
    pub metrics: Vec<EconomyMetricStat>,
}

/// 座位经济明细（分页）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomyRow {
    pub seed: u64,
    pub seat: u8,
    pub role: String,
    pub hero_id: Option<String>,
    pub hero_name: Option<String>,
    pub placement: Option<u8>,
    pub economy: SeatEconomy,
}

/// 报告指标：按角色从对局明细聚合的曲线与评测锚点摘要。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MetricsSummary {
    #[serde(default)]
    pub series: Vec<MetricSeries>,
    #[serde(default)]
    pub anchors: Vec<AnchorSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricSeries {
    /// 指标字段名：`mean_placement`、`top4_rate` 或 `win_rate`。
    pub name: String,
    /// 座位角色；一条曲线对应一个角色。
    #[serde(default)]
    pub role: String,
    pub points: Vec<MetricPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnchorSummary {
    pub anchor: String,
    pub games: u64,
    pub mean_placement: f64,
    pub advantage: f64,
    pub advantage_ci95: f64,
}

/// `GET /api/runs/{id}/report` 的完整响应。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub run: RunSummary,
    pub meta: Option<RunMeta>,
    pub stages: Vec<StageState>,
    #[serde(default)]
    pub metrics: MetricsSummary,
    #[serde(default)]
    pub heroes: Vec<HeroStat>,
    #[serde(default)]
    pub champion_stats: Vec<ChampionCardStat>,
    #[serde(default)]
    pub champions: Vec<ChampionEntry>,
    #[serde(default)]
    pub board_combos: Vec<BoardCombo>,
    #[serde(default)]
    pub card_stats: Vec<CardStat>,
    #[serde(default)]
    pub economy_averages: Vec<EconomyAverage>,
    #[serde(default)]
    pub economy_distributions: Vec<EconomyDistribution>,
    #[serde(default)]
    pub economy_rows: Vec<EconomyRow>,
    pub source: String,
    pub games_total: usize,
    pub skipped_lines: usize,
}

/// 分页响应。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub offset: usize,
    pub limit: usize,
    pub total: usize,
    #[serde(default)]
    pub skipped_lines: usize,
}

/// 进程监控信息。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub alive: bool,
    pub pid: Option<u32>,
    pub pgid: Option<u32>,
    pub cpu_percent: Option<f64>,
    pub rss_bytes: Option<u64>,
    pub elapsed: Option<String>,
}

/// run 概览响应。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunDetail {
    pub run: RunSummary,
    pub meta: Option<RunMeta>,
    pub stages: Vec<StageState>,
    pub process: ProcessInfo,
    #[serde(default)]
    pub metrics: MetricsSummary,
    /// 训练产物所在文件系统的当前可用字节数；读取失败时为空。
    #[serde(default)]
    pub disk_free_bytes: Option<u64>,
}

/// 错误响应体。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: String,
    pub message: String,
}
