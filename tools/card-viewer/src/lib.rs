//! 文明战旗卡牌查看工具：连接服务端卡牌/技能索引与详情接口。
//!
//! 桌面端 `cargo run` 直接启动；iOS 通过 [`rune::ios::view_app`] 暴露 C 工厂，
//! 由 `ios/ios-app` 打包成独立应用。

mod api;
mod view;

use api::CardFilters;
use rune::{App, AppHandle, AppSpec, ColorScheme, Key, KeyEvent, Pixels, TextEdit, Tx};
use serde_json::Value;

pub use api::{DEFAULT_URL, LOCAL_URL, RELEASE_URL};

/// 列表行高，供键盘选择时估算滚动位置。
pub const ROW_H: f32 = 34.0;

/// 中文字体：与客户端共用同一份子集，覆盖全部卡牌/技能文本与工具界面用字。
const CJK_FONT: &[u8] =
    include_bytes!("../../../client/assets/common/fonts/NotoSansSC-Regular-subset.ttf");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Cards,
    Skills,
}

/// 详情内页签；技能页的第二页由界面标为「效果」。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DetailTab {
    Overview,
    Skills,
    Json,
}

/// 界面外观：跟随系统，或固定浅色 / 深色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    System,
    Light,
    Dark,
}

impl Appearance {
    /// 解析为令牌用的深色标志。
    #[must_use]
    pub(crate) fn resolve(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }

    fn color_scheme(self) -> ColorScheme {
        match self {
            Self::System => ColorScheme::System,
            Self::Light => ColorScheme::Light,
            Self::Dark => ColorScheme::Dark,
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

pub struct State {
    handle: Option<AppHandle<State>>,
    url: TextEdit,
    tab: Tab,
    detail_open: bool,
    /// 详情页横向拖动中的位移（点）；`None` 时按开关取静止位置。
    detail_drag: Option<f32>,
    settings_open: bool,
    appearance: Appearance,
    connected_base: Option<String>,
    loading: bool,
    status: String,
    error: Option<String>,
    version: String,
    locale: String,
    card_query: TextEdit,
    card_filters: CardFilters,
    card_items: Vec<Value>,
    card_total: Option<usize>,
    selected_card: Option<String>,
    card_detail: Option<Value>,
    card_detail_json: String,
    card_detail_tab: DetailTab,
    face: Face,
    cards_seq: u64,
    card_seq: u64,
    face_seq: u64,
    skill_query: TextEdit,
    skill_items: Vec<Value>,
    skill_total: Option<usize>,
    selected_skill: Option<String>,
    skill_detail: Option<Value>,
    skill_detail_json: String,
    skill_detail_tab: DetailTab,
    skills_seq: u64,
    skill_seq: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            handle: None,
            url: TextEdit::new(DEFAULT_URL),
            tab: Tab::Cards,
            detail_open: false,
            detail_drag: None,
            settings_open: false,
            appearance: Appearance::System,
            connected_base: None,
            loading: false,
            status: "未连接".to_string(),
            error: None,
            version: String::new(),
            locale: String::new(),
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
        }
    }
}

impl State {
    pub fn switch_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.close_detail();
        self.settings_open = false;
    }

    /// 点卡后打开手机端的全屏详情页。
    pub fn open_card_detail(&mut self, id: &str) {
        self.tab = Tab::Cards;
        self.select_card(id);
        self.detail_open = true;
    }

    /// 点技能后打开手机端的全屏详情页。
    pub fn open_skill_detail(&mut self, id: &str) {
        self.tab = Tab::Skills;
        self.select_skill(id);
        self.detail_open = true;
    }

    /// 关闭全屏详情页，并清理拖动中的位移。
    pub fn close_detail(&mut self) {
        self.detail_open = false;
        self.detail_drag = None;
    }

    pub fn open_settings(&mut self) {
        self.settings_open = true;
    }

    pub fn close_settings(&mut self) {
        self.settings_open = false;
    }

    /// 切换界面外观：下次重建视图时使用新令牌，原生窗口外观同步。
    pub fn set_appearance(&mut self, appearance: Appearance) {
        if self.appearance == appearance {
            return;
        }
        self.appearance = appearance;
        if let Some(handle) = &self.handle {
            handle.set_color_scheme(appearance.color_scheme());
        }
    }

