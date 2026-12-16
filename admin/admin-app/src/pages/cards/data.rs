//! 卡牌页数据：卡牌与技能的索引、详情、卡面与筛选。
//!
//! 地址与访问令牌来自应用根共享状态；本页只保存卡牌相关状态与请求序号。
//! 状态字段与变更方法不对外公开；UI 只经只读访问器读取，写操作走 `dispatch`。

use rattune_app::RattuneAppHost;
use serde_json::Value;

use crate::AppState;
use crate::cards_api::{self as api, CardFilters};
use crate::rattune_rune::{Drag, Phase, Pixels, TextEdit, Tx};

/// 卡牌列表行高，供键盘选择时估算滚动位置。
pub const ROW_H: f32 = 34.0;

/// 卡牌模块的页签。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CardTab {
    #[default]
    Cards,
    Skills,
}

impl CardTab {
    /// 当前页签的列表滚动键。
    fn scroll_key(self) -> &'static str {
        match self {
            Self::Cards => "card-list-scroll",
            Self::Skills => "skill-list-scroll",
        }
    }
}

/// 卡牌/技能详情的内页签；技能页的第二页由界面标为「效果」。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DetailTab {
    #[default]
    Overview,
    Skills,
    Json,
}

/// 详情区的卡面状态。
#[derive(Default)]
pub enum Face {
    #[default]
    None,
    Loading,
    Missing,
    Image(Pixels),
}

/// 卡牌页状态。
#[derive(Default)]
pub struct CardsData {
    tab: CardTab,
    /// 卡牌数据当前对应的服务端地址；与 `base` 不同时重新加载。
    connected_base: Option<String>,
    loading: bool,
    status: String,
    error: Option<String>,
    version: String,
    locale: String,
    card_query: TextEdit,
    filters: CardFilters,
    card_items: Vec<Value>,
    card_total: Option<usize>,
    selected_card: Option<String>,
    card_detail: Option<Value>,
    card_detail_json: String,
    card_detail_tab: DetailTab,
    face: Face,
    skill_query: TextEdit,
    skill_items: Vec<Value>,
    skill_total: Option<usize>,
    selected_skill: Option<String>,
    skill_detail: Option<Value>,
    skill_detail_json: String,
    skill_detail_tab: DetailTab,
    /// 手机端全屏详情是否打开。
    detail_open: bool,
    /// 详情页横向拖动中的位移（点）；`None` 时按开关取静止位置。
    detail_drag: Option<f32>,
    cards_seq: u64,
    card_seq: u64,
    face_seq: u64,
    skills_seq: u64,
    skill_seq: u64,
}

impl CardsData {
    // ── 只读访问器 ────────────────────────────────────────────────────────

    pub fn tab(&self) -> CardTab {
        self.tab
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn connected_base(&self) -> Option<&str> {
        self.connected_base.as_deref()
    }

    pub fn locale(&self) -> &str {
        &self.locale
    }

    pub fn card_query(&self) -> &TextEdit {
        &self.card_query
    }

    pub fn card_query_mut(&mut self) -> &mut TextEdit {
        &mut self.card_query
    }

    pub fn skill_query(&self) -> &TextEdit {
        &self.skill_query
    }

    pub fn skill_query_mut(&mut self) -> &mut TextEdit {
        &mut self.skill_query
    }

    pub fn card_type(&self) -> Option<&'static str> {
        self.filters.card_type
    }

    pub fn scientist(&self) -> Option<bool> {
        self.filters.scientist
    }

    pub fn shop_pool(&self) -> Option<bool> {
        self.filters.in_shop_pool
    }

    pub fn card_items(&self) -> &[Value] {
        &self.card_items
    }

    pub fn skill_items(&self) -> &[Value] {
        &self.skill_items
    }

    pub fn card_total(&self) -> Option<usize> {
        self.card_total
    }

    pub fn skill_total(&self) -> Option<usize> {
        self.skill_total
    }

    pub fn selected_card(&self) -> Option<&str> {
        self.selected_card.as_deref()
    }

