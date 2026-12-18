extends Node
## 全局状态：保存认证、房间与对局视图，只做服务端消息的字段搬运。

signal auth_changed
signal room_changed
signal view_changed
## 一封 `StateUpdate` 携带的领域事件；只服务动画与音效，不作为状态来源。
signal events_received(events: Array)
signal game_started
signal game_over
## 选英雄阶段开始或刷新；载荷已写入 `hero_pick`，页面据此导航到对局页。
signal hero_pick_started
## 房间被解散或本人被移出；页面据此提示原因并回大厅。
signal room_closed
signal error_received
signal social_changed
signal invite_received
signal invite_result_received
## 账号视图（`AccountView`）更新；账号页与大厅底栏据此展示绑定状态。
signal account_changed
## 绑定验证码已发出；账号页开始 60 秒倒计时。
signal phone_code_sent
## 房间内邀请 token 已创建；房间页据此打开 Steam 好友邀请。
signal room_invite_received
## 成就新解锁；参数为 Steam 成就 API 名，由 `Platform` 同步到 Steam。
signal achievement_unlocked(api_name: String)
## Steam 邀请不能处理：`already_in_room`；页面据此提示，不改房间状态。
signal steam_invite_rejected(reason: String)
## 匹配队列状态变化：入队、人数刷新或取消；`queue_state` 只在排队时有意义。
signal queue_changed
## 自动匹配成局；参数为分配的座位号，房间 id 已写入 `room_id`。
signal match_found(seat: int)
## 全服排行榜已更新；排行榜页据此重排。
signal leaderboard_changed
## 个人主页已更新；个人主页据此重排。
signal profile_changed
## 建议提交成功；建议弹窗据此展示成功态。
signal suggestion_submitted
## 建议提交失败；参数为稳定错误码。
signal suggestion_failed(code: String)
## 账号在别处登录、本端已被顶下线；登录页据此显示提示并停留，不自动重登。
signal login_required
## 接管进入进行中的对局：快照到达时本地还没有对局视图；页面据此进入对局页。
signal game_resumed

const SUGGESTION_PATH := "/api/v1/suggestions"
const SUGGESTION_TIMEOUT_SECONDS := 15.0

var player_id := ""
var player_code := ""
var token := ""
var display_name := ""
## 本人玩家头像 id；未选择时为空串，展示层回退默认头像。
var avatar_id := ""
## 服务端下发的本人账号视图；未登录时为空字典。
var account: Dictionary = {}
## 绑定验证码过期时间；只用于账号页倒计时。
var phone_code_expires_at := ""
## 本房间的 Steam 邀请 token 视图；离开房间即清空。
var room_invite: Dictionary = {}
## 未登录时收到的 Steam 邀请 token；认证成功后补发。
var pending_steam_invite := ""
## 已解锁成就：`achievementId -> steamApiName`，用于幂等补同步。
var unlocked_achievements: Dictionary = {}

var room_id := ""
var room_code := ""
var room_players: Array = []
## 本端已被顶下线；保持到下次登录成功，登录页据此不自动重登。
var session_replaced := false
## 开始时空位是否用机器人补满；以 `RoomUpdate` 下发的 `botFill` 为准。
var room_bot_fill := false
## 最近一次 `HeroPickStarted` 的载荷；不在选英雄阶段时为空字典。
var hero_pick: Dictionary = {}

## 本次结算的实际积分变化与段位前后；房间局四项为 null/空串。
var rating_delta: Variant = null
var rating_after: Variant = null
var tier_before := ""
var tier_after := ""
## 最近一次查询的全服排行榜条目。
var leaderboard: Array = []
## 最近一次查询的个人主页；未查询时为空字典。
var profile: Dictionary = {}
## 个人主页目标玩家与返回页面，由入口页写入。
var profile_target := ""
var profile_return_page := ""

## 最近一条 `QueueState`；未排队时为空字典。
var queue_state: Dictionary = {}
var queueing := false
## 入队时的本地毫秒时刻；等待时长由本地时钟累计，不依赖服务端下发节奏。
var queue_started_at_msec := 0
## `MatchFound` 分配的座位号；未匹配时为 -1。
var match_seat := -1

var phase := ""
var turn := 1
var deadline := ""
var view: Dictionary = {}
var last_seq := 0

