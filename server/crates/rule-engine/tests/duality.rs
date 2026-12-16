//! 波粒二象性容器：入手即摇定显性技能，当回合买入并打出只结算显性技能。

mod common;

use common::{set_shop, setup_with_gold};
use rule_engine::effects::{TargetRef, Zone};
use rule_engine::intent::Intent;
use rule_engine::state::HandCard;

/// 目标友方随从获得的两种显性技能效果互斥：一个给连击，一个给嘲讽。
fn keywords(minion: &rule_engine::state::MinionInstance) -> (bool, bool) {
    let has = |keyword: &str| minion.granted.iter().any(|(name, _)| name == keyword);
    (has("windfury"), has("taunt"))
}

#[test]
fn container_bought_and_played_same_turn_keeps_only_rolled_skill() {
    let (engine, mut state) = setup_with_gold(7);
    // 目标随从：已知 1 攻 1 血的启用随从，棋盘为空时直接登记一张。
    let target_id = 99;
    let friendly = engine
        .catalog
        .cards
        .values()
        .find(|card| {
            card.card_type == rule_engine::data::CardType::Minion
                && card.in_shop_pool
                && card.enabled
                && card.attack == Some(1)
                && card.health.is_some()
        })
        .expect("应有 1 攻启用随从")
        .id
        .clone();
    let target = common::minion(&engine.catalog, target_id, &friendly);
    state.players[0].board.push(target);
    set_shop(&mut state, 0, &[Some("observer".to_string())]);
    state.players[0].gold = 10;
    state.players[0].era = rule_engine::data::Era::Future;

    engine
        .apply(&mut state, 0, Intent::BuyMinion { slot: 0 })
        .expect("购买观测者应成功");
    let HandCard::Minion(observer) = &state.players[0].hand[0] else {
        panic!("观测者应进入手牌");
    };
    let choice = observer
        .duality_choice
        .expect("容器卡入手时应立即摇定显性技能");
    let choice_id = engine.catalog.skill(choice).id.clone();

    engine
        .apply(
            &mut state,
            0,
            Intent::PlayCard {
                hand_index: 0,
                position: None,
                target: Some(TargetRef {
                    zone: Zone::Board,
                    id: target_id,
                }),
            },
        )
        .expect("当回合打出观测者应成功");

    let target = state.players[0]
        .board
        .iter()
        .find(|minion| minion.instance_id == target_id)
        .expect("目标随从仍在场");
    let (windfury, taunt) = keywords(target);
    match choice_id.as_str() {
        "galileo-inertia" => {
            assert!(windfury, "显性技能为连击时应获得连击");
            assert!(!taunt, "不得同时结算另一项被持有技能");
        }
        "battlecry-friendly-taunt" => {
            assert!(taunt, "显性技能为嘲讽时应获得嘲讽");
            assert!(!windfury, "不得同时结算另一项被持有技能");
        }
        other => panic!("不应摇出非被持有技能：{other}"),
    }
}
