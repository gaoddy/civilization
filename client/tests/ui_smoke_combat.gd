extends "res://tests/smoke_case.gd"
## 战斗视图冒烟：顶部恢复对手英雄、双方随从行夹住河道，河道始终只显示回合数；
## 演示播完后双方英雄卡缓慢靠岸再猛击对冲，演出结束才回报一次 `CombatPlayed`，
## 战斗阶段不显示招募倒计时。
##
## 断言在演示播放中与播放结束两种状态下都要成立。

## 记录发送内容的假连接：只实现战斗回报用例关心的接口。
class RecordingSocket extends RefCounted:
	var sent: Array = []

	func get_ready_state() -> int:
		return WebSocketPeer.STATE_OPEN

	func poll() -> void:
		pass

	func get_available_packet_count() -> int:
		return 0

	func send_text(text: String) -> int:
		sent.append(text)
		return OK


func _ready() -> void:
	await _check_combat_center_only()
	await _check_clash_variants()
	await _check_hero_clash()
	await _check_combat_played_once()
	await _check_combat_ignores_started_at()
	await _check_combat_intro_pauses_playback()
	await _check_combat_intro_ghost()
	await _check_combat_hides_countdown()
	await _check_attack_collision_flight()
	await _check_fx_local_scaled()
	await _check_death_fades_after_strike()
	await _check_flash_after_card_free()
	await _check_detail_survives_refresh()
	await _check_fixed_slots()
	_finish()


func _check_combat_center_only() -> void:
	var instance := await _combat_instance("2030-01-01T00:00:00Z")
	if instance == null:
		return
	_expect_combat_center(instance, false)
	# 开战画面 1200ms + 3 条动作 × 320ms + 2000ms 横幅停留之外再多推一拍，
	# 确保进入结束态。
	for _step in 12:
		instance._process(0.4)
	_expect_combat_center(instance, true)
	instance.queue_free()
	await get_tree().process_frame
	GameStore.view = {}
	_clear_combat()
	GameStore.turn = 1
	GameStore.phase = ""
	GameStore.deadline = ""


## 对冲演出按胜方区分：负局由对手顶退我方、伤害飘在我方一侧；平局双方弹回不飘伤害；
## 幽灵战同样播放对冲。胜局细节由 `_check_hero_clash` 覆盖。
func _check_clash_variants() -> void:
	var lose := FixtureScript.combat_result()
	lose["winnerId"] = "p2"
	await _expect_clash_variant(lose, true, true, "负局")
	var draw := FixtureScript.combat_result()
	draw["winnerId"] = null
	draw["damage"] = 0
	await _expect_clash_variant(draw, false, false, "平局")
	var ghost := FixtureScript.combat_result()
	ghost["mirror"] = true
	await _expect_clash_variant(ghost, true, false, "幽灵战")


## 摆一份战报并推进到对冲命中，断言伤害飘字是否出现、是否落在败方一侧。
func _expect_clash_variant(
	combat: Dictionary,
	expect_damage: bool,
	expect_below: bool,
	stage: String,
) -> void:
	var instance := await _combat_instance("2030-01-01T00:00:00Z", combat)
	if instance == null:
		_reset_store()
		return
	var clash: Node = instance.find_child("CombatHeroClash", true, false)
	_expect(clash != null, "%s对局页应有英雄对冲覆盖层" % stage)
	if clash == null:
		instance.queue_free()
		await get_tree().process_frame
		_reset_store()
		return
	if not _advance_to_clash(instance, clash):
		_expect(false, "%s演示结束后应进入对冲演出" % stage)
	else:
		instance._process(CombatHeroClash.HIT_MS / 1000.0 + 0.05)
		var damage_label: Variant = _fx_child(clash, "HeroClashDamage")
		_expect(
			(damage_label != null) == expect_damage,
			"%s伤害飘字出现与否不符合预期（实际%s）"
				% [stage, "有" if damage_label != null else "无"],
		)
		if damage_label != null:
			var river: Control = instance.find_child("CombatRiver", true, false)
			var center_y := river.get_global_rect().get_center().y if river != null else 0.0
			var above: bool = damage_label.global_position.y < center_y
			_expect(
				above == not expect_below,
				"%s伤害飘字应落在败方一侧，实际 y=%.1f / 河道中心 %.1f"
					% [stage, damage_label.global_position.y, center_y],
			)
	instance.queue_free()
	await get_tree().process_frame
	_reset_store()