    pub fn selected_skill(&self) -> Option<&str> {
        self.selected_skill.as_deref()
    }

    pub fn card_detail(&self) -> Option<&Value> {
        self.card_detail.as_ref()
    }

    pub fn skill_detail(&self) -> Option<&Value> {
        self.skill_detail.as_ref()
    }

    pub fn card_detail_json(&self) -> &str {
        &self.card_detail_json
    }

    pub fn skill_detail_json(&self) -> &str {
        &self.skill_detail_json
    }

    /// 当前页签下详情区的内页签。
    pub fn detail_tab(&self) -> DetailTab {
        match self.tab {
            CardTab::Cards => self.card_detail_tab,
            CardTab::Skills => self.skill_detail_tab,
        }
    }

    pub fn face(&self) -> &Face {
        &self.face
    }

    pub fn detail_open(&self) -> bool {
        self.detail_open
    }

    pub fn detail_drag(&self) -> Option<f32> {
        self.detail_drag
    }

    // ── 变更 ──────────────────────────────────────────────────────────────

    fn switch_tab(&mut self, tab: CardTab) {
        self.tab = tab;
        self.close_detail();
    }

    fn switch_detail_tab(&mut self, tab: DetailTab) {
        match self.tab {
            CardTab::Cards => self.card_detail_tab = tab,
            CardTab::Skills => self.skill_detail_tab = tab,
        }
    }

    fn set_card_type(&mut self, card_type: Option<&'static str>) {
        self.filters.card_type = card_type;
    }

    fn set_scientist(&mut self, scientist: Option<bool>) {
        self.filters.scientist = scientist;
    }

    fn set_shop_pool(&mut self, in_shop_pool: Option<bool>) {
        self.filters.in_shop_pool = in_shop_pool;
    }

    /// 关闭全屏详情页，并清理拖动中的位移。
    fn close_detail(&mut self) {
        self.detail_open = false;
        self.detail_drag = None;
    }

    fn clear_card_detail(&mut self) {
        self.selected_card = None;
        self.card_detail = None;
        self.card_detail_json.clear();
        self.face = Face::None;
    }