    /// 切换当前页签的详情内页签。
    pub fn switch_detail_tab(&mut self, tab: DetailTab) {
        match self.tab {
            Tab::Cards => self.card_detail_tab = tab,
            Tab::Skills => self.skill_detail_tab = tab,
        }
    }

    /// 键盘上下移动选中项，并把列表滚到该项估算位置。
    pub fn move_selection(&mut self, delta: i32, tx: &mut Tx) {
        let (id, scroll_key, y, cards) = {
            let (items, selected, scroll_key) = match self.tab {
                Tab::Cards => (&self.card_items, &self.selected_card, "card-list-scroll"),
                Tab::Skills => (&self.skill_items, &self.selected_skill, "skill-list-scroll"),
            };
            if items.is_empty() {
                return;
            }
            let current = selected.as_ref().and_then(|selected| {
                items
                    .iter()
                    .position(|item| api::text_field(item, "id") == *selected)
            });
            let next = match current {
                Some(index) => (index as i32 + delta).clamp(0, items.len() as i32 - 1) as usize,
                None => 0,
            };
            (
                api::text_field(&items[next], "id"),
                scroll_key,
                next as f32 * ROW_H,
                self.tab == Tab::Cards,
            )
        };
        if cards {
            self.select_card(&id);
        } else {
            self.select_skill(&id);
        }
        tx.scroll_to_y(scroll_key, y);
    }

    /// 连接当前地址，同时拉取卡牌与技能索引。
    pub fn connect(&mut self) {
        let base = api::normalize_base(&self.url.text);
        self.url = TextEdit::new(base.clone());
        self.loading = true;
        self.error = None;
        self.settings_open = false;
        self.status = format!("连接 {base}…");
        self.connected_base = Some(base);
        self.version.clear();
        self.locale.clear();
        self.card_total = None;
        self.skill_total = None;
        self.card_items.clear();
        self.skill_items.clear();
        self.clear_card_detail();
        self.clear_skill_detail();
        self.reload_cards();
        self.reload_skills();
    }

    /// 按当前搜索词与筛选条件重新请求卡牌索引。
    pub fn reload_cards(&mut self) {
        let (Some(base), Some(handle)) = (self.connected_base.clone(), self.handle.clone()) else {
            return;
        };
        let query = self.card_query.text.clone();
        let filters = self.card_filters;
        self.cards_seq += 1;
        let seq = self.cards_seq;
        let spawn = rune::task::spawn("card-viewer cards", move || {
            let result = api::fetch_cards(&base, &query, filters);
            handle.update(move |state, tx| {
                if state.cards_seq != seq {
                    return;
                }
                state.loading = false;
                match result {
                    Ok(body) => state.apply_card_index(body),
                    Err(error) => state.error = Some(error),
                }
                tx.instant();
            });
        });
        if let Err(error) = spawn {
            self.loading = false;
            self.error = Some(format!("无法启动卡牌索引任务：{error}"));
        }
    }

    fn apply_card_index(&mut self, body: Value) {
        self.apply_version(&body);
        self.card_items = body
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.card_total = Some(self.card_items.len());
        let ids: Vec<String> = self
            .card_items
            .iter()
            .filter_map(|item| item.get("id").and_then(Value::as_str))
            .map(str::to_string)
            .collect();
        let keep_selection = self
            .selected_card
            .as_ref()
            .is_some_and(|selected| ids.iter().any(|id| id == selected));
        if !keep_selection {
            self.clear_card_detail();
        }
        if self.selected_card.is_none()
            && let Some(first) = ids.first()
        {
            self.select_card(first);
        }
        self.refresh_status();
    }

