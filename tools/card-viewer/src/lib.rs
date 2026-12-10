//! 文明战旗卡牌查看工具：连接服务端 `GET /content`，浏览卡牌与卡面。
//!
//! 桌面端 `cargo run` 直接启动；iOS 通过 [`rune::ios::view_app`] 暴露 C 工厂，
//! 由 `ios/ios-app` 打包成独立应用。

mod content;
mod view;

use std::collections::HashMap;

use rune::{App, AppHandle, AppSpec, Pixels, TextEdit};
use serde_json::Value;

pub use content::DEFAULT_URL;

/// 详情区的卡面状态。
pub enum Face {
    None,
    Loading,
    Missing,
    Image(Pixels),
}

pub struct State {
    handle: Option<AppHandle<State>>,
    url: TextEdit,
    query: TextEdit,
    connected_base: Option<String>,
    loading: bool,
    status: String,
    error: Option<String>,
    version: String,
    cards: Vec<Value>,
    skills: HashMap<String, Value>,
    filtered: Vec<usize>,
    selected: Option<usize>,
    detail_lines: Vec<(String, String)>,
    detail_skills: Vec<(String, String)>,
    detail_json: String,
    face: Face,
    content_seq: u64,
    face_seq: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            handle: None,
            url: TextEdit::new(DEFAULT_URL),
            query: TextEdit::new(""),
            connected_base: None,
            loading: false,
            status: "未连接".to_string(),
            error: None,
            version: String::new(),
            cards: Vec::new(),
            skills: HashMap::new(),
            filtered: Vec::new(),
            selected: None,
            detail_lines: Vec::new(),
            detail_skills: Vec::new(),
            detail_json: String::new(),
            face: Face::None,
            content_seq: 0,
            face_seq: 0,
        }
    }
}

impl State {
    /// 重新计算搜索过滤结果。
    pub fn refresh_filter(&mut self) {
        let query = self.query.text.clone();
        self.filtered = (0..self.cards.len())
            .filter(|&index| content::matches_query(&self.cards[index], &query))
            .collect();
    }

    /// 连接当前地址，结果通过 [`AppHandle::update`] 回到界面线程。
    pub fn connect(&mut self) {
        let base = content::normalize_base(&self.url.text);
        self.url = TextEdit::new(base.clone());
        self.loading = true;
        self.error = None;
        self.status = format!("连接 {base}…");
        let Some(handle) = self.handle.clone() else {
            self.loading = false;
            self.error = Some("应用句柄未就绪".to_string());
            return;
        };
        self.content_seq += 1;
        let seq = self.content_seq;
        let spawn = rune::task::spawn("card-viewer content", move || {
            let result = content::fetch_content(&base);
            handle.update(move |state, tx| {
                if state.content_seq != seq {
                    return;
                }
                state.loading = false;
                match result {
                    Ok(content) => state.apply_content(&base, content),
                    Err(error) => {
                        state.error = Some(error);
                        state.status = String::new();
                    }
                }
                tx.instant();
            });
        });
        if let Err(error) = spawn {
            self.loading = false;
            self.error = Some(format!("无法启动连接任务：{error}"));
        }
    }

    fn apply_content(&mut self, base: &str, content: content::Content) {
        self.version = content.version;
        self.cards = content.cards;
        self.skills = content.skills;
        self.connected_base = Some(base.to_string());
        self.status = format!(
            "已连接 {base} · 内容版本 {} · {} 张卡牌",
            if self.version.is_empty() {
                "（无）"
            } else {
                self.version.as_str()
            },
            self.cards.len()
        );
        self.selected = None;
        self.face = Face::None;
        self.detail_lines.clear();
        self.detail_skills.clear();
        self.detail_json.clear();
        self.refresh_filter();
        if let Some(&first) = self.filtered.first() {
            self.select(first);
        }
    }

