//! 外壳、训练页与设置页的渲染与交互：布局不溢出、键名与状态变化符合预期。

use admin_app::pages::train::data::parse_reuse_options;
use admin_app::pages::train_record::data::RunTab;
use admin_app::state::{AppAction, AppState, Appearance, Module, Page};
use rattune_app::rattune_rune::{Env, Runtime};
use rattune_app::{RattuneAppHost, RattuneMemoryStore};
use serde_json::json;

/// 把应用状态包进统一骨架的宿主；测试不写真实偏好。
fn host(state: AppState) -> RattuneAppHost<AppState> {
    let mut host = RattuneAppHost::with_state(state, Box::new(RattuneMemoryStore::new()));
    host.shell.finish_launching();
    host
}

/// 装配到骨架的运行时；先出两帧，树才建好可以查找与点击。
fn runtime_with_width(state: AppState, width: f32) -> Runtime<RattuneAppHost<AppState>> {
    let mut runtime = Runtime::new(
        host(state),
        rattune_app::view::<AppState>,
        (width, 820.0),
        Env::new(true, 1.0),
    );
    runtime.frame(0.0);
    runtime.frame(1.0 / 60.0);
    runtime
}

fn runtime(state: AppState) -> Runtime<RattuneAppHost<AppState>> {
    runtime_with_width(state, 1180.0)
}

fn render(state: AppState) {
    let mut runtime = runtime(state);
    runtime.frame(0.0);
    runtime.frame(1.0 / 60.0);
}

fn sheet_state() -> AppState {
    let mut state = AppState::default();
    state.train_mut().open_sheet();
    state
}

/// 运行中的详情页数据：字段齐全，供渲染与宽度检查使用。
fn running_detail_state() -> AppState {
    let mut state = AppState::default();
    state.dispatch_app(AppAction::OpenRun("s15".to_string()));
    state
        .record_mut()
        .apply_log("[stage] 八人完整对局 开始".to_string());
    state.record_mut().apply_detail(Some(json!({
        "run": {"run_id": "s15", "status": "running", "current_stage": "full-game",
                "progress": {"done": 6, "total": 10}},
        "process": {"alive": true, "pid": 42, "cpu_percent": 12.5, "rss_bytes": 1048576,
                    "elapsed": "01:02:03"},
        "stages": [
            {"stage": "board-pairs", "status": "done", "started_at": "2026-12-11 10:00:00",
             "ended_at": "2026-12-11 10:10:00"},
            {"stage": "full-game", "status": "running", "started_at": "2026-12-11 11:00:00",
             "ended_at": null,
             "progress": {"done": 1200, "total": 3000, "unit": "局",
                          "detail": "更新 150，熵 1.020，决策 1800"}}
        ],
        "meta": {"params": {"resume_mode": "continue"}},
        "metrics": {"series": [], "anchors": []}
    })));
    state
}

#[test]
fn empty_state_renders() {
    render(AppState::default());
}

#[test]
fn running_detail_renders() {
    let mut runtime = runtime(running_detail_state());
    runtime.frame(0.0);
    runtime.frame(1.0 / 60.0);
    // 页头之外的详情内容必须真正占高：外层居中曾把整列高度压成 0，只剩标题。
    let timeline = runtime
        .elements()
        .into_iter()
        .find(|element| element.label.as_deref() == Some("阶段时间线"))
        .expect("阶段时间线");
    assert!(
        timeline.rect[3] > 0.0,
        "详情内容高度塌陷：{:?}",
        timeline.rect
    );
    // 日志在右侧并占满内容区高度，带一键复制按钮。
    let elements = runtime.elements();
    let log = elements
        .iter()
        .find(|element| element.role == "log")
        .expect("日志面板");
    assert!(
        log.rect[0] > timeline.rect[0],
        "日志应在详情内容右侧：log={:?} timeline={:?}",
        log.rect,
        timeline.rect
    );
    assert!(log.rect[3] > 400.0, "日志应占满右侧高度：{:?}", log.rect);
    assert!(
        elements
            .iter()
            .any(|element| element.role == "button" && element.label.as_deref() == Some("复制")),
        "日志应有复制按钮"
    );
    // 运行中的阶段卡片展示自己的进度条。
    assert!(
        elements.iter().any(|element| element.role == "progressbar"),
        "阶段卡片应有进度条"
    );
}

