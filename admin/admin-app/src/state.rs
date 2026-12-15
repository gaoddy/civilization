//! 客户端状态：服务器连接、run 选择、轮询与写操作。
//!
//! 所有聚合数据来自服务端；这里只保存原始 JSON 与界面状态。

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use crate::rune::{Pixels, TextEdit};
use rattune_app::{RattunePage, RattuneRouter};
use serde_json::{Value, json};

use crate::api;
use crate::cards_api::CardFilters;

/// 页面身份：三个模块入口加训练记录二级页。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Train,
    Cards,
    Settings,
    Record,
}

impl Page {
    fn module(self) -> Module {
        match self {
            Self::Train | Self::Record => Module::Train,
            Self::Cards => Module::Cards,
            Self::Settings => Module::Settings,
        }
    }
}

impl RattunePage for Page {
    fn key(&self) -> &'static str {
        match self {
            Self::Train => "train",
            Self::Cards => "cards",
            Self::Settings => "settings",
            Self::Record => "train-record",
        }
    }

    fn title(&self) -> &'static str {
        match self {
            Self::Train => "训练",
            Self::Cards => "卡牌",
            Self::Settings => "设置",
            Self::Record => "训练记录",
        }
    }
}

/// 一级模块：训练管理、卡牌浏览与设置。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Module {
    Train,
    Cards,
    Settings,
}

impl Module {
    pub const ALL: [Module; 3] = [Module::Train, Module::Cards, Module::Settings];

    pub fn label(self) -> &'static str {
        match self {
            Self::Train => "训练",
            Self::Cards => "卡牌",
            Self::Settings => "设置",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Train => "train",
            Self::Cards => "cards",
            Self::Settings => "settings",
        }
    }
}

/// 训练模块当前页面：训练记录列表或 run 二级页。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrainPage {
    List,
    Record,
}

/// run 二级页内的页签。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunTab {
    Detail,
    Report,
}

impl RunTab {
    pub const ALL: [RunTab; 2] = [RunTab::Detail, RunTab::Report];

    pub fn label(self) -> &'static str {
        match self {
            Self::Detail => "详情",
            Self::Report => "报告",
        }
    }
}

/// 卡牌模块的页签。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CardTab {
    Cards,
    Skills,
}

/// 卡牌/技能详情的内页签；技能页的第二页由界面标为「效果」。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DetailTab {
    Overview,
    Skills,
    Json,
}

/// 界面外观：跟随系统，或固定浅色 / 深色。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    /// 解析为令牌用的深色标志。
    #[must_use]
    pub fn resolve(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

/// 详情区的卡面状态。
pub enum Face {
    None,
    Loading,
    Missing,
    Image(Pixels),
}

/// 报告数据源。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Train,
    Eval,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Train => "train",
            Self::Eval => "eval",
        }
    }
}

/// 续跑模式，与服务端 `resume_mode` 取值一致。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ResumeMode {
    RestartStage,
    ContinueStage,
}

impl ResumeMode {
    pub const ALL: [ResumeMode; 2] = [ResumeMode::RestartStage, ResumeMode::ContinueStage];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::RestartStage => "restart-stage",
            Self::ContinueStage => "continue-stage",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::RestartStage => "重跑本阶段",
            Self::ContinueStage => "阶段内续训",
        }
    }
}

/// 启动表单的参数预设。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainPreset {
    /// 正式训练默认值。
    Default,
    /// 快速诊断：能判定策略形态的最低参数，可验证是否塌缩与 argmax 行为。
    Smoke,
}

