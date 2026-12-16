//! 对局驱动测试：开局、意图去重、拒绝、计时推进、逐座位视图与序号。
//!
//! 全部使用 [`FixedClock`] 与进程内引擎，不启网络。商店由种子确定，因此同一
//! 测试内多次构造的初始状态一致。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use protocol::intents::Intent as ProtocolIntent;
use protocol::{ErrorCode, ServerMessage};
use room_service::clock::{Clock, FixedClock};
use room_service::envelope::SeatChannel;
use room_service::game::{
    GameStage, GameTask, HERO_PICK_SECONDS, RoomCommand, SeatUpdate, UpdateKind,
};
use room_service::room::PlayerSlot;
use rule_engine::data::{CardType, Catalog, Playstyle, Skill};
use rule_engine::state::Seat;

const CARDS_JSON: &str = include_str!("../../../data/current/cards.json");
const HEROES_JSON: &str = include_str!("../../../data/current/heroes.json");
const SKILLS_JSON: &str = include_str!("../../../data/current/skills.json");
const CONFIG_JSON: &str = include_str!("../../../data/current/config.json");
const TAXONOMY_JSON: &str = include_str!("../../../data/current/taxonomy.json");

/// 8 个座位各用一张不同的英雄卡。
const HEROES: [&str; 8] = [
    "adam-smith",
    "darwin",
    "davinci",
    "edison",
    "einstein",
    "faraday",
    "galileo",
    "knuth",
];

/// 对局引擎种子；与测试断言的具体商店无关，只要稳定即可。
const SEED: u64 = 7;

fn catalog() -> Catalog {
    Catalog::from_json(
        CARDS_JSON,
        HEROES_JSON,
        SKILLS_JSON,
        CONFIG_JSON,
        TAXONOMY_JSON,
    )
    .expect("卡表应能加载")
}

fn heroes() -> BTreeMap<Seat, String> {
    HEROES
        .iter()
        .enumerate()
        .map(|(seat, hero)| (seat as Seat, (*hero).to_string()))
        .collect()
}

/// 按座位号升序的 8 个玩家；下标即座位号。
fn players() -> Vec<PlayerSlot> {
    (0..8)
        .map(|seat| PlayerSlot {
            player_id: format!("p{seat}"),
            display_name: format!("玩家{seat}"),
            avatar_id: String::new(),
            ready: true,
            is_bot: false,
            channel: SeatChannel::new(),
            connected: true,
            disconnected_at_ms: None,
        })
        .collect()
}

/// 每个座位 4 张候选：以本座位英雄开头，便于机器人「选第一张」断言。
fn candidates() -> BTreeMap<Seat, Vec<String>> {
    (0..8)
        .map(|seat| {
            (
                seat as Seat,
                (0..4)
                    .map(|offset| HEROES[(seat + offset) % HEROES.len()].to_string())
                    .collect(),
            )
        })
        .collect()
}

/// 构造选英雄阶段的对局；`bot_seats` 中的座位标为机器人。
fn picking_task(clock: FixedClock, bot_seats: &[Seat]) -> (GameTask, FixedClock) {
    let players = players()
        .into_iter()
        .enumerate()
        .map(|(seat, mut slot)| {
            slot.is_bot = bot_seats.contains(&(seat as Seat));
            slot
        })
        .collect();
    let task = GameTask::new_picking(
        catalog(),
        SEED,
        playstyles(),
        candidates(),
        players,
        Arc::new(clock.clone()) as Arc<dyn Clock>,
        Arc::new(room_service::AchievementCatalog::embedded()),
    )
    .expect("选英雄阶段应能构造");
    (task.with_room_id("room_test"), clock)
}

/// 默认全人真的选英雄对局。
fn human_picking_task() -> (GameTask, FixedClock) {
    picking_task(FixedClock::new(1_000_000), &[])
}

/// 各座位本人候选的第一张。
fn first_pick(seat: Seat) -> String {
    candidates()[&seat][0].clone()
}

/// 统计一批更新里某类 `GameStarted` 的数量。
fn count_game_started(updates: &[SeatUpdate]) -> usize {
    updates
        .iter()
        .filter(|update| matches!(update.kind, UpdateKind::GameStarted))
        .count()
}

fn count_game_over(updates: &[SeatUpdate]) -> usize {
    updates
        .iter()
        .filter(|update| matches!(update.kind, UpdateKind::GameOver(_)))
        .count()
}

fn select(player: &str, card_id: &str) -> RoomCommand {
    RoomCommand::SelectHero {
        player_id: player.to_string(),
        card_id: card_id.to_string(),
    }
}

#[test]
fn new_picking_bots_pick_first_candidate() {
    let (task, _clock) = picking_task(FixedClock::new(1_000_000), &[1, 2, 3]);

    assert_eq!(task.stage(), GameStage::HeroPick);
    for seat in [1_u8, 2, 3] {
        assert!(task.is_bot_seat(seat), "座位 {seat} 应为机器人");
        assert_eq!(
            task.seat_pick(seat),
            Some(first_pick(seat).as_str()),
            "机器人应立即选本人候选第一张"
        );
    }
    assert!(!task.is_bot_seat(0));
    assert_eq!(task.seat_pick(0), None, "真人等待确认");
}

/// 选英雄策略桩：把机器人改选成候选最后一张。
struct LastHeroPolicy;

impl bot_ai::Policy for LastHeroPolicy {
    fn plan(
        &self,
        _state: &rule_engine::state::GameState,
        _seat: Seat,
        _engine: &rule_engine::engine::Engine,
        _blocked: &[rule_engine::intent::Intent],
    ) -> Option<rule_engine::intent::Intent> {
        None
    }

    fn pick_hero(
        &self,
        _state: &rule_engine::state::GameState,
        _seat: Seat,
        _engine: &rule_engine::engine::Engine,
        candidates: &[String],
    ) -> Option<String> {
        candidates.last().cloned()
    }
}

/// 设置策略时机器人座位按策略重选英雄；真人座位不受影响。
#[test]
fn set_policy_repicks_bot_heroes() {
    let (mut task, _clock) = picking_task(FixedClock::new(1_000_000), &[1, 2]);
    task.set_policy(Box::new(LastHeroPolicy));

    for seat in [1_u8, 2] {
        assert_eq!(
            task.seat_pick(seat),
            Some(candidates()[&seat].last().expect("有候选").as_str()),
            "座位 {seat} 应按策略改选"
        );
    }
    assert_eq!(task.seat_pick(0), None, "真人仍等待确认");
}

/// 策略返回候选外的英雄时忽略，保留原来的第一张。
#[test]
fn set_policy_ignores_hero_outside_candidates() {
    struct OutsideHero;

    impl bot_ai::Policy for OutsideHero {
        fn plan(
            &self,
            _state: &rule_engine::state::GameState,
            _seat: Seat,
            _engine: &rule_engine::engine::Engine,
            _blocked: &[rule_engine::intent::Intent],
        ) -> Option<rule_engine::intent::Intent> {
            None
        }

        fn pick_hero(
            &self,
            _state: &rule_engine::state::GameState,
            _seat: Seat,
            _engine: &rule_engine::engine::Engine,
            _candidates: &[String],
        ) -> Option<String> {
            Some("not-a-hero".to_string())
        }
    }

    let (mut task, _clock) = picking_task(FixedClock::new(1_000_000), &[3]);
    task.set_policy(Box::new(OutsideHero));
    assert_eq!(task.seat_pick(3), Some(first_pick(3).as_str()));
}

#[test]
fn hero_pick_started_carries_own_candidates_only() {
    let (mut task, _clock) = human_picking_task();

    let payload = match task
        .hero_pick_started_for(0)
        .expect("座位 0 应能编码")
        .parse()
        .expect("载荷可解析")
    {
        ServerMessage::HeroPickStarted(payload) => payload,
        other => panic!("期望 HeroPickStarted，实际为 {other:?}"),
    };
    assert_eq!(payload.candidates, candidates()[&0], "只填本人候选");
    assert_eq!(payload.candidates.len(), 4);
    assert_eq!(payload.players.len(), 8);
    assert!(payload.players.iter().all(|item| !item.is_bot));
    assert!(payload.players.iter().all(|item| !item.picked));
    assert_eq!(payload.players[0].seat, 0);
    assert_eq!(
        payload.players[0].player_id, "p0",
        "载荷须带玩家 id 供客户端识别本人"
    );
    assert_eq!(payload.players[5].player_id, "p5", "玩家 id 与座位一一对应");
    assert!(!payload.deadline.is_empty(), "截止时刻应为 RFC3339");

    let other = match task
        .hero_pick_started_for(1)
        .expect("座位 1 应能编码")
        .parse()
        .expect("载荷可解析")
    {
        ServerMessage::HeroPickStarted(payload) => payload,
        other => panic!("期望 HeroPickStarted，实际为 {other:?}"),
    };
    assert_eq!(other.candidates, candidates()[&1]);
    assert_ne!(other.candidates, payload.candidates, "不同座位候选不同");
}

#[test]
fn human_pick_waits_for_others() {
    let (mut task, _clock) = human_picking_task();

    let updates = task.handle(select("p0", &first_pick(0)));

    assert_eq!(task.stage(), GameStage::HeroPick, "一人确认后仍在选英雄");
    assert_eq!(task.seat_pick(0), Some(first_pick(0).as_str()));
    assert_eq!(updates.len(), 8, "全员都应收到 HeroPick 更新");
    assert!(
        updates
            .iter()
            .all(|update| matches!(update.kind, UpdateKind::HeroPick)),
        "选英雄阶段不产生 View/Snapshot"
    );
}

#[test]
fn all_picked_starts_game_once() {
    let (mut task, _clock) = human_picking_task();

    let mut last = Vec::new();
    for seat in 0..8_u8 {
        last = task.handle(select(&format!("p{seat}"), &first_pick(seat)));
    }

    assert_eq!(task.stage(), GameStage::Playing);
    assert_eq!(count_game_started(&last), 8, "每座位恰好一条 GameStarted");

    let again = task.handle(select("p0", &first_pick(0)));
    assert_eq!(error_codes(&again), vec![ErrorCode::InvalidStage]);
    assert_eq!(count_game_started(&again), 0);
    assert_eq!(count_game_over(&again), 0);
    assert_eq!(task.stage(), GameStage::Playing, "重复确认不得重新开局");
}

#[test]
fn pick_rejects_foreign_candidate() {
    let (mut task, _clock) = human_picking_task();

    let updates = task.handle(select("p0", "knuth"));

    assert_eq!(error_codes(&updates), vec![ErrorCode::InvalidChoice]);
    assert_eq!(task.seat_pick(0), None, "被拒后不记录选择");
    assert_eq!(task.stage(), GameStage::HeroPick);
}

#[test]
fn tick_at_deadline_auto_picks_and_starts() {
    let (mut task, clock) = human_picking_task();

    clock.advance(HERO_PICK_SECONDS * 1000 - 1);
    assert!(task.tick().is_empty(), "未到点不得推进");
    assert_eq!(task.stage(), GameStage::HeroPick);

    clock.advance(1);
    let updates = task.tick();
    assert_eq!(task.stage(), GameStage::Playing);
    assert_eq!(count_game_started(&updates), 8);

    for seat in 0..8_u8 {
        let list = &candidates()[&seat];
        let expected_index = (usize::try_from(
            (SEED ^ u64::from(seat).wrapping_mul(0x9E37_79B9_7F4A_7C15)) % list.len() as u64,
        )
        .expect("候选下标")) as usize;
        assert_eq!(
            task.seat_pick(seat),
            Some(list[expected_index].as_str()),
            "超时自动选必须由 seed+座位 确定"
        );
    }
}

#[test]
fn pick_stage_reconnect_returns_hero_pick() {
    let (mut task, _clock) = human_picking_task();

    let snapshot = task.handle(RoomCommand::RequestSnapshot {
        player_id: "p0".to_string(),
    });
    assert_eq!(snapshot.len(), 1);
    assert!(matches!(snapshot[0].kind, UpdateKind::HeroPick));

    let (out, _rx) = tokio::sync::mpsc::channel(4);
    let reconnected = task.handle(RoomCommand::Reconnect {
        player_id: "p0".to_string(),
        last_seq: 0,
        out,
    });
    assert_eq!(reconnected.len(), 1);
    assert!(matches!(reconnected[0].kind, UpdateKind::HeroPick));
    assert!(
        reconnected
            .iter()
            .all(|update| !matches!(update.kind, UpdateKind::Snapshot)),
        "选英雄阶段不回快照"
    );
}

