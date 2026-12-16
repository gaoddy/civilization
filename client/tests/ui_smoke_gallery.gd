extends "res://tests/smoke_case.gd"
## 卡牌图鉴冒烟：去标题、筛选下拉、按宽度动态分列、详情浮层、手机档位与对局覆盖层卡池。


func _ready() -> void:
	await _check_content_source()
	await _check_lobby_page()
	await _check_filters()
	await _check_categories_and_kinds()
	await _check_hero_section()
	await _check_mode_filters()
	await _check_empty_hero_pool()
	await _check_detail_art()
	await _check_empty_catalog()
	await _check_scroll_loading()
	await _check_dynamic_columns()
	await _check_phone_layout()
	await _check_tablet_layout()
	await _check_detail_drawer()
	await _check_detail()
	await _check_suggestion_entry()
	await _check_hero_suggestion_default()
	await _check_suggestion_target_picker()
	await _check_skill_names()
	await _check_lobby_entry()
	await _check_match_overlay()
	_finish()


## 内容来源：本地内容目录已装载，图鉴直接展示；地址由 WebSocket 地址推导。
func _check_content_source() -> void:
	_expect(CardDB.is_loaded(), "冒烟应通过 CIVILIZATION_CONTENT_DIR 装载卡牌内容")
	_expect(CardDB.cards.size() > 0, "卡牌内容不应为空")
	_expect(
		CardDB.content_url_for("ws://127.0.0.1:8080/ws") == "http://127.0.0.1:8080/content",
		"ws 地址应推导为 http 内容地址",
	)
	_expect(
		CardDB.content_url_for("wss://civilization.satori.host/ws")
		== "https://civilization.satori.host/content",
		"wss 地址应推导为 https 内容地址",
	)
	var instance := await _mount_gallery()
	if instance == null:
		return
	var status := instance.find_child("GalleryContentStatus", true, false) as Control
	_expect(status != null and not status.is_visible_in_tree(), "内容就绪时不应显示加载提示")
	var grid := instance.find_child("GalleryGrid", true, false) as Control
	_expect(grid != null and grid.is_visible_in_tree(), "内容就绪时应展示卡牌网格")


## 页面骨架：没有标题与左栏，头部是视图分段 + 三个筛选下拉 + 计数 + 返回。
func _check_lobby_page() -> void:
	var instance := await _mount_gallery()
	if instance == null:
		return
	_expect(instance.find_child("GalleryTitle", true, false) == null, "图鉴页不应再显示标题")
	var header: Node = instance.find_child("GalleryHeader", true, false)
	var mode_bar: Node = instance.find_child("GalleryModeBar", true, false)
	var minion: Node = instance.find_child("ModeMinion", true, false)
	var hero: Node = instance.find_child("ModeHero", true, false)
	_expect(
		header != null and mode_bar != null and mode_bar.get_parent() == header,
		"视图切换应与筛选、返回同处头部一行",
	)
	_expect(minion != null and hero != null, "视图切换应为随从 / 英雄两个分段")
	_expect(
		minion != null and minion.button_pressed and minion.text == tr("ui.gallery.mode_minion"),
		"图鉴默认应处于随从视图",
	)
	_expect(instance.find_child("GalleryToc", true, false) == null, "图鉴不应再有左侧分类目录")
	_expect(instance.find_child("GalleryCategoryPanel", true, false) == null, "图鉴不应再有手机分类面板")
	_expect(instance.find_child("GallerySubtitle", true, false) == null, "头部不应有副标题")
	var count: Node = instance.find_child("GalleryCount", true, false)
	_expect(
		count != null and count.text.contains(str(_cards_total())),
		"头部应显示结果计数 %d" % _cards_total(),
	)
	for node_name: Variant in ["GalleryEraSelect", "GalleryPlaySelect", "GalleryKindSelect"]:
		var select := instance.find_child(node_name, true, false) as Button
		_expect(select != null and select.text.contains("全部"), "筛选下拉缺少初始值：%s" % node_name)
	_expect(
		header != null and header.get_global_rect().end.x <= instance.get_viewport_rect().size.x,
		"图鉴头部不应横向溢出视口",
	)
	var header_height := float(UITheme.pill_button_height())
	_expect(
		is_equal_approx(header_height, 32.0),
		"桌面胶囊按钮高度应为 32，实际：%d" % int(header_height),
	)
	_expect(
		header != null and is_equal_approx(header.size.y, header_height),
		"桌面图鉴头部高度应跟随工具行按钮高度（%d），实际：%s"
		% [int(header_height), str(header.size) if header != null else "无"],
	)
	for node_name: Variant in [
		"ModeMinion",
		"ModeHero",
		"GalleryEraSelect",
		"GalleryPlaySelect",
		"GalleryKindSelect",
		"GalleryClose",
	]:
		var control := instance.find_child(node_name, true, false) as Control
		_expect(
			control != null and is_equal_approx(control.size.y, header_height),
			"头部控件应与工具行按钮同高：%s，实际：%s"
			% [node_name, str(control.size) if control != null else "无"],
		)
		_expect(control is ToolbarButton, "头部控件应为方角工具按钮：%s" % node_name)
		if control != null:
			var box := control.get_theme_stylebox("normal") as StyleBoxFlat
			_expect(
				box != null and box.corner_radius_top_left == 0,
				"头部控件不应使用圆角：%s" % node_name,
			)
			_expect(
				control.has_meta(FrameMaterial.GUIDE_META)
					and not bool(control.get_meta(FrameMaterial.GUIDE_META)),
				"头部控件默认不带引导流光：%s" % node_name,
			)
	_expect(
		_filtered_count(instance) == _cards_total(),
		"大厅图鉴应有 %d 张，实际：%d" % [_cards_total(), _filtered_count(instance)],
	)
	var rows: Variant = instance.find_child("GalleryGridRows", true, false) as GridContainer
	_expect(rows != null, "图鉴网格应有行容器")
	await _expect_columns_fit(rows, "桌面")
	_expect(rows != null and rows.get_child_count() >= 27, "首屏至少加载一批 27 张卡")
	var scroll: Node = instance.find_child("GalleryScroll", true, false)
	_expect(scroll is ScrollContainer, "图鉴网格应有滚动容器")
	_expect(instance.find_child("GalleryPager", true, false) == null, "图鉴不应再有分页条")
	var status: Node = instance.find_child("GalleryLoadStatus", true, false)
	_expect(
		status != null and status.text.contains("已显示") and status.text.contains("继续下滑加载"),
		"网格底部应显示已加载张数与加载提示，实际：%s" % (status.text if status != null else "无"),
	)
	var initial_layer := instance.find_child("GalleryDetailLayer", true, false) as Control
	_expect(
		initial_layer != null and not initial_layer.is_visible_in_tree(),
		"进入图鉴不应自动打开详情浮层",
	)
	var first_tile: GalleryCardTile = null
	if rows != null and rows.get_child_count() > 0:
		first_tile = rows.get_child(0) as GalleryCardTile
	_expect(
		first_tile != null and first_tile.selected,
		"进入图鉴应预选中首张卡并保留选中描边",
	)
	await _unmount(instance)


