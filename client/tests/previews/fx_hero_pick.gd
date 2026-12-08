extends Node
## 选英雄覆盖层预览：在真实对局页上注入 HeroPickStarted 载荷，直接看选英雄阶段布局。
##
## 入口：`make ui-preview SETUP=res://tests/previews/fx_hero_pick.gd FIXTURE=game`
## 手机档位追加 `DEVICE=phone`；固定夹具数据，不改生产代码路径。

const PAGE_SCENE := "res://pages/game/game.tscn"
const CANDIDATES := ["adam-smith", "darwin", "gauss", "lavoisier"]
## 预览里已有两名玩家选完，便于检查座位点与「本人未选」状态。
const PICKED_SEATS := [1, 4]


static func build(_opts: Dictionary = {}) -> Node:
	GameStore.player_id = "p0"
	GameStore.hero_pick = _payload()
	var page := load(PAGE_SCENE) as PackedScene
	return page.instantiate()


## 载荷形状与 `HeroPickStarted` 一致：4 名候选、8 个座位、10 分钟后截止。
static func _payload() -> Dictionary:
	var players: Array = []
	for seat in range(8):
		players.append({
			"seat": seat,
			"playerId": "p%d" % seat,
			"displayName": "玩家%d" % seat,
			"isBot": seat > 0,
			"picked": PICKED_SEATS.has(seat),
		})
	return {
		"deadline": _deadline_in(600),
		"candidates": CANDIDATES.duplicate(),
		"players": players,
	}


static func _deadline_in(seconds: int) -> String:
	var target := int(Time.get_unix_time_from_system()) + seconds
	return Time.get_datetime_string_from_unix_time(target) + "Z"