#[test]
fn forfeit_during_pick_is_settled_after_start() {
    let (mut task, _clock) = human_picking_task();

    let before = task.handle(RoomCommand::Forfeit {
        player_id: "p0".to_string(),
    });
    assert_eq!(task.stage(), GameStage::HeroPick, "弃权不立即开局");
    assert_eq!(count_game_over(&before), 0, "选英雄阶段不立即终局");
    assert_eq!(count_game_started(&before), 0);
    assert!(task.seat_pick(0).is_some(), "弃权座位自动补一张英雄");

    let mut last = Vec::new();
    for seat in 1..8_u8 {
        last = task.handle(select(&format!("p{seat}"), &first_pick(seat)));
    }
    assert_eq!(task.stage(), GameStage::Playing);
    assert_eq!(count_game_started(&last), 7, "弃权座位不收 GameStarted");
    assert!(
        last.iter().all(|update| update.player_id != "p0"),
        "弃权座位不再收到更新"
    );
    assert!(
        last.iter().any(
            |update| update.player_id == "p1" && matches!(update.kind, UpdateKind::View { .. })
        ),
        "待弃权必须在开局后结算并通知其他座位"
    );
}

#[test]
fn deadline_and_last_pick_race_starts_once() {
    let (mut task, clock) = human_picking_task();
    for seat in 0..7_u8 {
        let _ = task.handle(select(&format!("p{seat}"), &first_pick(seat)));
    }

    clock.advance(HERO_PICK_SECONDS * 1000);
    let timeout_updates = task.tick();
    assert_eq!(count_game_started(&timeout_updates), 8);
    assert_eq!(task.stage(), GameStage::Playing);

    let late = task.handle(select("p7", &first_pick(7)));
    assert_eq!(error_codes(&late), vec![ErrorCode::InvalidStage]);
    assert_eq!(count_game_started(&late), 0);
    assert_eq!(count_game_over(&late), 0);
}

#[test]
fn last_human_disconnect_times_out_and_starts_once() {
    let (mut task, clock) = human_picking_task();
    for seat in 0..7_u8 {
        let _ = task.handle(select(&format!("p{seat}"), &first_pick(seat)));
    }

    let disconnected = task.handle(RoomCommand::Disconnect {
        player_id: "p7".to_string(),
    });
    assert!(disconnected.is_empty(), "断线本身不产出下行更新");
    assert_eq!(task.stage(), GameStage::HeroPick, "断线不提前开局");

    // 超过选英雄截止（也超过 30 秒断线宽限）：未选真人按确定性公式补选。
    clock.advance(HERO_PICK_SECONDS * 1000 + 1_000);
    let updates = task.tick();
    assert_eq!(task.stage(), GameStage::Playing, "到点应开局");
    assert_eq!(
        count_game_started(&updates),
        8,
        "断线不是弃权，8 个座位都应收到 GameStarted"
    );

    let list = &candidates()[&7];
    let expected_index = usize::try_from(
        (SEED ^ u64::from(7_u8).wrapping_mul(0x9E37_79B9_7F4A_7C15)) % list.len() as u64,
    )
    .expect("候选下标");
    assert_eq!(
        task.seat_pick(7),
        Some(list[expected_index].as_str()),
        "离线座位必须由 seed+座位 确定性地补选英雄"
    );

    let again = task.tick();
    assert_eq!(task.stage(), GameStage::Playing, "重复 tick 不得重新开局");
    assert_eq!(count_game_started(&again), 0);
}

#[test]
fn last_pick_then_tick_starts_once() {
    let (mut task, clock) = human_picking_task();
    for seat in 0..7_u8 {
        let _ = task.handle(select(&format!("p{seat}"), &first_pick(seat)));
    }

    let last = task.handle(select("p7", &first_pick(7)));
    assert_eq!(task.stage(), GameStage::Playing);
    assert_eq!(count_game_started(&last), 8);
    assert_eq!(count_game_over(&last), 0);

    clock.advance(HERO_PICK_SECONDS * 1000);
    let after = task.tick();
    assert_eq!(task.stage(), GameStage::Playing);
    assert_eq!(
        count_game_started(&after),
        0,
        "最后一人确认已开局，随后 tick 不得重复开局"
    );
    assert_eq!(count_game_over(&after), 0);
}

#[test]
fn combat_played_during_hero_pick_is_invalid_stage() {
    let (mut task, _clock) = human_picking_task();

    let updates = task.handle(RoomCommand::CombatPlayed {
        player_id: "p0".to_string(),
    });

    assert_eq!(task.stage(), GameStage::HeroPick, "错误命令不得推进阶段");
    assert_eq!(error_codes(&updates), vec![ErrorCode::InvalidStage]);
    assert!(
        updates
            .iter()
            .all(|update| !matches!(update.kind, UpdateKind::View { .. } | UpdateKind::Snapshot)),
        "选英雄阶段不应返回对局视图或快照"
    );
}

