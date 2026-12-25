//! 外壳、训练页与设置页的渲染与交互：布局不溢出、键名与状态变化符合预期。

use admin_app::pages::train::data::parse_reuse_options;
use admin_app::pages::train_record::data::RunTab;
use admin_app::state::{AppAction, AppState, Appearance, Module, Page};
use rattune_app::rattune_rune::{Env, Runtime};
use rattune_app::{RattuneAppHost, RattuneMemoryStore};
use serde_json::json;

/// 把应用状态包进统一骨架的宿主；测试不写真实偏好。
fn host(state: AppState) -> RattuneAppHost<AppState> {
    let mut host = RattuneAppHost::with_state(|| state, Box::new(RattuneMemoryStore::new()));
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
        "disk_free_bytes": 107_374_182_400u64,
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
    // 系统占用卡片展示当前磁盘剩余空间。
    assert!(
        elements
            .iter()
            .any(|element| element.label.as_deref() == Some("磁盘剩余")),
        "详情页应展示磁盘剩余空间"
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

/// 报告页数据：字段齐全，供渲染、交互与宽度检查使用。
fn report_state() -> AppState {
    let mut state = AppState::default();
    state.dispatch_app(AppAction::OpenRun("s15".to_string()));
    state.record_mut().set_tab(RunTab::Report);
    state.record_mut().apply_report(Some(json!({
        "games_total": 3000,
        "skipped_lines": 2,
        "metrics": {
            "series": [
                {"name": "mean_placement", "role": "learner",
                 "points": [{"x": 1.0, "y": 4.5}, {"x": 2.0, "y": 4.0}]},
                {"name": "mean_placement", "role": "heuristic",
                 "points": [{"x": 1.0, "y": 5.0}, {"x": 2.0, "y": 4.8}]},
                {"name": "top4_rate", "role": "learner",
                 "points": [{"x": 1.0, "y": 0.4}, {"x": 2.0, "y": 0.5}]},
                {"name": "win_rate", "role": "learner",
                 "points": [{"x": 1.0, "y": 0.1}, {"x": 2.0, "y": 0.2}]},
                {"name": "entropy", "role": "",
                 "points": [{"x": 0.0, "y": 1.2}, {"x": 1.0, "y": 0.9}]},
                {"name": "lr", "role": "",
                 "points": [{"x": 0.0, "y": 0.0003}, {"x": 1.0, "y": 0.0002}]},
                {"name": "grad_norm", "role": "",
                 "points": [{"x": 0.0, "y": 10.0}, {"x": 1.0, "y": 4.0}]}
            ],
            "anchors": [{"anchor": "heuristic", "games": 2000, "mean_placement": 4.03,
                         "advantage": 0.539, "advantage_ci95": 0.097}]
        },
        "heroes": [{"name": "亚当·斯密", "games": 24, "mean_placement": 4.5,
                    "win_rate": 0.1, "top4_rate": 0.5, "champion_count": 3}],
        "champion_stats": [{"name": "火枪手", "appearance_rate": 0.2, "mean_attack": 10.0,
                            "mean_health": 12.0, "golden_rate": 0.1, "mean_position": 2.5}],
        "champions": [{"seed": 7, "turn": 18, "era": 5, "hero_name": "达尔文",
                       "names": ["火枪手", "学者"],
                       "board": [
                           {"position": 1, "card_id": "musketeer", "golden": false, "attack": 8,
                            "health": 10, "keywords": []},
                           {"position": 2, "card_id": "scholar", "golden": true, "attack": 4,
                            "health": 6, "keywords": ["圣盾"]}
                       ]}],
        "board_combos": [{"cards": [
                             {"card_id": "musketeer", "name": "火枪手", "level": 3,
                              "golden": false, "attack": 10, "health": 20}
                         ],
                         "appearances": 2, "max_power": 30, "mean_power": 28.5,
                         "hero_name": "达尔文"}],
        "card_stats": [{"name": "火枪手", "seat_appearance_rate": 0.01,
                        "mean_placement": 4.0, "mean_attack": 8.0, "mean_health": 9.0,
                        "golden_rate": 0.05}],
        "economy_averages": [{"role": "learner", "seats": 10, "gold_earned": 100.0,
                              "gold_spent": 90.0, "rerolls": 20.0, "buys": 30.0,
                              "sells": 8.0, "cards_played": 12.0, "era_upgrades": 2.5,
                              "hero_power_uses": 4.0, "minion_ability_uses": 1.5,
                              "damage_dealt": 12.0}],
        "economy_distributions": [{"role": "learner", "seats": 10, "metrics": [
            {"metric": "金币收入", "stats": {"min": 80.0, "median": 98.0,
                                            "max": 120.0, "mean": 100.0}}
        ]}]
    })));
    state
}

#[test]
fn completed_report_renders() {
    render(report_state());
}

#[test]
fn report_renders_at_compact_width() {
    let mut runtime = runtime_with_width(report_state(), 390.0);
    runtime.frame(0.0);
    runtime.frame(1.0 / 60.0);
}

#[test]
fn report_metric_chips_switch_chart_series() {
    let mut runtime = runtime(report_state());
    runtime.frame(0.0);
    // 全部角色时每个角色一条曲线，图例与最近值都按角色列出。
    let labels: Vec<String> = runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.label)
        .collect();
    assert!(
        labels
            .iter()
            .any(|label| label.contains("最近：学习者 4.000 · 启发式 4.800")),
        "曲线最近值应分角色展示：{labels:#?}"
    );
    runtime.click_by_role("button", "前四率");
    assert_eq!(runtime.state.state.record().chart_metric(), 1);
    runtime.frame(1.0 / 60.0);
    let labels: Vec<String> = runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.label)
        .collect();
    assert!(
        labels
            .iter()
            .any(|label| label.contains("最近：x = 2.000，学习者 = 50.0%")),
        "比例指标应按百分比展示：{labels:#?}"
    );
}