#[test]
fn detail_page_fits_window_width() {
    for width in [1180.0, 900.0, 390.0] {
        let mut runtime = runtime_with_width(running_detail_state(), width);
        runtime.frame(0.0);
        runtime.frame(1.0 / 60.0);
        // 表格内容按最小列宽横向滚动，超出视口是预期；控件与标题必须留在窗口内。
        let overflowing: Vec<String> = runtime
            .elements()
            .into_iter()
            .filter(|element| {
                matches!(
                    element.role,
                    "button" | "tab" | "textbox" | "tablist" | "heading"
                )
            })
            .filter(|element| element.rect[0] + element.rect[2] > width + 0.5)
            .map(|element| {
                format!(
                    "role={} label={:?} rect={:?}",
                    element.role, element.label, element.rect
                )
            })
            .collect();
        assert!(
            overflowing.is_empty(),
            "窗口宽 {width} 时控件横向溢出：{overflowing:#?}"
        );
    }
}

#[test]
fn completed_report_renders() {
    let mut state = AppState::default();
    state.dispatch_app(AppAction::OpenRun("s15".to_string()));
    state.record_mut().set_tab(RunTab::Report);
    state.record_mut().apply_report(Some(json!({
        "games_total": 3000,
        "skipped_lines": 0,
        "metrics": {"series": [
            {"name": "entropy", "points": [{"x": 0.0, "y": 1.0}, {"x": 1.0, "y": 0.5}]}
        ], "anchors": []},
        "heroes": [{"name": "亚当·斯密", "games": 24, "mean_placement": 4.5,
                    "win_rate": 0.1, "top4_rate": 0.5}],
        "champion_stats": [{"name": "火枪手", "appearance_rate": 0.2, "mean_attack": 10.0,
                            "mean_health": 12.0, "golden_rate": 0.1}],
        "champions": [{"seed": 7, "turn": 18, "hero_name": "达尔文",
                       "names": ["火枪手", "学者"]}],
        "card_stats": [{"name": "火枪手", "seat_appearance_rate": 0.01,
                        "mean_placement": 4.0, "mean_attack": 8.0, "mean_health": 9.0}],
        "economy_averages": [{"role": "learner", "seats": 10, "gold_earned": 100.0,
                              "gold_spent": 90.0, "rerolls": 20.0, "buys": 30.0,
                              "damage_dealt": 12.0}]
    })));
    render(state);
}

#[test]
fn failed_run_without_report_renders() {
    let mut state = AppState::default();
    state.dispatch_app(AppAction::OpenRun("bad".to_string()));
    state.record_mut().set_tab(RunTab::Report);
    state.set_error("连接失败".to_string());
    render(state);
}

#[test]
fn list_with_start_sheet_renders() {
    render(sheet_state());
}

#[test]
fn start_sheet_header_centers_title_between_actions() {
    let width = 1180.0;
    let mut runtime = runtime(sheet_state());
    runtime.frame(0.0);
    // 列表页还有打开抽屉的「启动训练」按钮，标题栏内的控件按抽屉层限定。
    let cancel = runtime
        .find_by_role_in("start-sheet", "button", "取消")
        .expect("取消按钮")
        .rect;
    let title = runtime
        .find_by_role_in("start-sheet", "heading", "启动训练")
        .expect("居中标题")
        .rect;
    let help = runtime
        .find_by_role_in("start-sheet", "button", "参数说明")
        .expect("参数说明入口")
        .rect;
    let start = runtime
        .find_by_role_in("start-sheet", "button", "启动训练")
        .expect("启动训练按钮")
        .rect;
    assert!(
        cancel[0] + cancel[2] <= title[0],
        "取消应在标题左侧：取消 {cancel:?} 标题 {title:?}"
    );
    assert!(
        title[0] + title[2] <= help[0],
        "标题应在右侧入口左侧：标题 {title:?} 参数说明 {help:?}"
    );
    assert!(
        help[0] + help[2] <= start[0],
        "参数说明应在启动训练左侧：参数说明 {help:?} 启动训练 {start:?}"
    );
    let left_gap = title[0];
    let right_gap = width - (title[0] + title[2]);
    assert!(
        (left_gap - right_gap).abs() < 40.0,
        "标题未居中：左留白 {left_gap} 右留白 {right_gap}"
    );
}

