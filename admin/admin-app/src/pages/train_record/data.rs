//! 训练记录页数据：run 详情、日志尾部与报告。
//!
//! 状态字段与变更方法不对外公开；UI 只经只读访问器读取，写操作走 `dispatch`。

use std::collections::{HashMap, HashSet};

use rattune_app::RattuneAppHost;
use serde_json::Value;

use crate::AppState;
use crate::api;
use crate::cards_api;
use crate::commands;
use crate::rattune_rune::{OverlayTarget, Pixels};
use crate::rattune_ui::data::RattuneSort;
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

    /// 数据源可筛选的角色与文案：评测只有学习者与锚点，训练有学习者、启发式与联盟。
    pub fn roles(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Train => &[
                ("learner", "学习者"),
                ("heuristic", "启发式"),
                ("weak_greedy", "弱贪心"),
                ("league", "联盟"),
                ("random", "随机"),
            ],
            Self::Eval => &[("learner", "学习者"), ("anchor", "锚点")],
        }
    }

    pub fn supports_role(self, role: Option<&str>) -> bool {
        match role {
            None => true,
            Some(role) => self.roles().iter().any(|(id, _)| *id == role),
        }
    }
}

/// 报告页下方的分组页签。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReportSection {
    #[default]
    Heroes,
    ChampionCards,
    BoardCombos,
    CardStats,
    Economy,
    ChampionHistory,
}

impl ReportSection {
    pub const ALL: [ReportSection; 6] = [
        Self::Heroes,
        Self::ChampionCards,
        Self::BoardCombos,
        Self::CardStats,
        Self::Economy,
        Self::ChampionHistory,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Heroes => "英雄名次",
            Self::ChampionCards => "冠军随从",
            Self::BoardCombos => "阵容组合",
            Self::CardStats => "随从统计",
            Self::Economy => "座位经济",
            Self::ChampionHistory => "冠军历史",
        }
    }
}

/// 报告阵容里的卡面状态：按 `card_id` 缓存缩略图。
pub enum CardFace {
    Loading,
    Missing,
    Image(Pixels),
}

/// 缩略图上限（2 倍图），卡面在报告里按约 68×88 点展示。
const FACE_THUMB_W: u32 = 136;
const FACE_THUMB_H: u32 = 176;

/// 每批后台拉取的卡面数量，避免大量请求挤在同一批次。
const FACE_BATCH: usize = 8;

/// 训练记录页状态。
#[derive(Default)]
pub struct RecordData {
    detail: Option<Value>,
    log: String,
    report: Option<Value>,
    /// 正在按当前数据源与角色重新拉取报告；旧报告保留到新结果到达，避免页面塌陷。
    report_loading: bool,
    run_tab: RunTab,
    source: Source,
    /// 报告角色筛选；`None` 表示全部角色。
    role: Option<String>,
    /// 报告页下方当前分组页签。
    report_section: ReportSection,
    /// 训练曲线当前选中的指标下标（按指标表顺序）。
    chart_metric: usize,
    /// 当前分组表格的排序状态；切换分组、数据源或角色时清空。
    report_sort: Option<RattuneSort>,
    /// 删除确认框是否打开。
    delete_confirm: bool,
    /// 报告阵容卡面缓存；进入「阵容组合」或「冠军历史」时按需补齐。
    faces: HashMap<String, CardFace>,
    /// 卡面缓存世代；切记录或清空时递增，丢弃在途结果。
    face_generation: u64,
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