## 时代与玩法下拉：计数、禁用与清除。
func _check_filters() -> void:
	var instance := await _mount_gallery()
	if instance == null:
		return

	await _pick(instance, "GalleryEraSelect", "Chapter1")
	_expect(
		_filtered_count(instance) == _cards_with("prehistoric", "", ""),
		"史前章应有 %d 张，实际：%d"
		% [_cards_with("prehistoric", "", ""), _filtered_count(instance)],
	)

	await _pick(instance, "GalleryEraSelect", "Chapter7")
	_expect(
		_filtered_count(instance) == _cards_with("future", "", ""),
		"未来章应有 %d 张，实际：%d"
		% [_cards_with("future", "", ""), _filtered_count(instance)],
	)
	# 未来章下没有鱼纲卡时该分类应禁用。
	var select := instance.find_child("GalleryPlaySelect", true, false) as Button
	await _push_click(instance, select.get_global_rect().get_center())
	await get_tree().process_frame
	var fish: Node = instance.find_child("TaxonFish", true, false)
	_expect(fish != null and fish.disabled, "未来章下没有鱼纲卡时该分类应禁用")
	var mammal: Node = instance.find_child("TaxonMammal", true, false)
	_expect(mammal != null, "玩法下拉缺少哺乳纲")
	if mammal != null:
		await _push_click(instance, mammal.get_global_rect().get_center())
	_expect(
		_filtered_count(instance) == _cards_with("future", "mammal", ""),
		"未来 + 哺乳纲应有 %d 张，实际：%d"
		% [_cards_with("future", "mammal", ""), _filtered_count(instance)],
	)

	await _pick(instance, "GalleryEraSelect", "ChapterAll")
	_expect(
		_filtered_count(instance) == _cards_with("", "mammal", ""),
		"清除时代后应保留哺乳纲的 %d 张，实际：%d"
		% [_cards_with("", "mammal", ""), _filtered_count(instance)],
	)
	await _pick(instance, "GalleryPlaySelect", "TaxonAll")
	_expect(
		_filtered_count(instance) == _cards_total(),
		"清除筛选后应恢复 %d 张，实际：%d" % [_cards_total(), _filtered_count(instance)],
	)
	await _unmount(instance)


## 13 个玩法与随从 / 效果二级筛选；多玩法卡按全部归属计数。
func _check_categories_and_kinds() -> void:
	var instance := await _mount_gallery()
	if instance == null:
		return
	await _pick(instance, "GalleryPlaySelect", "TaxonMammal")
	_expect(
		_filtered_count(instance) == _cards_with("", "mammal", ""),
		"哺乳纲应有 %d 张，实际：%d"
		% [_cards_with("", "mammal", ""), _filtered_count(instance)],
	)

	await _pick(instance, "GalleryKindSelect", "KindMinion")
	_expect(
		_filtered_count(instance) == _cards_with("", "mammal", "minion"),
		"哺乳纲 + 随从应有 %d 张，实际：%d"
		% [_cards_with("", "mammal", "minion"), _filtered_count(instance)],
	)
	await _pick(instance, "GalleryKindSelect", "KindEffect")
	_expect(
		_filtered_count(instance) == _cards_with("", "mammal", "effect"),
		"哺乳纲 + 效果应有 %d 张，实际：%d"
		% [_cards_with("", "mammal", "effect"), _filtered_count(instance)],
	)

	# 切换顶层分类时二级筛选回到「全部」。
	await _pick(instance, "GalleryPlaySelect", "TaxonMammal")
	_expect(
		_filtered_count(instance) == _cards_with("", "mammal", ""),
		"哺乳纲顶层应有 %d 张，实际：%d"
		% [_cards_with("", "mammal", ""), _filtered_count(instance)],
	)
	var kind_select := instance.find_child("GalleryKindSelect", true, false) as Button
	_expect(
		kind_select != null and kind_select.text.contains(tr("ui.gallery.kind_all")),
		"切换顶层分类后二级筛选应回到全部，实际：%s" % (kind_select.text if kind_select != null else "无"),
	)

	await _pick(instance, "GalleryPlaySelect", "TaxonAll")
	_expect(
		_filtered_count(instance) == _cards_total(),
		"清除分类筛选后应恢复 %d 张，实际：%d"
		% [_cards_total(), _filtered_count(instance)],
	)
	await _unmount(instance)