#[test]
fn start_button_opens_and_cancels_sheet() {
    let mut runtime = runtime(AppState::default());
    runtime.frame(0.0);
    runtime.click("start-run");
    assert!(runtime.state.state.train().start_sheet_open());
    let field = runtime
        .find_by_role("textbox", "RUN_ID（留空自动生成）")
        .expect("抽屉表单字段可见");
    assert!(
        field.rect[3] > 0.0,
        "抽屉表单字段高度为 0：{:?}",
        field.rect
    );
    let dialog = runtime
        .elements()
        .into_iter()
        .find(|element| element.role == "dialog")
        .expect("抽屉为对话层");
    assert!(
        dialog.rect[1] + dialog.rect[3] > 700.0,
        "抽屉未贴在窗口底部：{:?}",
        dialog.rect
    );
    assert!(
        dialog.rect[3] > 400.0,
        "抽屉表单区高度不足：{:?}",
        dialog.rect
    );
    runtime.click_by_role("button", "取消");
    assert!(!runtime.state.state.train().start_sheet_open());
}

#[test]
fn start_sheet_fits_narrow_width() {
    for width in [1180.0, 900.0, 390.0] {
        let mut runtime = runtime_with_width(sheet_state(), width);
        runtime.frame(0.0);
        runtime.frame(1.0 / 60.0);
        let overflowing: Vec<String> = runtime
            .elements()
            .into_iter()
            .filter(|element| {
                matches!(
                    element.role,
                    "button" | "checkbox" | "switch" | "textbox" | "heading"
                )
            })
            .filter(|element| element.rect[0] + element.rect[2] > width + 0.5)
            .map(|element| {
                format!(
                    "role={} label={:?} rect={:?}",
                    element.role, element.label, element.rect
                )
            })
            .collect();
        assert!(
            overflowing.is_empty(),
            "窗口宽 {width} 时启动抽屉控件横向溢出：{overflowing:#?}"
        );
    }
}

#[test]
fn start_sheet_toggles_stage_selection() {
    let mut runtime = runtime(AppState::default());
    runtime.frame(0.0);
    runtime.click("start-run");
    runtime.frame(0.0);
    assert!(runtime.state.state.train().stage_selected("board-value"));
    runtime.click_by_role("switch", "棋盘估值");
    runtime.frame(0.0);
    assert!(!runtime.state.state.train().stage_selected("board-value"));
    runtime.click_by_role("switch", "棋盘估值");
    runtime.frame(0.0);
    assert!(runtime.state.state.train().stage_selected("board-value"));
}

#[test]
fn start_sheet_stage_card_switches_between_params_and_old_data() {
    let mut runtime = runtime(sheet_state());
    runtime.frame(0.0);
    // 启用时只有参数，没有旧数据行；停用后反过来。
    assert!(runtime.find_by_role("textbox", "棋盘对局数").is_ok());
    assert!(runtime.find_by_role("button", "不共用").is_err());
    runtime.click_by_role("switch", "棋盘对");
    runtime.frame(0.0);
    assert!(!runtime.state.state.train().stage_selected("board-pairs"));
    assert!(runtime.find_by_role("textbox", "棋盘对局数").is_err());
    assert!(runtime.find_by_role("button", "不共用").is_ok());
    runtime.click_by_role("switch", "棋盘对");
    runtime.frame(0.0);
    assert!(runtime.find_by_role("textbox", "棋盘对局数").is_ok());
    assert!(runtime.find_by_role("button", "不共用").is_err());
}