    pub fn report_loading(&self) -> bool {
        self.report_loading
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

    pub fn report_section(&self) -> ReportSection {
        self.report_section
    }

    pub fn chart_metric(&self) -> usize {
        self.chart_metric
    }

    pub fn report_sort(&self) -> Option<RattuneSort> {
        self.report_sort
    }

    pub fn delete_confirm_open(&self) -> bool {
        self.delete_confirm
    }

    /// 指定卡牌的卡面状态；未请求时为空。
    pub fn face(&self, card_id: &str) -> Option<&CardFace> {
        self.faces.get(card_id)
    }

    /// 当前卡面缓存世代；后台结果按世代校验是否过期。
    pub fn face_generation(&self) -> u64 {
        self.face_generation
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
        self.report_loading = false;
        // 新记录的报告默认看训练明细，不沿用上一条记录的筛选。
        self.source = Source::Train;
        self.role = None;
        self.report_section = ReportSection::default();
        self.chart_metric = 0;
        self.report_sort = None;
        self.delete_confirm = false;
        self.log.clear();
        self.log_scroll_pending = false;
        self.reset_faces();
    }

    /// 返回列表时清空当前记录的数据。
    pub fn clear(&mut self) {
        self.delete_confirm = false;
        self.detail = None;
        self.report = None;
        self.report_loading = false;
        self.log.clear();
        self.log_scroll_pending = false;
        self.reset_faces();
    }

    /// 清空卡面并让在途结果失效。
    fn reset_faces(&mut self) {
        self.faces.clear();
        self.face_generation += 1;
    }

    /// 给尚未缓存的卡面标记加载中；返回本次需要拉取的卡牌 id。
    pub fn mark_faces_loading(&mut self, ids: &[String]) -> Vec<String> {
        let mut fetch = Vec::new();
        for id in ids {
            if matches!(self.face(id), Some(CardFace::Image(_) | CardFace::Loading)) {
                continue;
            }
            self.faces.insert(id.clone(), CardFace::Loading);
            fetch.push(id.clone());
        }
        fetch
    }

    /// 应用一批卡面结果；世代已过期时丢弃。
    pub fn apply_faces(&mut self, generation: u64, results: Vec<(String, CardFace)>) {
        if self.face_generation != generation {
            return;
        }
        for (id, face) in results {
            self.faces.insert(id, face);
        }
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
        self.report_loading = false;
    }

    /// 标记报告正在重拉。
    pub fn set_report_loading(&mut self, loading: bool) {
        self.report_loading = loading;
    }

    /// 切换页签；内容由调用方按新页签拉取。
    pub fn set_tab(&mut self, tab: RunTab) {
        self.run_tab = tab;
    }

    /// 切换报告数据源；换源后旧报告作废，新源不支持的角色筛选清空。
    pub fn set_source(&mut self, source: Source) {
        self.source = source;
        if !source.supports_role(self.role.as_deref()) {
            self.role = None;
        }
        self.report_sort = None;
        self.report_loading = true;
    }

    /// 按角色筛选报告；旧报告保留到新结果到达。
    pub fn set_role(&mut self, role: Option<String>) {
        self.role = role;
        self.report_sort = None;
        self.report_loading = true;
    }

    /// 切换报告分组页签；换分组清空排序。
    pub fn set_report_section(&mut self, section: ReportSection) {
        self.report_section = section;
        self.report_sort = None;
    }

    /// 切换训练曲线展示的指标。
    pub fn set_chart_metric(&mut self, index: usize) {
        self.chart_metric = index;
    }

    /// 更新当前分组表格的排序。
    pub fn set_report_sort(&mut self, sort: RattuneSort) {
        self.report_sort = Some(sort);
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
    /// 切换报告分组页签。
    SetReportSection(ReportSection),
    /// 切换训练曲线指标。
    SetChartMetric(usize),
    /// 更新当前分组表格排序。
    SetReportSort(RattuneSort),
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
        Action::SetReportSection(section) => {
            state.record_mut().set_report_section(section);
            ensure_faces(state);
        }
        Action::SetChartMetric(index) => state.record_mut().set_chart_metric(index),
        Action::SetReportSort(sort) => state.record_mut().set_report_sort(sort),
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
    state.record_mut().set_report_loading(true);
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
                    ensure_faces(state);
                }
                Err(error) => {
                    state.record_mut().set_report_loading(false);
                    state.set_error(error);
                }
            }
        })
    });
}