/// 可复用训练产物的阶段；顺序与服务端阶段表一致。
pub struct ReuseStage {
    /// 请求体 `reuse` 的字段名。
    pub key: &'static str,
    /// 阶段 key，与服务端 `reuse-options` 响应一致。
    pub stage: &'static str,
    pub label: &'static str,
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
pub struct ReuseField {
    pub path: TextEdit,
}

impl ReuseField {
    fn new() -> Self {
        Self {
            path: TextEdit::new(""),
        }
    }
}

/// 服务端维护的一份旧数据：某 run 的某阶段产物。
#[derive(Clone, PartialEq)]
pub struct ReuseOption {
    pub run_id: String,
    pub created_at: String,
    pub path: String,
}

/// 某个阶段的旧数据候选；`options` 为空表示暂无可用旧数据。
pub struct StageReuseOptions {
    pub stage: String,
    pub options: Vec<ReuseOption>,
}

/// 解析 `/api/reuse-options` 响应；缺字段按空处理，不让整表失败。
fn parse_reuse_options(value: &Value) -> Vec<StageReuseOptions> {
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
    /// 阶段 key，与服务端 `stages` 参数一致。
    pub key: &'static str,
    pub label: &'static str,
}

pub const STAGE_OPTIONS: [StageOption; 10] = [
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
        key: "bc-gate",
        label: "行为克隆门槛",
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
        key: "snapshot-eval",
        label: "快照评选",
    },
    StageOption {
        key: "eval",
        label: "最终评测",
    },
    StageOption {
        key: "report",
        label: "报告",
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
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ShapingMode {
    Rule,
    Enhanced,
    Learned,
}

impl ShapingMode {
    pub const ALL: [ShapingMode; 3] = [
        ShapingMode::Rule,
        ShapingMode::Enhanced,
        ShapingMode::Learned,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rule => "rule",
            Self::Enhanced => "enhanced",
            Self::Learned => "learned",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Rule => "规则型",
            Self::Enhanced => "增强规则型",
            Self::Learned => "学习型",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Rule => "棋盘槽卡牌规则价值的均值（默认）。",
            Self::Enhanced => {
                "棋盘 + 手牌 + 可购商店正价值 − 闲置金币，鼓励刷新找效果牌与花掉闲置金币。"
            }
            Self::Learned => "棋盘估值价值头的读数（tanh），仅建议用于消融对照。",
        }
    }
}

/// 启动表单的文本字段。
pub struct Form {
    pub run_id: TextEdit,
    pub seed: TextEdit,
    pub games: TextEdit,
    pub demo_episodes: TextEdit,
    pub demo_shard_episodes: TextEdit,
    pub behavior_cloning_epochs: TextEdit,
    pub episodes: TextEdit,
    pub full_game_episodes: TextEdit,
    pub batch_episodes: TextEdit,
    pub recruit_eval_seeds: TextEdit,
    pub seeds: TextEdit,
    pub anchors: TextEdit,
    pub snapshot_eval_seeds: TextEdit,
    pub ablate_features: bool,
    pub resume_mode: ResumeMode,
    /// 完整对局势函数塑形口径。
    pub shaping: ShapingMode,
    /// 十个阶段是否执行；默认全选。
    pub stages: [bool; 10],
    /// 按阶段复用已有 run 的产物；只对未启用阶段生效。
    pub reuse: [ReuseField; 6],
    /// 旧数据列表读取状态提示。
    pub reuse_notice: String,
    /// 是否显示行级参数说明；默认收起，只在卡片说明之外按需展开。
    pub help_open: bool,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            run_id: TextEdit::new(""),
            seed: TextEdit::new("0"),
            games: TextEdit::new("8000"),
            demo_episodes: TextEdit::new("1000"),
            demo_shard_episodes: TextEdit::new("250"),
            behavior_cloning_epochs: TextEdit::new("20"),
            episodes: TextEdit::new("5000"),
            full_game_episodes: TextEdit::new("3000"),
            batch_episodes: TextEdit::new("8"),
            recruit_eval_seeds: TextEdit::new("200"),
            seeds: TextEdit::new("2000"),
            anchors: TextEdit::new("heuristic,weak"),
            snapshot_eval_seeds: TextEdit::new("300"),
            ablate_features: false,
            resume_mode: ResumeMode::RestartStage,
            shaping: ShapingMode::Rule,
            stages: [true; 10],
            reuse: std::array::from_fn(|_| ReuseField::new()),
            reuse_notice: String::new(),
            help_open: false,
        }
    }
}

/// 卡牌列表行高，供键盘选择时估算滚动位置。
pub const ROW_H: f32 = 34.0;

/// 后台任务回推的状态更新；`poll` 每帧逐条应用。
pub type StateUpdate = Box<dyn FnOnce(&mut State) + Send>;

/// 客户端整体状态。
pub struct State {
    /// 导航：模块入口各自的页面栈；训练记录二级页压在训练入口上。
    pub router: RattuneRouter<Page>,
    /// 后台任务回推通道；`poll` 排空后逐条应用。
    pub(crate) updates_tx: Sender<StateUpdate>,
    pub(crate) updates_rx: Receiver<StateUpdate>,
    /// 在途后台任务数；大于零时继续请求下一帧。
    pub(crate) pending: AtomicU32,
    /// 界面外观；三档，默认跟随系统，不持久化。
    pub appearance: Appearance,
    /// run 二级页内的页签。
    pub run_tab: RunTab,
    /// 启动训练底部抽屉是否打开。
    pub start_sheet: bool,
    pub server: TextEdit,
    pub token: TextEdit,
    pub auto_launch: bool,
    /// 本机重启 admin-server 期间为真，用于防重复点击并压住轮询与自动连接。
    pub restarting: bool,
    pub connected: bool,
    /// 启动后是否已尝试过一次自动连接。
    pub auto_connect_tried: bool,
    pub status: String,
    pub error: Option<String>,
    pub runs: Vec<Value>,
    pub selected: Option<String>,
    pub detail: Option<Value>,
    pub log: String,
    pub report: Option<Value>,
    pub source: Source,
    /// 报告角色筛选；`None` 表示全部角色。
    pub role: Option<String>,
    pub form: Form,
    /// 启动表单的旧数据候选；打开抽屉时从服务端拉取。
    pub reuse_options: Vec<StageReuseOptions>,
    pub last_poll: Instant,
    pub runs_seq: u64,
    pub detail_seq: u64,
    pub log_seq: u64,
    pub report_seq: u64,
    pub reuse_options_seq: u64,
    pub action_seq: u64,

