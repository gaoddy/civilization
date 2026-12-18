//! 数据层与 Action：页面动作经 dispatch 落到状态，脱离界面即可验证。

use admin_app::pages::cards::data::{self as cards, Action as CardAction, CardTab};
use admin_app::pages::settings::data::{self as settings, Action as SettingsAction};
use admin_app::pages::train::data::{self as train, Action as TrainAction, parse_reuse_options};
use admin_app::pages::train_record::data::{
    self as record, Action as RecordAction, RunTab, Source,
};
use admin_app::state::{AppAction, AppState, Module, Page};
use rattune_app::{RattuneAppHost, RattuneMemoryStore};
use serde_json::json;

fn host(state: AppState) -> RattuneAppHost<AppState> {
    RattuneAppHost::with_state(|| state, Box::new(RattuneMemoryStore::new()))
}

#[test]
fn start_sheet_opens_and_closes_through_dispatch() {
    let mut host = host(AppState::default());
    assert!(!host.state.train().start_sheet_open());
    train::dispatch(&mut host, TrainAction::OpenStartSheet);
    assert!(host.state.train().start_sheet_open());
    train::dispatch(&mut host, TrainAction::CloseStartSheet);
    assert!(!host.state.train().start_sheet_open());
}

#[test]
fn stage_toggle_and_old_data_selection_share_one_rule() {
    let mut host = host(AppState::default());
    assert!(host.state.train().stage_selected("board-value"));
    train::dispatch(&mut host, TrainAction::SetStage("board-value", false));
    assert!(!host.state.train().stage_selected("board-value"));

    let options = parse_reuse_options(&json!({
        "stages": [{"stage": "board-value", "options": [
            {"run_id": "s15", "created_at": "2026-12-11 10:00:00", "path": "/old/board-value"}
        ]}]
    }));
    host.state.train_mut().apply_reuse_options(options);
    train::dispatch(
        &mut host,
        TrainAction::SelectReuse("board-value", Some("/old/board-value".to_string())),
    );
    assert!(
        !host.state.train().stage_selected("board-value"),
        "选旧数据即跳过"
    );
    assert_eq!(
        host.state.train().reuse_path("board-value"),
        "/old/board-value"
    );
    assert_eq!(
        host.state.train().form_body()["reuse"]["board_value"],
        "/old/board-value"
    );

    train::dispatch(&mut host, TrainAction::SetStage("board-value", true));
    assert!(
        host.state.train().reuse_path("board-value").is_empty(),
        "勾回执行即清空"
    );
}

#[test]
fn preset_keeps_the_seed_and_run_id() {
    let mut host = host(AppState::default());
    host.state.train_mut().form_mut().run_id_mut().text = "s16".to_string();
    train::dispatch(
        &mut host,
        TrainAction::ApplyPreset(admin_app::pages::train::data::TrainPreset::Smoke),
    );
    let body = host.state.train().form_body();
    assert_eq!(body["games"], 4000);
    assert_eq!(body["run_id"], "s16");
    assert_eq!(body["seed"], 0, "预设不动种子");
    assert_eq!(
        body["shaping"],
        serde_json::json!(["rule", "enhanced", "learned"])
    );
}

#[test]
fn selecting_a_run_opens_the_record_page() {
    let mut host = host(AppState::default());
    train::dispatch(&mut host, TrainAction::SelectRun("s15".to_string()));
    assert_eq!(host.state.page(), Page::Record);
    assert_eq!(host.state.selected_run(), Some("s15"));
    assert_eq!(host.state.record().run_tab(), RunTab::Detail);
}

#[test]
fn record_tab_and_report_filters_go_through_dispatch() {
    let mut host = host(AppState::default());
    host.state
        .dispatch_app(AppAction::OpenRun("s15".to_string()));
    record::dispatch(&mut host, RecordAction::OpenTab(RunTab::Report));
    assert_eq!(host.state.record().run_tab(), RunTab::Report);
    record::dispatch(&mut host, RecordAction::SetSource(Source::Eval));
    assert!(host.state.record().source() == Source::Eval);
    record::dispatch(
        &mut host,
        RecordAction::SetRole(Some("learner".to_string())),
    );
    assert_eq!(host.state.record().role(), Some("learner"));
}

#[test]
fn back_leaves_the_record_page_and_clears_it() {
    let mut host = host(AppState::default());
    host.state
        .dispatch_app(AppAction::OpenRun("s15".to_string()));
    host.state
        .record_mut()
        .apply_detail(Some(json!({"run": {"status": "running"}})));
    record::dispatch(&mut host, RecordAction::Back);
    assert_eq!(host.state.page(), Page::Train);
    assert_eq!(host.state.selected_run(), None);
    assert!(host.state.record().detail().is_none());
}

#[test]
fn the_unknown_run_status_falls_back_to_the_list_row() {
    let mut host = host(AppState::default());
    host.state.train_mut().apply_runs(vec![json!({
        "run_id": "s15",
        "status": "completed"
    })]);
    host.state
        .dispatch_app(AppAction::OpenRun("s15".to_string()));
    assert_eq!(host.state.selected_run_status(), Some("completed"));
    host.state
        .record_mut()
        .apply_detail(Some(json!({"run": {"status": "running"}})));
    assert_eq!(
        host.state.selected_run_status(),
        Some("running"),
        "详情优先"
    );
}

#[test]
fn card_tab_switch_closes_the_phone_detail_layer() {
    let mut host = host(AppState::default());
    host.state
        .dispatch_app(AppAction::SwitchModule(Module::Cards));
    assert_eq!(host.state.page(), Page::Cards);
    cards::dispatch(
        &mut host,
        CardAction::OpenCardDetail("adam-smith".to_string()),
    );
    assert!(host.state.cards().detail_open());
    cards::dispatch(&mut host, CardAction::SwitchTab(CardTab::Skills));
    assert!(!host.state.cards().detail_open(), "切页签关闭全屏详情");
    assert_eq!(host.state.cards().tab(), CardTab::Skills);
}

#[test]
fn card_filters_are_stored_without_a_connection() {
    let mut host = host(AppState::default());
    cards::dispatch(&mut host, CardAction::SetCardType(Some("minion")));
    cards::dispatch(&mut host, CardAction::SetScientist(Some(true)));
    cards::dispatch(&mut host, CardAction::SetShopPool(Some(false)));
    let cards = host.state.cards();
    assert_eq!(cards.card_type(), Some("minion"));
    assert_eq!(cards.scientist(), Some(true));
    assert_eq!(cards.shop_pool(), Some(false));
}

#[test]
fn settings_actions_reach_the_shared_state() {
    let mut host = host(AppState::default());
    settings::dispatch(
        &mut host,
        SettingsAction::SetAppearance(admin_app::state::Appearance::Dark),
    );
    settings::dispatch(&mut host, SettingsAction::SetAutoLaunch(false));
    assert!(host.state.appearance() == admin_app::state::Appearance::Dark);
    assert!(!host.state.auto_launch());
}

#[test]
fn the_restart_button_only_shows_for_loopback() {
    let mut host = host(AppState::default());
    assert!(host.state.can_restart());
    host.state.server_mut().text = "http://10.0.0.2:8790".to_string();
    assert!(!host.state.can_restart());
}