## 随从 / 英雄视图：英雄视图隐藏时代与类型，玩法下拉改用英雄分类。
func _check_hero_section() -> void:
	var instance := await _mount_gallery()
	if instance == null:
		return
	var mode_hero := instance.find_child("ModeHero", true, false) as Button
	_expect(mode_hero != null, "头部缺少英雄视图分段")
	if mode_hero != null:
		await _push_click(instance, mode_hero.get_global_rect().get_center())
	_expect(
		_filtered_count(instance) == _heroes_total(),
		"英雄视图应有 %d 张，实际：%d" % [_heroes_total(), _filtered_count(instance)],
	)
	var era_select := instance.find_child("GalleryEraSelect", true, false) as Control
	var kind_select := instance.find_child("GalleryKindSelect", true, false) as Control
	_expect(era_select == null or not era_select.is_visible_in_tree(), "英雄视图不应显示时代筛选")
	_expect(kind_select == null or not kind_select.is_visible_in_tree(), "英雄视图不应显示类型筛选")
	var play_select := instance.find_child("GalleryPlaySelect", true, false) as Control
	_expect(
		play_select != null and play_select.is_visible_in_tree(),
		"英雄视图应显示玩法筛选",
	)

	await _pick(instance, "GalleryPlaySelect", "HeroCategoryMammal")
	_expect(
		_filtered_count(instance) == _heroes_with("mammal"),
		"英雄哺乳纲应有 %d 张，实际：%d"
		% [_heroes_with("mammal"), _filtered_count(instance)],
	)
	await _pick(instance, "GalleryPlaySelect", "HeroCategoryAll")
	_expect(
		_filtered_count(instance) == _heroes_total(),
		"英雄分类清空后应恢复 %d 张，实际：%d"
		% [_heroes_total(), _filtered_count(instance)],
	)

	var rows: Node = instance.find_child("GalleryGridRows", true, false)
	if rows != null and rows.get_child_count() > 0:
		var first_tile: Control = rows.get_child(0)
		_expect(first_tile.find_child("CardDesc", true, false) == null, "英雄卡面不应显示技能文本")
		_expect(first_tile.find_child("CostBadge", true, false) == null, "英雄卡面不应有费用角标")
		_expect(
			first_tile.find_child("CardAttack", true, false) == null
				and first_tile.find_child("CardHealth", true, false) == null,
			"英雄卡面不应有攻击与生命",
		)
		await _push_click(instance, first_tile.get_global_rect().get_center())
		var layer := instance.find_child("GalleryDetailLayer", true, false) as Control
		_expect(layer != null and layer.is_visible_in_tree(), "点击英雄卡应打开详情浮层")
		var detail_name := instance.find_child("GalleryDetailName", true, false)
		_expect(detail_name != null and detail_name.text != "", "英雄详情应显示卡名")
		var intro := instance.find_child("GalleryDetailIntroduction", true, false)
		_expect(intro != null and intro.text != "", "英雄详情应显示介绍")
		var text := _node_text(instance.find_child("GalleryDetail", true, false))
		_expect(
			not text.contains(TranslationServer.translate("ui.game.detail.type")),
			"英雄详情不应显示类型行：%s" % text,
		)
		_expect(
			not text.contains(TranslationServer.translate("ui.game.detail.taxonomy")),
			"英雄详情不应显示科学分类：%s" % text,
		)
		_expect(
			not text.contains(TranslationServer.translate("ui.game.detail.era")),
			"英雄详情不应显示时代：%s" % text,
		)

	# 切回随从视图恢复普通卡池、时代与类型筛选。
	var mode_minion := instance.find_child("ModeMinion", true, false) as Button
	if mode_minion != null:
		await _push_click(instance, mode_minion.get_global_rect().get_center())
	_expect(
		_filtered_count(instance) == _cards_total(),
		"切回随从视图应恢复 %d 张，实际：%d"
		% [_cards_total(), _filtered_count(instance)],
	)
	_expect(era_select != null and era_select.is_visible_in_tree(), "切回随从视图应恢复时代筛选")
	await _unmount(instance)


## 切换视图保留各视图筛选：随从视图选中的时代在英雄视图往返后仍然生效。
func _check_mode_filters() -> void:
	var instance := await _mount_gallery()
	if instance == null:
		return
	await _pick(instance, "GalleryEraSelect", "Chapter1")
	_expect(
		_filtered_count(instance) == _cards_with("prehistoric", "", ""),
		"史前章应有 %d 张，实际：%d"
		% [_cards_with("prehistoric", "", ""), _filtered_count(instance)],
	)
	var mode_hero := instance.find_child("ModeHero", true, false) as Button
	var header := instance.find_child("GalleryHeader", true, false) as Control
	var header_height := header.size.y if header != null else 0.0
	if mode_hero != null:
		await _push_click(instance, mode_hero.get_global_rect().get_center())
	_expect(
		_filtered_count(instance) == _heroes_total(),
		"英雄视图不受时代筛选影响，实际：%d" % _filtered_count(instance),
	)
	_expect(
		header != null and is_equal_approx(header.size.y, header_height),
		"切换视图后头部高度应保持不变，实际：%s" % (str(header.size) if header != null else "无"),
	)
	var mode_minion := instance.find_child("ModeMinion", true, false) as Button
	if mode_minion != null:
		await _push_click(instance, mode_minion.get_global_rect().get_center())
	_expect(
		_filtered_count(instance) == _cards_with("prehistoric", "", ""),
		"切回随从视图应保留史前筛选，实际：%d" % _filtered_count(instance),
	)
	await _unmount(instance)


## 本局没有可用英雄时，英雄分段禁用且保持随从视图。
func _check_empty_hero_pool() -> void:
	var gallery := CardGallery.new()
	gallery.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(gallery)
	gallery.set_catalog(CardDB.cards.keys(), tr("ui.gallery.back_lobby"), [])
	await get_tree().process_frame
	var hero := gallery.find_child("ModeHero", true, false) as Button
	_expect(hero != null and hero.disabled, "没有可用英雄时应禁用英雄分段")
	_expect(
		hero != null and not hero.button_pressed,
		"没有可用英雄时应保持随从视图",
	)
	_expect(
		gallery.call("_filtered_ids").size() == _cards_total(),
		"没有可用英雄时随从视图仍为 %d 张" % _cards_total(),
	)
	gallery.queue_free()
	await get_tree().process_frame


## 空图鉴：没有卡片时只显示空态与 0 张计数，详情保持收起。
func _check_empty_catalog() -> void:
	var gallery := CardGallery.new()
	gallery.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(gallery)
	gallery.set_catalog([], tr("ui.gallery.back_lobby"))
	await get_tree().process_frame
	_expect(gallery.call("_filtered_ids").size() == 0, "空图鉴不应有可展示卡牌")
	var empty := gallery.find_child("GalleryEmpty", true, false)
	_expect(empty != null and empty.is_visible_in_tree(), "空图鉴应显示空态")
	var count := gallery.find_child("GalleryCount", true, false) as Label
	_expect(count != null and count.text.contains("0"), "空图鉴计数应为 0")
	var layer := gallery.find_child("GalleryDetailLayer", true, false) as Control
	_expect(layer != null and not layer.is_visible_in_tree(), "空图鉴不应打开详情浮层")
	gallery.queue_free()
	await get_tree().process_frame


func _check_scroll_loading() -> void:
	var instance := await _mount_gallery()
	if instance == null:
		return
	var rows: Node = instance.find_child("GalleryGridRows", true, false)
	var scroll: Variant = instance.find_child("GalleryScroll", true, false) as ScrollContainer
	if rows == null or scroll == null:
		_expect(false, "图鉴缺少网格或滚动容器")
		await _unmount(instance)
		return
	var before: Variant = rows.get_child_count()
	_expect(before >= 27, "首屏应至少加载一批，实际：%d" % before)
	await get_tree().process_frame
	await get_tree().process_frame
	scroll.scroll_vertical = int(scroll.get_v_scroll_bar().max_value)
	await get_tree().process_frame
	await get_tree().process_frame
	await get_tree().process_frame
	_expect(
		rows.get_child_count() > before,
		"滚到底部应加载下一批，实际：%d → %d" % [before, rows.get_child_count()],
	)
	var status: Node = instance.find_child("GalleryLoadStatus", true, false)
	_expect(
		status != null and status.text.begins_with("已显示"),
		"加载后应更新底部状态，实际：%s" % (status.text if status != null else "无"),
	)
	await _unmount(instance)