## 胜局对冲：双方英雄卡靠岸后猛击、胜方顶退败方、败方飘出伤害，随后回位并恢复原卡。
func _check_hero_clash() -> void:
	var instance := await _combat_instance("2030-01-01T00:00:00Z")
	if instance == null:
		return
	var clash: Node = instance.find_child("CombatHeroClash", true, false)
	_expect(clash != null, "对局页应有英雄对冲覆盖层")
	if clash == null:
		instance.queue_free()
		await get_tree().process_frame
		_reset_store()
		return
	_expect(clash.mouse_filter == Control.MOUSE_FILTER_IGNORE, "对冲覆盖层不应拦截鼠标")
	var own_card: Control = instance._hero_row.hero_card()
	var opponent_card: Control = instance._combat_view.opponent_hero_card()
	_expect(own_card != null, "我方英雄卡应可用于对冲")
	_expect(opponent_card != null, "对手英雄卡应可用于对冲")
	_expect(_advance_to_clash(instance, clash), "演示结束后应进入对冲演出")
	_expect(clash.playing(), "对冲演出应处于进行中")
	_expect(_fx_child(clash, "HeroClashOwn") != null, "对冲应克隆我方英雄卡")
	_expect(_fx_child(clash, "HeroClashOpponent") != null, "对冲应克隆对手英雄卡")
	_expect(
		_clone_keeps_avatar(_fx_child(clash, "HeroClashOwn"), own_card),
		"我方英雄克隆卡应保留头像与描边",
	)
	_expect(
		_clone_keeps_avatar(_fx_child(clash, "HeroClashOpponent"), opponent_card),
		"对手英雄克隆卡应保留头像与描边",
	)
	_expect(own_card != null and own_card.modulate.a < 0.5, "对冲期间我方原卡应隐藏")
	_expect(opponent_card != null and opponent_card.modulate.a < 0.5, "对冲期间对手原卡应隐藏")
	instance._process(CombatHeroClash.HIT_MS / 1000.0 + 0.05)
	var label: Variant = _fx_child(clash, "HeroClashDamage")
	_expect(label != null, "胜局命中后应飘出伤害")
	if label is Label:
		_expect(
			(label as Label).text == "-5",
			"伤害数字应取服务端 damage，实际「%s」" % (label as Label).text,
		)
	instance._process(1.0)
	_expect(not clash.playing(), "回位后对冲演出应结束")
	_expect(_fx_child(clash, "HeroClashOwn") == null, "回位后我方克隆卡应释放")
	_expect(_fx_child(clash, "HeroClashOpponent") == null, "回位后对手克隆卡应释放")
	_expect(own_card != null and own_card.modulate.a > 0.5, "回位后我方原卡应恢复")
	_expect(opponent_card != null and opponent_card.modulate.a > 0.5, "回位后对手原卡应恢复")
	instance.queue_free()
	await get_tree().process_frame
	_reset_store()


## 推进到对冲开始；最多 30 拍 0.2 秒，避免固定步数被开战画面与停留边界影响。
func _advance_to_clash(instance: Node, clash: Node) -> bool:
	for _step in 30:
		instance._process(0.2)
		if clash.playing():
			return true
	return false


## 战斗回报：对冲演出结束后才发送一次 `CombatPlayed`，同一回合继续推进不重复发送。
func _check_combat_played_once() -> void:
	var socket := RecordingSocket.new()
	Net.socket = socket
	var instance := await _combat_instance("2030-01-01T00:00:00Z")
	if instance == null:
		_fake_disconnect()
		return
	_expect(_advance_to_clash(instance, instance._hero_clash), "演示结束后应进入对冲演出")
	var sent := _sent_count(socket, Protocol.MSG_COMBAT_PLAYED)
	_expect(sent == 0, "对冲演出结束前不应发送 CombatPlayed，实际 %d 次" % sent)
	# 演出总时长约 1.43 秒；按 0.4 秒一拍推进到结束之后。
	for _step in 4:
		instance._process(0.4)
	sent = _sent_count(socket, Protocol.MSG_COMBAT_PLAYED)
	_expect(sent == 1, "演出完成后应发送一次 CombatPlayed，实际 %d 次" % sent)
	for _step in 5:
		instance._process(0.4)
	sent = _sent_count(socket, Protocol.MSG_COMBAT_PLAYED)
	_expect(sent == 1, "同一回合继续推进不应重复发送 CombatPlayed，实际 %d 次" % sent)
	instance.queue_free()
	await get_tree().process_frame
	GameStore.view = {}
	_clear_combat()
	GameStore.turn = 1
	GameStore.phase = ""
	GameStore.deadline = ""
	_fake_disconnect()


