//! 训练记录页数据：run 详情、日志尾部与报告。
//!
//! 状态字段与变更方法不对外公开；UI 只经只读访问器读取，写操作走 `dispatch`。

use rattune_app::RattuneAppHost;
use serde_json::Value;

use crate::AppState;
use crate::api;
use crate::commands;
use crate::rattune_rune::OverlayTarget;
use crate::state::ResumeMode;

/// 删除确认框的浮层目标；宿主挂在应用外壳上。
pub const DELETE_CONFIRM: OverlayTarget = OverlayTarget::new("run-delete-confirm");

/// run 二级页内的页签。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunTab {
    #[default]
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

/// 报告数据源。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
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

/// 训练记录页状态。
#[derive(Default)]
pub struct RecordData {
    detail: Option<Value>,
    log: String,
    report: Option<Value>,
    run_tab: RunTab,
    source: Source,
    /// 报告角色筛选；`None` 表示全部角色。
    role: Option<String>,
    /// 删除确认框是否打开。
    delete_confirm: bool,
    detail_seq: u64,
    log_seq: u64,
    report_seq: u64,
    /// 日志内容有变化时置位；详情页轮询据此把日志滚动到底部跟随末尾。
    log_scroll_pending: bool,
}

impl RecordData {
    pub fn detail(&self) -> Option<&Value> {
        self.detail.as_ref()
    }

    pub fn log(&self) -> &str {
        &self.log
    }

    pub fn report(&self) -> Option<&Value> {
        self.report.as_ref()
    }

    pub fn run_tab(&self) -> RunTab {
        self.run_tab
    }

    pub fn source(&self) -> Source {
        self.source
    }

    pub fn role(&self) -> Option<&str> {
        self.role.as_deref()
    }

    pub fn delete_confirm_open(&self) -> bool {
        self.delete_confirm
    }

    pub fn open_delete_confirm(&mut self) {
        self.delete_confirm = true;
    }

    pub fn close_delete_confirm(&mut self) {
        self.delete_confirm = false;
    }

    /// 进入一条记录：落在「详情」页签，并清掉上一条记录的报告筛选。
    pub fn open(&mut self) {
        self.run_tab = RunTab::Detail;
        self.detail = None;
        self.report = None;
        // 新记录的报告默认看训练明细，不沿用上一条记录的筛选。
        self.source = Source::Train;
        self.role = None;
        self.delete_confirm = false;
        self.log.clear();
        self.log_scroll_pending = false;
    }

    /// 返回列表时清空当前记录的数据。
    pub fn clear(&mut self) {
        self.delete_confirm = false;
        self.detail = None;
        self.report = None;
        self.log.clear();
        self.log_scroll_pending = false;
    }

    /// 应用详情响应。
    pub fn apply_detail(&mut self, detail: Option<Value>) {
        self.detail = detail;
    }

    /// 应用日志尾部响应；内容变化时标记一次滚动到底部。
    pub fn apply_log(&mut self, log: String) {
        if self.log != log {
            self.log = log;
            self.log_scroll_pending = true;
        }
    }

    /// 取走待处理的滚动到底部请求。
    pub fn take_log_scroll_pending(&mut self) -> bool {
        std::mem::take(&mut self.log_scroll_pending)
    }

    /// 应用报告响应。
    pub fn apply_report(&mut self, report: Option<Value>) {
        self.report = report;
    }

    /// 切换页签；内容由调用方按新页签拉取。
    pub fn set_tab(&mut self, tab: RunTab) {
        self.run_tab = tab;
    }

    /// 切换报告数据源；换源后旧报告作废。
    pub fn set_source(&mut self, source: Source) {
        self.source = source;
        self.report = None;
    }

    /// 按角色筛选报告；换筛选后旧报告作废。
    pub fn set_role(&mut self, role: Option<String>) {
        self.role = role;
        self.report = None;
    }
}

/// 训练记录页的 Action。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// 切换详情/报告页签；进入报告页签时读取报告。
    OpenTab(RunTab),
    /// 切换报告数据源。
    SetSource(Source),
    /// 按角色筛选报告。
    SetRole(Option<String>),
    /// 刷新当前页签的数据。
    Refresh,
    /// 停止当前 run。
    Stop,
    /// 续跑当前 run。
    Resume(ResumeMode),
    /// 打开删除确认框。
    AskDelete,
    /// 关闭删除确认框。
    CancelDelete,
    /// 确认删除当前 run。
    ConfirmDelete,
    /// 返回训练记录列表。
    Back,
}