var ranking: Array = []
var game_seed := ""
## 服务端下发的本人本局统计；结算页直接展示，不做二次计算。
var self_stats: Dictionary = {}
## `RoomClosed` 的原因：`kicked`（被移出）或 `dissolved`（房间解散）。
var room_closed_reason := ""
var last_error: Dictionary = {}
var last_combat: Dictionary = {}
## `last_combat` 所属回合；与当前 `turn` 不一致时不展示，避免旧战报被当成新战斗。
var last_combat_turn := -1
var timer_seconds := -1

## 好友视图：服务端下发的四段列表原样保存，展示排序由服务端负责。
var friends: Array = []
var incoming_requests: Array = []
var outgoing_requests: Array = []
var recent_players: Array = []
## 待处理的好友邀请；收到 `InviteAccepted` 或回执后按 `inviteId` 移除。
var pending_invites: Array = []
var last_invite_result: Dictionary = {}

## 建议提交 HTTP 客户端；首次提交时创建。
var _suggestion_http: HTTPRequest = null
var _suggestion_in_flight := false


func handle(type: String, payload: Dictionary) -> void:
	match type:
		Protocol.MSG_AUTH_RESULT:
			player_id = str(payload.get("playerId", ""))
			player_code = str(payload.get("playerCode", ""))
			token = str(payload.get("token", ""))
			session_replaced = false
			if token != "" and not Platform.is_steam():
				SessionStore.save_token(token)
			_flush_pending_steam_invite()
			auth_changed.emit()
		Protocol.MSG_ACCOUNT_VIEW:
			account = payload
			player_code = str(payload.get("playerCode", player_code))
			display_name = str(payload.get("displayName", display_name))
			avatar_id = str(payload.get("avatarId", avatar_id))
			account_changed.emit()
		Protocol.MSG_PHONE_CODE_SENT:
			phone_code_expires_at = str(payload.get("expiresAt", ""))
			phone_code_sent.emit()
		Protocol.MSG_ROOM_INVITE_CODE:
			room_invite = payload
			room_invite_received.emit()
		Protocol.MSG_ACHIEVEMENT_STATE:
			var unlocked: Variant = payload.get("unlocked", [])
			if unlocked is Array:
				for item: Variant in unlocked:
					if item is Dictionary:
						_unlock_achievement(item)
		Protocol.MSG_ACHIEVEMENT_UNLOCKED:
			_unlock_achievement(payload)
		Protocol.MSG_FRIEND_UPDATE:
			friends = payload.get("friends", [])
			incoming_requests = payload.get("incoming", [])
			outgoing_requests = payload.get("outgoing", [])
			recent_players = payload.get("recent", [])
			social_changed.emit()
		Protocol.MSG_FRIEND_INVITE:
			_upsert_invite(payload)
			social_changed.emit()
			invite_received.emit()
		Protocol.MSG_FRIEND_INVITE_RESULT:
			last_invite_result = payload
			_drop_invite(str(payload.get("inviteId", "")))
			social_changed.emit()
			invite_result_received.emit()
		Protocol.MSG_INVITE_ACCEPTED:
			# 接受邀请只拿到房间码；入房仍走普通 `JoinRoom`，避免跨房间任务挂载。
			_drop_invite(str(payload.get("inviteId", "")))
			social_changed.emit()
			reset_room()
			Net.send(Protocol.MSG_JOIN_ROOM, {"code": str(payload.get("roomCode", ""))})
		Protocol.MSG_ROOM_UPDATE:
			room_id = str(payload.get("roomId", ""))
			room_code = str(payload.get("code", ""))
			room_players = payload.get("players", [])
			room_bot_fill = bool(payload.get("botFill", false))
			phase = str(payload.get("phase", Protocol.PHASE_LOBBY))
			room_changed.emit()
		Protocol.MSG_HERO_PICK_STARTED:
			# 选英雄阶段还没进入对局视图：只保存载荷并发信号，不改 `view` 与 `phase`。
			hero_pick = payload
			hero_pick_started.emit()
		Protocol.MSG_QUEUE_STATE:
			queue_state = payload
			queueing = true
			queue_changed.emit()
		Protocol.MSG_MATCH_FOUND:
			# 匹配房不下发大厅 `RoomUpdate`；这里先写入房间 id，断线重连才能找回该局。
			match_seat = int(payload.get("seat", -1))
			room_id = str(payload.get("roomId", room_id))
			_clear_queue()
			match_found.emit(match_seat)
		Protocol.MSG_GAME_STARTED:
			_apply_view(payload.get("view", {}))
			clear_hero_pick()
			game_started.emit()
			view_changed.emit()
		Protocol.MSG_STATE_UPDATE:
			_apply_view(payload.get("view", {}))
			_emit_events(payload.get("events", []))
			view_changed.emit()
		Protocol.MSG_SNAPSHOT:
			# 只有接管进入进行中对局时本地还没有视图；正常对局重连不触发。
			var had_view := not view.is_empty()
			_apply_view(payload.get("view", {}))
			view_changed.emit()
			if not had_view and not view.is_empty():
				game_resumed.emit()
		Protocol.MSG_PHASE_CHANGED:
			phase = str(payload.get("phase", phase))
			turn = int(payload.get("turn", turn))
			deadline = str(payload.get("deadline", deadline))
			view_changed.emit()
		Protocol.MSG_TIMER_WARNING:
			timer_seconds = int(payload.get("secondsLeft", -1))
			view_changed.emit()
		Protocol.MSG_COMBAT_RESULT:
			last_combat = payload
			last_combat_turn = turn
			view_changed.emit()
		Protocol.MSG_GAME_OVER:
			ranking = payload.get("ranking", [])
			game_seed = str(payload.get("seed", ""))
			self_stats = payload.get("selfStats", {})
			# 房间局四项为 null；客户端只搬运，不在本地算分。
			rating_delta = payload.get("ratingDelta")
			rating_after = payload.get("ratingAfter")
			tier_before = str(payload.get("tierBefore", "") if payload.get("tierBefore") != null else "")
			tier_after = str(payload.get("tierAfter", "") if payload.get("tierAfter") != null else "")
			phase = Protocol.PHASE_GAME_OVER
			clear_hero_pick()
			game_over.emit()
		Protocol.MSG_LEADERBOARD:
			leaderboard = payload.get("entries", [])
			leaderboard_changed.emit()
		Protocol.MSG_PLAYER_PROFILE:
			profile = payload
			profile_changed.emit()
		Protocol.MSG_ROOM_CLOSED:
			# `reset_room` 会清空关闭原因，先暂存再在清空后写回，页面才能区分提示文案。
			var reason := str(payload.get("reason", ""))
			clear_hero_pick()
			reset_room()
			room_closed_reason = reason
			# 房间已在服务端退役（解散或被踢），账号成员关系已清理，不再补发 LeaveRoom。
			room_closed.emit()
		Protocol.MSG_ERROR:
			last_error = payload
			if str(payload.get("code", "")) == Protocol.ERROR_SESSION_REPLACED:
				# 顶号统一在这里收口：不当作普通错误弹给当前页面，直接回登录页。
				apply_session_replaced()
				_route_login()
				return
			# 已在房间时服务端拒绝入队；本地排队态已无意义，直接收起浮层。
			if str(payload.get("code", "")) == Protocol.ERROR_QUEUE_IN_ROOM:
				_clear_queue()
			error_received.emit()
		_:
			pass