## 列数按可用宽度动态计算：容器变窄后列数减少，两种宽度都按最大可容纳列数铺满一行。
func _check_dynamic_columns() -> void:
	var wide_columns := await _columns_at_width(1200.0)
	var narrow_columns := await _columns_at_width(700.0)
	_expect(
		wide_columns > narrow_columns,
		"网格列数应随可用宽度变化：1200 宽 %d 列，700 宽 %d 列" % [wide_columns, narrow_columns],
	)


## 在指定宽度下挂载裸网格，返回解算后的列数；同时断言列数已铺满一行。
func _columns_at_width(width: float) -> int:
	var grid := GalleryGrid.new()
	grid.size = Vector2(width, 600)
	add_child(grid)
	await get_tree().process_frame
	grid.set_cards(CardDB.cards.keys().slice(0, 40), "", false)
	for _i in range(3):
		await get_tree().process_frame
	var rows := grid.find_child("GalleryGridRows", true, false) as GridContainer
	var columns := rows.columns if rows != null else 0
	await _expect_columns_fit(rows, "%d 宽容器" % int(width))
	grid.queue_free()
	await get_tree().process_frame
	return columns


## 网格列数应为当前可用宽度下能放下的最大值，卡宽平分剩余宽度：
## 整行铺满、右侧不留空，卡面不小于基础卡宽，再多一列会放不下。
## 先等布局稳定，纵向滚动条出现后网格宽度才减去滚动条宽度。
func _expect_columns_fit(rows: GridContainer, label: String) -> void:
	await get_tree().process_frame
	await get_tree().process_frame
	if rows == null:
		return
	var gap_name := (
		"space-md" if ScreenProfile.device_kind() == ScreenProfile.DEVICE_PHONE else "space-lg"
	)
	var gap := float(UITheme.space(gap_name))
	var base := float(UITheme.metric("card-width"))
	var width := rows.size.x
	_expect(width > 0.0, "%s网格宽度不应为零" % label)
	if rows.get_child_count() == 0:
		return
	var tile := rows.get_child(0) as Control
	var card := tile.size.x
	_expect(
		card >= base - 0.5,
		"%s卡面应不小于基础卡宽 %d，实际 %s" % [label, int(base), str(card)],
	)
	var last := rows.get_child(mini(rows.columns, rows.get_child_count()) - 1) as Control
	_expect(
		last != null and absf(last.get_rect().end.x - width) <= 1.0,
		"%s一行应铺满网格：最后一列右缘 %s，网格宽 %s"
		% [label, str(last.get_rect().end.x) if last != null else "无", str(width)],
	)
	_expect(
		float(rows.columns + 1) * base + float(rows.columns) * gap > width,
		"%s网格列数应尽量多，避免过度放大：%d 列，可用宽度 %s"
		% [label, rows.columns, str(width)],
	)


## 手机 960×540：列数按宽度动态计算，头部筛选不越界，详情浮层从底部打开且不出屏。
func _check_phone_layout() -> void:
	ScreenProfile.set_device_for_test("phone")
	var host := Control.new()
	host.name = "PhoneGalleryHost"
	host.size = Vector2(960, 540)
	add_child(host)
	var page: Variant = load("res://pages/gallery/gallery.tscn").instantiate()
	host.add_child(page)
	await get_tree().process_frame
	await get_tree().process_frame
	await get_tree().process_frame

	var bounds := Rect2(host.get_global_rect().position, host.size).grow(1.0)
	for node_name: Variant in ["GalleryHeader", "GalleryEraSelect", "GalleryPlaySelect", "GalleryScroll"]:
		var node := page.find_child(str(node_name), true, false) as Control
		_expect(node != null and node.is_visible_in_tree(), "手机图鉴缺少可见的 %s" % node_name)
		if node != null:
			_expect(
				bounds.encloses(node.get_global_rect()),
				"%s 在手机基准下越界：%s 不在 %s 内"
				% [node_name, str(node.get_global_rect()), str(bounds)],
			)
	_expect(page.find_child("GalleryToc", true, false) == null, "手机图鉴不应再有左侧目录")

	var rows := page.find_child("GalleryGridRows", true, false) as GridContainer
	_expect(rows != null, "手机图鉴缺少网格")
	await _expect_columns_fit(rows, "手机")
	_expect(rows != null and rows.get_child_count() >= 12, "手机首屏至少加载一批 12 张卡")

	var layer := page.find_child("GalleryDetailLayer", true, false) as Control
	_expect(layer != null and not layer.is_visible_in_tree(), "手机进入图鉴不应打开详情")
	var tile := rows.get_child(0) as Control
	if tile != null:
		await _push_click(page, tile.get_global_rect().get_center())
	_expect(layer != null and layer.is_visible_in_tree(), "手机点击卡牌应打开详情浮层")
	var drawer := page.find_child("GalleryDrawer", true, false) as Control
	_expect(drawer != null and bounds.encloses(drawer.get_global_rect()), "手机详情抽屉不应越界")
	var header := page.find_child("GalleryHeader", true, false) as Control
	if drawer != null and header != null:
		var drawer_rect := drawer.get_global_rect()
		_expect(
			is_equal_approx(drawer_rect.position.y, header.get_global_rect().end.y),
			"手机详情抽屉应从头部下沿开始，实际：%s" % str(drawer_rect),
		)
		_expect(
			is_equal_approx(drawer_rect.end.y, host.get_global_rect().end.y),
			"手机详情抽屉应贴到页面底边，实际：%s" % str(drawer_rect),
		)
		_expect(
			is_equal_approx(drawer_rect.size.x, float(UITheme.stage_metric("gallery-drawer-width"))),
			"手机详情抽屉宽度应为 gallery-drawer-width，实际：%s" % str(drawer_rect),
		)
	await _push_key(page, KEY_ESCAPE)
	_expect(layer != null and not layer.is_visible_in_tree(), "Esc 应只收起详情浮层")

	host.queue_free()
	await get_tree().process_frame
	ScreenProfile.set_device_for_test("desktop")


