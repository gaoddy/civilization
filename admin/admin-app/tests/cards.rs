//! 卡牌页渲染：桌面控制台与手机壳层。

use admin_app::pages::cards::data::{self as cards, Action as CardAction, CardTab};
use admin_app::state::{AppAction, AppState, Module};
use rattune_app::rattune_rune::{Env, Runtime};
use rattune_app::{RattuneAppHost, RattuneMemoryStore};
use serde_json::json;

/// 卡牌模块的演示数据：索引、详情与技能都按服务端响应形状注入。
fn sample() -> AppState {
    let mut state = AppState::default();
    state.dispatch_app(AppAction::SwitchModule(Module::Cards));
    state.cards_mut().apply_index(json!({
        "version": "abc123",
        "locale": "zh-Hans",
        "items": [{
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
        }]
    }));
    state.cards_mut().apply_skill_index(json!({
        "version": "abc123",
        "locale": "zh-Hans",
        "items": [{
            "id": "division-of-labor",
            "name": "分工",
            "keyword": null,
            "cost": 1,
            "uses_per_turn": null
        }]
    }));
    state.cards_mut().apply_card_detail(json!({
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
    }));
    state.cards_mut().apply_skill_detail(json!({
        "skill": {
            "id": "division-of-labor",
            "name": "分工",
            "text": "使一个友方人科随从获得一次成长",
            "effects": []
        },
        "cards": [{"id": "adam-smith", "name": "亚当·斯密"}]
    }));
    state
}

fn runtime_for(
    state: AppState,
    tab: Option<CardTab>,
    size: (f32, f32),
    scale: f32,
) -> Runtime<RattuneAppHost<AppState>> {
    let mut host = RattuneAppHost::with_state(|| state, Box::new(RattuneMemoryStore::new()));
    host.shell.finish_launching();
    if let Some(tab) = tab {
        cards::dispatch(&mut host, CardAction::SwitchTab(tab));
    }
    let mut rt = Runtime::new(
        host,
        rattune_app::view::<AppState>,
        size,
        Env::new(true, scale),
    );
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt
}

#[test]
fn desktop_renders_navigation_and_card_detail() {
    let rt = runtime_for(sample(), None, (1280.0, 860.0), 2.0);
    assert!(rt.find("module-cards").is_some());
    assert!(rt.find("card-adam-smith").is_some());
    assert!(rt.find("card-detail").is_some());
}

#[test]
fn skills_tab_renders_the_skill_detail() {
    let rt = runtime_for(sample(), Some(CardTab::Skills), (1280.0, 860.0), 2.0);
    assert!(rt.find("skill-division-of-labor").is_some());
    assert!(rt.find("skill-detail").is_some());
}

#[test]
fn phone_renders_search_and_detail_layer() {
    let mut host = RattuneAppHost::with_state(sample, Box::new(RattuneMemoryStore::new()));
    host.shell.finish_launching();
    let mut rt = Runtime::new(
        host,
        rattune_app::view::<AppState>,
        (393.0, 852.0),
        Env::new(true, 3.0),
    );
    rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    assert!(rt.find("phone-search").is_some());
    assert!(rt.find("phone-tab-skills").is_some());
    assert!(rt.find("detail-page").is_some());
}