#[test]
fn report_chart_switches_to_training_metrics() {
    let mut runtime = runtime(report_state());
    runtime.frame(0.0);
    runtime.click_by_role("button", "熵");
    assert_eq!(runtime.state.state.record().chart_metric(), 3);
    runtime.frame(1.0 / 60.0);
    let labels: Vec<String> = runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.label)
        .collect();
    assert!(
        labels
            .iter()
            .any(|label| label.contains("最近：x = 1.000，熵 = 0.9000")),
        "训练指标应作为单条曲线展示最近值：{labels:#?}"
    );
    runtime.click_by_role("button", "学习率");
    runtime.frame(1.0 / 60.0);
    let labels: Vec<String> = runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.label)
        .collect();
    assert!(
        labels
            .iter()
            .any(|label| label.contains("最近：x = 1.000，学习率 = 0.0002")),
        "学习率应按小数量级展示：{labels:#?}"
    );
}

#[test]
fn report_section_tabs_switch_sections_and_clear_sort() {
    let mut runtime = runtime(report_state());
    runtime.frame(0.0);
    // 默认分组是英雄名次，表头可排序。
    runtime.click_by_role("columnheader", "局数");
    assert_eq!(
        runtime.state.state.record().report_sort(),
        Some(rattune_app::rattune_ui::data::RattuneSort::ascending(1))
    );
    runtime.click_by_role("tab", "座位经济");
    assert_eq!(
        runtime.state.state.record().report_section(),
        admin_app::pages::train_record::data::ReportSection::Economy
    );
    assert_eq!(runtime.state.state.record().report_sort(), None);
    runtime.frame(1.0 / 60.0);
    // 冠军历史直接展示卡牌：卡名带英文原名与中文翻译，攻/血为卡面角落的 chip。
    runtime.click_by_role("tab", "冠军历史");
    runtime.frame(1.0 / 60.0);
    let elements = runtime.elements();
    let labels: Vec<&str> = elements
        .iter()
        .filter_map(|element| element.label.as_deref())
        .collect();
    assert!(
        labels.contains(&"musketeer（火枪手）"),
        "冠军阵型应展示英文原名与中文名，实际标签：{labels:?}"
    );
    assert!(
        labels.contains(&"scholar（学者）"),
        "冠军阵型应展示第二张卡的英文原名与中文名，实际标签：{labels:?}"
    );
    assert!(
        labels.contains(&"种子 7 · 达尔文 · 第 18 回合 · 时代 5"),
        "冠军行应保留种子、英雄、回合与时代，实际标签：{labels:?}"
    );
    assert!(
        labels.contains(&"攻击 8")
            && labels.contains(&"生命 10")
            && labels.contains(&"攻击 4")
            && labels.contains(&"生命 6"),
        "攻击与生命应各自作为 chip 展示，实际标签：{labels:?}"
    );
    assert!(
        labels.contains(&"金色 · 圣盾"),
        "金色与关键词应作为卡牌标记展示，实际标签：{labels:?}"
    );
    let card = elements
        .iter()
        .find(|element| {
            element.role == "img" && element.label.as_deref() == Some("musketeer（火枪手）")
        })
        .expect("卡面占位");
    let attack = elements
        .iter()
        .find(|element| element.label.as_deref() == Some("攻击 8"))
        .expect("攻击 chip");
    let health = elements
        .iter()
        .find(|element| element.label.as_deref() == Some("生命 10"))
        .expect("生命 chip");
    let card_cx = card.rect[0] + card.rect[2] / 2.0;
    let card_cy = card.rect[1] + card.rect[3] / 2.0;
    let attack_center = (
        attack.rect[0] + attack.rect[2] / 2.0,
        attack.rect[1] + attack.rect[3] / 2.0,
    );
    let health_center = (
        health.rect[0] + health.rect[2] / 2.0,
        health.rect[1] + health.rect[3] / 2.0,
    );
    assert!(
        attack_center.0 < card_cx && attack_center.1 > card_cy,
        "攻击 chip 应在卡面左下角：chip={:?} card={:?}",
        attack.rect,
        card.rect
    );
    assert!(
        health_center.0 > card_cx && health_center.1 > card_cy,
        "生命 chip 应在卡面右下角：chip={:?} card={:?}",
        health.rect,
        card.rect
    );
    // 阵容组合也用卡牌展示，保留排名、英雄与战力摘要。
    runtime.click_by_role("tab", "阵容组合");
    runtime.frame(1.0 / 60.0);
    let elements = runtime.elements();
    let labels: Vec<&str> = elements
        .iter()
        .filter_map(|element| element.label.as_deref())
        .collect();
    assert!(
        labels.contains(&"musketeer（火枪手）"),
        "阵容组合应展示英文原名与中文名"
    );
    assert!(
        labels
            .iter()
            .any(|label| label.contains("出现 2 次") && label.contains("最高战力 30")),
        "阵容组合应保留出现次数与战力摘要，实际标签：{labels:?}"
    );
}