## 平板 1280×720（触控）：头部取触控高度，详情抽屉贴右整高、右侧留 24。
func _check_tablet_layout() -> void:
	ScreenProfile.set_device_for_test("tablet")
	var host := Control.new()
	host.name = "TabletGalleryHost"
	host.size = Vector2(1280, 720)
	add_child(host)
	var page: Variant = load("res://pages/gallery/gallery.tscn").instantiate()
	host.add_child(page)
	for _i in range(3):
		await get_tree().process_frame

	var header := page.find_child("GalleryHeader", true, false) as Control
	var pill_height := float(UITheme.pill_button_height())
	_expect(
		pill_height >= float(UITheme.metric("pill-button-height")),
		"触控胶囊按钮高度不应低于全局高度，实际：%d" % int(pill_height),
	)
	var touch_style := UITheme.pill_button_style("neutral", "normal")
	_expect(
		is_zero_approx(touch_style.expand_margin_top)
			and is_zero_approx(touch_style.expand_margin_bottom),
		"触控工具行按钮背景不应外扩，实际：%s/%s"
		% [str(touch_style.expand_margin_top), str(touch_style.expand_margin_bottom)],
	)
	_expect(
		header != null and is_equal_approx(header.size.y, pill_height),
		"平板头部高度应与胶囊按钮同高，实际：%s" % (str(header.size) if header != null else "无"),
	)
	var rows := page.find_child("GalleryGridRows", true, false) as GridContainer
	_expect(rows != null, "平板图鉴缺少网格")
	await _expect_columns_fit(rows, "平板")
	if rows != null and rows.get_child_count() > 0:
		var tile := rows.get_child(0) as Control
		await _push_click(page, tile.get_global_rect().get_center())
	var drawer := page.find_child("GalleryDrawer", true, false) as Control
	if header != null and drawer != null:
		var drawer_rect := drawer.get_global_rect()
		var host_rect := host.get_global_rect()
		_expect(
			is_equal_approx(drawer_rect.position.y, header.get_global_rect().end.y),
			"平板详情抽屉应从头部下沿开始，实际：%s" % str(drawer_rect),
		)
		_expect(
			is_equal_approx(drawer_rect.end.y, host_rect.end.y),
			"平板详情抽屉应贴到页面底边，实际：%s" % str(drawer_rect),
		)
		_expect(
			is_equal_approx(drawer_rect.end.x, host_rect.end.x - UITheme.space("space-2xl")),
			"平板详情抽屉右侧应留外边距 24，实际：%s" % str(drawer_rect),
		)
		_expect(
			is_equal_approx(drawer_rect.size.x, float(UITheme.stage_metric("gallery-drawer-width"))),
			"平板详情抽屉宽度应为 gallery-drawer-width，实际：%s" % str(drawer_rect),
		)

	var minion := page.find_child("ModeMinion", true, false) as Button
	var before_height := minion.size.y if minion != null else 0.0
	var era_select := page.find_child("GalleryEraSelect", true, false) as Button
	await _tap(page, era_select.get_global_rect().get_center())
	await get_tree().process_frame
	var chapter1 := page.find_child("Chapter1", true, false) as Button
	if chapter1 != null:
		await _tap(page, chapter1.get_global_rect().get_center())
	await get_tree().process_frame
	_expect(
		minion != null and is_equal_approx(minion.size.y, before_height),
		"触控选择筛选项后分段高度不应变化，实际：%s → %s"
		% [str(before_height), str(minion.size) if minion != null else "无"],
	)
	if minion != null:
		_expect(
			is_equal_approx(minion.size.y, pill_height),
			"触控分段高度应等于胶囊按钮高度，实际：%s" % str(minion.size),
		)
		for state: Variant in ["normal", "hover", "pressed", "hover_pressed", "focus", "disabled"]:
			var style := minion.get_theme_stylebox(state)
			_expect(
				style != null
					and is_zero_approx(style.expand_margin_top)
					and is_zero_approx(style.expand_margin_bottom),
				"触控选择筛选项后分段 %s 背景不应外扩，实际：%s"
				% [state, str(style.expand_margin_top) if style != null else "无"],
			)

	host.queue_free()
	await get_tree().process_frame
	ScreenProfile.set_device_for_test("desktop")


## 详情浮层：点卡打开、点遮罩与 Esc 关闭，选中描边同步。
func _check_detail_drawer() -> void:
	var instance := await _mount_gallery()
	if instance == null:
		return
	var rows: Node = instance.find_child("GalleryGridRows", true, false)
	if rows == null or rows.get_child_count() < 2:
		_expect(false, "图鉴网格不足两张卡")
		await _unmount(instance)
		return
	var tile := rows.get_child(1) as GalleryCardTile
	var card_id := str(tile.card_id)
	await _push_click(instance, tile.get_global_rect().get_center())
	var layer := instance.find_child("GalleryDetailLayer", true, false) as Control
	_expect(layer != null and layer.is_visible_in_tree(), "点击卡牌应打开详情浮层")
	_expect(
		instance.find_child("GalleryDetailClose", true, false) == null,
		"详情抽屉不应再有右上角关闭按钮",
	)
	_expect(
		instance.find_child("GalleryDrawerBar", true, false) == null,
		"详情抽屉不应再有顶部按钮栏",
	)
	_expect(tile.selected, "打开详情后卡面应保持选中描边")
	var detail_name: Node = instance.find_child("GalleryDetailName", true, false)
	_expect(
		detail_name != null and detail_name.text == CardDB.display_name(card_id),
		"详情应切换为 %s" % CardDB.display_name(card_id),
	)
	var header := instance.find_child("GalleryHeader", true, false) as Control
	var drawer := instance.find_child("GalleryDrawer", true, false) as Control
	if header != null and drawer != null:
		var drawer_rect := drawer.get_global_rect()
		_expect(
			is_equal_approx(drawer_rect.position.y, header.get_global_rect().end.y),
			"详情抽屉应从头部下沿开始，实际：%s" % str(drawer_rect),
		)
		_expect(
			is_equal_approx(drawer_rect.end.y, layer.get_global_rect().end.y),
			"详情抽屉应贴到页面底边，实际：%s" % str(drawer_rect),
		)
		_expect(
			is_equal_approx(drawer_rect.size.x, float(UITheme.stage_metric("gallery-drawer-width"))),
			"详情抽屉宽度应为 gallery-drawer-width，实际：%s" % str(drawer_rect),
		)
	# 点遮罩关闭，网格仍保留选中。
	await _push_click(instance, Vector2(12, 360))
	_expect(layer != null and not layer.is_visible_in_tree(), "点遮罩应收起详情浮层")
	_expect(tile.selected, "收起浮层后应保留选中描边")
	# 重新打开后按 Esc 先收浮层。
	await _push_click(instance, tile.get_global_rect().get_center())
	_expect(layer != null and layer.is_visible_in_tree(), "再次点卡应重新打开详情浮层")
	await _push_key(instance, KEY_ESCAPE)
	_expect(layer != null and not layer.is_visible_in_tree(), "Esc 应先收起详情浮层")
	_expect(instance.is_inside_tree(), "收起详情不应离开图鉴页")
	await _unmount(instance)