## 事件只按消息转发一次：同一封 `StateUpdate` 的 `view_changed` 可能来自
## 多个字段，音效与动画不能按视图差异重复推断。
func _emit_events(value: Variant) -> void:
	if value is Array and not value.is_empty():
		events_received.emit(value)


func _apply_view(value: Variant) -> void:
	if not (value is Dictionary) or value.is_empty():
		return
	var previous_phase := phase
	view = value
	# `PlayerView` 必带 `roomId`：匹配房接管没有大厅 `RoomUpdate`，靠这里保留房间上下文，
	# 断线重连才能找回同一局。
	var view_room_id := str(view.get("roomId", ""))
	if view_room_id != "":
		room_id = view_room_id
	phase = str(view.get("phase", phase))
	turn = int(view.get("turn", turn))
	deadline = str(view.get("phaseDeadline", deadline))
	# 战报只属于刚结束的这一场：离开战斗（回到招募）即丢弃，否则没有本回合
	# `CombatResult` 的座位（未配对、已出局、消息丢失）会把旧战斗当新战斗重播。
	if previous_phase == Protocol.PHASE_COMBAT and phase != Protocol.PHASE_COMBAT:
		last_combat = {}
		last_combat_turn = -1


## 本端被顶下线：清空会话与房间状态，标记顶号并通知登录页。
##
## 不负责导航，由调用方决定去向，便于冒烟单独验证状态变化。
func apply_session_replaced() -> void:
	session_replaced = true
	reset_session()
	last_error = {"code": Protocol.ERROR_SESSION_REPLACED}
	login_required.emit()


