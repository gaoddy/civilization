//! 数据层与 Action：页面动作经 dispatch 落到状态，脱离界面即可验证。

use admin_app::pages::cards::data::{self as cards, Action as CardAction, CardTab};
use admin_app::pages::settings::data::{self as settings, Action as SettingsAction};
use admin_app::pages::train::data::{self as train, Action as TrainAction, parse_reuse_options};
use admin_app::pages::train_record::data::{
    self as record, Action as RecordAction, RunTab, Source,
};
use admin_app::state::{
    AppAction, AppState, Module, Page, SERVER_PREFERENCE, TOKEN_PREFERENCE, preference_specs,
};
use rattune_app::{
    PREFERENCES_KEY, RattuneApp, RattuneAppHost, RattuneMemoryStore, RattunePreferences,
    RattuneStore, current,
};
use serde_json::json;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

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
        serde_json::json!(["rule", "enhanced", "guide"])
    );
    assert_eq!(body["build_guide"], "output/ai-guides/build-guide.json");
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

/// 可观察写入内容的测试存储。
#[derive(Clone, Default)]
struct SharedStore(Rc<RefCell<BTreeMap<String, String>>>);

impl RattuneStore for SharedStore {
    fn load(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.0.borrow().get(key).cloned())
    }

    fn save(&self, key: &str, value: &str) -> Result<(), String> {
        self.0
            .borrow_mut()
            .insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn remove(&self, key: &str) -> Result<(), String> {
        self.0.borrow_mut().remove(key);
        Ok(())
    }
}

#[test]
fn saved_server_and_token_restore_on_launch() {
    let mut prefs = RattunePreferences::new(preference_specs());
    prefs
        .set(SERVER_PREFERENCE, "http://10.0.0.5:8790/")
        .unwrap();
    prefs.set(TOKEN_PREFERENCE, " secret-token ").unwrap();
    let state = <AppState as RattuneApp>::launch(&prefs);
    assert_eq!(state.base(), "http://10.0.0.5:8790");
    assert_eq!(state.token().text, "secret-token");
    assert_eq!(state.saved_server(), "http://10.0.0.5:8790");
    assert_eq!(state.saved_token(), "secret-token");

    let empty = RattunePreferences::new(preference_specs());
    let fallback = <AppState as RattuneApp>::launch(&empty);
    assert_eq!(fallback.base(), admin_app::api::DEFAULT_BASE);
    assert_eq!(fallback.token().text, "");
}

#[test]
fn persist_writes_only_saved_values_not_drafts() {
    let mut state = AppState::default();
    state.server_mut().text = "http://10.0.0.9:8790".to_string();
    state.token_mut().text = "draft".to_string();
    let mut prefs = RattunePreferences::new(preference_specs());
    <AppState as RattuneApp>::persist(&state, &mut prefs);
    assert_eq!(
        prefs.get(SERVER_PREFERENCE),
        Some(admin_app::api::DEFAULT_BASE),
        "未点保存的草稿不应写入偏好"
    );
    assert_eq!(prefs.get(TOKEN_PREFERENCE), Some(""));

    state.save_connection();
    <AppState as RattuneApp>::persist(&state, &mut prefs);
    assert_eq!(prefs.get(SERVER_PREFERENCE), Some("http://10.0.0.9:8790"));
    assert_eq!(prefs.get(TOKEN_PREFERENCE), Some("draft"));
}

#[test]
fn saving_settings_persists_and_shows_notice() {
    let store = SharedStore::default();
    let mut host = RattuneAppHost::with_state(AppState::default, Box::new(store.clone()));
    host.state.server_mut().text = "http://10.0.0.7:8790".to_string();
    host.state.token_mut().text = "abc".to_string();
    settings::dispatch(&mut host, SettingsAction::Save);
    assert_eq!(host.state.saved_server(), "http://10.0.0.7:8790");
    assert_eq!(host.state.saved_token(), "abc");
    let snapshot = store.0.borrow().clone();
    let doc: serde_json::Value =
        serde_json::from_str(snapshot.get(PREFERENCES_KEY).expect("偏好已写入")).unwrap();
    assert_eq!(doc["values"][SERVER_PREFERENCE], "http://10.0.0.7:8790");
    assert_eq!(doc["values"][TOKEN_PREFERENCE], "abc");
    assert_eq!(host.state.settings_notice(), Some("已保存"));
    assert!(
        host.shell.notice().is_none(),
        "保存反馈在设置页内展示，不应占用底部全局提示条"
    );
}

#[test]
fn connect_does_not_persist_draft_settings() {
    let mut host = host(AppState::default());
    host.state.server_mut().text = "http://10.0.0.8:8790".to_string();
    settings::dispatch(&mut host, SettingsAction::Connect);
    assert_eq!(
        host.state.saved_server(),
        admin_app::api::DEFAULT_BASE,
        "连接只重连，不写偏好"
    );
}

#[test]
fn local_server_controls_follow_platform() {
    let state = AppState::default();
    assert_eq!(
        state.local_server_supported(),
        current() == rattune_app::RattunePlatform::MacOs
    );
}
