//! 应用根状态：导航、服务器连接、界面外观与四个页面的数据。
//!
//! 页面私有状态在各自 `pages/<page>/data.rs`，这里只保存跨页共享的会话状态、
//! 后台任务通道与轮询节奏；聚合数据一律来自服务端。

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use crate::rattune_rune::{TextEdit, Tx};
use crate::rattune_ui::theme::RattunePreset;
use rattune_app::{RattunePage, RattunePlatform, RattunePreferenceSpec, RattuneTabPage};

use crate::api;
use crate::pages::cards::data::CardsData;
use crate::pages::train::data::TrainData;
use crate::pages::train_record::data::{RecordData, RunTab};

/// 偏好键：保存的服务器地址与访问令牌。
pub const SERVER_PREFERENCE: &str = "server";
/// 偏好键：保存的访问令牌。
pub const TOKEN_PREFERENCE: &str = "token";
/// 偏好键：主题预设（`RattunePreset` 的 snake_case 名）。
pub const THEME_PREFERENCE: &str = "theme";
/// 偏好键：界面外观（`system` / `light` / `dark`）。
pub const APPEARANCE_PREFERENCE: &str = "appearance";

/// 本机偏好里声明过的连接与界面设置；地址缺省为空串，启动时回落到默认地址。
pub fn preference_specs() -> Vec<RattunePreferenceSpec> {
    vec![
        RattunePreferenceSpec::new(SERVER_PREFERENCE, "", "saved admin server address"),
        RattunePreferenceSpec::new(TOKEN_PREFERENCE, "", "saved admin access token"),
        RattunePreferenceSpec::new(THEME_PREFERENCE, "graphite", "saved admin theme preset"),
        RattunePreferenceSpec::new(
            APPEARANCE_PREFERENCE,
            "system",
            "saved admin appearance mode",
        ),
    ]
}

/// 页面身份：三个模块入口加训练记录二级页。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Train,
    Cards,
    Settings,
    Record,
}