#[test]
fn report_champion_history_renders_card_faces_when_loaded() {
    use admin_app::pages::train_record::data::{CardFace, ReportSection};
    let mut state = report_state();
    state
        .record_mut()
        .set_report_section(ReportSection::ChampionHistory);
    let pixels = rattune_app::rattune_rune::Pixels::from_rgba(1, 1, vec![255, 255, 255, 255]);
    let generation = state.record().face_generation();
    state.record_mut().apply_faces(
        generation,
        vec![("musketeer".to_string(), CardFace::Image(pixels))],
    );
    let mut runtime = runtime(state);
    runtime.frame(0.0);
    runtime.frame(1.0 / 60.0);
    let elements = runtime.elements();
    assert!(
        elements.iter().any(|element| {
            element.role == "image" && element.label.as_deref() == Some("musketeer（火枪手）")
        }),
        "卡面图片应带英文原名与中文名作为无障碍名"
    );
    assert!(
        !elements
            .iter()
            .any(|element| element.label.as_deref() == Some("火枪手")),
        "已加载卡面的随从不再叠加纯中文占位"
    );
    assert!(
        elements.iter().any(|element| {
            element.role == "img" && element.label.as_deref() == Some("scholar（学者）")
        }),
        "尚未加载卡面的随从应回落为带卡名的占位"
    );
}