## 详情预览：英雄与随从都取卡面美术，无美术显示占位，不再现场拼装卡面。
func _check_detail_art() -> void:
	var detail := GalleryDetail.new()
	add_child(detail)
	detail.show_card("zhenghe")
	await get_tree().process_frame
	var art := detail.find_child("GalleryDetailArt", true, false) as TextureRect
	_expect(art != null and art.texture != null, "有卡面美术的卡应显示卡图")
	_expect(
		detail.find_child("GalleryDetailArtPlaceholder", true, false) == null,
		"有卡面美术时不应显示占位",
	)
	var card_face_path := ""
	if art != null and art.texture != null:
		card_face_path = art.texture.resource_path

	detail.show_hero("zhenghe")
	await get_tree().process_frame
	var hero_art := detail.find_child("GalleryDetailArt", true, false) as TextureRect
	_expect(hero_art != null and hero_art.texture != null, "英雄详情应显示卡图")
	_expect(
		hero_art != null and hero_art.texture.resource_path.contains("cards/faces"),
		"英雄详情预览应使用卡面而不是立绘",
	)
	_expect(
		hero_art != null and hero_art.texture.resource_path == card_face_path,
		"英雄与随从详情应使用同一张卡面",
	)
	var frame := detail.find_child("GalleryDetailArtFrame", true, false) as Control
	var preview_width := UITheme.stage_metric("gallery-preview-width")
	var expected_preview := Vector2(preview_width, UITheme.card_face_height(preview_width))
	_expect(
		frame != null and frame.custom_minimum_size == expected_preview,
		"详情预览框应按卡面比例显示为 %s，实际：%s"
		% [str(expected_preview), frame.custom_minimum_size if frame != null else "无"],
	)
	var card_frame := detail.find_child("CardFrame", true, false) as CardFrame
	_expect(card_frame != null, "详情封面应复用公共卡框 CardFrame")

	# 卡面已全量接入，真实卡表里不再有无美术的卡；占位分支用不存在的卡 id 覆盖，
	# 保证后续新增卡牌、美术未就绪时仍回退玩法色底与首字占位。
	var artless := "__no_card_art__"
	detail.show_card(artless)
	await get_tree().process_frame
	_expect(
		detail.find_child("GalleryDetailArt", true, false) == null,
		"无卡面美术时不应构建卡图",
	)
	_expect(
		detail.find_child("GalleryDetailArtPlaceholder", true, false) != null,
		"无卡面美术时应显示占位",
	)
	detail.queue_free()
	await get_tree().process_frame


func _check_detail() -> void:
	var instance := await _mount_gallery()
	if instance == null:
		return
	var rows: Node = instance.find_child("GalleryGridRows", true, false)
	if rows == null or rows.get_child_count() < 2:
		_expect(false, "图鉴网格不足两张卡")
		await _unmount(instance)
		return
	var tile := rows.get_child(1) as GalleryCardTile
	var card_id := str(tile.card_id)
	# 触屏拖拽靠 ScrollContainer 收到同一次按下起手，卡面不能吞掉按下事件。
	var scroll := instance.find_child("GalleryScroll", true, false) as ScrollContainer
	var press_reached := [false]
	if scroll != null:
		scroll.gui_input.connect(
			func(event: InputEvent) -> void:
				if event is InputEventMouseButton and (event as InputEventMouseButton).pressed:
					press_reached[0] = true
		)
	await _push_click(instance, tile.get_global_rect().get_center())
	_expect(scroll != null and press_reached[0], "卡面按下应继续冒泡到滚动区，触屏拖拽才能滚动")
	var detail_name: Node = instance.find_child("GalleryDetailName", true, false)
	_expect(
		detail_name != null and detail_name.text == CardDB.display_name(card_id),
		"点击第二张卡后详情应切换为 %s" % CardDB.display_name(card_id),
	)
	var other := rows.get_child(2) as Control
	if other != null:
		await _real_drag(instance, tile.get_global_rect().get_center(), other.get_global_rect().get_center())
		_expect(
			detail_name != null and detail_name.text == CardDB.display_name(card_id),
			"从当前卡拖到另一张卡松手不应切换详情",
		)
	_expect(
		instance.find_child("GalleryDetailEraGlyph", true, false) == null,
		"普通卡详情卡名旁不应有时代象形",
	)
	var detail_text := _node_text(instance.find_child("GalleryDetail", true, false))
	var entry := CardDB.card(card_id)
	var meta := instance.find_child("GalleryDetailMeta", true, false) as Label
	_expect(meta != null and not meta.text.is_empty(), "详情首行应有一行元信息")
	if meta != null:
		_expect(
			meta.text.contains(UIWording.enum_text("card_type", str(entry.get("card_type", "")))),
			"元信息应包含类型：%s" % meta.text,
		)
		_expect(
			meta.text.contains(tr("ui.game.detail.cost_value") % CardDB.display_cost(card_id)),
			"元信息应包含费用：%s" % meta.text,
		)
		if entry.get("attack") != null or entry.get("health") != null:
			var stats := tr("ui.gallery.stats_labeled") % [
				CardText.stat_text(entry.get("attack")),
				CardText.stat_text(entry.get("health")),
			]
			_expect(
				meta.text.contains(stats),
				"元信息应包含带标签的攻防「%s」：%s" % [stats, meta.text],
			)
	var taxonomy := CardDB.taxon_path(str(entry.get("taxon", "")))
	_expect(
		not taxonomy.is_empty() and detail_text.contains(str(taxonomy[0])),
		"详情应包含科学分类：%s" % detail_text,
	)
	if CardDB.display_text(card_id) != "":
		_expect(
			instance.find_child("GalleryDetailEffectLine0", true, false) != null,
			"效果应逐行显示在封面下方：%s" % detail_text,
		)
	for probe_id: Variant in ["adam-smith", "olympic-festival"]:
		var probe := GalleryDetail.new()
		add_child(probe)
		probe.show_card(probe_id)
		await get_tree().process_frame
		_expect(
			probe.find_child("GalleryDetailEraGlyph", true, false) == null,
			"详情不应有时代象形：%s" % probe_id,
		)
		probe.queue_free()
	await _unmount(instance)