#[test]
fn bots_finish_recruit_without_humans() {
    let (mut task, clock) = picking_task(FixedClock::new(1_000_000), &[0, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(task.stage(), GameStage::HeroPick);

    clock.advance(HERO_PICK_SECONDS * 1000);
    let updates = task.tick();

    assert_eq!(task.stage(), GameStage::Playing);
    assert_eq!(count_game_started(&updates), 8);
    assert!(
        updates
            .iter()
            .all(|update| !matches!(update.kind, UpdateKind::AchievementUnlocked { .. })),
        "机器人座位不得产生 AchievementUnlocked"
    );
    assert_eq!(
        task.player_view(0).expect("视图应可用").phase,
        protocol::view::Phase::GameOver,
        "全员机器人即可即时回报战斗，应直接打完对局，不能停在战斗阶段空等"
    );
}

#[test]
fn playstyles_and_seed_unchanged() {
    let (mut task, clock) = human_picking_task();
    for seat in 0..8_u8 {
        let _ = task.handle(select(&format!("p{seat}"), &first_pick(seat)));
    }

    let mut game_over = None;
    for _ in 0..30 {
        clock.advance(150_000);
        let mut updates = task.tick();
        updates.extend(play_combat(&mut task));
        if let Some(payload) = updates.into_iter().find_map(|update| match update.kind {
            UpdateKind::GameOver(payload) => Some(payload),
            _ => None,
        }) {
            game_over = Some(payload);
            break;
        }
    }
    let game_over = game_over.expect("30 个回合内应结束对局");
    assert_eq!(
        game_over.seed,
        format!("{SEED:016x}"),
        "对局公开种子必须与传入 seed 一致"
    );
}

/// 测试固定玩法：覆盖各级随从，保证商店不至于因池过小而全空。
fn playstyles() -> [Playstyle; 5] {
    [
        Playstyle::Mammal,
        Playstyle::Bird,
        Playstyle::Plant,
        Playstyle::Virus,
        Playstyle::Machine,
    ]
}

fn task_with(catalog: Catalog) -> (GameTask, FixedClock) {
    let clock = FixedClock::new(1_000_000);
    let clock_arc: Arc<dyn room_service::clock::Clock> = Arc::new(clock.clone());
    let task = GameTask::new(
        catalog,
        SEED,
        playstyles(),
        heroes(),
        players(),
        clock_arc,
        Arc::new(room_service::AchievementCatalog::embedded()),
    )
    .expect("开局应当成功");
    (task, clock)
}

fn task() -> (GameTask, FixedClock) {
    task_with(catalog())
}

/// 给所有 1 级随从追加「打出时发现」技能：任何一次购买都会留下待选，
/// 用于在不改引擎的前提下确定性构造 `ChooseDiscover`。
fn catalog_with_discover_on_play() -> Catalog {
    let mut catalog = catalog();
    let skill_id = catalog.insert_skill(Skill {
        id: "test-discover-on-play".to_string(),
        keyword: None,
        effects: effects_of("OnPlay|Discover|self|pool=playstyle,choose=1"),
        cost: None,
        uses_per_turn: None,
        absorb: None,
        kind: None,
    });
    for card in catalog.cards.values_mut() {
        if card.card_type == CardType::Minion
            && card.level == 1
            && card.in_shop_pool
            && card.enabled
        {
            card.skills.push(skill_id);
        }
    }
    catalog
}

/// 首回合招募时长：60 秒。
const RECRUIT_TURN1_MS: u64 = 60_000;
/// 第二回合招募时长：60 + 15 = 75 秒。
const RECRUIT_SECONDS_FOR_TURN_2: u64 = 75_000;

/// 全部座位回报「演示完成」；非参战座位的回报被服务端忽略。
fn play_combat(task: &mut GameTask) -> Vec<SeatUpdate> {
    let mut updates = Vec::new();
    for seat in 0..8 {
        updates = task.handle(RoomCommand::CombatPlayed {
            player_id: format!("p{seat}"),
        });
    }
    updates
}

/// 从当前招募回合空过到下一回合招募：先到点进入战斗演示，再让全部座位回报。
///
/// 招募截止最长 120 秒，推进 150 秒足以覆盖任意回合的招募时长。
fn advance_turn(task: &mut GameTask, clock: &FixedClock) {
    clock.advance(150_000);
    let updates = task.tick();
    assert!(!updates.is_empty(), "到点应进入战斗演示");
    let updates = play_combat(task);
    assert!(!updates.is_empty(), "演示播完应推进到下一回合");
}

fn command(player: &str, client_intent_id: &str, intent: ProtocolIntent) -> RoomCommand {
    RoomCommand::Intent {
        player_id: player.to_string(),
        client_intent_id: client_intent_id.to_string(),
        intent,
    }
}

fn end_recruit(player: &str, client_intent_id: &str) -> RoomCommand {
    command(player, client_intent_id, ProtocolIntent::EndRecruit)
}

fn buy(slot: i64) -> ProtocolIntent {
    ProtocolIntent::BuyMinion { slot }
}

/// 第一个非空商店槽位。
fn first_nonempty_slot(task: &GameTask, seat: Seat) -> i64 {
    let view = task.player_view(seat).expect("视图应可用");
    view.self_
        .shop
        .iter()
        .find(|slot| slot.card_id.is_some())
        .map(|slot| slot.index)
        .expect("商店至少应有一个非空槽位")
}

/// 把更新编码成信封，返回每条更新的序号。
fn envelope_seqs(task: &mut GameTask, updates: &[SeatUpdate]) -> Vec<u64> {
    updates
        .iter()
        .map(|update| {
            task.envelope_for(update)
                .expect("更新应能编码成信封")
                .seq
                .get()
        })
        .collect()
}

fn error_codes(updates: &[SeatUpdate]) -> Vec<ErrorCode> {
    updates
        .iter()
        .filter_map(|update| match &update.kind {
            UpdateKind::Error(error) => Some(error.code),
            _ => None,
        })
        .collect()
}

/// 消费队首的目标待选：取己方最左侧随从发 `ChooseTarget`。
///
/// 战吼需要目标的随从入场后不再阻塞出牌，而是留下一目标待选；
/// 待选期间该座位不能执行其它招募意图，测试须先结算它。
fn resolve_target_pending(task: &mut GameTask, tag: &str) -> bool {
    let view = task.player_view(0).expect("视图应可用");
    let target = match view.self_.pending_choices.first() {
        Some(protocol::view::PendingChoice::Target { candidates, .. }) => {
            candidates.first().cloned()
        }
        _ => None,
    };
    let Some(target) = target else {
        return false;
    };
    let updates = task.handle(command(
        "p0",
        &format!("{tag}-choose-target"),
        ProtocolIntent::ChooseTarget { target },
    ));
    assert!(
        error_codes(&updates).is_empty(),
        "选定战吼目标应成功：{:?}",
        error_codes(&updates)
    );
    true
}

#[test]
fn game_advances_to_recruit_with_shop_and_gold() {
    let (task, _clock) = task();

    let view = task.player_view(0).expect("座位 0 视图应可用");
    assert_eq!(view.board_slots.get(), 7, "视图下发棋盘容量");
    let expected_gold = catalog()
        .config
        .gold_curve
        .first()
        .copied()
        .expect("金币曲线非空");

    assert_eq!(view.phase, protocol::view::Phase::Recruit);
    assert_eq!(view.turn.get(), 1);
    assert_eq!(view.self_.shop.len(), 6, "商店固定 6 个槽位");
    assert_eq!(view.self_.gold, u64::from(expected_gold));
    assert_eq!(view.players.len(), 8);
    assert_eq!(view.self_.player_id, "p0");
}

#[test]
fn duplicate_client_intent_id_executes_once() {
    let (mut task, _clock) = task();
    let slot = first_nonempty_slot(&task, 0);
    let gold_before = task.player_view(0).expect("视图应可用").self_.gold;

    let first = task.handle(command("p0", "buy-1", buy(slot)));
    assert!(error_codes(&first).is_empty(), "首次购买应成功");

    let gold_after_first = task.player_view(0).expect("视图应可用").self_.gold;
    assert!(gold_after_first < gold_before, "购买应扣金币");

    // 同一 (playerId, clientIntentId) 重发：只回当前视图，不再执行。
    let second = task.handle(command("p0", "buy-1", buy(slot)));
    assert!(error_codes(&second).is_empty(), "重发不应报错");
    assert_eq!(second.len(), 1, "重发只回操作者自己的视图");
    assert_eq!(second[0].player_id, "p0");
    assert!(matches!(second[0].kind, UpdateKind::View { .. }));

    let gold_after_second = task.player_view(0).expect("视图应可用").self_.gold;
    assert_eq!(gold_after_second, gold_after_first, "金币只能扣一次");
    assert!(
        task.state_update(0).expect("状态应可用").events.is_empty(),
        "重复 Applied 的 StateUpdate 事件为空"
    );
}

#[test]
fn rejected_intent_does_not_change_state() {
    let (mut task, _clock) = task();

    // 先花光 3 金币，再升级时代必然金币不足。
    let slot = first_nonempty_slot(&task, 0);
    task.handle(command("p0", "spend", buy(slot)));
    let before =
        serde_json::to_string(&task.state_update(0).expect("状态应可用")).expect("状态应可序列化");

    let rejected = task.handle(command("p0", "upgrade", ProtocolIntent::UpgradeEra));
    assert_eq!(error_codes(&rejected), vec![ErrorCode::NotEnoughGold]);

    let after =
        serde_json::to_string(&task.state_update(0).expect("状态应可用")).expect("状态应可序列化");
    assert_eq!(before, after, "拒绝不得改变状态");

    // 同一 clientIntentId 重发返回同一条 Error。
    let repeated = task.handle(command("p0", "upgrade", ProtocolIntent::UpgradeEra));
    assert_eq!(error_codes(&repeated), vec![ErrorCode::NotEnoughGold]);
    match (&rejected[0].kind, &repeated[0].kind) {
        (UpdateKind::Error(left), UpdateKind::Error(right)) => {
            assert_eq!(left.code, right.code);
            assert_eq!(left.message, right.message);
            assert_eq!(left.client_intent_id, right.client_intent_id);
        }
        _ => panic!("重发应返回 Error"),
    }
}

#[test]
fn all_end_recruit_stays_in_combat_until_deadline() {
    let (mut task, clock) = task();

    let mut combat_seats = BTreeSet::new();
    for seat in 0..8 {
        let updates = task.handle(end_recruit(&format!("p{seat}"), &format!("end-{seat}")));
        assert!(
            error_codes(&updates).is_empty(),
            "座位 {seat} 结束招募应成功"
        );
        for update in updates {
            if matches!(update.kind, UpdateKind::CombatResult(_)) {
                combat_seats.insert(update.player_id);
            }
        }
    }

    assert_eq!(combat_seats.len(), 8, "每个座位都应收到自己的 CombatResult");
    let view = task.player_view(0).expect("视图应可用");
    assert_eq!(
        view.phase,
        protocol::view::Phase::Combat,
        "全员结束后应停在战斗阶段等待演出回报"
    );
    assert_eq!(view.turn.get(), 1, "演出期间回合不变");

    // 演出未回报时服务端不推进：推进只剩截止兜底，尚未到点。
    clock.advance(RECRUIT_SECONDS_FOR_TURN_2 - 1);
    assert!(task.tick().is_empty(), "截止未到不应推进");
    assert_eq!(
        task.player_view(0).expect("视图应可用").phase,
        protocol::view::Phase::Combat,
        "截止未到仍停在战斗阶段"
    );

    // 兜底：全部座位都没回报时，到点强制结算。
    clock.advance(1);
    assert!(!task.tick().is_empty(), "兜底截止到点应结算");
    let view = task.player_view(0).expect("视图应可用");
    assert_eq!(
        view.phase,
        protocol::view::Phase::Recruit,
        "结算后进入下一回合招募"
    );
    assert_eq!(view.turn.get(), 2);
}

#[test]
fn next_recruit_deadline_anchors_at_combat_start() {
    let (mut task, clock) = task();

    for seat in 0..8 {
        task.handle(end_recruit(&format!("p{seat}"), &format!("end-{seat}")));
    }

    // 战斗此刻开始，下一回合招募时钟同时起跑：75 秒（60 + 15）。
    let deadline = task.player_view(0).expect("视图应可用").phase_deadline;
    let expected = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(
        i64::try_from(clock.now_ms() + RECRUIT_SECONDS_FOR_TURN_2).expect("时刻应可表示"),
    )
    .expect("时刻应合法");
    assert_eq!(deadline, expected, "战斗开始时即按下一回合招募时长设定截止");
}

#[test]
fn game_over_after_combat_skips_new_recruit() {
    let (mut task, clock) = task();
    // 活到出局阶段：空阵容逐回合超时推进，直到只剩 1 人。
    let mut game_over = false;
    for _ in 0..30 {
        clock.advance(150_000);
        let updates = task.tick();
        assert!(!updates.is_empty(), "每回合到点都应进入战斗");
        let updates = play_combat(&mut task);
        assert!(!updates.is_empty(), "演出播完都应结算");
        game_over =
            task.player_view(0).expect("视图应可用").phase == protocol::view::Phase::GameOver;
        if game_over {
            break;
        }
    }
    assert!(game_over, "30 个回合内应结束对局");

    // 结束那一刻起不再推进：没有新的招募截止，tick 返回空。
    clock.advance(150_000);
    assert!(task.tick().is_empty(), "结束后不再推进");
}

#[test]
fn recruit_timer_fires_at_sixty_seconds() {
    let (mut task, clock) = task();

    // 首回合招募时长 60 秒，之后每回合 +15 秒、上限 120 秒。
    clock.advance(RECRUIT_TURN1_MS - 1);
    assert!(task.tick().is_empty(), "未到 60 秒不应进入战斗");

    clock.advance(1);
    let updates = task.tick();
    assert!(!updates.is_empty(), "到点应进入战斗");
    assert!(
        updates
            .iter()
            .any(|update| matches!(update.kind, UpdateKind::CombatResult(_))),
        "进入战斗应下发 CombatResult"
    );
    assert_eq!(
        task.player_view(0).expect("视图应可用").phase,
        protocol::view::Phase::Combat,
        "到点先进入战斗"
    );

    // 同一毫秒重复 tick 幂等：战斗期间不按 tick 推进，只等回报或截止兜底。
    assert!(task.tick().is_empty(), "重复 tick 不得再次推进");

    play_combat(&mut task);
    let view = task.player_view(0).expect("视图应可用");
    assert_eq!(view.phase, protocol::view::Phase::Recruit);
    assert_eq!(view.turn.get(), 2);
    let expected_turn2 = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(
        i64::try_from(clock.now_ms() + RECRUIT_SECONDS_FOR_TURN_2).expect("时刻应可表示"),
    )
    .expect("时刻应合法");
    assert_eq!(view.phase_deadline, expected_turn2, "第二回合招募 75 秒");
}

#[test]
fn unspent_pending_choice_does_not_block_timeout() {
    let (mut task, clock) = task_with(catalog_with_discover_on_play());
    let slot = first_nonempty_slot(&task, 0);
    let updates = task.handle(command("p0", "discover-buy", buy(slot)));
    assert!(error_codes(&updates).is_empty(), "购买应成功");
    let played = task.handle(command(
        "p0",
        "discover-play",
        ProtocolIntent::PlayCard {
            hand_index: 0,
            position: None,
            target: None,
        },
    ));
    assert!(error_codes(&played).is_empty(), "打出应成功");

    let view = task.player_view(0).expect("视图应可用");
    assert!(
        !view.self_.pending_choices.is_empty(),
        "打出应留下未消费的发现待选"
    );

    clock.advance(150_000);
    let updates = task.tick();
    assert!(!updates.is_empty(), "待选未消费不应阻塞超时推进");
    play_combat(&mut task);
    assert_eq!(task.player_view(0).expect("视图应可用").turn.get(), 2);
}

#[test]
fn view_never_contains_other_seats_gold_or_shop() {
    let (mut task, _clock) = task();

    // 让座位 0 花光金币，两个座位的金币与商店都不同。
    let slot = first_nonempty_slot(&task, 0);
    task.handle(command("p0", "buy-for-privacy", buy(slot)));

    let seat0 = task.player_view(0).expect("座位 0 视图应可用");
    let seat1_update = task.state_update(1).expect("座位 1 状态应可用");
    let serialized = serde_json::to_string(&seat1_update).expect("状态应可序列化");

    let seat1_shop: BTreeSet<String> = seat1_update
        .view
        .self_
        .shop
        .iter()
        .filter_map(|slot| slot.card_id.clone())
        .collect();
    let seat0_only: Vec<String> = seat0
        .self_
        .shop
        .iter()
        .filter_map(|slot| slot.card_id.clone())
        .filter(|card_id| !seat1_shop.contains(card_id))
        .collect();
    assert!(!seat0_only.is_empty(), "夹具要求两个座位的商店不同");

    for card_id in &seat0_only {
        assert!(
            !serialized.contains(card_id),
            "座位 1 的视图不应包含座位 0 独有的商店卡 {card_id}"
        );
    }
    assert!(
        !serialized.contains("\"gold\":0"),
        "座位 1 的视图不应包含座位 0 花光后的金币值"
    );
    assert!(
        serialized.contains("\"gold\":3"),
        "座位 1 应只看到自己的金币"
    );
    assert_eq!(seat0.self_.gold, 0);
}

#[test]
fn seq_increases_per_seat_independently() {
    let (mut task, _clock) = task();
    let slot = first_nonempty_slot(&task, 0);

    // 广播给全部 8 个座位：每个座位各消耗一次自己的序号，互不影响。
    let updates = task.handle(command("p0", "seq-buy", buy(slot)));
    let seqs = envelope_seqs(&mut task, &updates);
    assert_eq!(seqs, vec![1; 8], "每个座位都应各推进到 1");
    for seat in 0..8 {
        assert_eq!(task.channel_seq(seat), 1, "座位 {seat} 序号应为 1");
    }

    // 同一条 (playerId, clientIntentId) 重发只回操作者自己的视图，
    // 不重新广播，因此只有座位 0 的序号继续递增。
    let repeat = task.handle(command("p0", "seq-buy", buy(slot)));
    let seqs = envelope_seqs(&mut task, &repeat);
    assert_eq!(seqs, vec![2]);
    assert_eq!(task.channel_seq(0), 2);
    for seat in 1..8 {
        assert_eq!(task.channel_seq(seat), 1, "座位 {seat} 序号不应变化");
    }
}

#[test]
fn tick_before_deadline_returns_empty() {
    let (mut task, clock) = task();

    clock.advance(RECRUIT_TURN1_MS - 1);
    assert!(task.tick().is_empty(), "未到点不应推进");

    let view = task.player_view(0).expect("视图应可用");
    assert_eq!(view.phase, protocol::view::Phase::Recruit);
    assert_eq!(view.turn.get(), 1);
}

#[test]
fn intent_from_unknown_player_is_rejected() {
    let (mut task, _clock) = task();
    let before =
        serde_json::to_string(&task.state_update(0).expect("状态应可用")).expect("状态应可序列化");

    let updates = task.handle(end_recruit("p99", "ghost-intent"));
    assert_eq!(error_codes(&updates), vec![ErrorCode::NotInRoom]);
    assert_eq!(updates[0].player_id, "p99");

    let after =
        serde_json::to_string(&task.state_update(0).expect("状态应可用")).expect("状态应可序列化");
    assert_eq!(before, after, "未知玩家的意图不得改变状态");
}

// ---------------------------------------------------------------------------
// 十种协议意图的服务层成功路径
//
// bot 只发送一部分意图，这些用例经 `GameTask::handle(RoomCommand::Intent)`
// 覆盖其余分支，断言可观察的视图变化。
// ---------------------------------------------------------------------------

#[test]
fn sell_minion_succeeds_and_refunds_gold() {
    let (mut task, _clock) = task();
    let slot = first_nonempty_slot(&task, 0);
    let bought = task.handle(command("p0", "sell-buy", buy(slot)));
    assert!(error_codes(&bought).is_empty(), "购买应成功");

    let view = task.player_view(0).expect("视图应可用");
    assert_eq!(view.self_.hand.len(), 1, "买入的牌进入手牌");
    assert!(view.self_.board.is_empty(), "买入不入场");
    task.handle(command(
        "p0",
        "sell-play",
        ProtocolIntent::PlayCard {
            hand_index: 0,
            position: None,
            target: None,
        },
    ));
    resolve_target_pending(&mut task, "sell-play");

    let view = task.player_view(0).expect("视图应可用");
    assert_eq!(view.self_.board.len(), 1, "打出的随从应上棋盘");
    let minion = &view.self_.board[0];
    let stats = minion.stats.as_ref().expect("服务端应下发攻防分层构成");
    assert_eq!(stats.attack.current, minion.attack, "攻击当前量与顶层一致");
    assert_eq!(stats.health.current, minion.health, "生命当前量与顶层一致");
    assert_eq!(
        stats.attack.initial as i128
            + stats.attack.permanent as i128
            + stats.attack.turn as i128
            + stats.attack.aura as i128
            - stats.attack.damage as i128,
        stats.attack.current as i128,
        "攻击各层与受击自洽"
    );
    let gold_after_buy = view.self_.gold;
    let minion_id = view.self_.board[0].minion_id.clone();

    let updates = task.handle(command(
        "p0",
        "sell-1",
        ProtocolIntent::SellMinion { minion_id },
    ));
    assert!(error_codes(&updates).is_empty(), "出售应成功");

    let after = task.player_view(0).expect("视图应可用");
    assert!(after.self_.board.is_empty(), "出售后棋盘随从数应下降为 0");
    assert_eq!(
        after.self_.gold,
        gold_after_buy + 1,
        "出售非金色随从应返还 1 金币"
    );
    assert_eq!(updates.len(), 8, "出售也应广播视图给所有座位");
}

#[test]
fn play_card_succeeds() {
    let (mut task, _clock) = task_with(catalog_with_discover_on_play());
    let slot = first_nonempty_slot(&task, 0);
    let bought = task.handle(command("p0", "play-buy", buy(slot)));
    assert!(error_codes(&bought).is_empty(), "购买应成功");

    let bought_view = task.player_view(0).expect("视图应可用");
    assert_eq!(bought_view.self_.hand.len(), 1, "买入的牌进入手牌");
    assert!(
        bought_view.self_.pending_choices.is_empty(),
        "买入不入场，不触发 OnPlay 发现"
    );

    // 打出手牌随从才触发 OnPlay 发现。
    let first_play = task.handle(command(
        "p0",
        "play-first",
        ProtocolIntent::PlayCard {
            hand_index: 0,
            position: None,
            target: None,
        },
    ));
    assert!(error_codes(&first_play).is_empty(), "打出手牌应成功");
    // 并列的目标战吼会把整段 `OnPlay`（含发现）延后到选定目标之后。
    resolve_target_pending(&mut task, "play-first");

    let pending = task.player_view(0).expect("视图应可用");
    assert_eq!(
        pending.self_.pending_choices.len(),
        1,
        "打出应留下一条发现待选"
    );
    let chosen = task.handle(command(
        "p0",
        "play-choose",
        ProtocolIntent::ChooseDiscover { choice: 0 },
    ));
    assert!(error_codes(&chosen).is_empty(), "选择发现应成功");

    let before = task.player_view(0).expect("视图应可用");
    assert_eq!(before.self_.hand.len(), 1, "选择后卡应进入手牌");
    let board_before = before.self_.board.len();
    // 棋盘已有随从时，需要目标的效果必须指定目标。
    let target = before
        .self_
        .board
        .first()
        .map(|minion| protocol::TargetRef {
            zone: protocol::TargetZone::Board,
            id: minion.minion_id.clone(),
        });
    let played_card_id = before.self_.hand[0].card_id.clone();

    let played = task.handle(command(
        "p0",
        "play-1",
        ProtocolIntent::PlayCard {
            hand_index: 0,
            position: None,
            target,
        },
    ));
    assert!(error_codes(&played).is_empty(), "打出手牌应成功");
    let played_events: Vec<&protocol::view::GameEvent> = played
        .iter()
        .filter(|update| update.player_id == "p0")
        .filter_map(|update| match &update.kind {
            UpdateKind::View { events } => Some(events.iter()),
            _ => None,
        })
        .flatten()
        .filter(|event| event.kind == protocol::GameEventKind::MinionPlayed)
        .collect();
    assert_eq!(played_events.len(), 1, "出牌应下发一条置入棋盘事件");
    assert_eq!(
        played_events[0].card_id.as_deref(),
        Some(played_card_id.as_str()),
        "置入事件应携带打出的卡牌 id"
    );
    resolve_target_pending(&mut task, "play-1");

    let after = task.player_view(0).expect("视图应可用");
    assert_eq!(after.self_.hand.len(), 0, "打出手牌后手牌数应下降");
    assert_eq!(
        after.self_.board.len(),
        board_before + 1,
        "打出的随从应进入棋盘"
    );
}

/// 把手牌里的随从依次打上棋盘；买入只入手牌，需要显式 `PlayCard`。
///
/// 棋盘已有随从时，需要目标的战吼必须指定目标；先按无目标发送，
/// 收到 `NoValidTarget` 后带己方第一个随从重发同一意图。
fn play_hand_minions(task: &mut GameTask, tag: &str) {
    let catalog = catalog();
    for round in 0..10 {
        let view = task.player_view(0).expect("视图应可用");
        let Some(card) = view.self_.hand.iter().find(|card| {
            catalog
                .cards
                .get(&card.card_id)
                .is_some_and(|card| card.card_type == CardType::Minion)
        }) else {
            return;
        };
        let hand_index = card.index;
        let updates = task.handle(command(
            "p0",
            &format!("{tag}-play-{round}"),
            ProtocolIntent::PlayCard {
                hand_index,
                position: None,
                target: None,
            },
        ));
        assert!(
            error_codes(&updates).is_empty(),
            "打出手牌随从应成功：{:?}",
            error_codes(&updates)
        );
        // 需要目标的战吼入场后留下目标待选，待选期间该座位不能继续招募。
        while resolve_target_pending(task, &format!("{tag}-{round}")) {}
    }
}

#[test]
fn rearrange_board_succeeds() {
    let (mut task, clock) = task();
    for round in 0..2 {
        let slot = first_nonempty_slot(&task, 0);
        task.handle(command("p0", &format!("rearrange-buy-{round}"), buy(slot)));
        play_hand_minions(&mut task, &format!("rearrange-{round}"));
        advance_turn(&mut task, &clock);
    }

    let before = task.player_view(0).expect("视图应可用");
    assert_eq!(before.self_.board.len(), 2, "两个回合应打上 2 个随从");
    let order: Vec<String> = before
        .self_
        .board
        .iter()
        .map(|minion| minion.minion_id.clone())
        .collect();
    assert_ne!(order[0], order[1], "两个随从实例应不同");

    let updates = task.handle(command(
        "p0",
        "rearrange-1",
        ProtocolIntent::RearrangeBoard {
            from_index: 0,
            to_index: 1,
        },
    ));
    assert!(error_codes(&updates).is_empty(), "调整站位应成功");

    let after = task.player_view(0).expect("视图应可用");
    assert_eq!(
        after.self_.board[0].minion_id, order[1],
        "0 号位应换成原来的 1 号随从"
    );
    assert_eq!(
        after.self_.board[1].minion_id, order[0],
        "1 号位应换成原来的 0 号随从"
    );
}

#[test]
fn freeze_shop_succeeds() {
    let (mut task, _clock) = task();
    let slot = first_nonempty_slot(&task, 0);

    let updates = task.handle(command(
        "p0",
        "freeze-1",
        ProtocolIntent::FreezeShop { slot: Some(slot) },
    ));
    assert!(error_codes(&updates).is_empty(), "冻结应成功");

    let view = task.player_view(0).expect("视图应可用");
    let frozen = view
        .self_
        .shop
        .iter()
        .find(|shop_slot| shop_slot.index == slot)
        .expect("被冻结的槽位应仍在商店里");
    assert!(frozen.frozen, "冻结后该槽位应带冻结标记");
    for other in view.self_.shop.iter().filter(|s| s.index != slot) {
        assert!(!other.frozen, "未指定的槽位不应被冻结");
    }
}

#[test]
fn unfreeze_shop_succeeds() {
    let (mut task, _clock) = task();
    let slot = first_nonempty_slot(&task, 0);

    task.handle(command(
        "p0",
        "freeze-1",
        ProtocolIntent::FreezeShop { slot: Some(slot) },
    ));
    let updates = task.handle(command(
        "p0",
        "unfreeze-1",
        ProtocolIntent::UnfreezeShop { slot: Some(slot) },
    ));
    assert!(error_codes(&updates).is_empty(), "解冻应成功");

    let view = task.player_view(0).expect("视图应可用");
    let unfrozen = view
        .self_
        .shop
        .iter()
        .find(|shop_slot| shop_slot.index == slot)
        .expect("被解冻的槽位应仍在商店里");
    assert!(!unfrozen.frozen, "解冻后该槽位不应带冻结标记");
}

#[test]
fn frozen_cards_survive_next_recruit_and_empty_slots_refill() {
    let (mut task, clock) = task();
    let freeze = task.handle(command(
        "p0",
        "freeze-all",
        ProtocolIntent::FreezeShop { slot: None },
    ));
    assert!(error_codes(&freeze).is_empty(), "整店冻结应成功");

    let before = task.player_view(0).expect("视图应可用");
    let frozen: Vec<(i64, String)> = before
        .self_
        .shop
        .iter()
        .filter(|slot| slot.frozen)
        .filter_map(|slot| {
            slot.instance_id
                .clone()
                .map(|instance_id| (slot.index, instance_id))
        })
        .collect();
    assert_eq!(frozen.len(), 6, "首回合商店应 6 槽且全部冻结");

    let bought_slot = first_nonempty_slot(&task, 0);
    task.handle(command("p0", "buy-frozen-card", buy(bought_slot)));

    advance_turn(&mut task, &clock);

    let after = task.player_view(0).expect("视图应可用");
    assert_eq!(after.self_.shop.len(), 6, "下回合商店应补满 6 槽");
    for (index, instance_id) in &frozen {
        if *index == bought_slot {
            continue;
        }
        let kept = after
            .self_
            .shop
            .iter()
            .find(|slot| slot.index == *index)
            .expect("槽位应存在");
        assert_eq!(
            kept.instance_id.as_deref(),
            Some(instance_id.as_str()),
            "{index} 号冻结卡应原位保留下回合"
        );
        assert!(kept.frozen, "{index} 号保留卡未解冻时应继续带冻结标记");
    }
    assert!(
        !after.self_.affordances.can_unfreeze,
        "新回合解冻权不继承，按钮应回到冻结"
    );
    let rejected = task.handle(command(
        "p0",
        "unfreeze-carried",
        ProtocolIntent::UnfreezeShop { slot: None },
    ));
    assert_eq!(error_codes(&rejected), vec![ErrorCode::InvalidStage]);
    let refilled = after
        .self_
        .shop
        .iter()
        .find(|slot| slot.index == bought_slot)
        .expect("槽位应存在");
    assert!(
        refilled.card_id.is_some(),
        "被买空的 {bought_slot} 号槽位下回合应补上新牌"
    );

    // 新回合重新按「冻结」后重新取得解冻权，解冻后保留卡才随商店重抽。
    task.handle(command(
        "p0",
        "freeze-again",
        ProtocolIntent::FreezeShop { slot: None },
    ));
    let armed = task.player_view(0).expect("视图应可用");
    assert!(
        armed.self_.affordances.can_unfreeze,
        "本回合冻结过后按钮应切到解冻"
    );
    let unfrozen = task.handle(command(
        "p0",
        "unfreeze-now",
        ProtocolIntent::UnfreezeShop { slot: None },
    ));
    assert!(
        error_codes(&unfrozen).is_empty(),
        "同回合重新冻结后解冻应成功"
    );

    advance_turn(&mut task, &clock);
    let third = task.player_view(0).expect("视图应可用");
    for (index, instance_id) in &frozen {
        if *index == bought_slot {
            continue;
        }
        let rerolled = third
            .self_
            .shop
            .iter()
            .find(|slot| slot.index == *index)
            .expect("槽位应存在");
        assert_ne!(
            rerolled.instance_id.as_deref(),
            Some(instance_id.as_str()),
            "{index} 号保留卡解冻后，再下一回合应随商店重抽"
        );
    }
}

#[test]
fn frozen_cards_survive_next_recruit_when_all_end_recruit() {
    let (mut task, _clock) = task();
    let freeze = task.handle(command(
        "p0",
        "freeze-all",
        ProtocolIntent::FreezeShop { slot: None },
    ));
    assert!(error_codes(&freeze).is_empty(), "整店冻结应成功");

    let before = task.player_view(0).expect("视图应可用");
    let frozen: Vec<(i64, String)> = before
        .self_
        .shop
        .iter()
        .filter(|slot| slot.frozen)
        .filter_map(|slot| {
            slot.instance_id
                .clone()
                .map(|instance_id| (slot.index, instance_id))
        })
        .collect();
    assert_eq!(frozen.len(), 6, "首回合商店应 6 槽且全部冻结");

    let bought_slot = first_nonempty_slot(&task, 0);
    task.handle(command("p0", "buy-frozen-card", buy(bought_slot)));

    for seat in 0..8 {
        task.handle(end_recruit(&format!("p{seat}"), &format!("end-{seat}")));
    }
    let updates = play_combat(&mut task);
    assert!(!updates.is_empty(), "全员结束后演示播完应推进到下一回合");

    let after = task.player_view(0).expect("视图应可用");
    assert_eq!(after.self_.shop.len(), 6, "下回合商店应补满 6 槽");
    for (index, instance_id) in &frozen {
        if *index == bought_slot {
            continue;
        }
        let kept = after
            .self_
            .shop
            .iter()
            .find(|slot| slot.index == *index)
            .expect("槽位应存在");
        assert_eq!(
            kept.instance_id.as_deref(),
            Some(instance_id.as_str()),
            "{index} 号冻结卡应原位保留下回合"
        );
        assert!(kept.frozen, "{index} 号保留卡未解冻时应继续带冻结标记");
    }
    assert!(
        !after.self_.affordances.can_unfreeze,
        "新回合解冻权不继承，按钮应回到冻结"
    );
}

#[test]
fn choose_discover_consumes_pending_choice() {
    let (mut task, _clock) = task_with(catalog_with_discover_on_play());
    let slot = first_nonempty_slot(&task, 0);
    task.handle(command("p0", "discover-buy", buy(slot)));
    task.handle(command(
        "p0",
        "discover-play",
        ProtocolIntent::PlayCard {
            hand_index: 0,
            position: None,
            target: None,
        },
    ));
    resolve_target_pending(&mut task, "discover-play");

    let before = task.player_view(0).expect("视图应可用");
    assert_eq!(
        before.self_.pending_choices.len(),
        1,
        "打出应留下一条发现待选"
    );

    let updates = task.handle(command(
        "p0",
        "discover-choose",
        ProtocolIntent::ChooseDiscover { choice: 0 },
    ));
    assert!(error_codes(&updates).is_empty(), "选择发现应成功");

    let after = task.player_view(0).expect("视图应可用");
    assert!(after.self_.pending_choices.is_empty(), "选择后待选应被消费");
    assert_eq!(after.self_.hand.len(), 1, "选择的卡应进入手牌");
}

#[test]
fn upgrade_era_succeeds() {
    let (mut task, clock) = task();
    // 空过前三回合进入第 4 回合，金币曲线给到 5，国富论再叠加 5；升级费用已从 4 降到 1。
    for _ in 0..3 {
        advance_turn(&mut task, &clock);
    }

    let before = task.player_view(0).expect("视图应可用");
    assert_eq!(before.turn.get(), 4, "应进入第 4 回合");
    assert_eq!(before.self_.era.get(), 1, "开局时代应为 1");
    assert_eq!(before.self_.gold, 10, "第 4 回合基础 5 金 + 国富论 5 金");
    assert_eq!(
        before.self_.upgrade_cost,
        Some(1),
        "第 4 回合升级费用应为 1"
    );

    let updates = task.handle(command("p0", "upgrade-era", ProtocolIntent::UpgradeEra));
    assert!(error_codes(&updates).is_empty(), "金币足够时升时代应成功");

    let after = task.player_view(0).expect("视图应可用");
    assert_eq!(after.self_.era.get(), 2, "升级后时代应增加");
    assert_eq!(after.self_.gold, 9, "升级应扣除 1 金币");
}

// ---------------------------------------------------------------------------
// GameOver 终局路径
// ---------------------------------------------------------------------------

/// 空阵容下逐回合超时推进，直到对局结束；返回最后一批更新。
fn reach_game_over(task: &mut GameTask, clock: &FixedClock) -> Vec<SeatUpdate> {
    for _ in 0..30 {
        clock.advance(150_000);
        let updates = task.tick();
        assert!(!updates.is_empty(), "每个回合到点都应进入战斗");
        let updates = play_combat(task);
        assert!(!updates.is_empty(), "演出播完都应结算");
        if task.player_view(0).expect("视图应可用").phase == protocol::view::Phase::GameOver {
            return updates;
        }
    }
    panic!("30 个回合内应结束对局");
}

#[test]
fn game_over_emits_ranking_and_seed() {
    let (mut task, clock) = task();
    let updates = reach_game_over(&mut task, &clock);

    assert_eq!(
        task.player_view(0).expect("视图应可用").phase,
        protocol::view::Phase::GameOver
    );

    // 载荷按座位各一份：用接收者 playerId 索引，验证每份只带本人统计。
    let game_overs: BTreeMap<&str, &protocol::server::GameOver> = updates
        .iter()
        .filter_map(|update| match &update.kind {
            UpdateKind::GameOver(game_over) => Some((update.player_id.as_str(), game_over)),
            _ => None,
        })
        .collect();
    assert_eq!(game_overs.len(), 8, "8 个座位各收到一份 GameOver");

    let expected_seed = format!("{SEED:016x}");
    for game_over in game_overs.values() {
        assert_eq!(game_over.seed, expected_seed);
    }

    // 每份载荷都包含完整排名：名次 1..=8 互不重复，玩家覆盖 8 个座位；
    // 本人统计的 place 必须与本人名次行一致。
    for (player_id, game_over) in &game_overs {
        let places: BTreeSet<u64> = game_over
            .ranking
            .iter()
            .map(|item| item.place.get())
            .collect();
        assert_eq!(places, (1..=8_u64).collect::<BTreeSet<_>>());
        let players: BTreeSet<&str> = game_over
            .ranking
            .iter()
            .map(|item| item.player_id.as_str())
            .collect();
        assert_eq!(players.len(), 8);

        let stats = game_over
            .self_stats
            .as_ref()
            .expect("每份 GameOver 都应带接收者本人的统计");
        let expected_place = game_over
            .ranking
            .iter()
            .position(|item| item.player_id == *player_id)
            .map(|index| index as u64 + 1)
            .expect("名次行应覆盖接收者本人");
        assert_eq!(stats.place.get(), expected_place);
    }
}

#[test]
fn game_over_reports_per_seat_self_stats() {
    let (mut task, clock) = task();
    let updates = reach_game_over(&mut task, &clock);

    let end_turn = i64::try_from(task.player_view(0).expect("视图应可用").turn.get())
        .expect("回合数应能放进 i64");
    assert!(end_turn > 0);

    let game_overs: BTreeMap<&str, &protocol::server::GameOver> = updates
        .iter()
        .filter_map(|update| match &update.kind {
            UpdateKind::GameOver(game_over) => Some((update.player_id.as_str(), game_over)),
            _ => None,
        })
        .collect();
    assert_eq!(game_overs.len(), 8);

    let mut places = BTreeSet::new();
    for seat in 0..8u8 {
        let player_id = format!("p{seat}");
        let game_over = game_overs
            .get(player_id.as_str())
            .expect("每个座位都应收到 GameOver");
        let stats = game_over
            .self_stats
            .as_ref()
            .expect("每份 GameOver 都应带接收者本人的统计");

        assert_eq!(game_over.ranking.len(), 8, "名次行应为 8 行");
        assert!(
            (1..=8).contains(&stats.place.get()),
            "座位 {seat} 的名次应在 1–8"
        );
        assert!(places.insert(stats.place.get()), "名次不得跨座位重复");
        assert!(stats.survived_turns <= end_turn, "存活回合不得超过结束回合");
        assert!(stats.survived_turns >= 0);
        assert!(stats.board.len() <= 7, "最终阵容最多 7 项");

        let row = game_over
            .ranking
            .iter()
            .find(|item| item.player_id == player_id)
            .expect("名次行应覆盖本人");
        assert_eq!(row.place.get(), stats.place.get(), "本人名次与名次行一致");
        assert_eq!(
            row.survived_turns,
            Some(stats.survived_turns),
            "名次行存活回合应与本人统计一致"
        );
        assert_eq!(
            row.damage_dealt,
            Some(stats.damage_dealt),
            "名次行造成伤害应与本人统计一致"
        );

        // 终局字段直接来自 `PlayerState` 与棋盘，必须与本人视图一致。
        let view = task.player_view(seat).expect("视图应可用");
        assert_eq!(
            stats.final_hp,
            u64::try_from(view.self_.hp.max(0)).expect("生命应为非负"),
            "最终生命应与终局状态一致"
        );
        assert_eq!(stats.final_era.get(), view.self_.era.get());
        assert_eq!(stats.remaining_gold, view.self_.gold);
        assert_eq!(stats.board.len(), view.self_.board.len());
        for (stat_item, board_item) in stats.board.iter().zip(&view.self_.board) {
            assert_eq!(stat_item.card_id, board_item.card_id);
            assert_eq!(stat_item.golden, board_item.golden);
            assert_eq!(stat_item.attack, board_item.attack);
            assert_eq!(stat_item.health, board_item.health);
        }
    }
    assert_eq!(places, (1..=8_u64).collect::<BTreeSet<_>>());
}

/// 取某座位收到的 `GameOver.selfStats`。
fn game_over_self_stats(updates: &[SeatUpdate], player_id: &str) -> protocol::server::SelfStats {
    updates
        .iter()
        .find_map(|update| match &update.kind {
            UpdateKind::GameOver(game_over) if update.player_id == player_id => {
                game_over.self_stats.clone()
            }
            _ => None,
        })
        .expect("该座位应收到带 selfStats 的 GameOver")
}

#[test]
fn hero_power_uses_accumulate_across_turns() {
    let (mut task, clock) = task();
    // 选一个无需指定目标、且本回合金币足够的英雄主动技能座位；英雄表里
    // darwin / edison / knuth 满足条件，按运行时视图判断而非硬编码座位。
    let (seat, skill_id) = (0..8u8)
        .find_map(|seat| {
            let view = task.player_view(seat)?;
            view.self_
                .hero_powers
                .iter()
                .find(|power| !power.requires_target)
                .map(|power| (seat, power.skill_id.clone()))
        })
        .expect("应存在无需目标的英雄主动技能");

    let updates = task.handle(command(
        &format!("p{seat}"),
        "hero-power-once",
        ProtocolIntent::UseHeroPower {
            skill_id,
            target: None,
        },
    ));
    assert!(error_codes(&updates).is_empty(), "英雄技能应能成功使用");

    // 跨两次 `start_turn`（引擎会清空 `hero_uses`），累计值不得丢失。
    advance_turn(&mut task, &clock);
    advance_turn(&mut task, &clock);

    let updates = reach_game_over(&mut task, &clock);
    let stats = game_over_self_stats(&updates, &format!("p{seat}"));
    assert!(
        stats.hero_power_uses >= 1,
        "英雄技能次数应跨回合累计，实际为 {}",
        stats.hero_power_uses
    );
}

#[test]
fn rerolls_exclude_automatic_turn_refresh() {
    let (mut task, clock) = task();
    let updates = reach_game_over(&mut task, &clock);

    let stats = game_over_self_stats(&updates, "p0");
    assert_eq!(stats.rerolls, 0, "回合开始的自动刷新不应计入 rerolls");
}

#[test]
fn rerolls_count_player_refresh() {
    let (mut task, clock) = task();
    let updates = task.handle(command("p0", "reroll-once", ProtocolIntent::RerollShop));
    assert!(error_codes(&updates).is_empty(), "主动刷新应成功");

    let updates = reach_game_over(&mut task, &clock);
    let stats = game_over_self_stats(&updates, "p0");
    assert_eq!(stats.rerolls, 1, "一次主动刷新应恰好计 1 次");
}

#[test]
fn intent_after_game_over_is_rejected() {
    let (mut task, clock) = task();
    reach_game_over(&mut task, &clock);

    let updates = task.handle(end_recruit("p0", "late-intent"));
    assert_eq!(error_codes(&updates), vec![ErrorCode::InvalidStage]);
    assert_eq!(
        task.player_view(0).expect("视图应可用").phase,
        protocol::view::Phase::GameOver,
        "拒绝的意图不得改变阶段"
    );
}

#[test]
fn tick_after_game_over_returns_empty() {
    let (mut task, clock) = task();
    reach_game_over(&mut task, &clock);

    clock.advance(150_000);
    assert!(task.tick().is_empty(), "结束后不再推进");
}

// ---------------------------------------------------------------------------
// 战斗动作侧别与镜像标记
// ---------------------------------------------------------------------------

fn fixture_minion(instance_id: u64) -> rule_engine::state::MinionInstance {
    let mut minion =
        rule_engine::state::MinionInstance::new(&catalog(), instance_id, "termite", false);
    minion.attacks_left = 1;
    minion
}

/// 双方各两个随从的真实战斗报告；含双方各一次主动攻击。
fn real_report(seat: Seat) -> rule_engine::settle::SeatCombatReport {
    use rule_engine::combat::CombatAction;
    rule_engine::settle::SeatCombatReport {
        seat,
        opponent_seat: Some(seat + 1),
        mirror: false,
        own_board: vec![fixture_minion(101), fixture_minion(102)],
        opponent_board: vec![fixture_minion(201), fixture_minion(202)],
        actions: vec![
            // 己方 0 号攻击对手 0 号。
            CombatAction::Attack {
                attacker: 101,
                target: 201,
                damage: 2,
                blocked: false,
            },
            // 对手 1 号主动攻击己方 1 号。
            CombatAction::Attack {
                attacker: 202,
                target: 102,
                damage: 1,
                blocked: false,
            },
            CombatAction::Death { minion: 201 },
            CombatAction::ContagionApplied { target: 102 },
        ],
        states: vec![
            vec![
                rule_engine::combat::MinionSnapshot {
                    instance_id: 101,
                    attack: 2,
                    health: 2,
                    alive: true,
                },
                rule_engine::combat::MinionSnapshot {
                    instance_id: 201,
                    attack: 1,
                    health: 0,
                    alive: false,
                },
            ],
            vec![
                rule_engine::combat::MinionSnapshot {
                    instance_id: 202,
                    attack: 1,
                    health: 1,
                    alive: true,
                },
                rule_engine::combat::MinionSnapshot {
                    instance_id: 102,
                    attack: 1,
                    health: 1,
                    alive: true,
                },
            ],
            vec![rule_engine::combat::MinionSnapshot {
                instance_id: 201,
                attack: 1,
                health: 0,
                alive: false,
            }],
            vec![rule_engine::combat::MinionSnapshot {
                instance_id: 102,
                attack: 1,
                health: 1,
                alive: true,
            }],
        ],
        damage: 3,
        winner: Some(seat),
    }
}

#[test]
fn combat_action_indices_carry_side() {
    use protocol::CombatResultActionsItemSourceSide as SourceSide;
    use protocol::CombatResultActionsItemTargetSide as TargetSide;

    let (task, _clock) = task();
    let mut reports = BTreeMap::new();
    reports.insert(2, real_report(2));

    let updates = task.combat_updates(&reports);
    assert_eq!(updates.len(), 1);
    let UpdateKind::CombatResult(result) = &updates[0].kind else {
        panic!("应生成 CombatResult");
    };

    let mut saw_own_source = false;
    let mut saw_opponent_source = false;
    for action in &result.actions {
        if let Some(index) = action.source_index {
            let side = action
                .source_side
                .expect("有 sourceIndex 就必须有 sourceSide");
            let board = match side {
                SourceSide::Own => &result.own_board,
                SourceSide::Opponent => &result.opponent_board,
            };
            assert!(
                (index as usize) < board.len(),
                "sourceIndex 必须能按侧别在对应棋盘取到随从"
            );
            match side {
                SourceSide::Own => saw_own_source = true,
                SourceSide::Opponent => saw_opponent_source = true,
            }
        }
        if let Some(index) = action.target_index {
            let side = action
                .target_side
                .expect("有 targetIndex 就必须有 targetSide");
            let board = match side {
                TargetSide::Own => &result.own_board,
                TargetSide::Opponent => &result.opponent_board,
            };
            assert!(
                (index as usize) < board.len(),
                "targetIndex 必须能按侧别在对应棋盘取到随从"
            );
        }
    }
    assert!(saw_own_source, "应至少有一条己方来源的动作");
    assert!(saw_opponent_source, "对手主动攻击的来源必须标为对手棋盘");

    // 具体侧别与下标：己方 0 号 -> 对手 0 号；对手 1 号 -> 己方 1 号。
    assert_eq!(result.actions[0].source_side, Some(SourceSide::Own));
    assert_eq!(result.actions[0].source_index, Some(0));
    assert_eq!(result.actions[0].target_side, Some(TargetSide::Opponent));
    assert_eq!(result.actions[0].target_index, Some(0));
    assert_eq!(result.actions[1].source_side, Some(SourceSide::Opponent));
    assert_eq!(result.actions[1].source_index, Some(1));
    assert_eq!(result.actions[1].target_side, Some(TargetSide::Own));
    assert_eq!(result.actions[1].target_index, Some(1));

    // 战斗回放的双方棋盘同样携带分层构成，当前量与顶层一致。
    for minion in result.own_board.iter().chain(result.opponent_board.iter()) {
        let stats = minion.stats.as_ref().expect("战斗回放也应下发攻防分层构成");
        assert_eq!(stats.attack.current, minion.attack);
        assert_eq!(stats.health.current, minion.health);
        assert_eq!(
            stats.attack.initial as i128
                + stats.attack.permanent as i128
                + stats.attack.turn as i128
                + stats.attack.aura as i128
                - stats.attack.damage as i128,
            stats.attack.current as i128
        );
        assert_eq!(
            stats.health.initial as i128
                + stats.health.permanent as i128
                + stats.health.turn as i128
                + stats.health.aura as i128
                - stats.health.damage as i128,
            stats.health.current as i128
        );
    }
}

#[test]
fn mirror_combat_result_is_marked() {
    use rule_engine::combat::CombatAction;

    let (task, _clock) = task();
    let mirror = rule_engine::settle::SeatCombatReport {
        seat: 1,
        opponent_seat: None,
        mirror: true,
        own_board: vec![fixture_minion(101)],
        opponent_board: vec![fixture_minion(101)],
        actions: vec![CombatAction::Attack {
            attacker: 101,
            target: 101,
            damage: 1,
            blocked: false,
        }],
        states: vec![vec![rule_engine::combat::MinionSnapshot {
            instance_id: 101,
            attack: 1,
            health: 1,
            alive: true,
        }]],
        damage: 0,
        winner: Some(1),
    };
    let mut reports = BTreeMap::new();
    reports.insert(1, mirror);

    let updates = task.combat_updates(&reports);
    assert_eq!(updates.len(), 1, "镜像战只产生 1 条 CombatResult");
    assert_eq!(updates[0].player_id, "p1");
    let UpdateKind::CombatResult(result) = &updates[0].kind else {
        panic!("应生成 CombatResult");
    };
    assert_eq!(result.mirror, Some(true));
}

#[test]
fn real_combat_result_is_not_marked() {
    let (task, _clock) = task();
    let mut reports = BTreeMap::new();
    reports.insert(2, real_report(2));

    let updates = task.combat_updates(&reports);
    assert_eq!(updates.len(), 1);
    let UpdateKind::CombatResult(result) = &updates[0].kind else {
        panic!("应生成 CombatResult");
    };
    assert_eq!(result.mirror, Some(false));
}

// ---------------------------------------------------------------------------
// 最近五回合战报与实时名次
// ---------------------------------------------------------------------------

/// 用指定种子与生命上限开局；战报用例需要可复现的淘汰节奏。
fn task_with_seed_and_hp(seed: u64, initial_hp: i32) -> (GameTask, FixedClock) {
    let mut catalog = catalog();
    catalog.config.initial_hp = initial_hp;
    let clock = FixedClock::new(1_000_000);
    let clock_arc: Arc<dyn Clock> = Arc::new(clock.clone());
    let task = GameTask::new(
        catalog,
        seed,
        playstyles(),
        heroes(),
        players(),
        clock_arc,
        Arc::new(room_service::AchievementCatalog::embedded()),
    )
    .expect("开局应当成功");
    (task, clock)
}

/// 消费该座位的目标待选（若有）；返回是否消费过。
fn resolve_target_pending_for(task: &mut GameTask, seat: Seat, tag: &str) -> bool {
    let player = format!("p{seat}");
    let view = task.player_view(seat).expect("视图应可用");
    let is_target = matches!(
        view.self_.pending_choices.first(),
        Some(protocol::view::PendingChoice::Target { .. })
    );
    if !is_target {
        return false;
    }
    let target = match view.self_.pending_choices.first() {
        Some(protocol::view::PendingChoice::Target { candidates, .. }) => {
            candidates.first().cloned()
        }
        _ => None,
    };
    let Some(target) = target else {
        return false;
    };
    let updates = task.handle(command(
        &player,
        &format!("{tag}-choose-target-{seat}"),
        ProtocolIntent::ChooseTarget { target },
    ));
    assert!(
        error_codes(&updates).is_empty(),
        "座位 {seat} 选定战吼目标应成功：{:?}",
        error_codes(&updates)
    );
    true
}

/// 让指定座位买入并打出一个 1 级随从，保证幽灵战有可用的幽灵阵容。
fn play_one_minion(task: &mut GameTask, seat: Seat, tag: &str) {
    let player = format!("p{seat}");
    let catalog = catalog();
    let view = task.player_view(seat).expect("视图应可用");
    let slot = view
        .self_
        .shop
        .iter()
        .find(|slot| {
            slot.card_id.as_ref().is_some_and(|card_id| {
                catalog.cards.get(card_id).is_some_and(|card| {
                    card.card_type == CardType::Minion
                        && u64::from(card.cost.unwrap_or(0)) <= view.self_.gold
                })
            })
        })
        .map(|slot| slot.index)
        .unwrap_or_else(|| panic!("座位 {seat} 的商店应至少有一个可买的随从"));
    let updates = task.handle(command(&player, &format!("{tag}-buy-{seat}"), buy(slot)));
    assert!(
        error_codes(&updates).is_empty(),
        "座位 {seat} 购买随从应成功：{:?}",
        error_codes(&updates)
    );
    let updates = task.handle(command(
        &player,
        &format!("{tag}-play-{seat}"),
        ProtocolIntent::PlayCard {
            hand_index: 0,
            position: None,
            target: None,
        },
    ));
    assert!(
        error_codes(&updates).is_empty(),
        "座位 {seat} 打出随从应成功：{:?}",
        error_codes(&updates)
    );
    while resolve_target_pending_for(task, seat, tag) {}
}

#[test]
fn combat_log_records_one_entry_per_fight() {
    let (mut task, clock) = task();
    advance_turn(&mut task, &clock);

    let view = task.player_view(0).expect("视图应可用");
    assert_eq!(view.turn.get(), 2, "推进一回合后应进入第 2 回合");
    assert_eq!(view.combat_log.len(), 4, "8 人应产生 4 场真实战");
    assert!(
        view.combat_log.iter().all(|entry| entry.turn.get() == 1),
        "首回合战报的 turn 应为 1"
    );
    assert!(
        view.combat_log.iter().all(|entry| !entry.mirror),
        "真实战不应标记 mirror"
    );
    assert!(
        view.combat_log.iter().all(|entry| entry.ghost_id.is_none()),
        "真实战不携带幽灵归属者"
    );

    let mut pairs = BTreeSet::new();
    let mut participants = BTreeSet::new();
    for entry in &view.combat_log {
        assert_eq!(entry.participant_ids.len(), 2, "真实战应有两位参战者");
        let participant_seats: Vec<u8> = entry
            .participant_ids
            .iter()
            .map(|player_id| player_id[1..].parse().expect("测试玩家 id 形如 pN"))
            .collect();
        assert!(
            participant_seats[0] < participant_seats[1],
            "participantIds 必须按座位号升序"
        );
        assert!(
            pairs.insert(entry.participant_ids.clone()),
            "同一场战斗只能记一条"
        );
        participants.extend(entry.participant_ids.iter().cloned());

        // 两位参战者收到的战报必须是同一条。
        for player_id in &entry.participant_ids {
            let seat: Seat = player_id[1..].parse().expect("测试玩家 id 形如 pN");
            let seat_view = task.player_view(seat).expect("视图应可用");
            let matched = seat_view
                .combat_log
                .iter()
                .find(|candidate| {
                    candidate.turn == entry.turn
                        && candidate.participant_ids == entry.participant_ids
                })
                .expect("参战座位应收到同一条战报");
            assert_eq!(matched.damage, entry.damage);
            assert_eq!(matched.mirror, entry.mirror);
            assert_eq!(matched.winner_id, entry.winner_id);
            assert_eq!(matched.loser_id, entry.loser_id);
            assert_eq!(matched.ghost_id, entry.ghost_id);
        }
    }
    assert_eq!(participants.len(), 8, "4 场战斗应覆盖全部 8 名玩家");
}

#[test]
fn combat_log_ghost_entry_has_single_participant() {
    // 全部座位各打一个随从后逐回合推进；生命上限压低到 2，让出局与幽灵战
    // 在少数回合内出现。种子决定配对，扫描保证可复现。
    //
    // 单个种子不保证同时出现「幽灵战失利」与「幽灵战获胜」，因此扫描
    // 0..=256；反击规则调整后战斗结果变化，扩大范围以重新覆盖两种幽灵战结果。
    let mut ghost_loss = None;
    let mut ghost_win = None;
    for seed in 0..=256u64 {
        let (mut task, clock) = task_with_seed_and_hp(seed, 2);
        for seat in 0..8 {
            play_one_minion(&mut task, seat, &format!("ghost-{seed}"));
        }
        for _ in 0..12 {
            advance_turn(&mut task, &clock);
            let view = task.player_view(0).expect("视图应可用");
            for entry in &view.combat_log {
                if !entry.mirror {
                    continue;
                }
                if ghost_loss.is_none() && entry.loser_id.is_some() && entry.damage > 0 {
                    ghost_loss = Some(entry.clone());
                }
                if ghost_win.is_none() && entry.winner_id.is_some() {
                    ghost_win = Some(entry.clone());
                }
            }
            if ghost_loss.is_some() && ghost_win.is_some() {
                break;
            }
            if view.phase == protocol::view::Phase::GameOver {
                break;
            }
        }
        if ghost_loss.is_some() && ghost_win.is_some() {
            break;
        }
    }

    let loss = ghost_loss.expect("需要调整夹具参数：种子 0..=256 内应出现一场幽灵战失利");
    assert!(loss.mirror, "幽灵战必须标记 mirror");
    assert_eq!(loss.participant_ids.len(), 1, "幽灵战只有对战方一个玩家 id");
    assert_eq!(
        loss.loser_id.as_deref(),
        Some(loss.participant_ids[0].as_str()),
        "幽灵战失利时 loserId 为对战方"
    );
    assert_eq!(loss.winner_id, None, "幽灵没有玩家 id，获胜时为 null");
    assert!(loss.ghost_id.is_some(), "幽灵战失利应携带幽灵归属者");
    assert_ne!(
        loss.ghost_id.as_deref(),
        Some(loss.participant_ids[0].as_str()),
        "幽灵归属者不能是对战方自己"
    );
    assert!(loss.damage > 0, "幽灵战失利必须造成伤害");
    assert!(loss.turn.get() <= 20, "战报回合号不超过对局回合上限");

    let win = ghost_win.expect("需要调整夹具参数：种子 0..=256 内应出现一场幽灵战获胜");
    assert!(win.mirror, "幽灵战必须标记 mirror");
    assert_eq!(win.participant_ids.len(), 1, "幽灵战只有对战方一个玩家 id");
    assert_eq!(
        win.winner_id.as_deref(),
        Some(win.participant_ids[0].as_str()),
        "幽灵战获胜时 winnerId 为对战方"
    );
    assert_eq!(
        win.loser_id, None,
        "幽灵不掉血，玩家赢下幽灵战时 loserId 必须为 null"
    );
    assert_eq!(win.damage, 0, "幽灵不受伤，玩家获胜不产生伤害");
    assert!(win.ghost_id.is_some(), "幽灵战获胜应携带幽灵归属者");
    assert_ne!(
        win.ghost_id.as_deref(),
        Some(win.participant_ids[0].as_str()),
        "幽灵归属者不能是对战方自己"
    );
    assert!(win.turn.get() <= 20, "战报回合号不超过对局回合上限");
}

#[test]
fn combat_log_keeps_only_last_five_turns() {
    let (mut task, clock) = task();
    for _ in 0..6 {
        advance_turn(&mut task, &clock);
    }

    let view = task.player_view(0).expect("视图应可用");
    assert_eq!(view.turn.get(), 7, "推进 6 回合后应进入第 7 回合");
    let turns: BTreeSet<u64> = view
        .combat_log
        .iter()
        .map(|entry| entry.turn.get())
        .collect();
    assert_eq!(
        turns,
        (2..=6).collect::<BTreeSet<_>>(),
        "只保留最近 5 个回合（第 1 回合应被丢弃）"
    );
    assert_eq!(view.combat_log.len(), 20, "每回合 4 场、共 5 个回合");
}

#[test]
fn snapshot_carries_combat_log_and_rank() {
    let (mut task, clock) = task();
    advance_turn(&mut task, &clock);

    let updates = task.handle(RoomCommand::RequestSnapshot {
        player_id: "p0".to_string(),
    });
    assert_eq!(updates.len(), 1, "快照请求应回一条更新");
    assert!(
        matches!(updates[0].kind, UpdateKind::Snapshot),
        "快照请求应走 Snapshot 路径"
    );
    let envelope = task.envelope_for(&updates[0]).expect("快照应能编码成信封");

    let view = envelope
        .payload
        .get("view")
        .expect("Snapshot 载荷应包含 view");
    let combat_log = view
        .get("combatLog")
        .and_then(serde_json::Value::as_array)
        .expect("快照应携带 combatLog 数组");
    assert_eq!(combat_log.len(), 4, "快照应带出已记录的 4 场战报");

    let players = view
        .get("players")
        .and_then(serde_json::Value::as_array)
        .expect("快照应携带 players 数组");
    assert_eq!(players.len(), 8);
    for player in players {
        let rank = player
            .get("rank")
            .and_then(serde_json::Value::as_u64)
            .expect("存活玩家的 rank 应为非空正整数");
        assert!((1..=8).contains(&rank), "rank 应在 1..=8 之间");
    }
}

#[test]
fn player_view_carries_hp_cap() {
    // 用非默认上限，确保下发值来自配置而不是写死的 40。
    let (task, _clock) = task_with_seed_and_hp(SEED, 37);
    let view = task.player_view(0).expect("视图应可用");
    assert_eq!(view.hp_cap.get(), 37, "hpCap 必须取自 config.initial_hp");
}

/// 测试夹具用 DSL 构造结构化效果；加载链路本身不再解析 DSL。
fn effects_of(raw: &str) -> Vec<rule_engine::effects::Effect> {
    rule_engine::effects::parse_effects(raw).expect("测试效果应可解析")
}

// ---------------------------------------------------------------------------
// 对局内弃权
// ---------------------------------------------------------------------------

fn forfeit(player: &str) -> RoomCommand {
    RoomCommand::Forfeit {
        player_id: player.to_string(),
    }
}

fn rank_of(view: &protocol::view::PlayerView, seat: i64) -> Option<u64> {
    view.players
        .iter()
        .find(|player| player.seat == seat)
        .and_then(|player| player.rank)
        .map(std::num::NonZeroU64::get)
}

/// 本次更新中收到视图的座位。
fn view_seats(updates: &[SeatUpdate]) -> BTreeSet<String> {
    updates
        .iter()
        .filter_map(|update| match update.kind {
            UpdateKind::View { .. } => Some(update.player_id.clone()),
            _ => None,
        })
        .collect()
}

/// 本次更新中收到的 `GameOver`，按接收者索引。
fn game_overs(updates: &[SeatUpdate]) -> BTreeMap<String, &protocol::server::GameOver> {
    updates
        .iter()
        .filter_map(|update| match &update.kind {
            UpdateKind::GameOver(game_over) => Some((update.player_id.clone(), game_over)),
            _ => None,
        })
        .collect()
}

#[test]
fn forfeit_during_recruit_marks_seat_and_updates_others() {
    let (mut task, _clock) = task();

    let updates = task.handle(forfeit("p0"));

    assert!(!updates.is_empty(), "弃权应产生更新");
    assert!(
        updates.iter().all(|update| update.player_id != "p0"),
        "弃权座位不应再收到任何更新"
    );
    assert_eq!(
        view_seats(&updates),
        (1..8).map(|seat| format!("p{seat}")).collect(),
        "其余 7 个座位都应收到视图"
    );
    assert!(
        game_overs(&updates).is_empty(),
        "仍有 7 名存活者，不应结束对局"
    );

    let view = task.player_view(0).expect("视图应可用");
    assert_eq!(rank_of(&view, 0), Some(8), "首个弃权者应为第 8 名");
    assert_eq!(view.self_.hp, 0, "弃权座位生命归零");
}

#[test]
fn second_forfeit_takes_seventh_place() {
    let (mut task, _clock) = task();
    task.handle(forfeit("p0"));

    let updates = task.handle(forfeit("p1"));
    assert!(
        updates.iter().all(|update| update.player_id != "p1"),
        "弃权座位不应再收到任何更新"
    );

    let view = task.player_view(1).expect("视图应可用");
    assert_eq!(rank_of(&view, 1), Some(7), "第二个弃权者应为第 7 名");
}

#[test]
fn forfeit_leaving_one_survivor_ends_the_game() {
    let (mut task, _clock) = task();
    for seat in 0..6 {
        task.handle(forfeit(&format!("p{seat}")));
    }

    // 只剩 p6、p7 存活；p6 弃权后 p7 成为唯一幸存者。
    let updates = task.handle(forfeit("p6"));

    assert_eq!(
        task.player_view(7).expect("视图应可用").phase,
        protocol::view::Phase::GameOver,
        "只剩一人时对局结束"
    );
    let game_overs = game_overs(&updates);
    assert_eq!(game_overs.len(), 1, "只有未弃权的幸存者收到 GameOver");
    let (player_id, payload) = game_overs.iter().next().expect("应有 GameOver");
    assert_eq!(player_id.as_str(), "p7");
    assert_eq!(payload.ranking[0].player_id, "p7", "排名首行为幸存者");
    assert_eq!(payload.ranking.len(), 8, "完整排名包含已弃权者");

    let view_index = updates
        .iter()
        .position(|update| {
            update.player_id == "p7" && matches!(update.kind, UpdateKind::View { .. })
        })
        .expect("幸存者应收到视图");
    let game_over_index = updates
        .iter()
        .position(|update| {
            update.player_id == "p7" && matches!(update.kind, UpdateKind::GameOver(_))
        })
        .expect("幸存者应收到 GameOver");
    assert!(view_index < game_over_index, "先视图后结果");
}

#[test]
fn forfeit_during_combat_does_not_block_settlement() {
    let (mut task, _clock) = task();
    for seat in 0..8 {
        task.handle(end_recruit(
            &format!("p{seat}"),
            &format!("forfeit-end-{seat}"),
        ));
    }
    assert_eq!(
        task.player_view(1).expect("视图应可用").phase,
        protocol::view::Phase::Combat
    );

    let updates = task.handle(forfeit("p0"));
    assert!(
        updates.iter().all(|update| update.player_id != "p0"),
        "弃权座位不应再收到任何更新"
    );
    assert_eq!(
        task.player_view(1).expect("视图应可用").phase,
        protocol::view::Phase::Combat,
        "其余座位尚未播完，继续等待"
    );

    let mut final_updates = Vec::new();
    for seat in 1..8u8 {
        final_updates = task.handle(RoomCommand::CombatPlayed {
            player_id: format!("p{seat}"),
        });
    }
    assert!(!final_updates.is_empty(), "其余座位播完应立即结算");
    assert!(
        final_updates.iter().all(|update| update.player_id != "p0"),
        "结算更新也不应投递给弃权座位"
    );

    let view = task.player_view(1).expect("视图应可用");
    assert_eq!(view.phase, protocol::view::Phase::Recruit);
    assert_eq!(view.turn.get(), 2, "结算后进入下一回合招募");
    assert_eq!(rank_of(&view, 0), Some(8), "弃权者保持末位");
}

#[test]
fn forfeit_from_eliminated_or_unknown_seat_returns_empty() {
    let (mut task, _clock) = task();
    assert!(!task.handle(forfeit("p0")).is_empty(), "首次弃权应成功");

    assert!(
        task.handle(forfeit("p0")).is_empty(),
        "已淘汰座位弃权应返回空更新"
    );
    assert!(
        task.handle(forfeit("p99")).is_empty(),
        "未知玩家弃权应返回空更新"
    );
}

// ---------------------------------------------------------------------------
// 随从主动技能
// ---------------------------------------------------------------------------

/// 测试用随从主动/被动技能 id。
const MINION_ACTIVE_SKILL: &str = "test-minion-active";
const MINION_PASSIVE_SKILL: &str = "test-minion-passive";
const MINION_TARGET_SKILL: &str = "test-minion-target";

/// 给全部 1 级商店随从换上「主动 + 被动」两个测试技能，并抬高首回合金币，
/// 让买入（固定 3 金）后仍有金币发动技能；效果均不需要目标。
fn catalog_with_minion_skills() -> Catalog {
    let mut catalog = catalog();
    catalog.config.gold_curve[0] = 8;
    let active = catalog.insert_skill(Skill {
        id: MINION_ACTIVE_SKILL.to_string(),
        keyword: None,
        effects: effects_of("OnActivate|RefreshShop|self|free=true"),
        cost: Some(1),
        uses_per_turn: Some(1),
        absorb: None,
        kind: None,
    });
    let passive = catalog.insert_skill(Skill {
        id: MINION_PASSIVE_SKILL.to_string(),
        keyword: None,
        effects: effects_of("OnPlay|RefreshShop|self|free=true"),
        cost: None,
        uses_per_turn: None,
        absorb: None,
        kind: None,
    });
    for card in catalog.cards.values_mut() {
        if card.card_type == CardType::Minion
            && card.level == 1
            && card.in_shop_pool
            && card.enabled
        {
            card.skills = vec![active, passive];
        }
    }
    catalog
}

/// 在 [`catalog_with_minion_skills`] 基础上再给 1 级随从加一个需要目标的主动技能。
fn catalog_with_targeting_minion_skill() -> Catalog {
    let mut catalog = catalog_with_minion_skills();
    let targeting = catalog.insert_skill(Skill {
        id: MINION_TARGET_SKILL.to_string(),
        keyword: None,
        effects: effects_of("OnActivate|Growth|target|times=1"),
        cost: Some(1),
        uses_per_turn: Some(1),
        absorb: None,
        kind: None,
    });
    for card in catalog.cards.values_mut() {
        if card.card_type == CardType::Minion
            && card.level == 1
            && card.in_shop_pool
            && card.enabled
        {
            card.skills.push(targeting);
        }
    }
    catalog
}

/// 让指定座位买入并打出一张 1 级随从，返回该随从的实例 id。
fn play_first_minion(task: &mut GameTask, seat: Seat, tag: &str) -> String {
    let player = format!("p{seat}");
    let slot = first_nonempty_slot(task, seat);
    let bought = task.handle(command(&player, &format!("{tag}-buy"), buy(slot)));
    assert!(
        error_codes(&bought).is_empty(),
        "座位 {seat} 购买应成功：{:?}",
        error_codes(&bought)
    );
    let view = task.player_view(seat).expect("视图应可用");
    let minion_catalog = catalog();
    let hand_index = view
        .self_
        .hand
        .iter()
        .find(|card| {
            minion_catalog
                .cards
                .get(&card.card_id)
                .is_some_and(|card| card.card_type == CardType::Minion)
        })
        .map(|card| card.index)
        .expect("手牌中应有刚买入的随从");
    let played = task.handle(command(
        &player,
        &format!("{tag}-play"),
        ProtocolIntent::PlayCard {
            hand_index,
            position: None,
            target: None,
        },
    ));
    assert!(
        error_codes(&played).is_empty(),
        "座位 {seat} 打出随从应成功：{:?}",
        error_codes(&played)
    );
    let view = task.player_view(seat).expect("视图应可用");
    view.self_
        .board
        .first()
        .expect("随从应上棋盘")
        .minion_id
        .clone()
}

#[test]
fn player_view_exposes_minion_abilities_on_own_board() {
    let (mut task, _clock) = task_with(catalog_with_minion_skills());
    let minion_id = play_first_minion(&mut task, 0, "ability-view");

    let view = task.player_view(0).expect("视图应可用");
    let minion = view
        .self_
        .board
        .iter()
        .find(|minion| minion.minion_id == minion_id)
        .expect("本人棋盘应包含刚打出的随从");
    assert_eq!(minion.abilities.len(), 1, "只下发主动技能，被动不出现");
    let ability = &minion.abilities[0];
    assert_eq!(ability.skill_id, MINION_ACTIVE_SKILL);
    assert_eq!(ability.cost, 1, "费用与引擎一致");
    assert_eq!(ability.uses_left, 1, "剩余次数与引擎一致");
    assert!(!ability.requires_target, "无需目标的技能");
    assert!(ability.target_candidates.is_empty(), "无目标候选");
    assert!(ability.can_use, "首回合金币足够，应可发动");
    assert_eq!(ability.disabled_reason, None);

    // 战斗回放走另一个映射入口：不暴露任何随从技能。
    let replay_catalog = catalog_with_minion_skills();
    let replay_minion =
        rule_engine::state::MinionInstance::new(&replay_catalog, 1, &minion.card_id, false);
    let replay = room_service::view::board_minion_from(&replay_catalog, 0, &replay_minion, false);
    assert!(replay.abilities.is_empty(), "战斗回放不暴露随从技能");
}

#[test]
fn use_minion_ability_spends_gold_and_consumes_use() {
    let (mut task, _clock) = task_with(catalog_with_minion_skills());
    let minion_id = play_first_minion(&mut task, 0, "ability-use");
    let gold_before = task.player_view(0).expect("视图应可用").self_.gold;

    let updates = task.handle(command(
        "p0",
        "ability-use-1",
        ProtocolIntent::UseMinionAbility {
            minion_id: minion_id.clone(),
            skill_id: MINION_ACTIVE_SKILL.to_string(),
            target: None,
        },
    ));
    assert!(
        error_codes(&updates).is_empty(),
        "随从主动技能应能成功发动：{:?}",
        error_codes(&updates)
    );

    let view = task.player_view(0).expect("视图应可用");
    assert_eq!(view.self_.gold, gold_before - 1, "发动技能应按 cost 扣金币");
    let ability = &view
        .self_
        .board
        .iter()
        .find(|minion| minion.minion_id == minion_id)
        .expect("棋盘随从仍在")
        .abilities[0];
    assert_eq!(ability.uses_left, 0, "本回合次数应递减");
    assert!(!ability.can_use, "次数用尽后不可再发动");
}

#[test]
fn use_minion_ability_rejects_foreign_minion_and_passive_skill() {
    let (mut task, _clock) = task_with(catalog_with_minion_skills());
    let own_minion = play_first_minion(&mut task, 0, "ability-own");
    let other_minion = play_first_minion(&mut task, 1, "ability-other");

    // 用别人随从的实例 id：本人棋盘上不存在该实例。
    let foreign = task.handle(command(
        "p0",
        "ability-foreign",
        ProtocolIntent::UseMinionAbility {
            minion_id: other_minion,
            skill_id: MINION_ACTIVE_SKILL.to_string(),
            target: None,
        },
    ));
    assert_eq!(error_codes(&foreign), vec![ErrorCode::NoSuchMinion]);

    // 技能属于该随从卡但是被动技能（无 cost）。
    let passive = task.handle(command(
        "p0",
        "ability-passive",
        ProtocolIntent::UseMinionAbility {
            minion_id: own_minion,
            skill_id: MINION_PASSIVE_SKILL.to_string(),
            target: None,
        },
    ));
    assert_eq!(error_codes(&passive), vec![ErrorCode::NotActiveSkill]);
}

#[test]
fn use_minion_ability_after_uses_exhausted_is_rejected() {
    let (mut task, _clock) = task_with(catalog_with_minion_skills());
    let minion_id = play_first_minion(&mut task, 0, "ability-limit");

    let first = task.handle(command(
        "p0",
        "ability-limit-1",
        ProtocolIntent::UseMinionAbility {
            minion_id: minion_id.clone(),
            skill_id: MINION_ACTIVE_SKILL.to_string(),
            target: None,
        },
    ));
    assert!(error_codes(&first).is_empty(), "首次发动应成功");
    let gold_after = task.player_view(0).expect("视图应可用").self_.gold;

    let second = task.handle(command(
        "p0",
        "ability-limit-2",
        ProtocolIntent::UseMinionAbility {
            minion_id: minion_id.clone(),
            skill_id: MINION_ACTIVE_SKILL.to_string(),
            target: None,
        },
    ));
    assert_eq!(
        error_codes(&second),
        vec![ErrorCode::HeroPowerLimit],
        "次数用尽后应返回 HERO_POWER_LIMIT"
    );
    let view = task.player_view(0).expect("视图应可用");
    assert_eq!(view.self_.gold, gold_after, "拒绝的意图不得扣金币");
    let ability = &view
        .self_
        .board
        .iter()
        .find(|minion| minion.minion_id == minion_id)
        .expect("棋盘随从仍在")
        .abilities[0];
    assert_eq!(ability.uses_left, 0, "拒绝后剩余次数保持为 0");
    assert!(!ability.can_use, "拒绝后仍不可发动");
}

#[test]
fn player_view_marks_unaffordable_minion_ability() {
    // 标准首回合金币 3：买入花光，主动技能 cost 1 无法支付。
    let mut catalog = catalog_with_minion_skills();
    catalog.config.gold_curve[0] = 3;
    let (mut task, _clock) = task_with(catalog);
    let minion_id = play_first_minion(&mut task, 0, "ability-unaffordable");

    let view = task.player_view(0).expect("视图应可用");
    let ability = &view
        .self_
        .board
        .iter()
        .find(|minion| minion.minion_id == minion_id)
        .expect("棋盘随从仍在")
        .abilities[0];
    assert_eq!(
        ability.disabled_reason,
        Some(ErrorCode::NotEnoughGold),
        "金币不足时视图应下发具体错误码"
    );
    assert!(!ability.can_use, "金币不足时不可发动");
    assert_eq!(ability.uses_left, 1, "未发动过，剩余次数不变");
}

#[test]
fn player_view_lists_target_candidates_for_targeted_minion_ability() {
    let (mut task, _clock) = task_with(catalog_with_targeting_minion_skill());
    let minion_id = play_first_minion(&mut task, 0, "ability-target");

    let view = task.player_view(0).expect("视图应可用");
    let board = view
        .self_
        .board
        .iter()
        .find(|minion| minion.minion_id == minion_id)
        .expect("棋盘随从仍在");
    let ability = board
        .abilities
        .iter()
        .find(|ability| ability.skill_id == MINION_TARGET_SKILL)
        .expect("应下发需要目标的主动技能");
    assert!(ability.requires_target, "技能需要目标");
    assert!(
        !ability.target_candidates.is_empty(),
        "本人棋盘有随从时应给出目标候选"
    );
    assert!(ability.can_use, "金币足够且候选非空，应可发动");
}