## 顶号后统一回登录页；已经在登录页时不重复切场景，由登录页自己刷新提示。
func _route_login() -> void:
	var scene := get_tree().current_scene
	if scene != null and scene.scene_file_path == UINavigation.PAGE_LOGIN:
		return
	UINavigation.navigate(self, UINavigation.PAGE_LOGIN)


func reset_room() -> void:
	room_id = ""
	room_code = ""
	room_players = []
	room_bot_fill = false
	hero_pick = {}
	phase = ""
	turn = 1
	deadline = ""
	view = {}
	last_seq = 0
	ranking = []
	game_seed = ""
	self_stats = {}
	rating_delta = null
	rating_after = null
	tier_before = ""
	tier_after = ""
	room_closed_reason = ""
	last_error = {}
	last_combat = {}
	last_combat_turn = -1
	timer_seconds = -1
	room_invite = {}
	match_seat = -1
	_clear_queue()
	if is_instance_valid(Platform):
		Platform.leave_lobby()


## 结算页返回等待区：清本局视图与选英雄状态，保留房间成员与社交列表。
func clear_game_view() -> void:
	room_bot_fill = false
	hero_pick = {}
	phase = ""
	turn = 1
	deadline = ""
	view = {}
	ranking = []
	self_stats = {}
	rating_delta = null
	rating_after = null
	tier_before = ""
	tier_after = ""
	last_combat = {}
	last_combat_turn = -1
	timer_seconds = -1


## 清空选英雄载荷；离开选英雄阶段或回到等待区时调用。
func clear_hero_pick() -> void:
	hero_pick = {}


## 本人座位号；不在房间时为 -1。
func my_seat() -> int:
	for player: Variant in room_players:
		if str(player.get("playerId", "")) == player_id:
			var seat: Variant = player.get("seat")
			return -1 if seat == null else int(seat)
	return -1


## 本人是否房主；以服务端下发的 `isHost` 为准。
func am_host() -> bool:
	for player: Variant in room_players:
		if str(player.get("playerId", "")) == player_id:
			return bool(player.get("isHost", false))
	return false


## 本人座位是否已确认（准备）；按座位查找，不依赖成员顺序。
func my_ready() -> bool:
	var seat := my_seat()
	if seat < 0:
		return false
	for player: Variant in room_players:
		var value: Variant = player.get("seat")
		if value != null and int(value) == seat:
			return bool(player.get("ready", false))
	return false


## 战报是否属于当前回合。
func combat_is_current() -> bool:
	return not last_combat.is_empty() and last_combat_turn == turn


func reset_social() -> void:
	friends = []
	incoming_requests = []
	outgoing_requests = []
	recent_players = []
	pending_invites = []
	last_invite_result = {}


func reset_session() -> void:
	reset_room()
	reset_social()
	# 先清在途标记再取消：取消若同步触发 `request_completed`，迟到结果直接忽略。
	_suggestion_in_flight = false
	if _suggestion_http != null:
		_suggestion_http.cancel_request()
	player_id = ""
	player_code = ""
	token = ""
	display_name = ""
	avatar_id = ""
	account = {}
	leaderboard = []
	profile = {}
	profile_target = ""
	profile_return_page = ""
	phone_code_expires_at = ""
	unlocked_achievements = {}
	pending_steam_invite = ""
	SessionStore.clear_token()


## 令牌续登：启动自动续登与登录页共用，令牌失效由登录页清空并回到登录表单。
func login_token(token: String) -> void:
	if token == "":
		return
	Net.send(Protocol.MSG_AUTH_REQUEST, {"token": token})


## 手机号 + 密码登录。
func login_password(phone: String, password: String) -> void:
	Net.send(
		Protocol.MSG_AUTH_REQUEST,
		{"phone": phone.strip_edges(), "password": password}
	)


## 手机号 + 密码注册：注册成功服务端直接下发认证结果，无需再次登录。
func register_account(phone: String, password: String, display_name: String) -> void:
	var name := display_name.strip_edges()
	GameStore.display_name = name
	Net.send(
		Protocol.MSG_REGISTER_REQUEST,
		{
			"phone": phone.strip_edges(),
			"password": password,
			"displayName": name,
		}
	)


## Steam 登录：票据只在登录时使用，续登与重连仍走令牌。
## `override_name` 用于 Steam 首次登录时昵称被占用，玩家在登录页输入新名字后重发；
## 非空时优先于 Steam 个人资料名。
func login_steam(ticket: String, persona_name: String, override_name := "") -> void:
	var payload := {"steamTicket": ticket}
	var name := steam_display_name(override_name)
	if name == "":
		name = steam_display_name(persona_name)
	if name != "":
		payload["displayName"] = name
		display_name = name
	Net.send(Protocol.MSG_AUTH_REQUEST, payload)