/// 训练记录页的写入口。
pub fn dispatch(host: &mut RattuneAppHost<AppState>, action: Action) {
    dispatch_in(&mut host.state, action);
}

/// 写入口的宿主无关形式。
pub fn dispatch_in(state: &mut AppState, action: Action) {
    match action {
        Action::OpenTab(tab) => {
            state.record_mut().set_tab(tab);
            reload_current(state);
        }
        Action::SetSource(source) => {
            state.record_mut().set_source(source);
            reload_report(state);
        }
        Action::SetRole(role) => {
            state.record_mut().set_role(role);
            reload_report(state);
        }
        Action::Refresh => reload_current(state),
        Action::Stop => commands::stop_run(state),
        Action::Resume(mode) => commands::resume_run(state, mode),
        Action::AskDelete => state.record_mut().open_delete_confirm(),
        Action::CancelDelete => state.record_mut().close_delete_confirm(),
        Action::ConfirmDelete => commands::delete_run(state),
        Action::Back => state.dispatch_app(crate::state::AppAction::CloseRun),
    }
}

/// 进入一条记录：清空旧数据并按新 run 拉取详情与日志。
pub fn enter(state: &mut AppState) {
    state.record_mut().open();
    reload_detail(state);
    reload_log(state);
}

/// 刷新当前页签；报告按明细全量聚合，只在切页签或显式刷新时读取。
pub fn reload_current(state: &mut AppState) {
    match state.record().run_tab() {
        RunTab::Detail => {
            reload_detail(state);
            reload_log(state);
        }
        RunTab::Report => reload_report(state),
    }
}

/// 拉取当前 run 的详情。
pub fn reload_detail(state: &mut AppState) {
    let Some(run_id) = state.selected_run().map(str::to_string) else {
        return;
    };
    let (base, token) = (state.base(), state.effective_token());
    state.record_mut().detail_seq += 1;
    let seq = state.record().detail_seq;
    let _ = state.spawn_update(move || {
        let result = api::get(&base, &token, &format!("/api/runs/{run_id}"));
        Box::new(move |state: &mut AppState| {
            if state.record().detail_seq != seq {
                return;
            }
            match result {
                Ok(value) => {
                    state.record_mut().apply_detail(Some(value));
                    state.clear_error();
                }
                Err(error) => state.set_error(error),
            }
        })
    });
}

/// 拉取当前 run 的日志尾部。
pub fn reload_log(state: &mut AppState) {
    let Some(run_id) = state.selected_run().map(str::to_string) else {
        return;
    };
    let (base, token) = (state.base(), state.effective_token());
    state.record_mut().log_seq += 1;
    let seq = state.record().log_seq;
    let _ = state.spawn_update(move || {
        let result = api::get(&base, &token, &format!("/api/runs/{run_id}/log?tail=500"));
        Box::new(move |state: &mut AppState| {
            if state.record().log_seq != seq {
                return;
            }
            if let Ok(value) = result {
                let tail = value
                    .get("tail")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                state.record_mut().apply_log(tail);
            }
        })
    });
}

/// 按当前数据源与角色筛选拉取报告。
pub fn reload_report(state: &mut AppState) {
    let Some(run_id) = state.selected_run().map(str::to_string) else {
        return;
    };
    let (base, token) = (state.base(), state.effective_token());
    let (source, role) = (
        state.record().source().as_str(),
        state.record().role().unwrap_or_default().to_string(),
    );
    state.record_mut().report_seq += 1;
    let seq = state.record().report_seq;
    let _ = state.spawn_update(move || {
        let result = api::get(
            &base,
            &token,
            &format!("/api/runs/{run_id}/report?source={source}&role={role}"),
        );
        Box::new(move |state: &mut AppState| {
            if state.record().report_seq != seq {
                return;
            }
            match result {
                Ok(value) => {
                    state.record_mut().apply_report(Some(value));
                    state.clear_error();
                }
                Err(error) => state.set_error(error),
            }
        })
    });
}

/// 停机前的在途请求可能晚到；递增序号让它们的结果失效。
pub fn invalidate(state: &mut AppState) {
    let record = state.record_mut();
    record.detail_seq += 1;
    record.log_seq += 1;
    record.report_seq += 1;
}