## 建议入口：详情内打开弹窗，默认分类与对象取当前卡牌；可切换分类与对象。
func _check_suggestion_entry() -> void:
	var instance := await _mount_gallery()
	if instance == null:
		return
	var rows: Node = instance.find_child("GalleryGridRows", true, false)
	if rows == null or rows.get_child_count() == 0:
		_expect(false, "图鉴网格为空，无法验证建议入口")
		await _unmount(instance)
		return
	var tile := rows.get_child(0) as GalleryCardTile
	await _push_click(instance, tile.get_global_rect().get_center())
	var suggest := instance.find_child("GallerySuggestButton", true, false) as Button
	_expect(suggest != null, "卡牌详情应提供「提出建议」入口")
	if suggest == null:
		await _unmount(instance)
		return
	await _push_click(instance, suggest.get_global_rect().get_center())
	await get_tree().process_frame
	var dialog := instance.find_child("SuggestionDialog", true, false) as SuggestionDialog
	_expect(dialog != null and dialog.is_layer_open(), "点「提出建议」应打开建议弹窗")
	if dialog == null:
		await _unmount(instance)
		return
	var card_button := dialog.find_child("CategoryCard", true, false) as Button
	_expect(
		card_button != null and card_button.button_pressed,
		"从卡牌详情进入时默认分类应为卡牌",
	)
	var target := dialog.find_child("SuggestionTargetSelect", true, false) as Button
	var detail_name := instance.find_child("GalleryDetailName", true, false) as Label
	_expect(
		target != null
		and detail_name != null
		and target.text.contains(detail_name.text),
		"默认对象应为详情中的卡牌：详情=%s，对象=%s"
		% [
			detail_name.text if detail_name != null else "无",
			target.text if target != null else "无",
		],
	)

	await _push_click(
		dialog,
		(dialog.find_child("CategoryMechanic", true, false) as Button).get_global_rect().get_center(),
	)
	var target_row := dialog.find_child("SuggestionTargetRow", true, false) as Control
	_expect(target_row != null and not target_row.visible, "机制分类不应显示对象选择")

	await _push_click(
		dialog,
		(dialog.find_child("CategorySkill", true, false) as Button).get_global_rect().get_center(),
	)
	_expect(target_row != null and target_row.visible, "技能分类应恢复对象选择")
	_expect(
		target != null and not target.text.contains(tr("ui.suggestion.target_none")),
		"技能分类应默认选中一个技能：%s" % (target.text if target != null else "无"),
	)

	await _push_click(
		dialog,
		(dialog.find_child("SuggestionSubmit", true, false) as Button).get_global_rect().get_center(),
	)
	var error := dialog.find_child("SuggestionError", true, false) as Label
	_expect(
		error != null and error.text == tr("ui.suggestion.content_empty"),
		"空正文提交应就地提示",
	)
	await _push_click(
		dialog,
		(dialog.find_child("SuggestionCancel", true, false) as Button).get_global_rect().get_center(),
	)
	await get_tree().process_frame
	_expect(
		instance.find_child("SuggestionDialog", true, false) == null,
		"取消应关闭建议弹窗",
	)
	await _unmount(instance)


## 英雄详情进入时默认分类为英雄、对象为当前英雄。
func _check_hero_suggestion_default() -> void:
	var dialog := SuggestionDialog.new()
	add_child(dialog)
	dialog.open_dialog("beethoven", true)
	await get_tree().process_frame
	var hero_button := dialog.find_child("CategoryHero", true, false) as Button
	_expect(
		hero_button != null and hero_button.button_pressed,
		"从英雄详情进入时默认分类应为英雄",
	)
	var target := dialog.find_child("SuggestionTargetSelect", true, false) as Button
	_expect(
		target != null and target.text.contains(CardDB.display_name("beethoven")),
		"默认对象应为当前英雄：%s" % (target.text if target != null else "无"),
	)
	dialog.close_dialog(true)
	await get_tree().process_frame


## 对象选择器：点条目回传 id，搜索按名称或 id 过滤。
func _check_suggestion_target_picker() -> void:
	var picker := SuggestionTargetPicker.new()
	add_child(picker)
	var selected: Array = []
	picker.target_selected.connect(func(id: String) -> void: selected.append(id))
	picker.open_picker(
		[
			{"id": "alpha", "name": "Alpha"},
			{"id": "beta", "name": "Beta"},
		],
		"alpha",
	)
	await get_tree().process_frame
	var list := picker.find_child("SuggestionTargetList", true, false) as VBoxContainer
	_expect(list != null and list.get_child_count() == 2, "选择器应列出全部条目")
	if list != null and list.get_child_count() == 2:
		var beta := list.get_child(1) as Button
		await _push_click(picker, beta.get_global_rect().get_center())
	_expect(selected == ["beta"], "点选条目应回传对象 id")

	var probe := SuggestionTargetPicker.new()
	add_child(probe)
	probe.open_picker(
		[
			{"id": "alpha", "name": "Alpha"},
			{"id": "beta", "name": "Beta"},
		],
		"alpha",
	)
	await get_tree().process_frame
	var search := probe.find_child("SuggestionTargetSearch", true, false) as LineEdit
	search.text = "beta"
	search.text_changed.emit("beta")
	await get_tree().process_frame
	var filtered := probe.find_child("SuggestionTargetList", true, false) as VBoxContainer
	_expect(
		filtered != null and filtered.get_child_count() == 1,
		"搜索应按名称过滤条目",
	)
	probe.close_picker()
	await get_tree().process_frame


## 缺技能展示名时，详情不得把内部技能 id 当成名称泄露出来。
func _check_skill_names() -> void:
	var missing := ""
	var card_id := ""
	for id: Variant in CardDB.cards:
		for skill_id: Variant in CardDB.card(str(id)).get("skills", []):
			if CardDB.skill_name(str(skill_id)) == "":
				missing = str(skill_id)
				card_id = str(id)
				break
		if missing != "":
			break
	if missing == "":
		return
	var detail := GalleryDetail.new()
	add_child(detail)
	detail.show_card(card_id)
	await get_tree().process_frame
	var text := _node_text(detail)
	_expect(not text.contains(missing), "详情不应显示技能内部 id：%s" % missing)
	detail.queue_free()
	await get_tree().process_frame


func _check_lobby_entry() -> void:
	GameStore.player_id = "p0"
	GameStore.view = FixtureScript.view()
	var instance := await _check_scene("res://pages/lobby/lobby.tscn", false)
	if instance == null:
		return
	var button: Node = instance.find_child("GalleryButton", true, false)
	_expect(button != null, "大厅缺少卡牌图鉴入口")
	if button != null:
		_expect(button.text == tr("ui.gallery.entry"), "大厅图鉴入口文案不正确")
	await _unmount(instance)