#[test]
fn report_role_filter_clears_when_source_changes() {
    let mut state = report_state();
    state.record_mut().set_role(Some("heuristic".to_string()));
    state
        .record_mut()
        .set_source(admin_app::pages::train_record::data::Source::Eval);
    assert_eq!(state.record().role(), None, "评测数据源没有启发式角色");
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
fn start_failure_shows_inside_sheet() {
    let mut state = sheet_state();
    let error = "spawn_failed：缺少 ai-train 二进制".to_string();
    state.set_error(error.clone());
    let mut runtime = runtime(state);
    runtime.frame(0.0);
    assert!(
        runtime
            .find_by_role_in("start-sheet", "alert", &error)
            .is_ok(),
        "启动失败提示应显示在抽屉内，不能被遮罩挡住"
    );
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
fn start_sheet_mask_and_dialog_mount_without_fade() {
    let mut runtime = runtime(AppState::default());
    runtime.frame(0.0);
    runtime.click("start-run");
    let mask = runtime
        .elements()
        .into_iter()
        .find(|element| element.role == "presentation")
        .expect("遮罩层");
    assert_eq!(mask.opacity, 1.0, "遮罩应在点击后的首帧完整显示，不做淡入");
    let dialog = runtime
        .elements()
        .into_iter()
        .find(|element| element.role == "dialog")
        .expect("抽屉为对话层");
    assert_eq!(dialog.opacity, 1.0, "抽屉内容应与遮罩同帧完整显示");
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
    assert!(runtime.find_by_role("button", "停止").is_ok());
    assert!(runtime.find_by_role("button", "重跑本阶段").is_ok());
    assert!(runtime.find_by_role("button", "从检查点续训").is_ok());
    runtime.click_by_role("radio", "报告");
    assert_eq!(runtime.state.state.record().run_tab(), RunTab::Report);
    assert!(runtime.find_by_role("button", "停止").is_err());
    assert!(runtime.find_by_role("button", "重跑本阶段").is_err());
    assert!(runtime.find_by_role("button", "从检查点续训").is_err());
    assert!(runtime.find_by_role("button", "删除").is_ok());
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

#[test]
fn theme_picker_switches_between_rattune_presets() {
    let mut state = AppState::default();
    state.dispatch_app(AppAction::SwitchModule(Module::Settings));
    let mut runtime = runtime(state);
    runtime.frame(0.0);
    // 全部预设都出现在设置页，默认选中石墨。
    let theme_chips = runtime
        .elements()
        .into_iter()
        .filter(|element| {
            element
                .key
                .as_deref()
                .is_some_and(|key| key.starts_with("theme-"))
        })
        .count();
    assert_eq!(
        theme_chips,
        rattune_app::rattune_ui::theme::RattunePreset::ALL.len(),
        "设置页应展示全部预设主题"
    );
    assert!(
        runtime.find("theme-graphite").is_some(),
        "默认主题石墨应有入口"
    );
    runtime.click("theme-moon_white");
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        runtime.state.state.theme(),
        rattune_app::rattune_ui::theme::RattunePreset::MoonWhite
    );
    let labels: Vec<String> = runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.label)
        .collect();
    assert!(
        labels.iter().any(|label| label.contains("当前主题：月白")),
        "应显示当前主题与简介：{labels:#?}"
    );
}

#[test]
fn adaptive_navigation_uses_sidebar_on_wide_windows() {
    let mut runtime = runtime(AppState::default());
    assert!(
        runtime.find("adaptive-sidebar").is_some(),
        "宽屏应显示侧边栏"
    );
    assert!(
        runtime.find("adaptive-bottom-bar").is_none(),
        "宽屏不显示底部导航"
    );
    runtime.click("module-settings");
    runtime.frame(1.0 / 60.0);
    assert_eq!(runtime.state.state.module(), Module::Settings);
    assert!(
        runtime.find("save-settings").is_some(),
        "设置页应有保存按钮"
    );
}

#[test]
fn adaptive_navigation_uses_bottom_bar_on_compact_windows() {
    let mut runtime = runtime_with_width(AppState::default(), 390.0);
    assert!(
        runtime.find("adaptive-bottom-bar").is_some(),
        "紧凑屏应显示底部导航"
    );
    assert!(
        runtime.find("adaptive-sidebar").is_none(),
        "紧凑屏不显示侧边栏"
    );
    runtime.click("module-settings");
    runtime.frame(1.0 / 60.0);
    assert_eq!(runtime.state.state.module(), Module::Settings);
    assert!(runtime.find("save-settings").is_some());
}

#[test]
fn compact_settings_fits_the_window_width() {
    let mut runtime = runtime_with_width(AppState::default(), 390.0);
    runtime.click("module-settings");
    runtime.frame(1.0 / 60.0);
    let overflowing: Vec<String> = runtime
        .elements()
        .into_iter()
        .filter(|element| matches!(element.role, "button" | "tab" | "textbox" | "heading"))
        .filter(|element| element.rect[0] + element.rect[2] > 390.5)
        .map(|element| {
            format!(
                "role={} label={:?} rect={:?}",
                element.role, element.label, element.rect
            )
        })
        .collect();
    assert!(
        overflowing.is_empty(),
        "紧凑屏设置页控件溢出：{overflowing:#?}"
    );
}

#[test]
fn compact_record_header_actions_wrap_inside_the_window() {
    let mut state = AppState::default();
    state.dispatch_app(AppAction::OpenRun("s15".to_string()));
    let mut runtime = runtime_with_width(state, 390.0);
    runtime.frame(0.0);
    runtime.frame(1.0 / 60.0);
    let overflowing: Vec<String> = runtime
        .elements()
        .into_iter()
        .filter(|element| matches!(element.role, "button" | "tab" | "textbox" | "heading"))
        .filter(|element| element.rect[0] + element.rect[2] > 390.5)
        .map(|element| {
            format!(
                "role={} label={:?} rect={:?}",
                element.role, element.label, element.rect
            )
        })
        .collect();
    assert!(
        overflowing.is_empty(),
        "紧凑屏记录页页头控件溢出：{overflowing:#?}"
    );
}

#[test]
fn compact_detail_shows_stage_cards_and_log() {
    let mut runtime = runtime_with_width(running_detail_state(), 390.0);
    runtime.frame(0.0);
    runtime.frame(1.0 / 60.0);
    let elements = runtime.elements();
    let scroll = elements
        .iter()
        .find(|element| element.key.as_deref() == Some("run-detail-scroll"))
        .expect("窄工作区详情应使用整页滚动");
    assert!(
        scroll.rect[3] > 0.0,
        "详情滚动区高度为 0：{:?}",
        scroll.rect
    );
    let card = elements
        .iter()
        .find(|element| element.key.as_deref() == Some("stage-board-pairs"))
        .expect("阶段卡片应在元素树中");
    assert!(
        card.rect[3] > 0.0,
        "紧凑屏阶段卡片高度为 0：{:?}",
        card.rect
    );
    let log = elements
        .iter()
        .find(|element| element.role == "log")
        .expect("日志面板");
    assert!(log.rect[3] > 0.0, "紧凑屏日志高度为 0：{:?}", log.rect);
    assert!(
        log.rect[1] >= card.rect[1] + card.rect[3] - 0.5,
        "日志不应覆盖阶段时间线：card={:?} log={:?}",
        card.rect,
        log.rect
    );
}

#[test]
fn settings_saved_notice_stays_inside_the_page_above_bottom_nav() {
    let mut state = AppState::default();
    state.dispatch_app(AppAction::SwitchModule(Module::Settings));
    state.set_settings_notice(Some("已保存".to_string()));
    let mut runtime = runtime_with_width(state, 390.0);
    runtime.frame(0.0);
    runtime.frame(1.0 / 60.0);
    let elements = runtime.elements();
    let notice = elements
        .iter()
        .find(|element| element.label.as_deref() == Some("已保存"))
        .expect("设置页内应显示已保存反馈");
    let nav = elements
        .iter()
        .find(|element| element.key.as_deref() == Some("adaptive-bottom-bar"))
        .expect("底部导航");
    assert!(
        notice.rect[1] + notice.rect[3] <= nav.rect[1] + 0.5,
        "保存反馈不应落在底部导航下方：notice={:?} nav={:?}",
        notice.rect,
        nav.rect
    );
    assert!(
        elements
            .iter()
            .all(|element| element.key.as_deref() != Some("notice")),
        "保存反馈不使用骨架底部全局提示条"
    );
}
