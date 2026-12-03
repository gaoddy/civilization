extends "res://tests/smoke_case.gd"
## 天梯冒烟：排行榜渲染、个人主页可见性、结算积分与段位变化提示。

const LEADERBOARD_SCENE := "res://pages/leaderboard/leaderboard.tscn"
const PROFILE_SCENE := "res://pages/profile/profile.tscn"
const RESULT_SCENE := "res://pages/result/result.tscn"


func _ready() -> void:
    await _check_leaderboard()
    await _check_leaderboard_scroll()
    await _check_profile_visible()
    await _check_profile_hidden()
    await _check_result_promoted()
    await _check_result_demoted()
    await _check_result_room_match()
    _restore()
    _finish()


func _check_leaderboard() -> void:
    GameStore.leaderboard = [
        {"rank": 1, "playerId": "p1", "displayName": "甲", "tier": "gold", "rating": 1300},
        {"rank": 2, "playerId": "p2", "displayName": "乙", "tier": "silver", "rating": 1200},
    ]
    var instance := await _check_scene(LEADERBOARD_SCENE, false)
    if instance == null:
        return
    var list = instance.find_child("LeaderboardList", true, false)
    _expect(list != null and list.get_child_count() == 2, "排行榜应渲染两行")
    if list != null and list.get_child_count() == 2:
        var expected := TranslationServer.translate("ui.leaderboard.row") % [
            1, "甲", TranslationServer.translate("ui.tier.gold"), 1300,
        ]
        _expect(str(list.get_child(0).text) == expected, "排行榜首行不符：%s" % list.get_child(0).text)
    var status = instance.find_child("LeaderboardStatus", true, false)
    _expect(status != null and not status.visible, "有数据时不显示空态")
    var header := instance.find_child("LeaderboardHeader", true, false) as Control
    var title := instance.find_child("LeaderboardTitle", true, false) as Control
    _expect(header != null and title != null, "排行榜应有标题与标题栏")
    if header != null and title != null:
        _expect(
            is_equal_approx(
                title.get_global_rect().get_center().x,
                header.get_global_rect().get_center().x,
            ),
            "排行榜标题应在标题栏水平居中",
        )
    var back := instance.find_child("BackButton", true, false)
    _expect(back is ToolbarButton, "排行榜返回按钮应使用统一的方角工具按钮")
    instance.queue_free()
    await get_tree().process_frame


## 排行榜行可点击，但按下必须继续冒泡到滚动区；触屏拖拽靠 ScrollContainer 收到同一次按下起手。
## 条目不带 playerId，行按钮不接跳转，只验证输入分发。
func _check_leaderboard_scroll() -> void:
    var entries := []
    for index in 30:
        entries.append({
            "rank": index + 1,
            "displayName": "玩家%d" % (index + 1),
            "tier": "gold",
            "rating": 1300 - index,
        })
    GameStore.leaderboard = entries
    var instance := await _check_scene(LEADERBOARD_SCENE, false)
    if instance == null:
        return
    await get_tree().process_frame
    var scroll := instance.find_child("LeaderboardScroll", true, false) as ScrollContainer
    var list := instance.find_child("LeaderboardList", true, false) as VBoxContainer
    _expect(scroll != null and list != null and list.get_child_count() == 30, "排行榜应渲染 30 行")
    if scroll == null or list == null or list.get_child_count() == 0:
        instance.queue_free()
        await get_tree().process_frame
        return
    var press_reached := [false]
    scroll.gui_input.connect(
        func(event: InputEvent) -> void:
            if event is InputEventMouseButton and (event as InputEventMouseButton).pressed:
                press_reached[0] = true
    )
    var row := list.get_child(1) as LeaderboardRow
    var activated := [false]
    row.activated.connect(func() -> void: activated[0] = true)
    await _push_click(instance, row.get_global_rect().get_center())
    _expect(press_reached[0], "排行榜行按下应继续冒泡到滚动区，触屏拖拽才能滚动")
    _expect(activated[0], "轻点排行榜行应发出点击")
    # 已在顶部时向下拖动，滚动区无法移动内容；行不能把这次拖动误判为点击。
    activated[0] = false
    var point := row.get_global_rect().get_center()
    await _push_motion(instance, point)
    await _push_button(instance, point, true)
    await _push_motion_held(instance, point + Vector2(0, 16), Vector2(0, 16))
    await _push_button(instance, point + Vector2(0, 16), false)
    _expect(not activated[0], "顶部小幅拖拽不应触发行点击")
    instance.queue_free()
    await get_tree().process_frame


func _seed_profile(recent_visible: bool, recent: Array) -> void:
    GameStore.profile_target = "p1"
    GameStore.profile_return_page = UINavigation.PAGE_LEADERBOARD
    GameStore.handle(
        Protocol.MSG_PLAYER_PROFILE,
        {
            "playerId": "p1",
            "displayName": "甲",
            "rating": 1300,
            "tier": "gold",
            "highestTier": "platinum",
            "recentVisible": recent_visible,
            "top4Ratio": 0.5,
            "recent": recent,
        },
    )