## 服务端时间字段不参与演示：`startedAt` 早已过期也应从第一帧开始并显示开场。
func _check_combat_ignores_started_at() -> void:
	var combat := FixtureScript.combat_result()
	combat["startedAt"] = Time.get_datetime_string_from_unix_time(
		int(Time.get_unix_time_from_system()) - 10
	) + "Z"
	var instance := await _combat_instance("2030-01-01T00:00:00Z", combat)
	if instance == null:
		_reset_store()
		return
	var intro: Node = instance.find_child("CombatIntro", true, false)
	_expect(
		intro != null and intro.visible,
		"startedAt 过期也应显示开战画面",
	)
	var opponent_row: Node = instance.find_child("CombatOpponentRow", true, false)
	var first: Variant = (
		opponent_row.get_child(0)
		if opponent_row != null and opponent_row.get_child_count() > 0
		else null
	)
	_expect(
		first != null and _stats_text(first) == "6 / 8",
		"startedAt 过期也不应预先应用首条动作",
	)
	instance.queue_free()
	await get_tree().process_frame
	_reset_store()


## 开战画面：首条动作前出现，显示期间暂停演示；1.2 秒后淡出并恢复推进。
func _check_combat_intro_pauses_playback() -> void:
	var instance := await _combat_instance("2030-01-01T00:00:00Z")
	if instance == null:
		return
	var intro: Node = instance.find_child("CombatIntro", true, false)
	_expect(intro != null, "首次战斗应创建开战画面")
	if intro != null:
		_expect(intro.visible, "首条动作前开战画面应可见")
		_expect(
			intro.mouse_filter == Control.MOUSE_FILTER_IGNORE,
			"开战画面不应拦截鼠标",
		)
		var caption: Node = intro.find_child("CombatIntroCaption", true, false)
		_expect(
			caption is Label
				and (caption as Label).text
					== TranslationServer.translate("ui.game.combat.intro")
				and (caption as Label).text != "ui.game.combat.intro",
			"开战画面应显示已翻译的「战斗开始」",
		)
	var opponent_row: Node = instance.find_child("CombatOpponentRow", true, false)
	var first: Variant = (
		opponent_row.get_child(0)
		if opponent_row != null and opponent_row.get_child_count() > 0
		else null
	)
	_expect(
		first != null and _stats_text(first) == "6 / 8",
		"开战画面显示期间不应应用首条动作",
	)
	# 场景装载本身会吃掉几帧，取 0.4 秒留出余量。
	instance._process(0.4)
	_expect(intro != null and intro.visible, "0.4 秒内开战画面应仍在显示")
	first = (
		opponent_row.get_child(0)
		if opponent_row != null and opponent_row.get_child_count() > 0
		else null
	)
	_expect(
		first != null and _stats_text(first) == "6 / 8",
		"开战画面显示期间不应推进战斗演示",
	)
	instance._process(CombatIntro.INTRO_MS / 1000.0)
	_expect(intro != null and not intro.visible, "开战画面应在总时长后淡出")
	instance._process(0.4)
	first = (
		opponent_row.get_child(0)
		if opponent_row != null and opponent_row.get_child_count() > 0
		else null
	)
	_expect(
		first != null and _stats_text(first) == "6 / 2",
		"开战画面结束后应恢复推进并应用首条动作",
	)
	instance.queue_free()
	await get_tree().process_frame
	_reset_store()


## 幽灵战的开战画面：对手块带幽灵角标。
func _check_combat_intro_ghost() -> void:
	var combat := FixtureScript.combat_result()
	combat["mirror"] = true
	var instance := await _combat_instance("2030-01-01T00:00:00Z", combat)
	if instance == null:
		_reset_store()
		return
	var intro: Node = instance.find_child("CombatIntro", true, false)
	_expect(intro != null and intro.visible, "幽灵战也应显示开战画面")
	if intro != null:
		_expect(
			intro.find_child("GhostBadge", true, false) != null,
			"幽灵战开战画面应带幽灵角标",
		)
	instance.queue_free()
	await get_tree().process_frame
	_reset_store()