#[test]
fn start_sheet_fields_are_one_per_row_with_label_first() {
    let mut runtime = runtime(sheet_state());
    runtime.frame(0.0);
    // 同一阶段的两个参数各占一行，不并排。
    let games = runtime
        .find_by_role_in("stage-board-pairs", "textbox", "棋盘对局数")
        .expect("棋盘对局数字段")
        .rect;
    let seed = runtime
        .find_by_role_in("stage-board-pairs", "textbox", "种子")
        .expect("种子字段")
        .rect;
    assert!(
        seed[1] >= games[1] + games[3],
        "同一阶段参数应各占一行：棋盘对局数 {games:?} 种子 {seed:?}"
    );
    // 标签在左、控件占满剩余整行：控件左缘位于标签列之后，右缘贴到行尾。
    let row = runtime
        .find_by_role_in("stage-board-pairs", "group", "棋盘对局数")
        .expect("参数行")
        .rect;
    assert!(
        games[0] > row[0] + 20.0,
        "控件应在标签右侧：行 {row:?} 控件 {games:?}"
    );
    assert!(
        games[0] + games[2] >= row[0] + row[2] - 1.0,
        "控件应占满剩余宽度：行 {row:?} 控件 {games:?}"
    );
}

#[test]
fn start_sheet_selects_old_data_from_options() {
    let mut state = sheet_state();
    state
        .train_mut()
        .apply_reuse_options(parse_reuse_options(&json!({
            "stages": [{"stage": "board-pairs", "options": [
                {"run_id": "s15", "created_at": "2026-12-11 10:00:00", "path": "/old/pairs.jsonl"}
            ]}]
        })));
    let mut runtime = runtime(state);
    runtime.frame(0.0);
    // 候选只在不启用时出现。
    assert!(runtime.find_by_role("button", "s15 · 12-11").is_err());
    runtime.click_by_role("switch", "棋盘对");
    runtime.frame(0.0);
    runtime.click_by_role("button", "s15 · 12-11");
    runtime.frame(0.0);
    assert!(!runtime.state.state.train().stage_selected("board-pairs"));
    assert_eq!(
        runtime.state.state.train().reuse_path("board-pairs"),
        "/old/pairs.jsonl"
    );
    assert_eq!(
        runtime.state.state.train().form_body()["reuse"]["board_pairs"],
        "/old/pairs.jsonl"
    );
}

#[test]
fn record_row_opens_detail_and_report_tabs() {
    let mut state = AppState::default();
    state.train_mut().apply_runs(vec![json!({
        "run_id": "s15",
        "status": "completed",
        "current_stage": "report",
        "progress": {"done": 10, "total": 10},
        "started_at": "2026-12-11 10:00:00",
        "elapsed_seconds": 3600
    })]);
    let mut runtime = runtime(state);
    runtime.frame(0.0);
    runtime.click("run-s15");
    assert_eq!(runtime.state.state.page(), Page::Record);
    assert_eq!(runtime.state.state.record().run_tab(), RunTab::Detail);
    runtime.click_by_role("tab", "报告");
    assert_eq!(runtime.state.state.record().run_tab(), RunTab::Report);
    runtime.click("run-back");
    assert_eq!(runtime.state.state.page(), Page::Train);
}

#[test]
fn modules_switch_from_the_shell() {
    let mut runtime = runtime(AppState::default());
    runtime.frame(0.0);
    runtime.click("module-settings");
    assert_eq!(runtime.state.state.page(), Page::Settings);
    runtime.click("module-train");
    assert_eq!(runtime.state.state.page(), Page::Train);
}

#[test]
fn restart_button_only_for_loopback() {
    let mut state = AppState::default();
    state.dispatch_app(AppAction::SwitchModule(Module::Settings));
    let rt = runtime(state);
    assert!(rt.find("restart-server").is_some());

    let mut external = AppState::default();
    external.dispatch_app(AppAction::SwitchModule(Module::Settings));
    external.server_mut().text = "http://10.0.0.2:8790".to_string();
    let rt = runtime(external);
    assert!(rt.find("restart-server").is_none());
}

#[test]
fn appearance_tabs_switch_the_palette() {
    let mut state = AppState::default();
    state.dispatch_app(AppAction::SwitchModule(Module::Settings));
    let mut runtime = runtime(state);
    runtime.click("appearance-light");
    runtime.frame(1.0 / 60.0);
    assert!(runtime.state.state.appearance() == Appearance::Light);
}