    // ── 卡牌模块 ──
    pub cards_tab: CardTab,
    /// 卡牌数据当前对应的服务端地址；与 `base()` 不同时重新加载。
    pub cards_connected_base: Option<String>,
    pub cards_loading: bool,
    pub cards_status: String,
    pub cards_error: Option<String>,
    pub cards_version: String,
    pub cards_locale: String,
    pub card_query: TextEdit,
    pub card_filters: CardFilters,
    pub card_items: Vec<Value>,
    pub card_total: Option<usize>,
    pub selected_card: Option<String>,
    pub card_detail: Option<Value>,
    pub card_detail_json: String,
    pub card_detail_tab: DetailTab,
    pub face: Face,
    pub cards_seq: u64,
    pub card_seq: u64,
    pub face_seq: u64,
    pub skill_query: TextEdit,
    pub skill_items: Vec<Value>,
    pub skill_total: Option<usize>,
    pub selected_skill: Option<String>,
    pub skill_detail: Option<Value>,
    pub skill_detail_json: String,
    pub skill_detail_tab: DetailTab,
    pub skills_seq: u64,
    pub skill_seq: u64,
    /// 手机端全屏详情是否打开。
    pub cards_detail_open: bool,
    /// 详情页横向拖动中的位移（点）；`None` 时按开关取静止位置。
    pub cards_detail_drag: Option<f32>,
}

impl Default for State {
    fn default() -> Self {
        let (updates_tx, updates_rx) = mpsc::channel();
        Self {
            router: RattuneRouter::new([Page::Train, Page::Cards, Page::Settings])
                .expect("三个模块入口"),
            updates_tx,
            updates_rx,
            pending: AtomicU32::new(0),
            appearance: Appearance::System,
            run_tab: RunTab::Detail,
            start_sheet: false,
            server: TextEdit::new("http://127.0.0.1:8790"),
            token: TextEdit::new(""),
            auto_launch: true,
            restarting: false,
            connected: false,
            auto_connect_tried: false,
            status: "未连接".to_string(),
            error: None,
            runs: Vec::new(),
            selected: None,
            detail: None,
            log: String::new(),
            report: None,
            source: Source::Train,
            role: None,
            form: Form::default(),
            reuse_options: Vec::new(),
            last_poll: Instant::now(),
            runs_seq: 0,
            detail_seq: 0,
            log_seq: 0,
            report_seq: 0,
            reuse_options_seq: 0,
            action_seq: 0,
            cards_tab: CardTab::Cards,
            cards_connected_base: None,
            cards_loading: false,
            cards_status: "未连接".to_string(),
            cards_error: None,
            cards_version: String::new(),
            cards_locale: String::new(),
            card_query: TextEdit::new(""),
            card_filters: CardFilters::default(),
            card_items: Vec::new(),
            card_total: None,
            selected_card: None,
            card_detail: None,
            card_detail_json: String::new(),
            card_detail_tab: DetailTab::Overview,
            face: Face::None,
            cards_seq: 0,
            card_seq: 0,
            face_seq: 0,
            skill_query: TextEdit::new(""),
            skill_items: Vec::new(),
            skill_total: None,
            selected_skill: None,
            skill_detail: None,
            skill_detail_json: String::new(),
            skill_detail_tab: DetailTab::Overview,
            skills_seq: 0,
            skill_seq: 0,
            cards_detail_open: false,
            cards_detail_drag: None,
        }
    }
}

impl State {
    pub fn base(&self) -> String {
        api::normalize_base(&self.server.text)
    }

    /// 当前页面。
    pub fn page(&self) -> Page {
        *self.router.page()
    }

    /// 当前一级模块；训练记录二级页归属训练模块。
    pub fn module(&self) -> Module {
        self.page().module()
    }

    /// 训练模块当前页；记录二级页以外都是列表。
    pub fn train_page(&self) -> TrainPage {
        if self.page() == Page::Record {
            TrainPage::Record
        } else {
            TrainPage::List
        }
    }

    /// 后台任务：线程计算结果后回推一笔状态更新，由 `poll_updates` 应用。
    pub fn spawn_update(
        &self,
        job: impl FnOnce() -> StateUpdate + Send + 'static,
    ) -> Result<(), String> {
        self.pending.fetch_add(1, Ordering::Relaxed);
        let tx = self.updates_tx.clone();
        crate::rune::task::spawn("admin update", move || {
            // 接收端随 State 销毁时（应用退出）结果无处可送；显式记录而不是静默丢弃。
            if let Err(error) = tx.send(job()) {
                eprintln!("admin update 结果丢弃：{error}");
            }
        })
        .map_err(|error| {
            self.pending.fetch_sub(1, Ordering::Relaxed);
            format!("{error}")
        })
    }