## 战斗阶段河道右端是「战斗中」徽标、不出现招募倒计时；回到招募恢复倒计时。
func _check_combat_hides_countdown() -> void:
	var instance := await _combat_instance("2030-01-01T00:00:00Z")
	if instance == null:
		return
	var recruit_river: Control = instance.find_child("RecruitRiver", true, false)
	_expect(
		recruit_river == null or not recruit_river.is_visible_in_tree(),
		"战斗阶段不应显示招募倒计时",
	)
	var pill: Label = instance.find_child("CombatStatusPill", true, false)
	_expect(
		pill != null
			and pill.is_visible_in_tree()
			and pill.text == TranslationServer.translate("ui.game.side_panel.combat"),
		"战斗河道右端应显示战斗中，实际「%s」" % ("" if pill == null else pill.text),
	)
	instance.queue_free()
	await get_tree().process_frame

	GameStore.phase = Protocol.PHASE_RECRUIT
	var view := FixtureScript.game_view()
	view["phase"] = Protocol.PHASE_RECRUIT
	GameStore.view = view
	GameStore.deadline = "2030-01-01T00:00:00Z"
	var recruit := await _check_scene("res://pages/game/game.tscn", false)
	if recruit != null:
		var combat_river: Control = recruit.find_child("CombatRiver", true, false)
		_expect(
			combat_river == null or not combat_river.is_visible_in_tree(),
			"招募阶段不应显示战斗河道",
		)
		var recruit_timer: Label = recruit.find_child("RecruitTimerLabel", true, false)
		var remaining_prefix := TranslationServer.translate(
			"ui.game.side_panel.remaining_seconds"
		).split("%")[0]
		_expect(
			recruit_timer != null and recruit_timer.text.contains(remaining_prefix),
			"招募阶段应恢复剩余秒数，实际「%s」" % ("" if recruit_timer == null else recruit_timer.text),
		)
		_expect_lane_backdrop(recruit, "ShopPanel", "BoardPanel", "招募")
		recruit.queue_free()
		await get_tree().process_frame
	GameStore.view = {}
	_clear_combat()
	GameStore.turn = 1
	GameStore.phase = ""
	GameStore.deadline = ""


## 攻方卡主动飞向目标再飞回：飞行中出现覆盖层克隆卡与原位隐藏，回位后原卡恢复。
func _check_attack_collision_flight() -> void:
	var instance := await _combat_instance("2030-01-01T00:00:00Z")
	if instance == null:
		return
	var source := _combat_card(instance, "mi_0")
	var target := _combat_card(instance, "mo_0")
	_expect(source != null, "攻方卡应在场")
	_expect(target != null, "目标卡应在场")
	if source == null or target == null:
		instance.queue_free()
		await get_tree().process_frame
		_reset_store()
		return
	var fx := instance.find_child("CombatFxLayer", true, false)
	_expect(fx != null, "战斗视图应有演出覆盖层")
	if fx != null:
		_expect(
			fx.mouse_filter == Control.MOUSE_FILTER_IGNORE,
			"演出覆盖层不应拦截鼠标",
		)
	# 开战画面结束后才开始计数；第一条攻击在 320ms 到期。
	instance._process(CombatIntro.INTRO_MS / 1000.0 + 0.1)
	instance._process(0.32)
	var clone := _fx_child(fx, "CombatFxAttack")
	_expect(clone != null, "攻击动作应产生飞行中的克隆卡")
	var source_hidden := source.modulate.a < 0.5
	_expect(
		source_hidden,
		"攻方原卡起飞后应隐藏，实际透明度 %.2f" % source.modulate.a,
	)
	_expect(
		_combat_card(instance, "mo_0") != null,
		"攻击动作不得让目标提前消失",
	)

	# 回程；回位后克隆释放、原卡恢复。步长按演出时长换算，
	# 并在 320ms 的下一拍到来前收尾，避免第二次攻击重新生成同名克隆。
	instance._process(CombatFx.FLY_MS / 1000.0 + 0.01)
	_expect(_fx_child(fx, "CombatFxAttack") != null, "回程中克隆卡应仍在")
	instance._process(CombatFx.FLY_MS / 1000.0)
	_expect(_fx_child(fx, "CombatFxAttack") == null, "回位后克隆卡应释放")
	var returned := _combat_card(instance, "mi_0")
	_expect(
		returned != null and returned.modulate.a > 0.5,
		"攻方回位后原卡应重新显示",
	)
	instance.queue_free()
	await get_tree().process_frame
	_reset_store()


## 缩放内容框下，演出层把画布坐标换算到自身局部时按整体变换计算，
## 不能只减 `global_position`，否则克隆卡与伤害飘字会偏移。
func _check_fx_local_scaled() -> void:
	var host := Control.new()
	host.size = Vector2(1280, 480)
	add_child(host)
	var frame := Control.new()
	frame.size = Vector2(1280, 720)
	frame.scale = Vector2(1280.0 / 1920.0, 1280.0 / 1920.0)
	host.add_child(frame)
	var card := Control.new()
	card.position = Vector2(400, 300)
	card.size = Vector2(84, 92)
	frame.add_child(card)
	var fx := CombatFx.new()
	fx.size = Vector2(1280, 720)
	frame.add_child(fx)
	await get_tree().process_frame
	var expected := fx.get_global_transform().affine_inverse() * card.global_position
	_expect(
		fx._local_point(card.global_position).is_equal_approx(expected),
		"缩放内容框下演出层应把画布坐标换算为局部坐标",
	)
	host.queue_free()
	await get_tree().process_frame


