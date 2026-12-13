//! 卡牌模块状态：索引、详情与卡面请求。
//!
//! 地址与访问令牌来自训练模块的设置；本模块只保存卡牌相关状态与请求序号。

use crate::rune::{Pixels, Tx};
use serde_json::Value;

use crate::cards_api as api;
use crate::state::{CardTab, DetailTab, Face, ROW_H, State};

impl State {
    pub fn cards_switch_tab(&mut self, tab: CardTab) {
        self.cards_tab = tab;
        self.cards_close_detail();
    }

    /// 点卡后打开手机端的全屏详情页。
    pub fn cards_open_card_detail(&mut self, id: &str) {
        self.cards_tab = CardTab::Cards;
        self.cards_select_card(id);
        self.cards_detail_open = true;
    }

    /// 点技能后打开手机端的全屏详情页。
    pub fn cards_open_skill_detail(&mut self, id: &str) {
        self.cards_tab = CardTab::Skills;
        self.cards_select_skill(id);
        self.cards_detail_open = true;
    }

    /// 关闭全屏详情页，并清理拖动中的位移。
    pub fn cards_close_detail(&mut self) {
        self.cards_detail_open = false;
        self.cards_detail_drag = None;
    }

    /// 切换当前页签的详情内页签。
    pub fn cards_switch_detail_tab(&mut self, tab: DetailTab) {
        match self.cards_tab {
            CardTab::Cards => self.card_detail_tab = tab,
            CardTab::Skills => self.skill_detail_tab = tab,
        }
    }

    /// 键盘上下移动选中项，并把列表滚到该项估算位置。
    pub fn cards_move_selection(&mut self, delta: i32, tx: &mut Tx) {
        let (id, scroll_key, y, cards) = {
            let (items, selected, scroll_key) = match self.cards_tab {
                CardTab::Cards => (&self.card_items, &self.selected_card, "card-list-scroll"),
                CardTab::Skills => (&self.skill_items, &self.selected_skill, "skill-list-scroll"),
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
                self.cards_tab == CardTab::Cards,
            )
        };
        if cards {
            self.cards_select_card(&id);
        } else {
            self.cards_select_skill(&id);
        }
        tx.scroll_to_y(scroll_key, y);
    }

    /// 按当前服务端地址拉取卡牌与技能索引。
    pub fn cards_load(&mut self) {
        let base = self.base();
        self.cards_loading = true;
        self.cards_error = None;
        self.cards_status = format!("连接 {base}…");
        self.cards_connected_base = Some(base);
        self.cards_version.clear();
        self.cards_locale.clear();
        self.card_total = None;
        self.skill_total = None;
        self.card_items.clear();
        self.skill_items.clear();
        self.cards_clear_card_detail();
        self.cards_clear_skill_detail();
        self.cards_reload_cards();
        self.cards_reload_skills();
    }

    /// 按当前搜索词与筛选条件重新请求卡牌索引。
    pub fn cards_reload_cards(&mut self) {
        let (Some(base), Some(handle)) = (self.cards_connected_base.clone(), self.handle.clone())
        else {
            return;
        };
        let token = self.effective_token();
        let query = self.card_query.text.clone();
        let filters = self.card_filters;
        self.cards_seq += 1;
        let seq = self.cards_seq;
        let spawn = crate::rune::task::spawn("admin cards", move || {
            let result = api::fetch_cards(&base, &token, &query, filters);
            handle.update(move |state, tx| {
                if state.cards_seq != seq {
                    return;
                }
                state.cards_loading = false;
                match result {
                    Ok(body) => state.cards_apply_index(body),
                    Err(error) => {
                        state.cards_connected_base = None;
                        state.cards_error = Some(error);
                    }
                }
                tx.instant();
            });
        });
        if let Err(error) = spawn {
            self.cards_loading = false;
            self.cards_error = Some(format!("无法启动卡牌索引任务：{error}"));
        }
    }

