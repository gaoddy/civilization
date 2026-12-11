//! 客户端状态：服务器连接、run 选择、轮询与写操作。
//!
//! 所有聚合数据来自服务端；这里只保存原始 JSON 与界面状态。

use std::time::{Duration, Instant};

use rune::{AppHandle, TextEdit};
use serde_json::{Value, json};

use crate::api;

/// 页面页签。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Runs,
    Detail,
    Report,
    Settings,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Runs, Tab::Detail, Tab::Report, Tab::Settings];

    pub fn label(self) -> &'static str {
        match self {
            Self::Runs => "训练",
            Self::Detail => "详情",
            Self::Report => "报告",
            Self::Settings => "设置",
        }
    }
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
        }
    }
}

/// 客户端整体状态。
pub struct State {
    pub handle: Option<AppHandle<State>>,
    pub tab: Tab,
    pub server: TextEdit,
    pub token: TextEdit,
    pub auto_launch: bool,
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
    pub last_poll: Instant,
    pub runs_seq: u64,
    pub detail_seq: u64,
    pub log_seq: u64,
    pub report_seq: u64,
    pub action_seq: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            handle: None,
            tab: Tab::Runs,
            server: TextEdit::new("http://127.0.0.1:8790"),
            token: TextEdit::new(""),
            auto_launch: true,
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
            last_poll: Instant::now(),
            runs_seq: 0,
            detail_seq: 0,
            log_seq: 0,
            report_seq: 0,
            action_seq: 0,
        }
    }
}

impl State {
    pub fn base(&self) -> String {
        api::normalize_base(&self.server.text)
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
        let (Some(handle), base, token) =
            (self.handle.clone(), self.base(), self.effective_token())
        else {
            return;
        };
        let auto_launch = self.auto_launch;
        let _ = rune::task::spawn("hub connect", move || {
            let mut result = api::get(&base, &token, "/api/health");
            if result.is_err() && auto_launch && api::is_loopback(&base) {
                if let Err(error) = api::launch_server(&base) {
                    result = Err(error);
                } else {
                    let token = token.clone();
                    result = api::get(&base, &token, "/api/health");
                }
            }
            handle.update(move |state, tx| {
                match result {
                    Ok(_) => {
                        state.connected = true;
                        state.status = format!("已连接 {}", state.base());
                        state.error = None;
                        state.reload_runs_inner();
                        if state.selected.is_some() {
                            state.reload_detail_inner();
                            state.reload_log_inner();
                        }
                    }
                    Err(error) => {
                        state.connected = false;
                        state.status = "连接失败".to_string();
                        state.error = Some(error);
                    }
                }
                tx.instant();
            });
        });
    }

    /// 每 2 秒刷新当前页签的数据；训练结束后自动降频。
    pub fn tick(&mut self) {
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
        match self.tab {
            Tab::Runs => self.reload_runs(),
            Tab::Detail => {
                self.reload_detail();
                self.reload_log();
            }
            // 报告按明细全量聚合，不在 2 秒轮询里重复读取；切页签或点刷新时更新。
            Tab::Report | Tab::Settings => {}
        }
    }

    pub fn reload_runs(&mut self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let (base, token) = (self.base(), self.effective_token());
        self.runs_seq += 1;
        let seq = self.runs_seq;
        let _ = rune::task::spawn("hub runs", move || {
            let result = api::get(&base, &token, "/api/runs");
            handle.update(move |state, tx| {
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
                tx.instant();
            });
        });
    }

    fn reload_runs_inner(&mut self) {
        self.reload_runs();
    }

    pub fn select_run(&mut self, run_id: String) {
        self.selected = Some(run_id);
        self.tab = Tab::Detail;
        self.detail = None;
        self.report = None;
        self.reload_detail();
        self.reload_log();
    }

    pub fn reload_detail(&mut self) {
        let (Some(handle), Some(run_id)) = (self.handle.clone(), self.selected.clone()) else {
            return;
        };
        let (base, token) = (self.base(), self.effective_token());
        self.detail_seq += 1;
        let seq = self.detail_seq;
        let _ = rune::task::spawn("hub detail", move || {
            let result = api::get(&base, &token, &format!("/api/runs/{run_id}"));
            handle.update(move |state, tx| {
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
                tx.instant();
            });
        });
    }

    fn reload_detail_inner(&mut self) {
        self.reload_detail();
    }

    pub fn reload_log(&mut self) {
        let (Some(handle), Some(run_id)) = (self.handle.clone(), self.selected.clone()) else {
            return;
        };
        let (base, token) = (self.base(), self.effective_token());
        self.log_seq += 1;
        let seq = self.log_seq;
        let _ = rune::task::spawn("hub log", move || {
            let result = api::get(&base, &token, &format!("/api/runs/{run_id}/log?tail=500"));
            handle.update(move |state, tx| {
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
                tx.instant();
            });
        });
    }

    fn reload_log_inner(&mut self) {
        self.reload_log();
    }

    pub fn reload_report(&mut self) {
        let (Some(handle), Some(run_id)) = (self.handle.clone(), self.selected.clone()) else {
            return;
        };
        let (base, token, source) = (self.base(), self.effective_token(), self.source.as_str());
        let role = self.role.clone().unwrap_or_default();
        self.report_seq += 1;
        let seq = self.report_seq;
        let _ = rune::task::spawn("hub report", move || {
            let result = api::get(
                &base,
                &token,
                &format!("/api/runs/{run_id}/report?source={source}&role={role}"),
            );
            handle.update(move |state, tx| {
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
                tx.instant();
            });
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

    pub fn resume_run(&mut self) {
        if let Some(run_id) = self.selected.clone() {
            self.action(format!("/api/runs/{run_id}/resume"), json!({}), false);
        }
    }

    fn action(&mut self, path: String, body: Value, start: bool) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let (base, token) = (self.base(), self.effective_token());
        self.action_seq += 1;
        let seq = self.action_seq;
        let _ = rune::task::spawn("hub action", move || {
            let result = api::post(&base, &token, &path, body);
            handle.update(move |state, tx| {
                if state.action_seq != seq {
                    return;
                }
                match result {
                    Ok(value) => {
                        state.error = None;
                        if start && let Some(run_id) = value.get("run_id").and_then(Value::as_str) {
                            state.selected = Some(run_id.to_string());
                            state.tab = Tab::Detail;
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
                tx.instant();
            });
        });
    }

    fn form_body(&self) -> Value {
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
}