    /// 选中卡牌并请求卡面；过期响应按序号丢弃。
    pub fn select(&mut self, index: usize) {
        if index >= self.cards.len() {
            return;
        }
        let (lines, skills, json) = {
            let card = &self.cards[index];
            (
                content::detail_lines(card),
                content::skill_lines(card, &self.skills),
                content::raw_json(card),
            )
        };
        self.selected = Some(index);
        self.detail_lines = lines;
        self.detail_skills = skills;
        self.detail_json = json;

        let (Some(base), Some(handle)) = (self.connected_base.clone(), self.handle.clone()) else {
            self.face = Face::None;
            return;
        };
        let id = content::card_id(&self.cards[index]).to_string();
        self.face = Face::Loading;
        self.face_seq += 1;
        let seq = self.face_seq;
        let spawn = rune::task::spawn("card-viewer face", move || {
            let result = content::fetch_face(&base, &id);
            handle.update(move |state, tx| {
                if state.face_seq != seq {
                    return;
                }
                state.face = match result {
                    Ok(Some(bytes)) => match content::decode_png(&bytes) {
                        Some((width, height, rgba)) => {
                            Face::Image(Pixels::from_rgba(width, height, rgba))
                        }
                        None => Face::Missing,
                    },
                    Ok(None) => Face::Missing,
                    Err(error) => {
                        state.error = Some(error);
                        Face::Missing
                    }
                };
                tx.instant();
            });
        });
        if let Err(error) = spawn {
            self.face = Face::Missing;
            self.error = Some(format!("无法启动卡面任务：{error}"));
        }
    }
}

pub fn app() -> App<State> {
    rune::set_app_id("com.civilization.cardviewer");
    let app = App::new(AppSpec::new(
        "卡牌查看",
        (1100.0, 760.0),
        State::default,
        view::view,
    ));
    let handle = app.handle();
    app.init(move || State {
        handle: Some(handle),
        ..State::default()
    })
}

pub fn start() {
    app().run();
}

/// SwiftUI / UIKit 宿主用的 C 工厂；返回 +1 持有的 `RuneView *`。
#[cfg(target_os = "ios")]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn card_viewer_create_view() -> *mut std::ffi::c_void {
    rune::ios::view_app(app())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};
    use serde_json::json;

    fn sample_state() -> State {
        let mut state = State {
            connected_base: Some("http://127.0.0.1:8080".to_string()),
            cards: vec![
                json!({
                    "id": "adam-smith",
                    "card_type": "minion",
                    "era": "industrial",
                    "display_cost": 3,
                    "attack": 4,
                    "health": 5,
                    "skills": ["wealth-of-nations"]
                }),
                json!({
                    "id": "louis-pasteur",
                    "card_type": "minion",
                    "era": "industrial",
                    "skills": []
                }),
            ],
            ..State::default()
        };
        state.skills.insert(
            "wealth-of-nations".to_string(),
            json!({"id": "wealth-of-nations", "keyword": "battlecry"}),
        );
        state.refresh_filter();
        state
    }

    #[test]
    fn filter_and_selection_fill_the_detail() {
        let mut state = sample_state();
        state.select(0);
        assert_eq!(state.filtered, vec![0, 1]);
        assert_eq!(state.selected, Some(0));
        assert!(state.detail_json.contains("adam-smith"));
        assert_eq!(state.detail_skills.len(), 1);
        assert!(state.detail_skills[0].1.contains("battlecry"));

        state.query = TextEdit::new("pasteur");
        state.refresh_filter();
        assert_eq!(state.filtered, vec![1]);
    }

    #[test]
    fn view_renders_the_selected_card() {
        let mut state = sample_state();
        state.select(0);
        let mut rt = Runtime::new(state, view::view, (1100.0, 760.0), Env::new(true, 2.0));
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("card-adam-smith").is_some());
        assert!(rt.find("card-detail").is_some());
        assert!(rt.find("server-url").is_some());
        assert!(rt.find("search").is_some());
    }

    #[test]
    fn view_renders_on_a_phone_viewport() {
        let mut state = sample_state();
        state.select(0);
        let mut rt = Runtime::new(state, view::view, (393.0, 852.0), Env::new(true, 3.0));
        rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("card-adam-smith").is_some());
        assert!(rt.find("card-detail").is_some());
    }
}