## Steam 个人资料名只作展示：去空白后按字符截断到 20，与服务端上限一致。
static func steam_display_name(value: String) -> String:
	return value.strip_edges().left(20)


## 处理 Steam 好友邀请：未认证先缓存，已在房间只提示，成功则消费 token 入房。
func accept_steam_invite(invite_token: String) -> void:
	var value := invite_token.strip_edges()
	if value == "":
		return
	if player_id == "" or token == "" or not Net.is_open():
		pending_steam_invite = value
		return
	if room_id != "":
		# 页面按现有错误码展示「请先离开当前房间」，房间状态保持不变。
		last_error = {"code": Protocol.ERROR_ALREADY_IN_ROOM}
		error_received.emit()
		steam_invite_rejected.emit("already_in_room")
		return
	redeem_room_invite(value)


func _flush_pending_steam_invite() -> void:
	if pending_steam_invite == "" or room_id != "":
		return
	var value := pending_steam_invite
	pending_steam_invite = ""
	redeem_room_invite(value)


func request_account() -> void:
	Net.send(Protocol.MSG_REQUEST_ACCOUNT, {})


## 更换玩家头像；结果经 `AccountView` 写回 `avatar_id` 并触发 `account_changed`。
func set_avatar(value: String) -> void:
	Net.send(Protocol.MSG_SET_AVATAR, {"avatarId": value})


## 修改展示名；结果经 `AccountView` 写回 `display_name` 并触发 `account_changed`。
func set_display_name(value: String) -> void:
	Net.send(Protocol.MSG_SET_DISPLAY_NAME, {"displayName": value})


## 请求全服排行榜；结果经 `MSG_LEADERBOARD` 写入 `leaderboard`。
func request_leaderboard() -> void:
	Net.send(Protocol.MSG_REQUEST_LEADERBOARD, {})


## 当前账号的段位 id（服务端下发；未登录或缺失时为空串）。
func my_tier() -> String:
	return str(account.get("tier", ""))


## 当前账号积分；服务端未下发时为 0。
func my_rating() -> int:
	var value: Variant = account.get("rating", 0)
	return 0 if value == null else int(value)


## 打开个人主页：记录目标玩家与返回页面，由页面负责导航。
func open_profile(target_player_id: String, return_page: String) -> void:
	profile_target = target_player_id
	profile_return_page = return_page


## 请求个人主页；`target_player_id` 为空时请求本人。
func request_profile(target_player_id := "") -> void:
	var payload := {}
	if target_player_id != "":
		payload["playerId"] = target_player_id
	Net.send(Protocol.MSG_REQUEST_PROFILE, payload)


## 提交一条玩家建议；写接口用会话令牌鉴权，结果经信号回传。
##
## `target_id` 为空时不发送该字段，服务端按机制/其他分类校验。
func submit_suggestion(category: String, target_id: String, content: String) -> bool:
	if token == "":
		suggestion_failed.emit(Protocol.ERROR_AUTH_FAILED)
		return false
	if _suggestion_in_flight:
		return false
	if _suggestion_http == null:
		_suggestion_http = HTTPRequest.new()
		_suggestion_http.timeout = SUGGESTION_TIMEOUT_SECONDS
		_suggestion_http.request_completed.connect(_on_suggestion_completed)
		add_child(_suggestion_http)
	var body := {"category": category, "content": content}
	if target_id != "":
		body["targetId"] = target_id
	var headers := PackedStringArray([
		"Content-Type: application/json",
		"Accept: application/json",
		"Authorization: Bearer %s" % token,
	])
	var err := _suggestion_http.request(
		Net.http_url_for(Net.url, SUGGESTION_PATH),
		headers,
		HTTPClient.METHOD_POST,
		JSON.stringify(body),
	)
	if err != OK:
		suggestion_failed.emit(Protocol.ERROR_INTERNAL_ERROR)
		return false
	_suggestion_in_flight = true
	return true


func _on_suggestion_completed(
	result: int, response_code: int, _headers: PackedStringArray, body: PackedByteArray
) -> void:
	if not _suggestion_in_flight:
		return
	_suggestion_in_flight = false
	if result == HTTPRequest.RESULT_SUCCESS and response_code == 201:
		suggestion_submitted.emit()
		return
	var code := Protocol.ERROR_INTERNAL_ERROR
	var parsed: Variant = JSON.parse_string(body.get_string_from_utf8())
	if parsed is Dictionary:
		var value := str(parsed.get("code", ""))
		if value != "":
			code = value
	suggestion_failed.emit(code)


