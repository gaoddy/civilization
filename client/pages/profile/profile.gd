extends Control
## 个人主页：身份卡、当前积分 / 历史最高 / 前 4 名比例三联，与最近 10 局战绩。
##
## 数据全部来自服务端 `PlayerProfile`；最近战绩是否可见由服务端 `recentVisible`
## 决定，客户端不做额外判断，也不在本地算分。
## 桌面左右两栏（身份卡 + 数据与战绩），手机单列（身份行在上、数据与战绩在下）。
## 展示区块由共享 `PageHeader` 与 `ProfileIdentityCard` / `ProfileStatsRow` /
## `ProfileRecentCard` / `ProfileLoadingHint` 承载；页面只做骨架、装配与状态订阅。

var _content: VBoxContainer
var _return_page := ""

## 非对局页面统一使用未来社会（时代 6）装饰。
const PAGE_ERA := 6


func _ready() -> void:
    UILayout.safe_area(self, PageBackgrounds.surface("profile"))
    _return_page = GameStore.profile_return_page
    if _return_page == "":
        _return_page = UINavigation.PAGE_LOBBY
    _build()
    FrameMaterial.dress_page(self, FrameMaterial.Style.BEVEL, PAGE_ERA)

    # 非对局页面应用未来社会（时代 6）装饰
    var era_transition := EraTransition.new()
    add_child(era_transition)
    era_transition.set_era_immediate(PAGE_ERA)

    GameStore.profile_changed.connect(_render)
    _render()
    GameStore.request_profile(GameStore.profile_target)


func _build() -> void:
    add_child(UIControls.background(PageBackgrounds.ambient("profile")))

    var layout := UIControls.column("space-lg")
    var margin := UIControls.margin(layout, UITheme.space("space-2xl"))
    margin.set_anchors_preset(Control.PRESET_FULL_RECT)
    add_child(margin)

    var header := PageHeader.new(
        tr("ui.profile.title"), tr("ui.profile.back"), "ProfileHeader", "ProfileTitle"
    )
    header.back_requested.connect(_on_back_pressed)
    layout.add_child(header)

    var scroll := ScrollContainer.new()
    scroll.name = "ProfileScroll"
    scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
    scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
    layout.add_child(scroll)

    _content = UIControls.column("space-lg")
    _content.name = "ProfileContent"
    _content.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    _content.size_flags_vertical = Control.SIZE_EXPAND_FILL
    scroll.add_child(_content)


func _render() -> void:
    UIControls.clear(_content)
    var profile := _current_profile()
    if profile.is_empty():
        _content.add_child(ProfileLoadingHint.new(tr("ui.profile.loading")))
        return

    var phone := ScreenProfile.device_kind() == ScreenProfile.DEVICE_PHONE
    var columns: BoxContainer
    if phone:
        columns = UIControls.column("space-lg")
    else:
        columns = UIControls.row("space-lg")
    columns.name = "ProfileColumns"
    columns.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    columns.size_flags_vertical = Control.SIZE_EXPAND_FILL
    _content.add_child(columns)

    var identity := ProfileIdentityCard.new(not phone)
    identity.set_profile(profile)
    columns.add_child(identity)

    var main := UIControls.column("space-lg")
    main.name = "ProfileMain"
    main.size_flags_horizontal = Control.SIZE_EXPAND_FILL
    main.size_flags_vertical = Control.SIZE_EXPAND_FILL
    var stats := ProfileStatsRow.new()
    stats.set_profile(profile)
    main.add_child(stats)
    var recent := ProfileRecentCard.new()
    recent.set_profile(profile)
    main.add_child(recent)
    columns.add_child(main)

    # 资料通常在页面首帧之后才到：页面级 dress_page 只扫一次，动态重建的卡片
    # 在这里补框体与时代装饰，否则重新收到的资料会缺少边框。
    FrameMaterial.apply_to_tree(_content, FrameMaterial.Style.BEVEL)
    FrameMaterial.apply_era_to_tree(_content, PAGE_ERA)


## 当前页面目标玩家的资料；收到其他玩家的旧结果时保持加载态，避免串号。
func _current_profile() -> Dictionary:
    var value = GameStore.profile
    if not (value is Dictionary) or value.is_empty():
        return {}
    var target := GameStore.profile_target
    if target != "" and str(value.get("playerId", "")) != target:
        return {}
    return value


func _on_back_pressed() -> void:
    UINavigation.navigate(self, _return_page)


## Android 系统返回：回到进入个人主页前的页面。
func system_back() -> bool:
    _on_back_pressed()
    return true