    /// 选中卡牌并请求详情与卡面；过期响应按序号丢弃。
    pub fn select_card(&mut self, id: &str) {
        self.selected_card = Some(id.to_string());
        self.card_detail = None;
        self.card_detail_json.clear();
        self.face = Face::Loading;
        let (Some(base), Some(handle)) = (self.connected_base.clone(), self.handle.clone()) else {
            return;
        };

        self.card_seq += 1;
        let card_seq = self.card_seq;
        let card_id = id.to_string();
        let card_base = base.clone();
        let card_handle = handle.clone();
        let spawn = rune::task::spawn("card-viewer card", move || {
            let result = api::fetch_card(&card_base, &card_id);
            card_handle.update(move |state, tx| {
                if state.card_seq != card_seq {
                    return;
                }
                match result {
                    Ok(body) => {
                        state.card_detail_json = api::pretty(&body);
                        state.card_detail = Some(body);
                    }
                    Err(error) => state.error = Some(error),
                }
                tx.instant();
            });
        });
        if let Err(error) = spawn {
            self.error = Some(format!("无法启动卡牌详情任务：{error}"));
        }

        self.face_seq += 1;
        let face_seq = self.face_seq;
        let face_id = id.to_string();
        let spawn = rune::task::spawn("card-viewer face", move || {
            let result = api::fetch_face(&base, &face_id);
            handle.update(move |state, tx| {
                if state.face_seq != face_seq {
                    return;
                }
                state.face = match result {
                    Ok(Some(bytes)) => match api::decode_png(&bytes) {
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

    fn clear_card_detail(&mut self) {
        self.selected_card = None;
        self.card_detail = None;
        self.card_detail_json.clear();
        self.face = Face::None;
    }

    /// 按当前搜索词重新请求技能索引。
    pub fn reload_skills(&mut self) {
        let (Some(base), Some(handle)) = (self.connected_base.clone(), self.handle.clone()) else {
            return;
        };
        let query = self.skill_query.text.clone();
        self.skills_seq += 1;
        let seq = self.skills_seq;
        let spawn = rune::task::spawn("card-viewer skills", move || {
            let result = api::fetch_skills(&base, &query);
            handle.update(move |state, tx| {
                if state.skills_seq != seq {
                    return;
                }
                state.loading = false;
                match result {
                    Ok(body) => state.apply_skill_index(body),
                    Err(error) => state.error = Some(error),
                }
                tx.instant();
            });
        });
        if let Err(error) = spawn {
            self.loading = false;
            self.error = Some(format!("无法启动技能索引任务：{error}"));
        }
    }

    fn apply_skill_index(&mut self, body: Value) {
        self.apply_version(&body);
        self.skill_items = body
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.skill_total = Some(self.skill_items.len());
        let ids: Vec<String> = self
            .skill_items
            .iter()
            .filter_map(|item| item.get("id").and_then(Value::as_str))
            .map(str::to_string)
            .collect();
        let keep_selection = self
            .selected_skill
            .as_ref()
            .is_some_and(|selected| ids.iter().any(|id| id == selected));
        if !keep_selection {
            self.clear_skill_detail();
        }
        if self.selected_skill.is_none()
            && let Some(first) = ids.first()
        {
            self.select_skill(first);
        }
        self.refresh_status();
    }

    /// 选中技能并请求详情。
    pub fn select_skill(&mut self, id: &str) {
        self.selected_skill = Some(id.to_string());
        self.skill_detail = None;
        self.skill_detail_json.clear();
        let (Some(base), Some(handle)) = (self.connected_base.clone(), self.handle.clone()) else {
            return;
        };
        self.skill_seq += 1;
        let seq = self.skill_seq;
        let skill_id = id.to_string();
        let spawn = rune::task::spawn("card-viewer skill", move || {
            let result = api::fetch_skill(&base, &skill_id);
            handle.update(move |state, tx| {
                if state.skill_seq != seq {
                    return;
                }
                match result {
                    Ok(body) => {
                        state.skill_detail_json = api::pretty(&body);
                        state.skill_detail = Some(body);
                    }
                    Err(error) => state.error = Some(error),
                }
                tx.instant();
            });
        });
        if let Err(error) = spawn {
            self.error = Some(format!("无法启动技能详情任务：{error}"));
        }
    }

    fn clear_skill_detail(&mut self) {
        self.selected_skill = None;
        self.skill_detail = None;
        self.skill_detail_json.clear();
    }

    /// 从技能详情跳到引用它的卡牌。
    pub fn open_card(&mut self, id: &str) {
        self.tab = Tab::Cards;
        self.select_card(id);
        self.detail_open = true;
    }

    fn apply_version(&mut self, body: &Value) {
        if let Some(version) = body.get("version").and_then(Value::as_str)
            && !version.is_empty()
        {
            self.version = version.to_string();
        }
        if let Some(locale) = body.get("locale").and_then(Value::as_str)
            && !locale.is_empty()
        {
            self.locale = locale.to_string();
        }
    }

    fn refresh_status(&mut self) {
        let Some(base) = self.connected_base.clone() else {
            return;
        };
        let cards = self
            .card_total
            .map_or_else(|| "…".to_string(), |total| format!("{total} 张卡牌"));
        let skills = self
            .skill_total
            .map_or_else(|| "…".to_string(), |total| format!("{total} 个技能"));
        let version = if self.version.is_empty() {
            "（无）"
        } else {
            self.version.as_str()
        };
        self.status = format!("已连接 {base} · 版本 {version} · {cards} · {skills}");
    }
}

fn on_key(state: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    match &event.key {
        Key::Down => {
            state.move_selection(1, tx);
            true
        }
        Key::Up => {
            state.move_selection(-1, tx);
            true
        }
        _ => false,
    }
}

pub fn app() -> App<State> {
    rune::set_app_id("com.civilization.cardviewer");
    // iOS 的系统字体回退覆盖不全，内置中文字体并注册为 Han 脚本回退。
    let cjk_families = rune::text::add_static_font(CJK_FONT);
    let spec = AppSpec {
        on_key: Some(on_key),
        ..AppSpec::new("卡牌查看", (1100.0, 760.0), State::default, view::view)
    };
    let mut app = App::new(spec);
    for family in &cjk_families {
        app = app.script_fallback(*b"Hani", family);
    }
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
    use rune::render::cpu_boot::{self, Scene, Target};
    use rune::{Env, Runtime, TouchPhase};
    use serde_json::json;

    fn sample_state() -> State {
        State {
            connected_base: Some("http://127.0.0.1:8080".to_string()),
            version: "abc123".to_string(),
            locale: "zh-Hans".to_string(),
            card_items: vec![json!({
                "id": "adam-smith",
                "name": "亚当·斯密",
                "card_type": "minion",
                "era": "industrial",
                "level": 4,
                "display_cost": 3,
                "attack": 6,
                "health": 6,
                "scientist": true,
                "in_shop_pool": true,
                "play": ["mammal"]
            })],
            card_total: Some(1),
            card_detail: Some(json!({
                "card": {
                    "id": "adam-smith",
                    "name": "亚当·斯密",
                    "card_type": "minion",
                    "display_cost": 3,
                    "introduction": "苏格兰经济学家。",
                    "play": ["mammal"]
                },
                "skills": [{
                    "id": "division-of-labor",
                    "name": "分工",
                    "text": "使一个友方人科随从获得一次成长",
                    "effects": []
                }]
            })),
            card_detail_json: "{}".to_string(),
            selected_card: Some("adam-smith".to_string()),
            skill_items: vec![json!({
                "id": "division-of-labor",
                "name": "分工",
                "keyword": null,
                "cost": 1,
                "uses_per_turn": null
            })],
            skill_total: Some(1),
            skill_detail: Some(json!({
                "skill": {
                    "id": "division-of-labor",
                    "name": "分工",
                    "text": "使一个友方人科随从获得一次成长",
                    "effects": []
                },
                "cards": [{"id": "adam-smith", "name": "亚当·斯密"}]
            })),
            skill_detail_json: "{}".to_string(),
            selected_skill: Some("division-of-labor".to_string()),
            ..State::default()
        }
    }

    #[test]
    fn cjk_font_registers() {
        let families = rune::text::add_static_font(CJK_FONT);
        assert!(!families.is_empty(), "内置中文字体应能注册");
    }

    #[test]
    fn view_renders_cards_tab_and_detail() {
        let state = sample_state();
        let mut rt = Runtime::new(state, view::view, (1100.0, 760.0), Env::new(true, 2.0));
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("card-adam-smith").is_some());
        assert!(rt.find("card-detail").is_some());
        assert!(rt.find("server-url").is_some());
        assert!(rt.find("search-cards").is_some());
        assert!(rt.find("tab-skills").is_some());
    }

    #[test]
    fn view_renders_skills_tab() {
        let mut state = sample_state();
        state.switch_tab(Tab::Skills);
        let mut rt = Runtime::new(state, view::view, (1100.0, 760.0), Env::new(true, 2.0));
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("skill-division-of-labor").is_some());
        assert!(rt.find("skill-detail").is_some());
        assert!(rt.find("search-skills").is_some());
    }

    #[test]
    fn view_renders_on_a_phone_viewport() {
        let state = sample_state();
        let mut rt = Runtime::new(state, view::view, (393.0, 852.0), Env::new(true, 3.0));
        rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("card-adam-smith").is_some());
        assert!(rt.find("phone-search").is_some());
        assert!(rt.find("phone-tab-skills").is_some());
        assert!(rt.find("detail-page").is_some());
    }

    #[test]
    fn appearance_resolves_against_the_system() {
        assert!(Appearance::System.resolve(true));
        assert!(!Appearance::System.resolve(false));
        assert!(!Appearance::Light.resolve(true));
        assert!(Appearance::Dark.resolve(false));
    }

    #[test]
    fn appearance_tabs_rebuild_the_desktop_palette() {
        let mut rt = Runtime::new(
            sample_state(),
            view::view,
            (1100.0, 760.0),
            Env::new(true, 1.0),
        );
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.appearance, Appearance::System);
        let dark = pixel(&paint(&rt, 1100, 760), 1100, 4, 4);

        rt.click("appearance-light");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.appearance, Appearance::Light);
        let light = pixel(&paint(&rt, 1100, 760), 1100, 4, 4);
        assert_ne!(dark, light, "切到浅色后背景应换色");
    }

    #[test]
    fn phone_settings_switch_the_appearance() {
        let mut state = sample_state();
        state.settings_open = true;
        let mut rt = phone_runtime(state);
        assert!(rt.find("appearance-light").is_some());
        rt.click("appearance-dark");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.appearance, Appearance::Dark);
    }

    #[test]
    fn tapping_a_row_opens_the_full_screen_detail() {
        let state = sample_state();
        let mut rt = Runtime::new(state, view::view, (393.0, 852.0), Env::new(true, 3.0));
        rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.detail_open);
        rt.click("card-adam-smith");
        rt.frame(1.0 / 60.0);
        assert!(rt.state.detail_open);
        assert!(rt.find("detail-back").is_some());
    }