func _check_profile_visible() -> void:
    _seed_profile(true, [
        {"placement": 1, "ratingDelta": 66, "ratingAfter": 1366, "finishedAt": "2026-11-01T00:00:00Z"},
        {"placement": 6, "ratingDelta": -43, "ratingAfter": 1323, "finishedAt": "2026-11-01T01:00:00Z"},
    ])
    var instance := await _check_scene(PROFILE_SCENE, false)
    if instance == null:
        return
    var title = instance.find_child("ProfileTitle", true, false)
    _expect(title != null, "ProfileTitle 节点应存在")
    var rating = instance.find_child("ProfileRating", true, false)
    _expect(rating != null and str(rating.text).contains("1300"), "个人主页应显示当前积分")
    var highest = instance.find_child("ProfileHighestTier", true, false)
    _expect(
        highest != null and str(highest.text).contains(TranslationServer.translate("ui.tier.platinum")),
        "个人主页应显示历史最高段位",
    )
    var top4 = instance.find_child("ProfileTop4", true, false)
    _expect(top4 != null and str(top4.text).contains("50%"), "前 4 名比例按服务端值展示")
    var recent = instance.find_child("ProfileRecent", true, false)
    _expect(recent != null and recent.get_child_count() == 2, "最近战绩行数不符")
    if recent != null and recent.get_child_count() == 2:
        var first := _node_text(recent.get_child(0))
        _expect(
            first.contains(TranslationServer.translate("ui.profile.recent_placement") % 1)
                and first.contains(TranslationServer.translate("ui.profile.recent_delta") % "+66")
                and first.contains(TranslationServer.translate("ui.profile.recent_after") % 1366),
            "最近战绩首行不符：%s" % first,
        )
    instance.queue_free()
    await get_tree().process_frame


func _check_profile_hidden() -> void:
    _seed_profile(false, [])
    var instance := await _check_scene(PROFILE_SCENE, false)
    if instance == null:
        return
    var text := _node_text(instance)
    _expect(
        text.contains(TranslationServer.translate("ui.profile.recent_hidden")),
        "非好友应提示最近战绩不可见",
    )
    _expect(
        text.contains(TranslationServer.translate("ui.profile.hidden")),
        "不可见时前 4 名比例应显示占位",
    )
    _expect(instance.find_child("ProfileRecent", true, false) == null, "不可见时不渲染战绩列表")
    instance.queue_free()
    await get_tree().process_frame


func _seed_result(delta, after, tier_before: String, tier_after: String) -> void:
    GameStore.player_id = "p0"
    GameStore.ranking = [{"playerId": "p0", "place": 1}]
    GameStore.game_seed = "seed"
    GameStore.self_stats = {}
    GameStore.rating_delta = delta
    GameStore.rating_after = after
    GameStore.tier_before = tier_before
    GameStore.tier_after = tier_after


func _check_result_promoted() -> void:
    _seed_result(66, 1066, "bronze", "silver")
    var instance := await _check_scene(RESULT_SCENE, false)
    if instance == null:
        return
    var block = instance.find_child("RatingBlock", true, false)
    _expect(block != null, "天梯局结算应显示积分块")
    if block != null:
        var delta = block.find_child("RatingDelta", true, false)
        var expected := TranslationServer.translate("ui.result.rating_delta") % ["+66", 1066]
        _expect(delta != null and str(delta.text) == expected, "积分变化文案不符：%s" % delta.text)
        var trend = block.find_child("TierTrend", true, false)
        _expect(
            trend != null and str(trend.text) == TranslationServer.translate("ui.result.promoted"),
            "跨段位上升应提示晋级",
        )
    instance.queue_free()
    await get_tree().process_frame


func _check_result_demoted() -> void:
    _seed_result(-66, 934, "silver", "bronze")
    var instance := await _check_scene(RESULT_SCENE, false)
    if instance == null:
        return
    var trend = instance.find_child("TierTrend", true, false)
    _expect(
        trend != null and str(trend.text) == TranslationServer.translate("ui.result.demoted"),
        "跨段位下降应提示降级",
    )
    instance.queue_free()
    await get_tree().process_frame


func _check_result_room_match() -> void:
    _seed_result(null, null, "", "")
    var instance := await _check_scene(RESULT_SCENE, false)
    if instance == null:
        return
    _expect(
        instance.find_child("RatingBlock", true, false) == null,
        "房间局不计分，结算页不显示积分块",
    )
    instance.queue_free()
    await get_tree().process_frame


func _restore() -> void:
    GameStore.reset_room()
    GameStore.leaderboard = []
    GameStore.profile = {}
    GameStore.profile_target = ""
    GameStore.profile_return_page = ""
    GameStore.player_id = ""
    GameStore.ranking = []
    GameStore.game_seed = ""
    GameStore.self_stats = {}