    /// 排空后台更新；返回本轮是否应用了更新。
    pub(crate) fn apply_updates(&mut self) -> bool {
        let mut changed = false;
        while let Ok(update) = self.updates_rx.try_recv() {
            update(self);
            self.pending.fetch_sub(1, Ordering::Relaxed);
            changed = true;
        }
        changed
    }

    /// 每帧应用后台更新并驱动轮询；在途任务与 2 秒刷新用定时唤醒保持节奏。
    pub fn poll_updates(&mut self, tx: &mut crate::rune::Tx) -> bool {
        let changed = self.apply_updates();
        self.tick();
        if self.pending.load(Ordering::Relaxed) > 0 {
            tx.wake_after(Duration::from_millis(16));
        } else {
            tx.wake_after(Duration::from_secs(2));
        }
        if changed {
            tx.instant();
        }
        changed
    }

    /// 应用启动参数预设；种子、RUN_ID、消融与续跑模式保持不变。
    pub fn apply_preset(&mut self, preset: TrainPreset) {
        let (games, demos, shard, epochs, episodes, full, batch, recruit, seeds, snapshot) =
            match preset {
                TrainPreset::Default => (
                    "8000", "1000", "250", "20", "5000", "3000", "8", "200", "2000", "300",
                ),
                TrainPreset::Smoke => (
                    "4000", "800", "200", "20", "2000", "1500", "8", "50", "200", "50",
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
        self.form.snapshot_eval_seeds.text = snapshot.to_string();
        self.form.anchors.text = "heuristic,weak".to_string();
    }

    /// 切换一级模块；首次进入卡牌模块时加载卡牌数据。
    pub fn set_module(&mut self, module: Module) {
        let entry = match module {
            Module::Train => Page::Train,
            Module::Cards => Page::Cards,
            Module::Settings => Page::Settings,
        };
        self.router.activate(&entry);
        if module == Module::Cards {
            self.ensure_cards();
        }
    }

    /// 切换界面外观：下次重建视图时使用新令牌。
    pub fn set_appearance(&mut self, appearance: Appearance) {
        if self.appearance == appearance {
            return;
        }
        self.appearance = appearance;
    }

    /// 卡牌数据未按当前地址加载时重新加载；未连接时等连接成功后再加载。
    pub fn ensure_cards(&mut self) {
        if !self.connected {
            return;
        }
        if self.cards_connected_base.as_deref() != Some(self.base().as_str()) {
            self.cards_load();
        }
    }

    pub fn effective_token(&self) -> String {
        let typed = self.token.text.trim().to_string();
        if !typed.is_empty() {
            return typed;
        }
        if api::is_loopback(&self.base()) {
            api::endpoint_token().unwrap_or_default()
        } else {
            String::new()
        }
    }

    /// 连接检查；本机地址失败且允许时自动拉起服务端后重试。
    pub fn connect(&self) {
        let (base, token) = (self.base(), self.effective_token());
        let auto_launch = self.auto_launch;
        let _ = self.spawn_update(move || {
            let mut result = api::get(&base, &token, "/api/health");
            if result.is_err() && auto_launch && api::is_loopback(&base) {
                if let Err(error) = api::launch_server(&base) {
                    result = Err(error);
                } else {
                    let token = token.clone();
                    result = api::get(&base, &token, "/api/health");
                }
            }
            Box::new(move |state: &mut State| {
                // 重启期间的连接检查会被停机打断，结果不能覆盖重启结果。
                if state.restarting {
                    return;
                }
                match result {
                    Ok(_) => {
                        state.connected = true;
                        state.status = format!("已连接 {}", state.base());
                        state.error = None;
                        state.reload_runs_inner();
                        if state.selected.is_some() {
                            state.reload_detail_inner();
                            state.reload_log_inner();
                            if state.train_page() == TrainPage::Record
                                && state.run_tab == RunTab::Report
                            {
                                state.reload_report();
                            }
                        }
                        if state.module() == Module::Cards {
                            state.ensure_cards();
                        }
                    }
                    Err(error) => {
                        state.connected = false;
                        state.status = "连接失败".to_string();
                        state.error = Some(error);
                    }
                }
            })
        });
    }

    /// 本机重启 admin-server：结束后按当前地址重新拉起并刷新数据。
    pub fn restart(&mut self) {
        if self.restarting {
            return;
        }
        let base = self.base();
        self.restarting = true;
        self.status = "正在重启服务器…".to_string();
        self.error = None;
        // 停机前的在途请求可能晚到；递增序列号让它们的结果失效。
        self.runs_seq += 1;
        self.detail_seq += 1;
        self.log_seq += 1;
        self.report_seq += 1;
        self.cards_seq += 1;
        self.card_seq += 1;
        self.skill_seq += 1;
        self.face_seq += 1;
        let _ = self.spawn_update(move || {
            let result = api::restart_server(&base);
            Box::new(move |state: &mut State| {
                state.restarting = false;
                // 地址在重启期间被改过：只结束标志，不把旧地址的结果写回。
                if state.base() != base {
                    return;
                }
                match result {
                    Ok(outcome) => {
                        state.connected = true;
                        state.error = None;
                        state.status = if outcome.was_running {
                            format!("已重启 {}", state.base())
                        } else {
                            format!("已启动 {}", state.base())
                        };
                        state.last_poll = Instant::now();
                        state.reload_runs_inner();
                        if state.selected.is_some() {
                            state.reload_detail_inner();
                            state.reload_log_inner();
                        }
                        if state.module() == Module::Cards {
                            // 地址没变时 `ensure_cards` 不会重载，这里强制取一次。
                            state.cards_connected_base = None;
                            state.ensure_cards();
                        }
                    }
                    Err(error) => {
                        state.connected = false;
                        state.status = "重启失败".to_string();
                        state.error = Some(error);
                    }
                }
            })
        });
    }

    /// 每 2 秒刷新当前页签的数据；训练结束后自动降频。
    pub fn tick(&mut self) {
        if self.restarting {
            return;
        }
        if !self.connected && !self.auto_connect_tried {
            self.auto_connect_tried = true;
            self.connect();
        }
        if !self.connected {
            return;
        }
        if self.last_poll.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_poll = Instant::now();
        match self.train_page() {
            TrainPage::List => self.reload_runs(),
            TrainPage::Record => match self.run_tab {
                RunTab::Detail => {
                    self.reload_detail();
                    self.reload_log();
                }
                // 报告按明细全量聚合，不在 2 秒轮询里重复读取；切页签或点刷新时更新。
                RunTab::Report => {}
            },
        }
    }

    pub fn reload_runs(&mut self) {
        let (base, token) = (self.base(), self.effective_token());
        self.runs_seq += 1;
        let seq = self.runs_seq;
        let _ = self.spawn_update(move || {
            let result = api::get(&base, &token, "/api/runs");
            Box::new(move |state: &mut State| {
                if state.runs_seq != seq {
                    return;
                }
                match result {
                    Ok(value) => {
                        state.runs = value.as_array().cloned().unwrap_or_default();
                        state.connected = true;
                        state.error = None;
                    }
                    Err(error) => {
                        state.connected = false;
                        state.error = Some(error);
                    }
                }
            })
        });
    }

    fn reload_runs_inner(&mut self) {
        self.reload_runs();
    }

    /// 打开训练记录二级页，落在「详情」页签。
    pub fn select_run(&mut self, run_id: String) {
        self.selected = Some(run_id);
        if self.page() != Page::Record {
            self.router.push(Page::Record);
        }
        self.run_tab = RunTab::Detail;
        self.detail = None;
        self.report = None;
        // 新记录的报告默认看训练明细，不沿用上一条记录的筛选。
        self.source = Source::Train;
        self.role = None;
        self.reload_detail();
        self.reload_log();
    }

    /// 返回训练记录列表并清空当前记录数据。
    pub fn close_run(&mut self) {
        if self.page() == Page::Record {
            self.router.pop();
        }
        self.selected = None;
        self.detail = None;
        self.report = None;
        self.log.clear();
    }

    /// 切换 run 二级页的页签；进入报告页签时重新读取报告。
    pub fn open_run_tab(&mut self, tab: RunTab) {
        self.run_tab = tab;
        match tab {
            RunTab::Detail => {
                self.reload_detail();
                self.reload_log();
            }
            RunTab::Report => self.reload_report(),
        }
    }

    /// 打开启动训练底部抽屉，并刷新旧数据候选。
    pub fn show_start_sheet(&mut self) {
        self.start_sheet = true;
        self.reload_reuse_options();
    }

    /// 关闭启动训练底部抽屉。
    pub fn close_start_sheet(&mut self) {
        self.start_sheet = false;
    }

    /// 顶栏刷新：列表页刷新记录；记录页刷新当前页签的数据。
    pub fn refresh(&mut self) {
        self.reload_runs();
        if self.train_page() != TrainPage::Record {
            return;
        }
        match self.run_tab {
            RunTab::Detail => {
                self.reload_detail();
                self.reload_log();
            }
            RunTab::Report => self.reload_report(),
        }
    }

    pub fn reload_detail(&mut self) {
        let Some(run_id) = self.selected.clone() else {
            return;
        };
        let (base, token) = (self.base(), self.effective_token());
        self.detail_seq += 1;
        let seq = self.detail_seq;
        let _ = self.spawn_update(move || {
            let result = api::get(&base, &token, &format!("/api/runs/{run_id}"));
            Box::new(move |state: &mut State| {
                if state.detail_seq != seq {
                    return;
                }
                match result {
                    Ok(value) => {
                        state.detail = Some(value);
                        state.error = None;
                    }
                    Err(error) => state.error = Some(error),
                }
            })
        });
    }

    fn reload_detail_inner(&mut self) {
        self.reload_detail();
    }

    pub fn reload_log(&mut self) {
        let Some(run_id) = self.selected.clone() else {
            return;
        };
        let (base, token) = (self.base(), self.effective_token());
        self.log_seq += 1;
        let seq = self.log_seq;
        let _ = self.spawn_update(move || {
            let result = api::get(&base, &token, &format!("/api/runs/{run_id}/log?tail=500"));
            Box::new(move |state: &mut State| {
                if state.log_seq != seq {
                    return;
                }
                if let Ok(value) = result {
                    state.log = value
                        .get("tail")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                }
            })
        });
    }

    fn reload_log_inner(&mut self) {
        self.reload_log();
    }

    pub fn reload_report(&mut self) {
        let Some(run_id) = self.selected.clone() else {
            return;
        };
        let (base, token, source) = (self.base(), self.effective_token(), self.source.as_str());
        let role = self.role.clone().unwrap_or_default();
        self.report_seq += 1;
        let seq = self.report_seq;
        let _ = self.spawn_update(move || {
            let result = api::get(
                &base,
                &token,
                &format!("/api/runs/{run_id}/report?source={source}&role={role}"),
            );
            Box::new(move |state: &mut State| {
                if state.report_seq != seq {
                    return;
                }
                match result {
                    Ok(value) => {
                        state.report = Some(value);
                        state.error = None;
                    }
                    Err(error) => state.error = Some(error),
                }
            })
        });
    }

    pub fn set_source(&mut self, source: Source) {
        self.source = source;
        self.report = None;
        self.reload_report();
    }

    pub fn set_role(&mut self, role: Option<String>) {
        self.role = role;
        self.report = None;
        self.reload_report();
    }

    /// 拉取启动表单的旧数据候选；打开抽屉时调用。
    pub fn reload_reuse_options(&mut self) {
        let (base, token) = (self.base(), self.effective_token());
        self.reuse_options_seq += 1;
        let seq = self.reuse_options_seq;
        let _ = self.spawn_update(move || {
            let result = api::get(&base, &token, "/api/reuse-options");
            Box::new(move |state: &mut State| {
                if state.reuse_options_seq != seq {
                    return;
                }
                match result {
                    Ok(value) => {
                        state.reuse_options = parse_reuse_options(&value);
                        state.form.reuse_notice.clear();
                    }
                    Err(error) => {
                        state.form.reuse_notice = format!("读取旧数据列表失败：{error}");
                    }
                }
            })
        });
    }

    /// 选某阶段的旧数据；`Some` 写入路径并把该阶段设为不启用，`None` 清空。
    pub fn select_reuse(&mut self, key: &str, path: Option<String>) {
        let Some(reuse) = reuse_index(key) else {
            return;
        };
        match path {
            Some(path) => {
                self.form.reuse[reuse].path.text = path;
                if let Some(index) = stage_index(key) {
                    self.form.stages[index] = false;
                }
            }
            None => self.form.reuse[reuse].path.text.clear(),
        }
    }

    /// 某阶段是否勾选执行。
    pub fn stage_selected(&self, key: &str) -> bool {
        stage_index(key)
            .map(|index| self.form.stages[index])
            .unwrap_or(false)
    }

    /// 单阶段的执行勾选；与批量选择同一规则，勾回执行时清空该阶段复用路径。
    pub fn set_stage(&mut self, key: &str, selected: bool) {
        let picks: Vec<i64> = STAGE_OPTIONS
            .iter()
            .enumerate()
            .filter(|(index, option)| {
                if option.key == key {
                    selected
                } else {
                    self.form.stages[*index]
                }
            })
            .map(|(index, _)| index as i64)
            .collect();
        self.set_stages(picks);
    }

    /// 展开或收起行级参数说明。
    pub fn toggle_help(&mut self) {
        self.form.help_open = !self.form.help_open;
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

    /// 用当前表单启动训练。
    pub fn start_run(&mut self) {
        let body = self.form_body();
        self.action("/api/runs".to_string(), body, true);
    }

    pub fn stop_run(&mut self) {
        if let Some(run_id) = self.selected.clone() {
            self.action(format!("/api/runs/{run_id}/stop"), json!({}), false);
        }
    }

    pub fn resume_run(&mut self, mode: ResumeMode) {
        if let Some(run_id) = self.selected.clone() {
            self.action(
                format!("/api/runs/{run_id}/resume"),
                json!({ "mode": mode.as_str() }),
                false,
            );
        }
    }

    fn action(&mut self, path: String, body: Value, start: bool) {
        let (base, token) = (self.base(), self.effective_token());
        self.action_seq += 1;
        let seq = self.action_seq;
        let _ = self.spawn_update(move || {
            let result = api::post(&base, &token, &path, body);
            Box::new(move |state: &mut State| {
                if state.action_seq != seq {
                    return;
                }
                match result {
                    Ok(value) => {
                        state.error = None;
                        if start && let Some(run_id) = value.get("run_id").and_then(Value::as_str) {
                            state.selected = Some(run_id.to_string());
                            if state.page() != Page::Record {
                                state.router.push(Page::Record);
                            }
                            state.run_tab = RunTab::Detail;
                            state.detail = None;
                            state.report = None;
                            state.start_sheet = false;
                        }
                        state.status = value
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("操作成功")
                            .to_string();
                        state.reload_runs();
                        if state.selected.is_some() {
                            state.reload_detail();
                            state.reload_log();
                        }
                    }
                    Err(error) => state.error = Some(error),
                }
            })
        });
    }

    pub(crate) fn form_body(&self) -> Value {
        let mut reuse = serde_json::Map::new();
        for (index, stage) in REUSE_STAGES.iter().enumerate() {
            let path = self.form.reuse[index].path.text.trim();
            if !self.stage_selected(stage.stage) && !path.is_empty() {
                reuse.insert(stage.key.to_string(), Value::String(path.to_string()));
            }
        }
        let stages: Vec<&str> = STAGE_OPTIONS
            .iter()
            .zip(self.form.stages)
            .filter(|(_, selected)| *selected)
            .map(|(stage, _)| stage.key)
            .collect();
        let params = json!({
            "run_id": self.form.run_id.text.trim(),
            "seed": parse_u64(&self.form.seed.text),
            "games": parse_u32(&self.form.games.text, 8000),
            "demo_episodes": parse_u32(&self.form.demo_episodes.text, 1000),
            "demo_shard_episodes": parse_u32(&self.form.demo_shard_episodes.text, 250),
            "behavior_cloning_epochs": parse_u32(&self.form.behavior_cloning_epochs.text, 20),
            "episodes": parse_u32(&self.form.episodes.text, 5000),
            "full_game_episodes": parse_u32(&self.form.full_game_episodes.text, 3000),
            "batch_episodes": parse_u32(&self.form.batch_episodes.text, 8),
            "recruit_eval_seeds": parse_u32(&self.form.recruit_eval_seeds.text, 200),
            "seeds": parse_u32(&self.form.seeds.text, 2000),
            "anchors": parse_anchors(&self.form.anchors.text),
            "snapshot_eval_seeds": parse_u32(&self.form.snapshot_eval_seeds.text, 300),
            "ablate_features": self.form.ablate_features,
            "resume_mode": self.form.resume_mode.as_str(),
            "shaping": self.form.shaping.as_str(),
            "reuse": Value::Object(reuse),
            "stages": stages,
        });
        params
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_body_has_defaults() {
        let state = State::default();
        let body = state.form_body();
        assert_eq!(body["games"], 8000);
        assert_eq!(body["anchors"][0], "heuristic");
        assert_eq!(body["anchors"][1], "weak");
        assert_eq!(body["run_id"], "");
        assert_eq!(body["shaping"], "rule");
        assert_eq!(body["reuse"], serde_json::json!({}));
        assert_eq!(body["stages"].as_array().map(Vec::len), Some(10));
        assert_eq!(body["stages"][0], "board-pairs");
        assert_eq!(body["stages"][9], "report");
    }

    #[test]
    fn form_body_sends_selected_shaping() {
        let mut state = State::default();
        state.form.shaping = ShapingMode::Enhanced;
        let body = state.form_body();
        assert_eq!(body["shaping"], "enhanced");
    }

    #[test]
    fn form_body_sends_selected_stages_only() {
        let mut state = State::default();
        state.set_stages(vec![0, 2, 8, 9]);
        let body = state.form_body();
        assert_eq!(
            body["stages"],
            serde_json::json!(["board-pairs", "teacher-demos", "eval", "report"])
        );
    }

    #[test]
    fn form_body_sends_reuse_only_for_unselected_non_empty() {
        let mut state = State::default();
        // 取消棋盘对：只有未勾选且路径非空的阶段才发送复用。
        state.set_stages(vec![1, 2, 3, 4, 5, 6, 7, 8, 9]);
        state.form.reuse[0].path.text = "/old/run/board-value/pairs.jsonl".to_string();
        state.form.reuse[2].path.text = "/old/run".to_string();
        state.form.reuse[4].path.text = "   ".to_string();
        let body = state.form_body();
        assert_eq!(
            body["reuse"]["board_pairs"],
            "/old/run/board-value/pairs.jsonl"
        );
        assert!(body["reuse"].get("teacher_demos").is_none());
        assert!(body["reuse"].get("recruit").is_none());
    }

    #[test]
    fn reselecting_stage_clears_reuse_path() {
        let mut state = State::default();
        state.set_stages(vec![1, 2, 3, 4, 5, 6, 7, 8, 9]);
        state.form.reuse[0].path.text = "/old/run".to_string();
        assert!(!state.stage_selected("board-pairs"));
        state.set_stages(vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert!(state.stage_selected("board-pairs"));
        assert!(state.form.reuse[0].path.text.is_empty());
    }

    #[test]
    fn selecting_old_data_unselects_stage_and_clears_on_stop() {
        let mut state = State::default();
        state.select_reuse(
            "board-pairs",
            Some("/old/board-value/pairs.jsonl".to_string()),
        );
        assert!(!state.stage_selected("board-pairs"), "选旧数据后阶段不启用");
        assert_eq!(
            state.form.reuse[0].path.text,
            "/old/board-value/pairs.jsonl"
        );
        let body = state.form_body();
        assert_eq!(body["reuse"]["board_pairs"], "/old/board-value/pairs.jsonl");
        assert!(
            !body["stages"]
                .as_array()
                .is_some_and(|stages| stages.iter().any(|stage| stage == "board-pairs"))
        );

        state.select_reuse("board-pairs", None);
        assert!(state.form.reuse[0].path.text.is_empty());
        assert!(!state.stage_selected("board-pairs"), "不共用即跳过");
        assert!(state.form_body()["reuse"].get("board_pairs").is_none());
    }

    #[test]
    fn parse_reuse_options_reads_stage_candidates() {
        let value = serde_json::json!({
            "catalog_hash": "abc",
            "stages": [
                {"stage": "full-game", "name": "八人完整对局", "options": [
                    {"run_id": "s15", "branch": "develop", "created_at": "2026-12-11 10:00:00", "path": "/a/full-game"},
                    {"run_id": "s14", "branch": "develop", "created_at": "2026-12-10 10:00:00", "path": "/b/full-game"}
                ]},
                {"stage": "report", "name": "报告", "options": []}
            ]
        });
        let stages = parse_reuse_options(&value);
        assert_eq!(stages.len(), 2);
        assert_eq!(stages[0].stage, "full-game");
        assert_eq!(stages[0].options.len(), 2);
        assert_eq!(stages[0].options[0].run_id, "s15");
        assert_eq!(stages[0].options[0].path, "/a/full-game");
        assert!(stages[1].options.is_empty());
        assert!(parse_reuse_options(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn smoke_preset_minimizes_params() {
        let mut state = State::default();
        state.apply_preset(TrainPreset::Smoke);
        let body = state.form_body();
        assert_eq!(body["games"], 4000);
        assert_eq!(body["demo_episodes"], 800);
        assert_eq!(body["demo_shard_episodes"], 200);
        assert_eq!(body["behavior_cloning_epochs"], 20);
        assert_eq!(body["episodes"], 2000);
        assert_eq!(body["full_game_episodes"], 1500);
        assert_eq!(body["seeds"], 200);
        assert_eq!(body["snapshot_eval_seeds"], 50);
        assert_eq!(body["anchors"][0], "heuristic");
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
    fn numbers_fall_back() {
        assert_eq!(parse_u32("x", 7), 7);
        assert_eq!(parse_u32("12", 7), 12);
        assert_eq!(parse_u64("9"), 9);
    }

    #[test]
    fn pushed_updates_apply_on_poll() {
        let mut state = State::default();
        state
            .spawn_update(|| Box::new(|state: &mut State| state.status = "已更新".to_string()))
            .expect("后台任务应启动");
        for _ in 0..100 {
            if state.apply_updates() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(state.status, "已更新");
        assert_eq!(state.pending.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn selecting_run_opens_detail_tab() {
        let mut state = State::default();
        state.select_run("s15".to_string());
        assert_eq!(state.page(), Page::Record);
        assert_eq!(state.run_tab, RunTab::Detail);
        assert_eq!(state.selected.as_deref(), Some("s15"));
    }

    #[test]
    fn closing_run_returns_to_list() {
        let mut state = State::default();
        state.select_run("s15".to_string());
        state.close_run();
        assert_eq!(state.page(), Page::Train);
        assert_eq!(state.selected, None);
        assert_eq!(state.detail, None);
        assert_eq!(state.report, None);
    }

    #[test]
    fn opening_report_tab_switches_tab() {
        let mut state = State::default();
        state.select_run("s15".to_string());
        state.open_run_tab(RunTab::Report);
        assert_eq!(state.run_tab, RunTab::Report);
    }
}