## 阵亡卡在攻方回位后消失：淡出时覆盖层仍有克隆，行内原卡已不可见。
func _check_death_fades_after_strike() -> void:
	var instance := await _combat_instance("2030-01-01T00:00:00Z")
	if instance == null:
		return
	# 开战画面结束后才开始计数；320ms 攻击、640ms 阵亡，推进到 0.66s。
	instance._process(CombatIntro.INTRO_MS / 1000.0 + 0.1)
	instance._process(0.5)
	instance._process(0.16)
	_expect(
		_combat_card(instance, "mo_0") == null,
		"阵亡后目标卡应移出阵容行",
	)
	var fx := instance.find_child("CombatFxLayer", true, false)
	_expect(_fx_child(fx, "CombatFxFade") != null, "阵亡后原位应留一张淡出中的克隆卡")
	instance._process(CombatFx.FADE_MS / 1000.0)
	_expect(_fx_child(fx, "CombatFxFade") == null, "淡出结束后克隆卡应释放")
	instance.queue_free()
	await get_tree().process_frame
	_reset_store()


## 阵亡发生在命中闪光未结束时：闪光条目引用的原卡已被行内回收，下一帧推进
## 不得再读到已释放的旧引用。
func _check_flash_after_card_free() -> void:
	var instance := await _combat_instance("2030-01-01T00:00:00Z")
	if instance == null:
		return
	var fx: Node = instance.find_child("CombatFxLayer", true, false)
	_expect(fx != null, "战斗视图应有演出覆盖层")
	if fx == null:
		instance.queue_free()
		await get_tree().process_frame
		_reset_store()
		return
	# 开战画面结束后按小步推进，并在每步之间让 queue_free 在帧末真正执行；
	# 目标阵亡时命中闪光仍在进行，原卡释放后闪光条目仍指向它。
	instance._process(CombatIntro.INTRO_MS / 1000.0 + 0.1)
	var died := false
	for _step in 40:
		instance._process(0.05)
		await get_tree().process_frame
		if _combat_card(instance, "mo_0") != null:
			continue
		died = true
		instance._process(0.05)
		await get_tree().process_frame
		break
	_expect(died, "攻击后的阵亡动作应让目标卡移出阵容行")
	_expect(
		fx._flashes.is_empty() and fx._punches.is_empty(),
		"阵亡卡释放后闪光与受击条目应被丢弃",
	)
	instance.queue_free()
	await get_tree().process_frame
	_reset_store()


## 战斗中和战斗结束回到棋盘后，公共摘要刷新不应让卡牌详情失效。
func _check_detail_survives_refresh() -> void:
	var instance := await _combat_instance("2030-01-01T00:00:00Z")
	if instance == null:
		_reset_store()
		return
	var detail: Control = instance.find_child("MinionDetailPanel", true, false)
	var combat_card := _combat_card(instance, "mi_0")
	_expect(detail != null and combat_card != null, "战斗视图应有详情面板与随从卡")
	if detail != null and combat_card != null:
		await _hover(instance, combat_card, combat_card.size / 2)
		_expect(detail.is_visible_in_tree(), "战斗卡首次悬停应显示详情")
		var view: Dictionary = GameStore.view.duplicate(true)
		view["players"][1]["hp"] = int(view["players"][1]["hp"]) - 1
		GameStore.view = view
		GameStore.view_changed.emit()
		await get_tree().process_frame
		await _push_motion(instance, Vector2(-40, -40))
		await _hover(instance, combat_card, combat_card.size / 2)
		_expect(
			detail.is_visible_in_tree(),
			"战斗阶段公共摘要刷新后，复用的战斗卡仍应显示详情",
		)

	GameStore.phase = Protocol.PHASE_RECRUIT
	GameStore.turn = 4
	var recruit: Dictionary = FixtureScript.game_view()
	recruit["phase"] = Protocol.PHASE_RECRUIT
	recruit["turn"] = 4
	GameStore.view = recruit
	_clear_combat()
	GameStore.view_changed.emit()
	await get_tree().process_frame
	await get_tree().process_frame
	var board_card: Control = instance.find_child("BoardMinion0", true, false)
	_expect(detail != null and board_card != null, "回到招募后应有棋盘随从卡")
	if detail != null and board_card != null:
		await _push_motion(instance, Vector2(-40, -40))
		await _hover(instance, board_card, board_card.size / 2)
		_expect(detail.is_visible_in_tree(), "战斗结束后棋盘卡应立即可看详情")
		var updated: Dictionary = GameStore.view.duplicate(true)
		updated["players"][1]["hp"] = int(updated["players"][1]["hp"]) - 1
		GameStore.view = updated
		GameStore.view_changed.emit()
		await get_tree().process_frame
		await _push_motion(instance, Vector2(-40, -40))
		await _hover(instance, board_card, board_card.size / 2)
		_expect(
			detail.is_visible_in_tree(),
			"战斗结束后的公共摘要刷新不应丢失棋盘卡详情",
		)
	instance.queue_free()
	await get_tree().process_frame
	_reset_store()