    fn cards_apply_index(&mut self, body: Value) {
        self.cards_apply_version(&body);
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
            self.cards_clear_card_detail();
        }
        if self.selected_card.is_none()
            && let Some(first) = ids.first()
        {
            self.cards_select_card(first);
        }
        self.cards_refresh_status();
    }

    /// 选中卡牌并请求详情与卡面；过期响应按序号丢弃。
    pub fn cards_select_card(&mut self, id: &str) {
        self.selected_card = Some(id.to_string());
        self.card_detail = None;
        self.card_detail_json.clear();
        self.face = Face::Loading;
        let (Some(base), Some(handle)) = (self.cards_connected_base.clone(), self.handle.clone())
        else {
            return;
        };
        let token = self.effective_token();

        self.card_seq += 1;
        let card_seq = self.card_seq;
        let card_id = id.to_string();
        let card_base = base.clone();
        let card_token = token.clone();
        let card_handle = handle.clone();
        let spawn = crate::rune::task::spawn("admin card", move || {
            let result = api::fetch_card(&card_base, &card_token, &card_id);
            card_handle.update(move |state, tx| {
                if state.card_seq != card_seq {
                    return;
                }
                match result {
                    Ok(body) => {
                        state.card_detail_json = api::pretty(&body);
                        state.card_detail = Some(body);
                    }
                    Err(error) => state.cards_error = Some(error),
                }
                tx.instant();
            });
        });
        if let Err(error) = spawn {
            self.cards_error = Some(format!("无法启动卡牌详情任务：{error}"));
        }

        self.face_seq += 1;
        let face_seq = self.face_seq;
        let face_id = id.to_string();
        let spawn = crate::rune::task::spawn("admin face", move || {
            let result = api::fetch_face(&base, &token, &face_id);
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
                        state.cards_error = Some(error);
                        Face::Missing
                    }
                };
                tx.instant();
            });
        });
        if let Err(error) = spawn {
            self.face = Face::Missing;
            self.cards_error = Some(format!("无法启动卡面任务：{error}"));
        }
    }

    fn cards_clear_card_detail(&mut self) {
        self.selected_card = None;
        self.card_detail = None;
        self.card_detail_json.clear();
        self.face = Face::None;
    }

    /// 按当前搜索词重新请求技能索引。
    pub fn cards_reload_skills(&mut self) {
        let (Some(base), Some(handle)) = (self.cards_connected_base.clone(), self.handle.clone())
        else {
            return;
        };
        let token = self.effective_token();
        let query = self.skill_query.text.clone();
        self.skills_seq += 1;
        let seq = self.skills_seq;
        let spawn = crate::rune::task::spawn("admin skills", move || {
            let result = api::fetch_skills(&base, &token, &query);
            handle.update(move |state, tx| {
                if state.skills_seq != seq {
                    return;
                }
                state.cards_loading = false;
                match result {
                    Ok(body) => state.cards_apply_skill_index(body),
                    Err(error) => {
                        state.cards_connected_base = None;
                        state.cards_error = Some(error);
                    }
                }
                tx.instant();
            });
        });
        if let Err(error) = spawn {
            self.cards_loading = false;
            self.cards_error = Some(format!("无法启动技能索引任务：{error}"));
        }
    }

    fn cards_apply_skill_index(&mut self, body: Value) {
        self.cards_apply_version(&body);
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
            self.cards_clear_skill_detail();
        }
        if self.selected_skill.is_none()
            && let Some(first) = ids.first()
        {
            self.cards_select_skill(first);
        }
        self.cards_refresh_status();
    }

    /// 选中技能并请求详情。
    pub fn cards_select_skill(&mut self, id: &str) {
        self.selected_skill = Some(id.to_string());
        self.skill_detail = None;
        self.skill_detail_json.clear();
        let (Some(base), Some(handle)) = (self.cards_connected_base.clone(), self.handle.clone())
        else {
            return;
        };
        let token = self.effective_token();
        self.skill_seq += 1;
        let seq = self.skill_seq;
        let skill_id = id.to_string();
        let spawn = crate::rune::task::spawn("admin skill", move || {
            let result = api::fetch_skill(&base, &token, &skill_id);
            handle.update(move |state, tx| {
                if state.skill_seq != seq {
                    return;
                }
                match result {
                    Ok(body) => {
                        state.skill_detail_json = api::pretty(&body);
                        state.skill_detail = Some(body);
                    }
                    Err(error) => state.cards_error = Some(error),
                }
                tx.instant();
            });
        });
        if let Err(error) = spawn {
            self.cards_error = Some(format!("无法启动技能详情任务：{error}"));
        }
    }

    fn cards_clear_skill_detail(&mut self) {
        self.selected_skill = None;
        self.skill_detail = None;
        self.skill_detail_json.clear();
    }

    /// 从技能详情跳到引用它的卡牌。
    pub fn cards_open_card(&mut self, id: &str) {
        self.cards_tab = CardTab::Cards;
        self.cards_select_card(id);
        self.cards_detail_open = true;
    }

    fn cards_apply_version(&mut self, body: &Value) {
        if let Some(version) = body.get("version").and_then(Value::as_str)
            && !version.is_empty()
        {
            self.cards_version = version.to_string();
        }
        if let Some(locale) = body.get("locale").and_then(Value::as_str)
            && !locale.is_empty()
        {
            self.cards_locale = locale.to_string();
        }
    }

    fn cards_refresh_status(&mut self) {
        let Some(base) = self.cards_connected_base.clone() else {
            return;
        };
        let cards = self
            .card_total
            .map_or_else(|| "…".to_string(), |total| format!("{total} 张卡牌"));
        let skills = self
            .skill_total
            .map_or_else(|| "…".to_string(), |total| format!("{total} 个技能"));
        let version = if self.cards_version.is_empty() {
            "（无）"
        } else {
            self.cards_version.as_str()
        };
        self.cards_status = format!("已连接 {base} · 版本 {version} · {cards} · {skills}");
    }
}