    fn clear_skill_detail(&mut self) {
        self.selected_skill = None;
        self.skill_detail = None;
        self.skill_detail_json.clear();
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

    /// 应用卡牌详情响应。
    pub fn apply_card_detail(&mut self, body: Value) {
        self.card_detail_json = api::pretty(&body);
        self.card_detail = Some(body);
    }

    /// 应用技能详情响应。
    pub fn apply_skill_detail(&mut self, body: Value) {
        self.skill_detail_json = api::pretty(&body);
        self.skill_detail = Some(body);
    }

    /// 应用卡面响应。
    pub fn apply_face(&mut self, face: Face) {
        self.face = face;
    }

    /// 应用卡牌索引响应；返回需要重新拉取详情的卡牌。
    ///
    /// 选中项已不在新结果里时先清空详情；清空后由第一条结果补位，此时必须重新拉取。
    pub fn apply_index(&mut self, body: Value) -> Option<String> {
        self.apply_version(&body);
        self.card_items = body
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.card_total = Some(self.card_items.len());
        let keep_selection = self.selected_card.as_ref().is_some_and(|selected| {
            self.card_items
                .iter()
                .any(|item| matches_id(item, selected))
        });
        if !keep_selection {
            self.clear_card_detail();
        }
        let first = self
            .card_items
            .first()
            .and_then(|item| item.get("id").and_then(Value::as_str))
            .map(str::to_string);
        if self.selected_card.is_none() {
            self.selected_card = first.clone();
        }
        self.refresh_status();
        first.filter(|_| !keep_selection)
    }

    /// 应用技能索引响应；返回需要重新拉取详情的技能。
    pub fn apply_skill_index(&mut self, body: Value) -> Option<String> {
        self.apply_version(&body);
        self.skill_items = body
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.skill_total = Some(self.skill_items.len());
        let keep_selection = self.selected_skill.as_ref().is_some_and(|selected| {
            self.skill_items
                .iter()
                .any(|item| matches_id(item, selected))
        });
        if !keep_selection {
            self.clear_skill_detail();
        }
        let first = self
            .skill_items
            .first()
            .and_then(|item| item.get("id").and_then(Value::as_str))
            .map(str::to_string);
        if self.selected_skill.is_none() {
            self.selected_skill = first.clone();
        }
        self.refresh_status();
        first.filter(|_| !keep_selection)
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

/// 列表项是否为指定 id。
fn matches_id(item: &Value, id: &str) -> bool {
    item.get("id").and_then(Value::as_str) == Some(id)
}

/// 卡牌页的 Action。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// 切换卡牌/技能页签。
    SwitchTab(CardTab),
    /// 选中卡牌。
    SelectCard(String),
    /// 选中技能。
    SelectSkill(String),
    /// 切换详情区的内页签。
    SwitchDetailTab(DetailTab),
    /// 卡牌类型筛选。
    SetCardType(Option<&'static str>),
    /// 科学家筛选。
    SetScientist(Option<bool>),
    /// 商店池筛选。
    SetShopPool(Option<bool>),
    /// 手机端点卡：打开全屏详情。
    OpenCardDetail(String),
    /// 手机端点技能：打开全屏详情。
    OpenSkillDetail(String),
    /// 从技能详情跳到引用它的卡牌。
    OpenCard(String),
    /// 关闭全屏详情。
    CloseDetail,
    /// 按当前搜索词与筛选重新请求卡牌索引。
    ReloadCards,
    /// 按当前搜索词重新请求技能索引。
    ReloadSkills,
}

/// 卡牌页的写入口。
pub fn dispatch(host: &mut RattuneAppHost<AppState>, action: Action) {
    dispatch_in(&mut host.state, action);
}

/// 写入口的宿主无关形式。
pub fn dispatch_in(state: &mut AppState, action: Action) {
    match action {
        Action::SwitchTab(tab) => state.cards_mut().switch_tab(tab),
        Action::SelectCard(id) => select_card(state, &id),
        Action::SelectSkill(id) => select_skill(state, &id),
        Action::SwitchDetailTab(tab) => state.cards_mut().switch_detail_tab(tab),
        Action::SetCardType(card_type) => {
            state.cards_mut().set_card_type(card_type);
            reload_cards(state);
        }
        Action::SetScientist(scientist) => {
            state.cards_mut().set_scientist(scientist);
            reload_cards(state);
        }
        Action::SetShopPool(in_shop_pool) => {
            state.cards_mut().set_shop_pool(in_shop_pool);
            reload_cards(state);
        }
        Action::OpenCardDetail(id) => open_detail(state, CardTab::Cards, id),
        Action::OpenSkillDetail(id) => open_detail(state, CardTab::Skills, id),
        Action::OpenCard(id) => open_detail(state, CardTab::Cards, id),
        Action::CloseDetail => state.cards_mut().close_detail(),
        Action::ReloadCards => reload_cards(state),
        Action::ReloadSkills => reload_skills(state),
    }
}

/// 切到该页签、选中该项并打开手机端全屏详情。
fn open_detail(state: &mut AppState, tab: CardTab, id: String) {
    state.cards_mut().switch_tab(tab);
    match tab {
        CardTab::Cards => select_card(state, &id),
        CardTab::Skills => select_skill(state, &id),
    }
    state.cards_mut().detail_open = true;
}

/// 卡牌数据未按当前地址加载时重新加载；未连接时等连接成功后再加载。
pub fn ensure(state: &mut AppState) {
    if !state.connected() {
        return;
    }
    let base = state.base();
    if state.cards().connected_base() != Some(base.as_str()) {
        load(state);
    }
}

/// 按当前服务端地址拉取卡牌与技能索引。
pub fn load(state: &mut AppState) {
    let base = state.base();
    {
        let cards = state.cards_mut();
        cards.loading = true;
        cards.error = None;
        cards.status = format!("连接 {base}…");
        cards.connected_base = Some(base);
        cards.version.clear();
        cards.locale.clear();
        cards.card_total = None;
        cards.skill_total = None;
        cards.card_items.clear();
        cards.skill_items.clear();
        cards.clear_card_detail();
        cards.clear_skill_detail();
    }
    reload_cards(state);
    reload_skills(state);
}

/// 按当前搜索词与筛选条件重新请求卡牌索引。
pub fn reload_cards(state: &mut AppState) {
    let Some(base) = state.cards().connected_base().map(str::to_string) else {
        return;
    };
    let token = state.effective_token();
    let (query, filters) = {
        let cards = state.cards();
        (cards.card_query.text.clone(), cards.filters)
    };
    state.cards_mut().cards_seq += 1;
    let seq = state.cards().cards_seq;
    let spawn = state.spawn_update(move || {
        let result = api::fetch_cards(&base, &token, &query, filters);
        Box::new(move |state: &mut AppState| {
            if state.cards().cards_seq != seq {
                return;
            }
            state.cards_mut().loading = false;
            match result {
                Ok(body) => {
                    let select = state.cards_mut().apply_index(body);
                    if let Some(id) = select {
                        select_card(state, &id);
                    }
                }
                Err(error) => {
                    let cards = state.cards_mut();
                    cards.connected_base = None;
                    cards.error = Some(error);
                }
            }
        })
    });
    if let Err(error) = spawn {
        let cards = state.cards_mut();
        cards.loading = false;
        cards.error = Some(format!("无法启动卡牌索引任务：{error}"));
    }
}

/// 按当前搜索词重新请求技能索引。
pub fn reload_skills(state: &mut AppState) {
    let Some(base) = state.cards().connected_base().map(str::to_string) else {
        return;
    };
    let token = state.effective_token();
    let query = state.cards().skill_query.text.clone();
    state.cards_mut().skills_seq += 1;
    let seq = state.cards().skills_seq;
    let spawn = state.spawn_update(move || {
        let result = api::fetch_skills(&base, &token, &query);
        Box::new(move |state: &mut AppState| {
            if state.cards().skills_seq != seq {
                return;
            }
            state.cards_mut().loading = false;
            match result {
                Ok(body) => {
                    let select = state.cards_mut().apply_skill_index(body);
                    if let Some(id) = select {
                        select_skill(state, &id);
                    }
                }
                Err(error) => {
                    let cards = state.cards_mut();
                    cards.connected_base = None;
                    cards.error = Some(error);
                }
            }
        })
    });
    if let Err(error) = spawn {
        let cards = state.cards_mut();
        cards.loading = false;
        cards.error = Some(format!("无法启动技能索引任务：{error}"));
    }
}

/// 选中卡牌并请求详情与卡面；过期响应按序号丢弃。
pub fn select_card(state: &mut AppState, id: &str) {
    {
        let cards = state.cards_mut();
        cards.selected_card = Some(id.to_string());
        cards.card_detail = None;
        cards.card_detail_json.clear();
        cards.face = Face::Loading;
    }
    let Some(base) = state.cards().connected_base().map(str::to_string) else {
        return;
    };
    let token = state.effective_token();

    state.cards_mut().card_seq += 1;
    let card_seq = state.cards().card_seq;
    let card_id = id.to_string();
    let card_base = base.clone();
    let card_token = token.clone();
    let spawn = state.spawn_update(move || {
        let result = api::fetch_card(&card_base, &card_token, &card_id);
        Box::new(move |state: &mut AppState| {
            if state.cards().card_seq != card_seq {
                return;
            }
            match result {
                Ok(body) => state.cards_mut().apply_card_detail(body),
                Err(error) => state.cards_mut().error = Some(error),
            }
        })
    });
    if let Err(error) = spawn {
        state
            .cards_mut()
            .error
            .replace(format!("无法启动卡牌详情任务：{error}"));
    }

    state.cards_mut().face_seq += 1;
    let face_seq = state.cards().face_seq;
    let face_id = id.to_string();
    let face_base = base.clone();
    let face_token = token.clone();
    let spawn = state.spawn_update(move || {
        let result = api::fetch_face(&face_base, &face_token, &face_id);
        Box::new(move |state: &mut AppState| {
            if state.cards().face_seq != face_seq {
                return;
            }
            let face = match result {
                Ok(Some(bytes)) => match api::decode_png(&bytes) {
                    Some((width, height, rgba)) => {
                        Face::Image(Pixels::from_rgba(width, height, rgba))
                    }
                    None => Face::Missing,
                },
                Ok(None) => Face::Missing,
                Err(error) => {
                    state.cards_mut().error = Some(error);
                    Face::Missing
                }
            };
            state.cards_mut().apply_face(face);
        })
    });
    if let Err(error) = spawn {
        let cards = state.cards_mut();
        cards.face = Face::Missing;
        cards.error = Some(format!("无法启动卡面任务：{error}"));
    }
}

/// 选中技能并请求详情。
pub fn select_skill(state: &mut AppState, id: &str) {
    {
        let cards = state.cards_mut();
        cards.selected_skill = Some(id.to_string());
        cards.skill_detail = None;
        cards.skill_detail_json.clear();
    }
    let Some(base) = state.cards().connected_base().map(str::to_string) else {
        return;
    };
    let token = state.effective_token();
    state.cards_mut().skill_seq += 1;
    let seq = state.cards().skill_seq;
    let skill_id = id.to_string();
    let spawn = state.spawn_update(move || {
        let result = api::fetch_skill(&base, &token, &skill_id);
        Box::new(move |state: &mut AppState| {
            if state.cards().skill_seq != seq {
                return;
            }
            match result {
                Ok(body) => state.cards_mut().apply_skill_detail(body),
                Err(error) => state.cards_mut().error = Some(error),
            }
        })
    });
    if let Err(error) = spawn {
        state
            .cards_mut()
            .error
            .replace(format!("无法启动技能详情任务：{error}"));
    }
}

/// 键盘上下移动选中项，并把列表滚到该项估算位置。
pub fn move_selection(state: &mut AppState, delta: i32, tx: &mut Tx) {
    let (id, scroll_key, y, tab) = {
        let cards = state.cards();
        let (items, selected) = match cards.tab {
            CardTab::Cards => (&cards.card_items, &cards.selected_card),
            CardTab::Skills => (&cards.skill_items, &cards.selected_skill),
        };
        if items.is_empty() {
            return;
        }
        let current = selected
            .as_ref()
            .and_then(|selected| items.iter().position(|item| matches_id(item, selected)));
        let next = match current {
            Some(index) => (index as i32 + delta).clamp(0, items.len() as i32 - 1) as usize,
            None => 0,
        };
        let id = items[next]
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        (id, cards.tab.scroll_key(), next as f32 * ROW_H, cards.tab)
    };
    match tab {
        CardTab::Cards => select_card(state, &id),
        CardTab::Skills => select_skill(state, &id),
    }
    tx.scroll_to_y(scroll_key, y);
}

/// 手机端详情层的左缘拖动；由 Rune 的 `on_edge_drag` 回调直接调用。
pub fn on_detail_drag(state: &mut AppState, drag: &Drag, tx: &mut Tx, width: f32) {
    let width = width.max(1.0);
    match drag.phase {
        Phase::Down => state.cards_mut().detail_drag = Some(0.0),
        Phase::Move => {
            state.cards_mut().detail_drag = Some(drag.dx.clamp(0.0, width));
            tx.instant();
        }
        Phase::Up => {
            let x = drag.dx.clamp(0.0, width);
            if drag.cancelled() || (x < width * 0.32 && drag.velocity()[0] < 700.0) {
                state.cards_mut().detail_drag = Some(0.0);
            } else {
                state.cards_mut().close_detail();
            }
        }
    }
}

/// 停机前的在途请求可能晚到；递增序号让它们的结果失效。
pub fn invalidate(state: &mut AppState) {
    let cards = state.cards_mut();
    cards.cards_seq += 1;
    cards.card_seq += 1;
    cards.skill_seq += 1;
    cards.face_seq += 1;
}