    #[test]
    fn edge_swipe_returns_from_the_detail_page() {
        let mut state = sample_state();
        state.detail_open = true;
        let mut rt = Runtime::new(state, view::view, (393.0, 852.0), Env::new(true, 3.0));
        rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        rt.touch(1, TouchPhase::Started, 8.0, 420.0, 0.0);
        rt.touch(1, TouchPhase::Moved, 300.0, 420.0, 0.05);
        rt.touch(1, TouchPhase::Ended, 300.0, 420.0, 0.1);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.detail_open);
    }

    const PHONE_W: u32 = 393;
    const PHONE_H: u32 = 852;

    fn phone_runtime(state: State) -> Runtime<State> {
        let mut rt = Runtime::new(
            state,
            view::view,
            (PHONE_W as f32, PHONE_H as f32),
            Env::new(true, 1.0),
        );
        rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        rt
    }

    fn paint(rt: &Runtime<State>, width: u32, height: u32) -> Vec<u8> {
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let scene = Scene::new(
            &rt.instances,
            &rt.text.atlas,
            &rt.images,
            (width, height),
            [0.0; 4],
        );
        cpu_boot::paint(&scene, &mut Target::new(&mut pixels, width, height), 1)
            .expect("headless CPU paint");
        pixels
    }

    fn paint_once(rt: &Runtime<State>) -> Vec<u8> {
        paint(rt, PHONE_W, PHONE_H)
    }

    fn pixel(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * width + x) * 4) as usize;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    }

    /// 元素内容区里字形墨迹的包围盒中心（窗口点）。内容区取矩形减去 padding 与 border，
    /// 圆角裁掉的角落不计入，避免把背景色当成墨迹。
    fn ink_center(pixels: &[u8], e: &rune::ElementInfo) -> (f32, f32) {
        let [x, y, w, h] = e.rect;
        let [inset_left, inset_top, inset_right, inset_bottom] = e.inset;
        let left = (x + inset_left).max(0.0);
        let top = (y + inset_top).max(0.0);
        let right = (x + w - inset_right).min(PHONE_W as f32);
        let bottom = (y + h - inset_bottom).min(PHONE_H as f32);
        let radius = e.radius.max(0.0);

        let x0 = left.floor() as u32;
        let y0 = top.floor() as u32;
        let x1 = (right.ceil() as u32).min(PHONE_W);
        let y1 = (bottom.ceil() as u32).min(PHONE_H);

        let mut histogram: std::collections::HashMap<[u8; 4], u32> =
            std::collections::HashMap::new();
        let mut inside = Vec::new();
        for py in y0..y1 {
            for pxx in x0..x1 {
                let fx = pxx as f32 + 0.5;
                let fy = py as f32 + 0.5;
                let corner_x = fx.clamp(x + radius, x + w - radius);
                let corner_y = fy.clamp(y + radius, y + h - radius);
                if (fx - corner_x).hypot(fy - corner_y) > radius {
                    continue;
                }
                let i = ((py * PHONE_W + pxx) * 4) as usize;
                let color = [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]];
                *histogram.entry(color).or_insert(0) += 1;
                inside.push((pxx, py, color));
            }
        }

        let background = histogram
            .into_iter()
            .max_by_key(|(_, count)| *count)
            .expect("元素内容区为空")
            .0;

        let mut min_x = u32::MAX;
        let mut min_y = u32::MAX;
        let mut max_x = 0;
        let mut max_y = 0;
        let mut any = false;
        for (pxx, py, color) in inside {
            let diff = |a: u8, b: u8| (i32::from(a) - i32::from(b)).abs();
            let delta = diff(color[0], background[0])
                .max(diff(color[1], background[1]))
                .max(diff(color[2], background[2]))
                .max(diff(color[3], background[3]));
            if delta > 8 {
                any = true;
                min_x = min_x.min(pxx);
                min_y = min_y.min(py);
                max_x = max_x.max(pxx);
                max_y = max_y.max(py);
            }
        }
        assert!(any, "元素内容区里没有找到字形墨迹");
        (
            (min_x as f32 + max_x as f32 + 1.0) / 2.0,
            (min_y as f32 + max_y as f32 + 1.0) / 2.0,
        )
    }

    /// 输入框只要求字形垂直居中，文字仍从左起排。
    fn assert_glyphs_centered(
        rt: &Runtime<State>,
        pixels: &[u8],
        key: &str,
        center_horizontally: bool,
    ) {
        let e = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("找不到元素 {key}"));
        let [x, y, w, h] = e.rect;
        let [inset_left, inset_top, inset_right, inset_bottom] = e.inset;
        let center_x = x + inset_left + (w - inset_left - inset_right) / 2.0;
        let center_y = y + inset_top + (h - inset_top - inset_bottom) / 2.0;
        let (ink_x, ink_y) = ink_center(pixels, &e);
        if center_horizontally {
            assert!(
                (ink_x - center_x).abs() <= 3.0,
                "{key} 水平未居中：墨迹中心 {ink_x:.1}，内容区中心 {center_x:.1}"
            );
        }
        assert!(
            (ink_y - center_y).abs() <= 4.0,
            "{key} 垂直未居中：墨迹中心 {ink_y:.1}，内容区中心 {center_y:.1}"
        );
    }

    #[test]
    fn phone_controls_center_their_glyphs() {
        let rt = phone_runtime(sample_state());
        let pixels = paint_once(&rt);
        assert_glyphs_centered(&rt, &pixels, "phone-search", false);
        for key in ["phone-tab-cards", "phone-tab-skills"] {
            assert_glyphs_centered(&rt, &pixels, key, true);
        }
    }

    #[test]
    fn settings_controls_center_their_glyphs() {
        let mut state = sample_state();
        state.settings_open = true;
        let rt = phone_runtime(state);
        let pixels = paint_once(&rt);
        assert_glyphs_centered(&rt, &pixels, "settings-url", false);
        assert_glyphs_centered(&rt, &pixels, "settings-connect", true);
    }
}