impl Page {
    /// 页面所属的一级模块。
    pub fn module(self) -> Module {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

    /// 模块的页面栈入口；训练记录二级页压在训练入口上。
    fn entry(self) -> Page {
        match self {
            Self::Train => Page::Train,
            Self::Cards => Page::Cards,
            Self::Settings => Page::Settings,
        }
    }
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

    /// 偏好里的取值。
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// 从偏好恢复；未知取值回落到跟随系统。
    #[must_use]
    pub fn from_key(key: &str) -> Self {
        match key.trim() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
}

/// 主题预设的偏好键名；预设的 snake_case 名。
pub fn preset_key(preset: RattunePreset) -> String {
    serde_json::to_value(preset)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// 从偏好恢复主题预设；未知取值回落到默认预设。
pub fn preset_from_key(key: &str) -> RattunePreset {
    let key = key.trim();
    RattunePreset::ALL
        .into_iter()
        .find(|preset| preset_key(*preset) == key)
        .unwrap_or(RattunePreset::DEFAULT)
}

/// 续跑模式，与服务端 `resume_mode` 取值一致；启动表单与记录页共用。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// 应用级 Action：模块切换、记录页进出、连接与外观。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppAction {
    /// 切换一级模块。
    SwitchModule(Module),
    /// 打开训练记录二级页。
    OpenRun(String),
    /// 返回训练记录列表。
    CloseRun,
    /// 顶栏刷新：按当前页刷新对应数据。
    Refresh,
    /// 连接服务端；本机地址失败且允许时自动拉起。
    Connect,
    /// 本机重启 admin-server。
    Restart,
    /// 切换界面外观。
    SetAppearance(Appearance),
    /// 切换主题预设。
    SetTheme(RattunePreset),
    /// 切换本机自动拉起。
    SetAutoLaunch(bool),
}

/// 后台任务回推的状态更新；`poll` 每帧逐条应用。
pub type StateUpdate = Box<dyn FnOnce(&mut AppState) + Send>;

/// 客户端整体状态：跨页共享的会话状态与四个页面的数据。
pub struct AppState {
    /// 导航：模块入口各自的页面栈；训练记录二级页压在训练入口上。
    tabs: RattuneTabPage<Page>,
    /// 后台任务回推通道；`poll` 排空后逐条应用。
    pub(crate) updates_tx: Sender<StateUpdate>,
    pub(crate) updates_rx: Receiver<StateUpdate>,
    /// 在途后台任务数；大于零时继续请求下一帧。
    pub(crate) pending: AtomicU32,
    /// 界面外观；三档，默认跟随系统，切换后写入偏好。
    appearance: Appearance,
    /// 主题预设；默认石墨，切换后写入偏好。
    theme: RattunePreset,
    /// 服务端地址与访问令牌（编辑草稿）。
    server: TextEdit,
    token: TextEdit,
    /// 已点「保存」并写入偏好的地址与令牌；`persist` 只写这两个值。
    saved_server: String,
    saved_token: String,
    /// 本机地址连接失败时是否自动拉起服务端。
    auto_launch: bool,
    /// 本机重启 admin-server 期间为真，用于防重复点击并压住轮询与自动连接。
    restarting: bool,
    connected: bool,
    /// 启动后是否已尝试过一次自动连接。
    auto_connect_tried: bool,
    status: String,
    error: Option<String>,
    /// 设置页操作反馈（如「已保存」）；在设置页内展示，不使用底部全局提示条。
    settings_notice: Option<String>,
    /// 记录页当前展示的 run；训练列表用它标出选中项。
    selected_run: Option<String>,
    last_poll: Instant,
    /// 写命令的请求序号；停机或在途请求晚到时用它丢弃过期结果。
    action_seq: u64,
    /// 训练模块数据：记录列表、启动抽屉与表单。
    train_data: TrainData,
    /// 训练记录页数据：详情、日志与报告。
    record_data: RecordData,
    /// 卡牌模块数据：索引、详情与卡面。
    cards_data: CardsData,
}

impl Default for AppState {
    fn default() -> Self {
        let (updates_tx, updates_rx) = mpsc::channel();
        Self {
            tabs: RattuneTabPage::new([Page::Train, Page::Cards, Page::Settings])
                .expect("三个模块入口"),
            updates_tx,
            updates_rx,
            pending: AtomicU32::new(0),
            appearance: Appearance::System,
            theme: RattunePreset::DEFAULT,
            server: TextEdit::new(api::DEFAULT_BASE),
            token: TextEdit::new(""),
            saved_server: api::DEFAULT_BASE.to_string(),
            saved_token: String::new(),
            auto_launch: true,
            restarting: false,
            connected: false,
            auto_connect_tried: false,
            status: "未连接".to_string(),
            error: None,
            settings_notice: None,
            selected_run: None,
            last_poll: Instant::now(),
            action_seq: 0,
            train_data: TrainData::default(),
            record_data: RecordData::default(),
            cards_data: CardsData::default(),
        }
    }
}

impl AppState {
    // ── 会话与共享状态 ────────────────────────────────────────────────────

    pub fn tabs(&self) -> &RattuneTabPage<Page> {
        &self.tabs
    }

    /// 宿主访问器用的可变路由；页面栈的压栈弹栈仍只经 `dispatch_app`。
    pub(crate) fn tabs_mut(&mut self) -> &mut RattuneTabPage<Page> {
        &mut self.tabs
    }

    /// 当前页面。
    pub fn page(&self) -> Page {
        *self.tabs.page()
    }

    /// 当前一级模块；训练记录二级页归属训练模块。
    pub fn module(&self) -> Module {
        self.page().module()
    }

    pub fn server(&self) -> &TextEdit {
        &self.server
    }

    pub fn server_mut(&mut self) -> &mut TextEdit {
        &mut self.server
    }

    pub fn token(&self) -> &TextEdit {
        &self.token
    }

    pub fn token_mut(&mut self) -> &mut TextEdit {
        &mut self.token
    }

    pub fn appearance(&self) -> Appearance {
        self.appearance
    }

    pub fn theme(&self) -> RattunePreset {
        self.theme
    }

    pub fn auto_launch(&self) -> bool {
        self.auto_launch
    }

    /// 已保存的服务器地址（规范化后）。
    pub fn saved_server(&self) -> &str {
        &self.saved_server
    }

    /// 已保存的访问令牌。
    pub fn saved_token(&self) -> &str {
        &self.saved_token
    }

    /// 从偏好恢复草稿与已保存值；空地址回落到默认地址。
    /// 主题与外观单独恢复，未知取值回落到默认。
    pub fn apply_preferences(&mut self, server: &str, token: &str, theme: &str, appearance: &str) {
        let server = if server.trim().is_empty() {
            api::DEFAULT_BASE.to_string()
        } else {
            api::normalize_base(server)
        };
        self.server = TextEdit::new(server.clone());
        self.token = TextEdit::new(token.trim());
        self.saved_server = server;
        self.saved_token = token.trim().to_string();
        self.theme = preset_from_key(theme);
        self.appearance = Appearance::from_key(appearance);
    }

    /// 把当前草稿记为已保存值；写入偏好与重连由设置页数据层完成。
    pub fn save_connection(&mut self) {
        self.saved_server = self.base();
        self.saved_token = self.token.text.trim().to_string();
    }

    /// 平台是否支持本机进程管理（自动拉起与重启服务器）；仅 macOS。
    pub fn local_server_supported(&self) -> bool {
        rattune_app::current() == RattunePlatform::MacOs
    }

    pub fn connected(&self) -> bool {
        self.connected
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// 记录连接结果；页面数据的回推也走这里。
    pub fn set_connected(&mut self, connected: bool) {
        self.connected = connected;
    }

    pub fn set_status(&mut self, status: String) {
        self.status = status;
    }

    pub fn clear_error(&mut self) {
        self.error = None;
    }

    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
    }

    /// 设置页内的操作反馈。
    pub fn settings_notice(&self) -> Option<&str> {
        self.settings_notice.as_deref()
    }

    pub fn set_settings_notice(&mut self, notice: Option<String>) {
        self.settings_notice = notice;
    }

    /// 写命令的下一个请求序号。
    pub(crate) fn next_action_seq(&mut self) -> u64 {
        self.action_seq += 1;
        self.action_seq
    }

    pub(crate) fn action_seq(&self) -> u64 {
        self.action_seq
    }

    pub fn restarting(&self) -> bool {
        self.restarting
    }

    /// 当前地址是否支持本机重启服务器；仅 macOS 的回环与本机别名地址。
    pub fn can_restart(&self) -> bool {
        self.local_server_supported() && api::is_loopback(&self.base())
    }

    pub fn selected_run(&self) -> Option<&str> {
        self.selected_run.as_deref()
    }

    /// 记录页标题栏用的 run 状态：先看详情，详情未到时回落到训练列表里已知的状态。
    ///
    /// run 身份在应用根，两页各自的数据都可能持有它，取状态由这里统一裁决。
    pub fn selected_run_status(&self) -> Option<&str> {
        if let Some(status) = self
            .record_data
            .detail()
            .and_then(|detail| detail["run"]["status"].as_str())
        {
            return Some(status);
        }
        let run_id = self.selected_run.as_deref()?;
        self.train_data
            .runs()
            .iter()
            .find(|run| run["run_id"].as_str() == Some(run_id))
            .and_then(|run| run["status"].as_str())
    }

    pub fn base(&self) -> String {
        api::normalize_base(&self.server.text)
    }

    /// 手填令牌优先，其次本机 `endpoint.json`；远程地址不回落到本机令牌。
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

    // ── 页面数据 ──────────────────────────────────────────────────────────

    pub fn train(&self) -> &TrainData {
        &self.train_data
    }

    pub fn train_mut(&mut self) -> &mut TrainData {
        &mut self.train_data
    }

    pub fn record(&self) -> &RecordData {
        &self.record_data
    }

    pub fn record_mut(&mut self) -> &mut RecordData {
        &mut self.record_data
    }

    pub fn cards(&self) -> &CardsData {
        &self.cards_data
    }

    pub fn cards_mut(&mut self) -> &mut CardsData {
        &mut self.cards_data
    }

    // ── 应用级动作 ────────────────────────────────────────────────────────

    /// 应用级动作的唯一写入口。
    pub fn dispatch_app(&mut self, action: AppAction) {
        match action {
            AppAction::SwitchModule(module) => self.set_module(module),
            AppAction::OpenRun(run_id) => self.open_run(run_id),
            AppAction::CloseRun => self.close_run(),
            AppAction::Refresh => self.refresh(),
            AppAction::Connect => self.connect(),
            AppAction::Restart => self.restart(),
            AppAction::SetAppearance(appearance) => self.set_appearance(appearance),
            AppAction::SetTheme(theme) => self.theme = theme,
            AppAction::SetAutoLaunch(enabled) => self.auto_launch = enabled,
        }
    }

    /// 切换一级模块；首次进入卡牌模块时加载卡牌数据。
    fn set_module(&mut self, module: Module) {
        self.tabs.activate(&module.entry());
        if module == Module::Cards {
            crate::pages::cards::data::ensure(self);
        }
    }

    fn set_appearance(&mut self, appearance: Appearance) {
        self.appearance = appearance;
    }

    /// 进入训练记录二级页，落在「详情」页签并清空上一条记录的数据。
    ///
    /// 只做导航与状态归零；详情、日志与报告由调用方随后拉取，
    /// 统一入口是 `commands::open_run`。
    pub fn open_run(&mut self, run_id: String) {
        self.selected_run = Some(run_id);
        if self.page() != Page::Record {
            self.tabs.push(Page::Record);
        }
        self.record_data.open();
    }

    /// 返回训练记录列表并清空当前记录数据。
    pub fn close_run(&mut self) {
        if self.page() == Page::Record {
            self.tabs.pop();
        }
        self.selected_run = None;
        self.record_data.clear();
    }

    /// 顶栏刷新与抽屉外的刷新：列表页刷新记录；记录页刷新当前页签的数据。
    fn refresh(&mut self) {
        crate::pages::train::data::reload_runs(self);
        if self.page() != Page::Record {
            return;
        }
        crate::pages::train_record::data::reload_current(self);
    }

    // ── 后台任务 ──────────────────────────────────────────────────────────

    /// 后台任务：线程计算结果后回推一笔状态更新，由 `poll_updates` 应用。
    pub fn spawn_update(
        &self,
        job: impl FnOnce() -> StateUpdate + Send + 'static,
    ) -> Result<(), String> {
        self.pending.fetch_add(1, Ordering::Relaxed);
        let tx = self.updates_tx.clone();
        crate::rattune_rune::task::spawn("admin update", move || {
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
    pub fn poll_updates(&mut self, tx: &mut Tx) -> bool {
        let changed = self.apply_updates();
        // 日志更新后跟到末尾；详情未加载或不在详情页签时不消费请求。
        if self.page() == Page::Record
            && self.record_data.run_tab() == RunTab::Detail
            && self.record_data.detail().is_some()
            && self.record_data.take_log_scroll_pending()
        {
            tx.scroll_to_bottom_instant("run-log-scroll");
        }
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

    /// 连接检查；本机地址失败且允许时自动拉起服务端后重试。
    pub fn connect(&mut self) {
        let (base, token) = (self.base(), self.effective_token());
        let auto_launch = self.auto_launch && self.local_server_supported();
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
            Box::new(move |state: &mut AppState| {
                // 重启期间的连接检查会被停机打断，结果不能覆盖重启结果。
                if state.restarting {
                    return;
                }
                match result {
                    Ok(_) => {
                        state.connected = true;
                        state.status = format!("已连接 {}", state.base());
                        state.error = None;
                        state.reload_after_connect();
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

    /// 连接成功后补齐当前页数据。
    fn reload_after_connect(&mut self) {
        crate::pages::train::data::reload_runs(self);
        if self.selected_run.is_some() {
            crate::pages::train_record::data::reload_detail(self);
            crate::pages::train_record::data::reload_log(self);
            if self.page() == Page::Record && self.record_data.run_tab() == RunTab::Report {
                crate::pages::train_record::data::reload_report(self);
            }
        }
        if self.module() == Module::Cards {
            crate::pages::cards::data::ensure(self);
        }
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
        crate::pages::train::data::invalidate(self);
        crate::pages::train_record::data::invalidate(self);
        crate::pages::cards::data::invalidate(self);
        let _ = self.spawn_update(move || {
            let result = api::restart_server(&base);
            Box::new(move |state: &mut AppState| {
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
                        crate::pages::train::data::reload_runs(state);
                        if state.selected_run.is_some() {
                            crate::pages::train_record::data::reload_detail(state);
                            crate::pages::train_record::data::reload_log(state);
                        }
                        if state.module() == Module::Cards {
                            // 地址没变时 `ensure` 不会重载，这里强制取一次。
                            crate::pages::cards::data::invalidate(state);
                            crate::pages::cards::data::ensure(state);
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
    fn tick(&mut self) {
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
        match self.page() {
            Page::Train => crate::pages::train::data::reload_runs(self),
            Page::Record => match self.record_data.run_tab() {
                RunTab::Detail => {
                    crate::pages::train_record::data::reload_detail(self);
                    crate::pages::train_record::data::reload_log(self);
                }
                // 报告按明细全量聚合，不在 2 秒轮询里重复读取；切页签或点刷新时更新。
                RunTab::Report => {}
            },
            Page::Cards | Page::Settings => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_and_appearance_preferences_round_trip_with_fallback() {
        let mut state = AppState::default();
        state.apply_preferences("", "", "moon_white", "dark");
        assert_eq!(state.theme(), RattunePreset::MoonWhite);
        assert_eq!(state.appearance(), Appearance::Dark);
        state.apply_preferences("", "", "unknown-theme", "weird");
        assert_eq!(state.theme(), RattunePreset::DEFAULT);
        assert_eq!(state.appearance(), Appearance::System);
        assert_eq!(preset_key(RattunePreset::InkGold), "ink_gold");
    }

    #[test]
    fn opening_a_run_carries_the_id_into_the_record_page() {
        let mut state = AppState::default();
        state.dispatch_app(AppAction::OpenRun("s15".to_string()));
        assert_eq!(state.page(), Page::Record);
        assert_eq!(state.selected_run(), Some("s15"));
        assert_eq!(state.record().run_tab(), RunTab::Detail);
    }

    #[test]
    fn delete_confirm_opens_cancels_and_resets_on_leave() {
        use crate::pages::train_record::data::{Action, dispatch_in};
        let mut state = AppState::default();
        state.dispatch_app(AppAction::OpenRun("s15".to_string()));
        dispatch_in(&mut state, Action::AskDelete);
        assert!(state.record().delete_confirm_open());
        dispatch_in(&mut state, Action::CancelDelete);
        assert!(!state.record().delete_confirm_open());
        dispatch_in(&mut state, Action::AskDelete);
        state.dispatch_app(AppAction::CloseRun);
        assert!(
            !state.record().delete_confirm_open(),
            "离开记录页时收起确认框"
        );
    }

    #[test]
    fn closing_a_run_returns_to_the_list() {
        let mut state = AppState::default();
        state.dispatch_app(AppAction::OpenRun("s15".to_string()));
        state.dispatch_app(AppAction::CloseRun);
        assert_eq!(state.page(), Page::Train);
        assert_eq!(state.selected_run(), None);
        assert!(state.record().detail().is_none());
    }

    #[test]
    fn switching_modules_activates_the_page_entry() {
        let mut state = AppState::default();
        state.dispatch_app(AppAction::SwitchModule(Module::Settings));
        assert_eq!(state.page(), Page::Settings);
        assert_eq!(state.module(), Module::Settings);
    }

    #[test]
    fn new_log_content_requests_scroll_to_bottom() {
        let mut state = AppState::default();
        state.dispatch_app(AppAction::OpenRun("s15".to_string()));
        assert!(!state.record_data.take_log_scroll_pending());
        state.record_mut().apply_log("一".to_string());
        assert!(state.record_data.take_log_scroll_pending());
        state.record_mut().apply_log("一".to_string());
        assert!(
            !state.record_data.take_log_scroll_pending(),
            "日志未变化时不重复请求"
        );
        state.record_mut().apply_log("二".to_string());
        assert!(state.record_data.take_log_scroll_pending());
    }

    #[test]
    fn pushed_updates_apply_on_poll() {
        let mut state = AppState::default();
        state
            .spawn_update(|| Box::new(|state: &mut AppState| state.status = "已更新".to_string()))
            .expect("后台任务应启动");
        for _ in 0..100 {
            if state.apply_updates() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(state.status(), "已更新");
        assert_eq!(state.pending.load(Ordering::Relaxed), 0);
    }
}