func _check_match_overlay() -> void:
	GameStore.player_id = "p0"
	GameStore.phase = Protocol.PHASE_RECRUIT
	GameStore.turn = 3
	GameStore.deadline = "2030-01-01T00:00:00Z"
	GameStore.view = FixtureScript.view()
	_clear_combat()
	var instance := await _check_scene("res://pages/game/game.tscn", false)
	if instance == null:
		return

	var button: Node = instance.find_child("GalleryButton", true, false)
	_expect(button != null, "对局右栏缺少图鉴入口")
	if button == null:
		await _unmount(instance)
		return
	await _push_click(instance, button.get_global_rect().get_center())

	var overlay: Node = instance.find_child("GalleryOverlay", true, false)
	_expect(overlay != null and overlay.is_visible_in_tree(), "对局图鉴覆盖层应打开")
	if overlay == null:
		await _unmount(instance)
		return

	var gallery := _card_gallery(instance.find_child("GalleryHeader", true, false))
	_expect(gallery != null, "对局图鉴缺少 CardGallery")
	if gallery != null:
		var ids: Array = gallery.get("_ids")
		var pool: Array = _match_pool_ids()
		_expect(ids.size() == pool.size(), "本局卡池应为 %d 张，实际：%d" % [pool.size(), ids.size()])
		_expect(ids.has("alan-turing"), "机械玩法卡应在本局卡池")
		_expect(ids.has("archimedes"), "机械玩法卡应在本局卡池")
		_expect(not ids.has("bruce-lee"), "未启用玩法的哺乳纲卡不应在本局卡池")
		_expect(not ids.has("ammonite-token"), "本局图鉴不应包含非池卡")
		_expect(not ids.has("aristotle"), "未启用玩法的爬行纲卡不应在本局卡池")

	_expect(
		gallery != null and gallery.call("_filtered_ids").size() == _match_pool_ids().size(),
		"本局图鉴应筛出 %d 张" % _match_pool_ids().size(),
	)
	_expect(instance.is_inside_tree(), "打开图鉴不应切换场景")
	_expect(instance.find_child("ShopSlot0", true, false) != null, "打开图鉴不应丢失对局内容")

	var close: Node = instance.find_child("GalleryClose", true, false)
	_expect(close != null, "图鉴缺少返回对局按钮")
	if close != null:
		await _push_click(instance, close.get_global_rect().get_center())
	_expect(not overlay.is_visible_in_tree(), "点击返回对局应收起图鉴")
	_expect(instance.find_child("ShopSlot0", true, false) != null, "收起图鉴后对局仍在")

	await _push_click(instance, button.get_global_rect().get_center())
	_expect(overlay.is_visible_in_tree(), "再次点击图鉴入口应重新打开")
	# 打开详情后，Esc 只收详情；再按一次才收图鉴。
	var rows := instance.find_child("GalleryGridRows", true, false)
	if rows != null and rows.get_child_count() > 0:
		var tile := rows.get_child(0) as Control
		await _push_click(instance, tile.get_global_rect().get_center())
		var layer := instance.find_child("GalleryDetailLayer", true, false) as Control
		_expect(layer != null and layer.is_visible_in_tree(), "对局图鉴点击卡牌应打开详情浮层")
		await _push_key(instance, KEY_ESCAPE)
		_expect(layer != null and not layer.is_visible_in_tree(), "Esc 应先收起详情浮层")
		_expect(overlay.is_visible_in_tree(), "收起详情后图鉴覆盖层应保留")
	await _push_key(instance, KEY_ESCAPE)
	_expect(not overlay.is_visible_in_tree(), "Esc 应收起图鉴")
	await _unmount(instance)


## 从 CardDB 动态取数：启用内容集合决定图鉴数量，避免写死数字随内容变化过期。
func _cards_total() -> int:
	return CardDB.cards.size()


func _heroes_total() -> int:
	return CardDB.heroes.size()


func _cards_with(era: String, play: String, kind: String) -> int:
	var total := 0
	for id: String in CardDB.cards:
		var entry: Dictionary = CardDB.card(id)
		if era != "" and str(entry.get("era", "")) != era:
			continue
		if kind != "" and str(entry.get("card_type", "")) != kind:
			continue
		if play != "" and not CardDB.play_categories(entry).has(play):
			continue
		total += 1
	return total


func _heroes_with(play: String) -> int:
	var total := 0
	for id: String in CardDB.heroes:
		var entry: Dictionary = CardDB.hero(id)
		if play == "" or CardDB.play_categories(entry).has(play):
			total += 1
	return total


## 本局卡池：按夹具启用玩法复算，口径与对局图鉴覆盖层一致（进池卡且命中玩法）。
func _match_pool_ids() -> Array:
	var factions: Array = FixtureScript.view().get("enabledFactions", [])
	var ids: Array = []
	for id: String in CardDB.cards:
		var entry: Dictionary = CardDB.card(id)
		if not CardDB.in_shop_pool(entry):
			continue
		for playstyle: String in CardDB.play_categories(entry):
			if factions.has(playstyle):
				ids.append(id)
				break
	return ids


func _mount_gallery() -> Node:
	GameStore.player_id = "p0"
	return await _check_scene("res://pages/gallery/gallery.tscn", false)


## 画布坐标处的触摸按下/松开事件，模拟真机触控。
func _tap(instance: Node, canvas_point: Vector2) -> void:
	for pressed: Variant in [true, false]:
		var event := InputEventScreenTouch.new()
		event.index = 0
		event.pressed = pressed
		event.position = canvas_point
		instance.get_viewport().push_input(event, true)
		await get_tree().process_frame


## 打开筛选下拉并点选条目；面板未出现时记为失败并返回。
func _pick(instance: Node, select_name: String, item_name: String) -> void:
	var select := instance.find_child(select_name, true, false) as Button
	if select == null:
		_expect(false, "缺少筛选触发器 %s" % select_name)
		return
	await _push_click(instance, select.get_global_rect().get_center())
	await get_tree().process_frame
	var item := instance.find_child(item_name, true, false) as Button
	if item == null:
		_expect(false, "筛选面板缺少 %s" % item_name)
		return
	await _push_click(instance, item.get_global_rect().get_center())
	await get_tree().process_frame


func _card_gallery(node: Node) -> CardGallery:
	var current := node
	while current != null:
		if current is CardGallery:
			return current as CardGallery
		current = current.get_parent()
	return null


func _filtered_count(instance: Node) -> int:
	var gallery := instance.find_child("CardGallery", true, false) as CardGallery
	return gallery.call("_filtered_ids").size() if gallery != null else 0


func _unmount(instance: Node) -> void:
	instance.queue_free()
	await get_tree().process_frame