## 固定占位：一方随从全灭后该行高度与位置不变；对冲演出前后两行与河道都不动。
func _check_fixed_slots() -> void:
	GameStore.player_id = "p0"
	GameStore.phase = Protocol.PHASE_COMBAT
	GameStore.turn = 3
	GameStore.deadline = "2030-01-01T00:00:00Z"
	var view := FixtureScript.game_view()
	view["phase"] = Protocol.PHASE_COMBAT
	view["opponentPlayerId"] = "p2"
	GameStore.view = view
	_set_combat(FixtureScript.combat_result_wipe())
	var instance := await _check_scene("res://pages/game/game.tscn", false)
	if instance == null:
		_reset_store()
		return
	var opponent_row: Control = instance.find_child("CombatOpponentRow", true, false)
	var own_row: Control = instance.find_child("CombatOwnRow", true, false)
	var river: Control = instance.find_child("CombatRiver", true, false)
	var turn_label: Label = instance.find_child("CombatTurnLabel", true, false)
	_expect(opponent_row != null and own_row != null, "战斗视图应有两行随从")
	_expect(river != null and turn_label != null, "战斗视图应有河道与回合数")
	if opponent_row == null or own_row == null or river == null or turn_label == null:
		instance.queue_free()
		await get_tree().process_frame
		_reset_store()
		return
	var combat_panel: Control = instance.find_child("CombatPanel", true, false)
	var panel_height := -1.0
	var river_offset := -1.0
	if combat_panel != null:
		panel_height = combat_panel.size.y
		river_offset = river.global_position.y - combat_panel.global_position.y
	_expect(
		combat_panel != null and is_equal_approx(panel_height, 438.0),
		"战斗组合总高应为 438，实际 %.1f" % panel_height,
	)
	_expect(
		is_equal_approx(river_offset, 242.0),
		"战斗河道应位于组合顶部下方 242，实际 %.1f" % river_offset,
	)
	var opponent_y := opponent_row.global_position.y
	var own_y := own_row.global_position.y
	var river_y := river.global_position.y
	var row_height := opponent_row.size.y
	var river_height := river.size.y
	_expect(
		is_equal_approx(row_height, UITheme.metric("card-height")),
		"随从行应有固定行高 %d，实际 %.1f" % [UITheme.metric("card-height"), row_height],
	)
	_expect(
		is_equal_approx(river_height, UITheme.metric("river-height")),
		"河道应有固定行高 %d，实际 %.1f" % [UITheme.metric("river-height"), river_height],
	)
	_expect(
		opponent_y < river_y and river_y < own_y,
		"对手行、河道、我方行应自上而下排列",
	)
	var turn_text := TranslationServer.translate("ui.game.side_panel.turn") % 3
	_expect(turn_label.text == turn_text, "演出前河道只显示回合数，实际「%s」" % turn_label.text)

	# 开战画面结束后，320ms 的阵亡动作让对手行清空；
	# 行高与两行位置都必须保持不变。
	instance._process(CombatIntro.INTRO_MS / 1000.0 + 0.1)
	instance._process(0.4)
	await get_tree().process_frame
	_expect(opponent_row.get_child_count() == 0, "对手随从全灭后行内应为空")
	_expect(_placeholder_count(opponent_row) == 0, "空行不应显示提示文案")
	_expect(
		is_equal_approx(opponent_row.size.y, row_height),
		"空行应与有随从时等高，实际 %.1f" % opponent_row.size.y,
	)
	_expect(
		is_equal_approx(opponent_row.global_position.y, opponent_y),
		"对手行不应因清空而移动",
	)
	_expect(
		is_equal_approx(own_row.global_position.y, own_y),
		"我方行不应因对手清空而移动",
	)
	_expect(
		is_equal_approx(river.global_position.y, river_y),
		"河道不应因对手清空而移动",
	)

	# 推进到对冲演出：河道只保留回合数，两行与河道都不动。
	Sfx.clear_log()
	for _step in 8:
		instance._process(0.4)
	await get_tree().process_frame
	_expect(
		Sfx.count_cue(Sfx.CUE_COMBAT_END) == 1,
		"演示播完后应发出一次结束演出请求",
	)
	_expect(
		turn_label.text == turn_text,
		"对冲演出后河道仍只显示回合数，实际「%s」" % turn_label.text,
	)
	_expect(
		is_equal_approx(river.size.y, river_height),
		"演出出现不应改变河道高度，实际 %.1f" % river.size.y,
	)
	_expect(
		is_equal_approx(opponent_row.global_position.y, opponent_y),
		"演出出现后对手行位置不变",
	)
	_expect(
		is_equal_approx(own_row.global_position.y, own_y),
		"演出出现后我方行位置不变",
	)

	instance.queue_free()
	await get_tree().process_frame
	_reset_store()