/// 为当前分组按需拉取报告里出现的卡面；只处理「阵容组合」与「冠军历史」。
pub fn ensure_faces(state: &mut AppState) {
    let ids = match state.record().report_section() {
        ReportSection::BoardCombos => card_ids(state.record().report(), "board_combos", "cards"),
        ReportSection::ChampionHistory => card_ids(state.record().report(), "champions", "board"),
        _ => return,
    };
    let fetch = state.record_mut().mark_faces_loading(&ids);
    if fetch.is_empty() {
        return;
    }
    let generation = state.record().face_generation;
    let (base, token) = (state.base(), state.effective_token());
    for chunk in fetch.chunks(FACE_BATCH) {
        let chunk = chunk.to_vec();
        let (base, token) = (base.clone(), token.clone());
        let _ = state.spawn_update(move || {
            let results = chunk
                .into_iter()
                .map(|id| {
                    let face = match cards_api::fetch_face(&base, &token, &id) {
                        Ok(Some(bytes)) => match decode_face_thumb(&bytes) {
                            Some(pixels) => CardFace::Image(pixels),
                            None => CardFace::Missing,
                        },
                        Ok(None) | Err(_) => CardFace::Missing,
                    };
                    (id, face)
                })
                .collect();
            Box::new(move |state: &mut AppState| {
                state.record_mut().apply_faces(generation, results);
            })
        });
    }
}

/// 收集报告里某一分组条目的 `card_id`，去重并保持出现顺序。
fn card_ids(report: Option<&Value>, rows_key: &str, cards_key: &str) -> Vec<String> {
    let Some(report) = report else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for row in report[rows_key].as_array().into_iter().flatten() {
        for card in row[cards_key].as_array().into_iter().flatten() {
            if let Some(id) = card["card_id"].as_str()
                && !id.is_empty()
                && seen.insert(id.to_string())
            {
                ids.push(id.to_string());
            }
        }
    }
    ids
}

/// 解码卡面 PNG 并缩到报告缩略图尺寸，避免缓存整张原图。
fn decode_face_thumb(bytes: &[u8]) -> Option<Pixels> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?;
    let thumb = image.thumbnail(FACE_THUMB_W, FACE_THUMB_H);
    let rgba = thumb.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(Pixels::from_rgba(width, height, rgba.into_raw()))
}

/// 停机前的在途请求可能晚到；递增序号让它们的结果失效。
pub fn invalidate(state: &mut AppState) {
    let record = state.record_mut();
    record.detail_seq += 1;
    record.log_seq += 1;
    record.report_seq += 1;
    record.reset_faces();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mark_faces_loading_skips_cached_and_dedupes() {
        let mut record = RecordData::default();
        let ids = vec!["a".to_string(), "b".to_string(), "a".to_string()];
        assert_eq!(record.mark_faces_loading(&ids), vec!["a", "b"]);
        // 加载中的卡面不重复排队，加载完的卡面也不再请求。
        assert!(record.mark_faces_loading(&ids).is_empty());
        record.apply_faces(0, vec![("a".to_string(), CardFace::Missing)]);
        assert_eq!(record.mark_faces_loading(&ids), vec!["a"]);
        assert!(matches!(record.face("b"), Some(CardFace::Loading)));
    }

    #[test]
    fn stale_face_results_are_dropped() {
        let mut record = RecordData::default();
        record.reset_faces();
        let generation = record.face_generation;
        record.apply_faces(generation - 1, vec![("a".to_string(), CardFace::Missing)]);
        assert!(record.face("a").is_none());
        record.apply_faces(generation, vec![("a".to_string(), CardFace::Missing)]);
        assert!(matches!(record.face("a"), Some(CardFace::Missing)));
    }

    #[test]
    fn face_thumbnail_decodes_png_and_rejects_garbage() {
        let image = image::RgbaImage::from_pixel(10, 12, image::Rgba([255, 0, 0, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("png 编码");
        assert!(decode_face_thumb(&png).is_some());
        assert!(decode_face_thumb(b"not png").is_none());
    }

    #[test]
    fn card_ids_collect_report_cards_in_order_without_duplicates() {
        let report = json!({
            "board_combos": [
                {"cards": [{"card_id": "a"}, {"card_id": "b"}]},
                {"cards": [{"card_id": "b"}, {"card_id": "c"}]}
            ]
        });
        assert_eq!(
            card_ids(Some(&report), "board_combos", "cards"),
            vec!["a", "b", "c"]
        );
        assert!(card_ids(None, "board_combos", "cards").is_empty());
    }
}
