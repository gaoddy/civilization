extends Control
## 结算：展示服务端下发的排名、本人本局数据与对局种子。
##
## 对局结束时服务端已销毁房间，本页只读本局下发内容；内容区可滚动，
## 「确定」固定在底部，点一次即回大厅。

## 展示区块由 `ResultRanking` / `ResultStatsSection` / `ResultRatingBlock` /
## `ResultActions` 承载；页面只做骨架、装配与导航。


func _ready() -> void:
    UILayout.safe_area(self, PageBackgrounds.surface("result"))
    _build()
    FrameMaterial.dress_page(self, FrameMaterial.Style.BEVEL, 6)

    # 非对局页面应用未来社会（时代 6）装饰
    var era_transition := EraTransition.new()
    add_child(era_transition)
    era_transition.set_era_immediate(6)


func _build() -> void:
    add_child(UIControls.background(PageBackgrounds.ambient("result")))

    var center := CenterContainer.new()
    center.set_anchors_preset(Control.PRESET_FULL_RECT)
    add_child(center)

    var panel := UIControls.panel()
    panel.custom_minimum_size = Vector2(760, 0)
    panel.size_flags_vertical = Control.SIZE_EXPAND_FILL
    center.add_child(panel)

    var layout := UIControls.column("space-lg")
    panel.add_child(UIControls.margin(layout, UITheme.space("space-2xl")))

    # 内容列放进滚动区，按钮行留在滚动区之外，数据再多也不会把入口挤走。
    var scroll := ScrollContainer.new()
    scroll.name = "ResultScroll"
    scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
    scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_AUTO
    scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
    layout.add_child(scroll)

    var content := UIControls.column("space-md-plus")
    content.name = "ResultContent"
    content.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    scroll.add_child(content)

    content.add_child(UIControls.label(tr("ui.result.title"), UITheme.font_size("font-hero")))
    content.add_child(UIControls.label(_my_place_text(), UITheme.font_size("font-title-xl")))
    var rating_block := _rating_block()
    if rating_block != null:
        content.add_child(rating_block)
    content.add_child(UIControls.separator())
    content.add_child(ResultRanking.new(
        GameStore.ranking.duplicate(), GameStore.player_id, Callable(GameStore, "player_name")
    ))

    content.add_child(UIControls.separator())
    content.add_child(UIControls.label(tr("ui.result.stats_title"), UITheme.font_size("font-title-xl")))
    content.add_child(ResultStatsSection.new(_stats_data()))

    content.add_child(UIControls.label(tr("ui.result.seed") % GameStore.game_seed, UITheme.font_size("font-body")))

    var actions := ResultActions.new()
    actions.confirm_pressed.connect(_on_confirm_pressed)
    layout.add_child(actions)


## 天梯结算块：房间局四项为 null 时不展示；积分与段位全部取服务端下发值。
func _rating_block() -> ResultRatingBlock:
    if GameStore.rating_delta == null:
        return null
    var after := 0 if GameStore.rating_after == null else int(GameStore.rating_after)
    return ResultRatingBlock.new(
        int(GameStore.rating_delta), after, GameStore.tier_before, GameStore.tier_after
    )


func _stats_data() -> Dictionary:
    var value = GameStore.self_stats
    return value if value is Dictionary else {}


func _my_place_text() -> String:
    for entry in GameStore.ranking:
        if str(entry.get("playerId", "")) == GameStore.player_id:
            return tr("ui.result.my_place") % int(entry.get("place", 0))
    return tr("ui.result.my_place_unrecorded")


func _on_confirm_pressed() -> void:
    # 房间已在对局结束时销毁，点「确定」只做客户端导航：清本地状态后回大厅，
    # 不再向服务端发送离开房间请求。
    GameStore.reset_room()
    Net.relogin()
    UINavigation.navigate(self, UINavigation.PAGE_LOBBY)