func request_phone_code(phone: String) -> void:
	Net.send(Protocol.MSG_REQUEST_PHONE_CODE, {"phone": phone.strip_edges()})


func bind_phone(phone: String, code: String) -> void:
	Net.send(
		Protocol.MSG_BIND_PHONE,
		{"phone": phone.strip_edges(), "code": code.strip_edges()},
	)


## 房主开始游戏；房主、阶段与准备情况由服务端校验。
func request_start() -> void:
	Net.send(Protocol.MSG_START_GAME, {})


## 房主切换机器人补位；房主与阶段由服务端校验。
func set_bot_fill(enabled: bool) -> void:
	Net.send(Protocol.MSG_SET_BOT_FILL, {"enabled": enabled})


## 选英雄阶段确认本人英雄；候选范围由服务端校验。
func select_hero(card_id: String) -> void:
	Net.send(Protocol.MSG_SELECT_HERO_CARD, {"cardId": card_id})


func create_room_invite() -> void:
	Net.send(Protocol.MSG_CREATE_ROOM_INVITE, {})


func redeem_room_invite(token: String) -> void:
	if token.strip_edges() == "":
		return
	Net.send(Protocol.MSG_REDEEM_ROOM_INVITE, {"token": token})


## 进入自动匹配队列；本地先进入排队态，人数与窗口以服务端 `QueueState` 为准。
func join_queue() -> void:
	if queueing:
		return
	queueing = true
	queue_state = {}
	queue_started_at_msec = Time.get_ticks_msec()
	queue_changed.emit()
	Net.send(Protocol.MSG_JOIN_QUEUE, {})


## 取消匹配：本地立即收起浮层；服务端取消不计败，也不扣分。
func leave_queue() -> void:
	var was_queueing := queueing
	_clear_queue()
	if was_queueing:
		Net.send(Protocol.MSG_LEAVE_QUEUE, {})


## 断线或回大厅时丢弃本地排队态；不发送取消，服务端按断线清理。
func abandon_queue() -> void:
	_clear_queue()


## 已等待秒数：从本地入队时刻起算，与服务端 `QueueState` 的下发节奏无关。
func queue_wait_seconds() -> float:
	if not queueing or queue_started_at_msec <= 0:
		return 0.0
	var elapsed := maxi(0, Time.get_ticks_msec() - queue_started_at_msec)
	return float(elapsed) / 1000.0


func _clear_queue() -> void:
	var changed := queueing or not queue_state.is_empty()
	queueing = false
	queue_state = {}
	queue_started_at_msec = 0
	if changed:
		queue_changed.emit()


func _unlock_achievement(item: Dictionary) -> void:
	var achievement_id := str(item.get("achievementId", ""))
	var api_name := str(item.get("steamApiName", ""))
	if achievement_id == "" or api_name == "":
		return
	if str(unlocked_achievements.get(achievement_id, "")) == api_name:
		return
	unlocked_achievements[achievement_id] = api_name
	achievement_unlocked.emit(api_name)


## 尚未过期的待处理邀请；服务端仍是最终校验方，这里只用于避免展示已过期的条目。
func live_invites() -> Array:
	var now := Time.get_unix_time_from_system()
	var result: Array = []
	for invite: Variant in pending_invites:
		var expires := UIFormat.unix_from_rfc3339(str(invite.get("expiresAt", "")))
		if expires <= 0.0 or expires > now:
			result.append(invite)
	return result


func _upsert_invite(payload: Dictionary) -> void:
	var invite_id := str(payload.get("inviteId", ""))
	if invite_id == "":
		return
	_drop_invite(invite_id)
	pending_invites.push_front(payload)


func _drop_invite(invite_id: String) -> void:
	if invite_id == "":
		return
	for index in range(pending_invites.size() - 1, -1, -1):
		if str(pending_invites[index].get("inviteId", "")) == invite_id:
			pending_invites.remove_at(index)


func player_name(pid: String) -> String:
	if pid == "":
		return ""
	for player: Variant in view.get("players", []):
		if str(player.get("playerId", "")) == pid:
			return str(player.get("displayName", pid))
	for player: Variant in room_players:
		if str(player.get("playerId", "")) == pid:
			return str(player.get("displayName", pid))
	return pid