## 阵容行内按实例 id 找随从卡。
func _combat_card(instance: Node, minion_id: String) -> Control:
	for row_name: Variant in ["CombatOwnRow", "CombatOpponentRow"]:
		var row: Node = instance.find_child(row_name, true, false)
		if row == null:
			continue
		for child: Variant in row.get_children():
			if (
				child is Control
				and not child.is_queued_for_deletion()
				and str(child.get_meta("minion_id", "")) == minion_id
			):
				return child
	return null


## 覆盖层上指定名称且尚未排队释放的节点。
func _fx_child(fx: Node, node_name: String) -> Control:
	if fx == null:
		return null
	for child in fx.get_children():
		if str(child.name) == node_name and not child.is_queued_for_deletion():
			return child
	return null


## 克隆卡必须和原件一样带头像与描边：`duplicate()` 会把 `_init()` 建的默认子层
## 叠在复制层之上，头像与描边被盖住，直接复制会在这里失败。
func _clone_keeps_avatar(clone: Control, source: Control) -> bool:
	if clone == null or source == null:
		return false
	if clone.get_child_count() != source.get_child_count():
		return false
	var clone_art := clone.find_child("AvatarFrameArt", true, false) as TextureRect
	var source_art := source.find_child("AvatarFrameArt", true, false) as TextureRect
	if clone_art == null or source_art == null or clone_art.texture != source_art.texture:
		return false
	var clone_ring: Variant = _ring_color(clone)
	return clone_ring != null and clone_ring == _ring_color(source)


func _ring_color(card: Control) -> Variant:
	var border := card.find_child("AvatarFrameBorder", true, false) as Panel
	if border == null:
		return null
	var box := border.get_theme_stylebox("panel") as StyleBoxFlat
	return box.border_color if box != null else null


## 清空战斗摆位，回到初始状态。
func _reset_store() -> void:
	GameStore.view = {}
	_clear_combat()
	GameStore.turn = 1
	GameStore.phase = ""
	GameStore.deadline = ""


## 已发送的信封中某种消息的数量。
func _sent_count(socket: RecordingSocket, type: String) -> int:
	var count := 0
	for text: Variant in socket.sent:
		var envelope: Variant = JSON.parse_string(str(text))
		if envelope is Dictionary and str(envelope.get("type", "")) == type:
			count += 1
	return count


## 战斗组合节点：
## - 旧的双方英雄条必须不存在，顶部恢复对手身份块；
## - 对手行、河道、我方行必须保留且顺序固定；
## - 河道在播放中与播放后都只显示回合数（结果由英雄对冲演出承载）。
func _expect_combat_center(instance: Node, finished: bool) -> void:
	var stage := "播放结束后" if finished else "播放中"
	_expect(instance.find_child("CombatOpponentStrip", true, false) == null, "战斗视图不应有对手英雄条（%s）" % stage)
	_expect(instance.find_child("CombatSelfStrip", true, false) == null, "战斗视图不应有我方英雄条（%s）" % stage)

	var opponent_view: Node = instance.find_child("OpponentHeroRow", true, false)
	_expect(opponent_view != null, "战斗顶部应恢复对手英雄行（%s）" % stage)
	if opponent_view != null:
		var portrait: Node = opponent_view.find_child("HeroCard", true, false)
		_expect(portrait != null, "对手英雄行应含英雄卡（%s）" % stage)
		_expect(portrait is GameHeroCard, "对手英雄卡应复用英雄卡组件（%s）" % stage)
		_expect(
			portrait != null and portrait.custom_minimum_size == Vector2(84, 84),
			"对手英雄卡应为 84×84（%s）" % stage,
		)

	var turn_label: Node = instance.find_child("CombatTurnLabel", true, false)
	var river: Node = instance.find_child("CombatRiver", true, false)
	var combat_gold: Node = instance.find_child("CombatGoldTile", true, false)
	_expect(combat_gold == null, "战斗河道不应显示金币（%s）" % stage)
	var opponent_row: Node = instance.find_child("CombatOpponentRow", true, false)
	var own_row: Node = instance.find_child("CombatOwnRow", true, false)
	_expect(river != null, "战斗河道应存在（%s）" % stage)
	_expect(turn_label != null, "战斗河道应显示回合数（%s）" % stage)
	_expect(opponent_row != null, "对手随从行仍在（%s）" % stage)
	_expect(own_row != null, "我方随从行仍在（%s）" % stage)
	_expect_combat_row_order(instance)
	_expect_lane_backdrop(instance, "CombatOpponentRowCenter", "CombatOwnRowCenter", stage)

	if turn_label == null:
		return
	var turn_text := TranslationServer.translate("ui.game.side_panel.turn") % GameStore.turn
	_expect(
		turn_label.text == turn_text,
		"战斗河道应只显示回合数（%s），实际「%s」" % [stage, turn_label.text],
	)
	if not finished:
		if opponent_row != null:
			_expect(opponent_row.get_child_count() == 2, "对手随从行应为 2 张")
		if own_row != null:
			_expect(own_row.get_child_count() == 3, "我方随从行应为 3 张")


## 车道背景：商店/棋盘两张区域提示图常驻页面容器，随阶段换车道来源但不消失。
## `shop_lane` / `board_lane` 给出当前阶段两条车道的控件名，用于核对水平居中。
func _expect_lane_backdrop(page: Node, shop_lane: String, board_lane: String, stage: String) -> void:
	var backdrop := page.find_child("GameLaneBackdrop", true, false) as Control
	_expect(backdrop != null, "对局页应有车道背景层（%s）" % stage)
	if backdrop == null:
		return
	var body := page.find_child(UILayout.PAGE_BODY_NAME, true, false) as Control
	_expect(
		body != null and backdrop.get_parent() == body,
		"车道背景应挂在 PageBody 下（%s）" % stage,
	)
	var surface := page.find_child(UILayout.PAGE_SURFACE_NAME, true, false) as Control
	var area := page.find_child(UILayout.SAFE_AREA_NAME, true, false) as Control
	if body != null and surface != null and area != null:
		_expect(
			surface.get_index() < backdrop.get_index()
				and backdrop.get_index() < area.get_index(),
			"车道背景应位于分区材质之上、安全区内容之下（%s）" % stage,
		)
	for entry: Variant in [
		["ShopLanePlate", shop_lane],
		["BoardLanePlate", board_lane],
	]:
		var plate := page.find_child(str(entry[0]), true, false) as TextureRect
		var lane := page.find_child(str(entry[1]), true, false) as Control
		_expect(
			plate != null and plate.texture != null and plate.is_visible_in_tree(),
			"车道背景应显示 %s（%s）" % [entry[0], stage],
		)
		_expect(
			plate != null and plate.mouse_filter == Control.MOUSE_FILTER_IGNORE,
			"车道背景不应接收输入（%s）" % stage,
		)
		if plate == null or lane == null:
			continue
		_expect(
			absf(plate.get_global_rect().get_center().x - lane.get_global_rect().get_center().x) < 1.5,
			"车道背景应对中 %s（%s）" % [entry[1], stage],
		)


## 战斗组合子节点顺序：对手身份块 → 对手行 → 河道 → 我方行（间距块可在其间）。
func _expect_combat_row_order(instance: Node) -> void:
	var body: Node = instance.find_child("CombatBody", true, false)
	if body == null:
		_expect(false, "战斗视图应有 CombatBody")
		return
	var order: Array = []
	for position: Variant in body.get_child_count():
		order.append(str(body.get_child(position).name))
	var expected := [
		"OpponentHeroRow",
		"OpponentWaiting",
		"CombatOpponentGap",
		"CombatOpponentRowCenter",
		"CombatRiverGap",
		"CombatRiver",
		"CombatOwnGap",
		"CombatOwnRowCenter",
	]
	_expect(
		order == expected,
		"战斗组合子节点顺序应为 %s，实际 %s" % [expected, order],
	)
